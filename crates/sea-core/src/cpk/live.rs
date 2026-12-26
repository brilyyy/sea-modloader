//! Swaps the file a loader is about to read for a loose one: a script's choice, or a file under a
//! `replace_cpk` root. The game's own disk backend opens it, and Sea keeps it open while the loader has
//! it (docs/INTERNALS.md). Called from the hooks in `prepare`.

use crate::{
    cpk::{self, DISK_BACKEND, disk_path, kept::Kept, loader},
    patch::{self, memory},
};
use sea_script::Host;
use sea_vfs::Vfs;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    ffi::CString,
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

/// The game's device table. Its first entry is the disk device.
const DEVICES: usize = 0x3707b30;
/// The functions that the slots of the disk backend's table must point to.
const CPK_OPEN: usize = 0x15ad32c;
const CPK_CLOSE: usize = 0x15ad568;
const CPK_FILE_SIZE: usize = 0x15b0c84;
const CPK_READ: usize = 0x15ad5a4;
/// Non-zero when the game's open takes a path that is not ASCII.
const UNICODE_PATHS: usize = 0x3707b18;
/// The game converts a path into a buffer of this many wide characters.
const PATH_BUFFER: usize = 521;

type Open = unsafe extern "system" fn(*const u8, i32, i32, *mut usize) -> i32;
type Close = unsafe extern "system" fn(usize) -> i32;

/// A file Sea holds open in the game's backend, closed on drop.
struct Pin {
    object: usize,
    close: Close,
}

impl Drop for Pin {
    fn drop(&mut self) {
        // SAFETY: only Sea's successful opens enter this map. See docs/INTERNALS.md.
        unsafe { (self.close)(self.object) };
    }
}

/// Where a replacement comes from, for the log.
#[derive(Clone, Copy)]
enum Source {
    /// The `ctx` call that chose it.
    Script(&'static str),
    /// A `replace_cpk` root.
    Root,
}

struct Candidate {
    path: PathBuf,
    source: Source,
}

/// A candidate that opened.
struct Replacement {
    file: Candidate,
    pin: Pin,
    len: u64,
    opened: Instant,
}

pub struct Live {
    base: usize,
    /// Shared with the script host, for `served`.
    pub vfs: Option<Arc<Vfs>>,
    /// What is open for each loader, keyed by its address.
    pins: Mutex<HashMap<usize, Pin>>,
    /// Opened by `query`, with the length, for the `prepare` that follows. By the replacement's
    /// path, so a script that changes its choice is never served the old file.
    kept: Mutex<Kept<(Pin, u64)>>,
    hits: AtomicU64,
    warned: Mutex<HashSet<String>>,
}

impl Live {
    pub fn new(base: usize, roots: Vec<PathBuf>) -> Self {
        Self {
            base,
            vfs: (!roots.is_empty()).then(|| Arc::new(Vfs::new(roots))),
            pins: Mutex::default(),
            kept: Mutex::default(),
            hits: AtomicU64::new(0),
            warned: Mutex::default(),
        }
    }

    /// Whether the loader now reads a replacement of the file named at `path`.
    ///
    /// SAFETY: loader is guarded and its original prepare just succeeded.
    pub unsafe fn prepare(
        &self,
        loader: usize,
        path: usize,
        allow_new: bool,
        host: Option<&Host>,
        log: &File,
    ) -> bool {
        self.expire();
        // A successful reset excludes pending reads. Never call CRI under the map lock.
        let old = self.pins.lock().unwrap().remove(&loader);
        drop(old);
        if path == 0 {
            return false;
        }
        let mut buf = [0; patch::MAX_PATH];
        let bytes = memory::path(path, &mut buf);
        let result = std::str::from_utf8(bytes)
            .map_err(io::Error::other)
            .and_then(|name| {
                // SAFETY: still inside the successful prepare guard.
                unsafe { self.resolve(loader, name, allow_new, host, log) }
            });
        match result {
            Ok(replaced) => replaced,
            Err(e) => {
                self.warn(bytes, e, log);
                false
            }
        }
    }

    /// The length of the replacement of the file named at `path`, if there is one that opens.
    pub fn query(&self, path: usize, host: Option<&Host>, log: &File) -> Option<u64> {
        self.expire();
        let mut buf = [0; patch::MAX_PATH];
        let bytes = memory::path(path, &mut buf);
        let name = std::str::from_utf8(bytes).ok()?;
        if !cpk::logical(name) {
            return None;
        }
        let found = self.first_that_opens(name, self.candidates(name, host), log)?;
        let Replacement {
            file,
            pin,
            len,
            opened,
        } = found;
        let surplus = self.kept.lock().unwrap().add(file.path, (pin, len), opened);
        // Closed here, with the lock released.
        drop(surplus);
        Some(len)
    }

    /// Closes what `query` opened too long ago.
    fn expire(&self) {
        let old = self.kept.lock().unwrap().expire(Instant::now());
        // Closed here, with the lock released.
        drop(old);
    }

    /// SAFETY: as [`Live::prepare`].
    unsafe fn resolve(
        &self,
        loader: usize,
        name: &str,
        allow_new: bool,
        host: Option<&Host>,
        log: &File,
    ) -> io::Result<bool> {
        if !cpk::logical(name) {
            return Ok(false);
        }
        let mut candidates = self.candidates(name, host).peekable();
        if candidates.peek().is_none() {
            return Ok(false);
        }
        let fields = loader::fields(loader).ok_or(io::ErrorKind::InvalidData)?;
        let borrowed = loader::borrowed(loader)?;
        // A file that is in no archive, served only when the query hook announced it.
        let new = allow_new && cpk::loose(fields, borrowed);
        if !new && !cpk::entry(name, fields) {
            return Ok(false);
        }
        let table = memory::word(loader + loader::BACKEND)?.wrapping_sub(self.base);
        if !cpk::servable(new, borrowed, table) {
            let device = memory::word(loader + loader::DEVICE)? as u32;
            return Err(io::Error::other(format!(
                "unsupported backend: borrowed={borrowed} device={device} table={table:x}"
            )));
        }
        let queue = self.disk_queue()?;
        let Some(Replacement { file, pin, len, .. }) = self.first_that_opens(name, candidates, log)
        else {
            return Ok(false);
        };
        let object = pin.object;
        let old = self.pins.lock().unwrap().insert(loader, pin);
        drop(old);
        // SAFETY: called inside the successful prepare guard, before submit.
        unsafe { loader::replace(loader, object, len, self.base + DISK_BACKEND, queue) };
        let n = self.hits.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        if cpk::sample(n) {
            log_replacement(log, n, name, &file, len);
        }
        Ok(true)
    }

    /// What may replace `name`, best first: the scripts' choices, then the `replace_cpk` roots.
    fn candidates<'a>(
        &'a self,
        name: &'a str,
        host: Option<&Host>,
    ) -> impl Iterator<Item = Candidate> + 'a {
        let scripts = host.map(|host| host.overrides(name)).unwrap_or_default();
        let scripts = scripts.into_iter().map(|(call, path)| Candidate {
            path,
            source: Source::Script(call),
        });
        // Looked up only if no script's file opens.
        let rooted = std::iter::once_with(move || {
            Some(Candidate {
                path: self.vfs.as_ref()?.resolve(name)?,
                source: Source::Root,
            })
        });
        scripts.chain(rooted.flatten())
    }

    fn first_that_opens(
        &self,
        name: &str,
        candidates: impl Iterator<Item = Candidate>,
        log: &File,
    ) -> Option<Replacement> {
        for file in candidates {
            // Again: looking for the file may have taken a while.
            self.expire();
            let kept = self.kept.lock().unwrap().take(&file.path);
            let opened = match kept {
                Some(((pin, len), opened)) => Ok((pin, len, opened)),
                None => self
                    .open(&file.path)
                    .map(|(pin, len)| (pin, len, Instant::now())),
            };
            match opened {
                Ok((pin, len, opened)) => {
                    return Some(Replacement {
                        file,
                        pin,
                        len,
                        opened,
                    });
                }
                Err(e) => {
                    let e = match file.source {
                        Source::Script(call) => {
                            io::Error::other(format!("{call} {:?}: {e}", file.path))
                        }
                        Source::Root => e,
                    };
                    self.warn(name.as_bytes(), e, log);
                }
            }
        }
        None
    }

    /// The queue of the disk device, once its entry looks as expected.
    fn disk_queue(&self) -> io::Result<usize> {
        let entry = memory::word(self.base + DEVICES)?;
        if entry != 0
            && memory::word(entry)? as u32 == 0
            && memory::word(entry + 0x40)? == self.base + DISK_BACKEND
        {
            let queue = memory::word(entry + 0x50)?;
            if queue != 0 {
                return Ok(queue);
            }
        }
        Err(io::Error::other("unexpected disk device"))
    }

    /// Opens `path` with the game's disk backend; returns it with its length.
    fn open(&self, path: &Path) -> io::Result<(Pin, u64)> {
        let table = self.base + DISK_BACKEND;
        if memory::word(table + 0x18)? != self.base + CPK_OPEN
            || memory::word(table + 0x20)? != self.base + CPK_CLOSE
            || memory::word(table + 0x28)? != self.base + CPK_FILE_SIZE
            || memory::word(table + 0x30)? != self.base + CPK_READ
        {
            return Err(io::Error::other("unexpected disk backend functions"));
        }
        // Checked here too, so that `query` announces nothing that `prepare` would refuse.
        self.disk_queue()?;
        let path = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        // The game reads the path as ANSI unless its flag says otherwise.
        let passed = if path.is_ascii() || memory::word(self.base + UNICODE_PATHS)? as u32 != 0 {
            Some(Cow::Borrowed(path.as_bytes()))
        } else {
            disk_path::ansi(path).map(Cow::Owned)
        };
        // In wide characters, as the game counts it; only a short path is not the same length.
        let fits = |p: &Cow<[u8]>| {
            let len = if p.is_ascii() {
                p.len()
            } else {
                path.encode_utf16().count()
            };
            len < PATH_BUFFER
        };
        let path = passed
            .filter(fits)
            .ok_or_else(|| io::Error::other("unsupported disk path"))?;
        let path = CString::new(path)?;
        let mut object = 0;
        // SAFETY: verified image and disk slots, terminated path and writable output.
        let open: Open = unsafe { std::mem::transmute(self.base + CPK_OPEN) };
        // SAFETY: validated disk function and arguments above.
        if unsafe { open(path.as_ptr().cast(), 3, 0, &mut object) } != 0 || object == 0 {
            return Err(io::Error::other("cpk_open failed"));
        }
        // SAFETY: matching disk close slot takes the object returned by cpk_open.
        let pin = Pin {
            object,
            close: unsafe { std::mem::transmute::<usize, Close>(self.base + CPK_CLOSE) },
        };
        // The opened file is authoritative: it may have been edited since it was found.
        let len = memory::word(object + 8)? as u64;
        if !cpk::valid_len(len) {
            return Err(io::Error::other("unsupported size"));
        }
        Ok((pin, len))
    }

    fn warn(&self, bytes: &[u8], e: io::Error, mut log: &File) {
        let line = format!(
            "replace_cpk fallback path={:?}: {e}\n",
            String::from_utf8_lossy(bytes)
        );
        // Once per path and cause: the game may request a broken file repeatedly.
        let mut warned = self.warned.lock().unwrap();
        if !warned.contains(&line) {
            let _ = log.write_all(line.as_bytes());
            warned.insert(line);
        }
    }
}

fn log_replacement(mut log: &File, n: u64, name: &str, file: &Candidate, len: u64) {
    let path = &file.path;
    let _ = match file.source {
        Source::Root => {
            let root = cpk::root(path, name);
            writeln!(
                log,
                "replace_cpk n={n} path={name:?} root={root:?} len={len} file={path:?}"
            )
        }
        Source::Script(call) => writeln!(
            log,
            "replace_cpk n={n} path={name:?} {call}={path:?} len={len}"
        ),
    };
}
