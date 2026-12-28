//! The two CRI hooks. `cpk_prepare` runs for every file the game is about to load: there Sea swaps
//! files, tells scripts and logs. `cpk_query` answers with the size of Sea's file. Also owns the
//! state the hooks share, including the script host.

use super::{live::Live, loader};
use crate::{
    cpk, game, last_error,
    patch::{self, hook, memory, signatures::CPK},
};
use sea_script::{Event, Host};
use std::{
    fs::File,
    io::{self, Write},
    panic::catch_unwind,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

type Prepare = unsafe extern "system" fn(usize, usize, usize, i32, usize) -> i32;
type Query = unsafe extern "system" fn(usize, usize, *mut [u64; 6], *mut u32) -> i32;

static ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static QUERY: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static STATE: OnceLock<State> = OnceLock::new();
/// Set after a panic: the hooks then only call the game.
static DISABLED: AtomicBool = AtomicBool::new(false);
/// The query hook is in, so files that are in no archive can be served.
static NEW_FILES: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicU64 = AtomicU64::new(0);

struct State {
    log: File,
    /// `[sea.probe] cpk_prepare`: log the calls.
    probe: bool,
    live: Option<Live>,
    host: Option<Host>,
}

pub fn install(
    base: usize,
    log: &File,
    probe: bool,
    live: Option<Live>,
    host: Option<Host>,
) -> io::Result<()> {
    let sig = CPK.iter().find(|s| s.name == "cpk_prepare").unwrap();
    let serves_files = live.is_some();
    STATE
        .set(State {
            log: log.try_clone()?,
            probe,
            live,
            host,
        })
        .map_err(|_| io::Error::other("already initialized"))?;
    // SAFETY: the signatures verified the image. This site takes five MS x64 arguments.
    unsafe { hook::install(base, sig, detour as Prepare as usize, &ORIGINAL)? }
    if serves_files {
        let sig = CPK.iter().find(|s| s.name == "cpk_query").unwrap();
        // SAFETY: 015a2894 takes binder, name and two optional output pointers.
        match unsafe { hook::install(base, sig, query as Query as usize, &QUERY) } {
            Ok(()) => NEW_FILES.store(true, Ordering::Release),
            Err(e) => {
                let _ = writeln!(&*log, "new files disabled: {e}");
            }
        }
    }
    Ok(())
}

/// The script host, if scripts or plugins run.
pub fn host() -> Option<&'static Host> {
    STATE.get()?.host.as_ref()
}

/// Notices added, removed and renamed loose files, under the `replace_cpk` roots and in mounted
/// folders, for as long as the game runs: with either it never returns.
pub fn refresh_roots() {
    let Some(state) = STATE.get() else {
        return;
    };
    let vfs = state.live.as_ref().and_then(|live| live.vfs.as_ref());
    if vfs.is_none() && state.host.is_none() {
        return;
    }
    let mut took = Duration::ZERO;
    loop {
        // Spend at most a twentieth of the time on it.
        std::thread::sleep(Duration::from_secs(2).max(took * 20));
        let start = Instant::now();
        if let Some(vfs) = vfs {
            vfs.refresh();
        }
        if let Some(host) = &state.host {
            host.refresh_mounts();
        }
        took = start.elapsed();
    }
}

unsafe extern "system" fn detour(
    loader: usize,
    binder: usize,
    path: usize,
    entry: i32,
    file: usize,
) -> i32 {
    // SAFETY: install publishes the process-lifetime trampoline before making this detour reachable.
    let status = unsafe {
        let original: Prepare = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
        original(loader, binder, path, entry, file)
    };
    last_error::preserve(|| {
        if status == 0 {
            game::match_hooks::file(path);
        }
        if DISABLED.load(Ordering::Relaxed) {
            return;
        }
        let work = || {
            let state = STATE.get().unwrap();
            let mut replaced = false;
            if status == 0
                && let Some(live) = &state.live
            {
                // Only a load by name from a binder can be a file that no archive has.
                let allow_new =
                    binder != 0 && entry < 0 && file == 0 && NEW_FILES.load(Ordering::Acquire);
                // SAFETY: 015a7860 holds loader+134 across this successful prepare.
                replaced = unsafe {
                    live.prepare(loader, path, allow_new, state.host.as_ref(), &state.log)
                };
            }
            if status == 0
                && path != 0
                && let Some(host) = &state.host
                && host.listens()
            {
                emit_file_loaded(host, loader, path, replaced);
            }
            if state.probe {
                log_call(&state.log, loader, path, status, entry);
            }
        };
        if catch_unwind(work).is_err() {
            DISABLED.store(true, Ordering::Relaxed);
        }
    });
    status
}

/// Tells scripts and plugins about a file, if its name and length can be read.
fn emit_file_loaded(host: &Host, loader: usize, path: usize, replaced: bool) {
    let mut buf = [0; patch::MAX_PATH];
    let name = memory::path(path, &mut buf);
    if !name.is_empty()
        && name != b"<unreadable>"
        && name.len() < patch::MAX_PATH
        && let Some(fields) = loader::fields(loader)
        && fields.extracted != u64::MAX
    {
        host.try_emit(Event {
            path: String::from_utf8_lossy(name).into_owned(),
            len: fields.extracted,
            replaced,
        });
    }
}

/// The probe's line for a sampled call.
fn log_call(mut log: &File, loader: usize, path: usize, status: i32, entry: i32) {
    use std::fmt::Write as _;
    let n = CALLS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if !cpk::sample(n) {
        return;
    }
    // SAFETY: no preconditions.
    let tid = unsafe { GetCurrentThreadId() };
    let mut buf = [0; patch::MAX_PATH];
    let name = String::from_utf8_lossy(memory::path(path, &mut buf));
    let mut line =
        format!("cpk_prepare n={n} tid={tid} status={status} path={name:?} entryId={entry}");
    if let Some(f) = loader::fields(loader) {
        let _ = writeln!(
            line,
            " +1a8={} +1b8={} +1c0={} +1c8={:#x}",
            f.extracted, f.position, f.stored, f.object
        );
    } else {
        line.push_str(" loader=<unreadable>\n");
    }
    let _ = log.write_all(line.as_bytes());
}

unsafe extern "system" fn query(
    binder: usize,
    path: usize,
    info: *mut [u64; 6],
    found: *mut u32,
) -> i32 {
    // SAFETY: the trampoline is published before redirecting the verified entry point.
    let status = unsafe {
        let original: Query = std::mem::transmute(QUERY.load(Ordering::Acquire));
        original(binder, path, info, found)
    };
    last_error::preserve(|| {
        let asked = status == 0
            && binder != 0
            && path != 0
            && !found.is_null()
            && NEW_FILES.load(Ordering::Acquire)
            && !DISABLED.load(Ordering::Relaxed);
        if !asked {
            return;
        }
        // SAFETY: 015a2894 initializes every non-null found output.
        let archived = unsafe { found.read_unaligned() } != 0;
        if archived && info.is_null() {
            return;
        }
        let answer = || {
            let Some(State {
                log,
                live: Some(live),
                host,
                ..
            }) = STATE.get()
            else {
                return;
            };
            // SAFETY: the original filled info for a found entry and it is non-null above.
            let entry = archived.then(|| unsafe { info.read_unaligned() });
            if let Some(len) = live.query(path, entry, host.as_ref(), log) {
                // SAFETY: original wrote these same outputs (0x30 bytes and a u32).
                unsafe {
                    if !info.is_null() {
                        info.write_unaligned(cpk::query_info(entry, len));
                    }
                    found.write_unaligned(1);
                }
            }
        };
        if catch_unwind(answer).is_err() {
            DISABLED.store(true, Ordering::Relaxed);
        }
    });
    status
}
