//! `ctx.provide` and `ctx.served`: files a script makes, and the bytes of the files other mods
//! serve. A provided file is `sea/cache/<mod id>/<SHA-256 of its content>`, then a rewrite rule.

use crate::vm::{Vm, set_exact, source_key};
use mlua::Value;
use sha2::{Digest, Sha256};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
};

/// Bytes of one provided or served file.
const FILE_LIMIT: usize = 16 * 1024 * 1024;
/// Per mod, over the files it provides now.
const TOTAL_LIMIT: usize = 64 * 1024 * 1024;
const COUNT_LIMIT: usize = 1_000;
/// Bytes one mod writes while the game runs: replaced files stay until the next start. Tiny in
/// unit tests, so that they can reach it.
const SESSION_LIMIT: u64 = if cfg!(test) { 64 } else { 1 << 30 };
const TEMPORARY: &str = ".tmp";

/// The size of each file a VM provides now, by normalized game path.
pub(crate) type Provided = Rc<RefCell<HashMap<String, usize>>>;

/// Where one mod's provided files go.
#[derive(Clone)]
pub(crate) struct Cache {
    pub(crate) folder: PathBuf,
    /// Bytes written since the game started, also by VMs that are gone.
    pub(crate) written: Rc<Cell<u64>>,
}

/// The file another mod serves for a game path.
pub(crate) type Served = Box<dyn Fn(&str) -> Option<PathBuf>>;

/// Removes the files that earlier sessions left in the cache folders of `ids`. Only regular files
/// named as [`store`] names them, and no symbolic link is followed.
pub(crate) fn clean<'a>(cache: &Path, ids: impl Iterator<Item = &'a str>, log: &dyn Fn(&str)) {
    for id in ids {
        let mut folder = cache.to_path_buf();
        // An id may be nested: every level must be a real folder, not a link.
        let real = |path: &Path| fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
        let linked = !real(&folder)
            || id.split('/').any(|part| {
                folder.push(part);
                !real(&folder)
            });
        if linked {
            continue;
        }
        let remove = || -> io::Result<()> {
            for entry in fs::read_dir(&folder)? {
                let entry = entry?;
                let name = entry.file_name();
                if name.to_str().is_some_and(ours) && entry.file_type()?.is_file() {
                    fs::remove_file(entry.path())?;
                }
            }
            Ok(())
        };
        if let Err(error) = remove() {
            log(&format!("[{id}] old provided files not removed: {error}"));
        }
    }
}

fn ours(name: &str) -> bool {
    let name = name.strip_suffix(TEMPORARY).unwrap_or(name);
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The file in `cache` with this content. It is complete once it has its name.
fn store(cache: &Cache, data: &[u8]) -> io::Result<PathBuf> {
    let folder = &cache.folder;
    let name: String = Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let path = folder.join(&name);
    // Written by this session, as `clean` ran at its start: never touched again.
    if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() == data.len() as u64) {
        return Ok(path);
    }
    let written = cache.written.get() + data.len() as u64;
    if written > SESSION_LIMIT {
        return Err(io::Error::other(
            "the mod has written its 1 GiB to sea/cache until the game is started again",
        ));
    }
    fs::create_dir_all(folder)?;
    let temporary = folder.join(name + TEMPORARY);
    fs::write(&temporary, data)
        .and_then(|()| fs::rename(&temporary, &path))
        .inspect_err(|_| drop(fs::remove_file(&temporary)))?;
    cache.written.set(written);
    Ok(path)
}

/// The whole of a regular file of at most [`FILE_LIMIT`] bytes, as it is.
fn bytes(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(FILE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > FILE_LIMIT {
        return Err(io::Error::other("larger than 16 MiB"));
    }
    Ok(bytes)
}

impl Vm {
    /// Adds `ctx.provide` and `ctx.served`.
    pub(crate) fn files(
        &self,
        ctx: &mlua::Table,
        cache: Cache,
        provided: Provided,
        served: Served,
    ) -> mlua::Result<()> {
        let rules = self.rules.clone();
        let dirty = self.dirty.clone();
        let budget = self.budget.clone();
        ctx.set(
            "provide",
            self.lua
                .create_function(move |_, (path, data): (String, Value)| {
                    let error = |e: String| mlua::Error::runtime(format!("provide {path:?}: {e}"));
                    let key = source_key(&path)?;
                    if key.contains('*') {
                        return Err(error("the path cannot have *".into()));
                    }
                    let mut rules = rules.borrow_mut();
                    let mut provided = provided.borrow_mut();
                    // The length is checked before anything is copied.
                    let len = match &data {
                        Value::Nil => {
                            if set_exact(&mut rules, key.clone(), None)? {
                                dirty.set(true);
                            }
                            provided.remove(&key);
                            return Ok(());
                        }
                        Value::String(data) => data.as_bytes().len(),
                        Value::Buffer(data) => data.len(),
                        _ => return Err(error("data must be a string, a buffer or nil".into())),
                    };
                    if len == 0 {
                        return Err(error("the data is empty".into()));
                    }
                    if len > FILE_LIMIT {
                        return Err(error("the data is larger than 16 MiB".into()));
                    }
                    let old = provided.get(&key).copied();
                    if old.is_none() && provided.len() >= COUNT_LIMIT {
                        return Err(error("file limit reached (1000)".into()));
                    }
                    if provided.values().sum::<usize>() - old.unwrap_or(0) + len > TOTAL_LIMIT {
                        return Err(error("size limit reached (64 MiB)".into()));
                    }
                    let file = budget
                        .file(|| match &data {
                            Value::String(data) => store(&cache, &data.as_bytes()),
                            Value::Buffer(data) => store(&cache, &data.to_vec()),
                            _ => unreachable!(),
                        })
                        .map_err(|e| error(e.to_string()))?;
                    if set_exact(&mut rules, key.clone(), Some(file))? {
                        dirty.set(true);
                    }
                    provided.insert(key, len);
                    Ok(())
                })?,
        )?;
        let budget = self.budget.clone();
        ctx.set(
            "served",
            self.lua.create_function(move |lua, path: String| {
                let Some(file) = budget.file(|| served(&path)) else {
                    return Ok(None);
                };
                let data = budget
                    .file(|| bytes(&file))
                    .map_err(|e| mlua::Error::runtime(format!("served {path:?}: {e}")))?;
                lua.create_string(data).map(Some)
            })?,
        )
    }
}
