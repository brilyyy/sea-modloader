//! `ctx.api`, `ctx.config`, `ctx.read`, `ctx.toml`, `ctx.mount` and `ctx.every`: what a script reads from its
//! mod folder, the folders it mounts and its timers.

use crate::vm::{Vm, content_path, parts};
use mlua::{Function, Lua, Table, Value};
use sea_vfs::Vfs;
use std::{
    cell::RefCell,
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// `ctx.api`, the version of the script API.
const API: i32 = 1;
/// Bytes of a file read by `ctx.read` or `ctx.toml`, and of `config.toml`.
pub(crate) const READ_LIMIT: usize = 1024 * 1024;
const TIMER_LIMIT: usize = 32;

/// The folders one mod has mounted.
#[derive(Default)]
pub(super) struct Mounts {
    /// Made at the first `true`, kept until the script is replaced. Keyed like a game path.
    known: HashMap<String, Arc<Vfs>>,
    /// Turned on, oldest first.
    on: Vec<Arc<Vfs>>,
}

impl Mounts {
    /// Appends in priority order: the mount turned on last wins.
    pub(super) fn publish(&self, to: &mut Vec<Arc<Vfs>>) {
        to.extend(self.on.iter().rev().cloned());
    }

    /// Returns whether the published mounts changed.
    pub(super) fn set(&mut self, folder: &Path, name: &str, on: bool) -> mlua::Result<bool> {
        let invalid =
            || mlua::Error::runtime("mount folder must be a normal relative path under content/");
        let path = content_path(folder, name).ok_or_else(invalid)?;
        let key = sea_vfs::normalize(name)
            .filter(|key| key.contains('/'))
            .ok_or_else(invalid)?;
        let error = |e: String| mlua::Error::runtime(format!("mount {name:?}: {e}"));
        let mount = match self.known.get(&key) {
            Some(mount) => mount.clone(),
            None => {
                if !fs::metadata(&path)
                    .map_err(|e| error(e.to_string()))?
                    .is_dir()
                {
                    return Err(error("not a folder".into()));
                }
                if !on {
                    return Ok(false);
                }
                let mount = Arc::new(Vfs::new(vec![path]));
                self.known.insert(key, mount.clone());
                mount
            }
        };
        let at = self.on.iter().position(|other| Arc::ptr_eq(other, &mount));
        match (on, at) {
            (true, None) => self.on.push(mount),
            (false, Some(at)) => drop(self.on.remove(at)),
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// One `ctx.every`.
struct Timer {
    id: u64,
    period: Duration,
    next: Instant,
    function: Function,
}

#[derive(Default)]
pub(super) struct Timers {
    active: Vec<Timer>,
    last_id: u64,
}

impl Timers {
    /// Adds a timer and returns its id.
    fn start(&mut self, period: Duration, function: Function) -> mlua::Result<u64> {
        if self.active.len() >= TIMER_LIMIT {
            return Err(mlua::Error::runtime("timer limit reached (32)"));
        }
        self.last_id += 1;
        self.active.push(Timer {
            id: self.last_id,
            period,
            next: Instant::now() + period,
            function,
        });
        Ok(self.last_id)
    }
}

/// A regular file of at most `limit` bytes, without a UTF-8 BOM.
pub(super) fn read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    // Checked before opening: opening a pipe would block.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("not a file"));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other(format!(
            "larger than {} KiB",
            limit / 1024
        )));
    }
    if bytes.starts_with(b"\xef\xbb\xbf") {
        bytes.drain(..3);
    }
    Ok(bytes)
}

/// A file in the mod's folder, by a normal relative path.
fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    parts(name).map(|parts| parts.fold(folder.to_path_buf(), |path, part| path.join(part)))
}

/// A TOML file of at most [`READ_LIMIT`] bytes. The errors name it as `name`.
fn parse_toml(path: &Path, name: &str) -> mlua::Result<toml::Table> {
    let error = |e: String| mlua::Error::runtime(format!("{name}: {e}"));
    let bytes = read(path, READ_LIMIT).map_err(|e| error(e.to_string()))?;
    let text = String::from_utf8(bytes).map_err(|e| error(e.to_string()))?;
    toml::from_str(&text).map_err(|e| error(e.to_string()))
}

/// The mod's `config.toml`, empty without the file.
pub(super) fn config(folder: &Path) -> mlua::Result<toml::Table> {
    let path = folder.join("config.toml");
    match fs::metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(toml::Table::new()),
        _ => parse_toml(&path, "config.toml"),
    }
}

/// TOML as Luau values, for `ctx.config` and `ctx.toml`.
fn table(lua: &Lua, from: toml::Table) -> mlua::Result<Table> {
    let to = lua.create_table()?;
    for (key, item) in from {
        to.set(key, value(lua, item)?)?;
    }
    Ok(to)
}

fn value(lua: &Lua, from: toml::Value) -> mlua::Result<Value> {
    Ok(match from {
        toml::Value::String(s) => Value::String(lua.create_string(s)?),
        toml::Value::Integer(n) => Value::Number(n as f64),
        toml::Value::Float(n) => Value::Number(n),
        toml::Value::Boolean(b) => Value::Boolean(b),
        toml::Value::Datetime(d) => Value::String(lua.create_string(d.to_string())?),
        toml::Value::Array(items) => {
            let to = lua.create_table()?;
            for item in items {
                to.push(value(lua, item)?)?;
            }
            Value::Table(to)
        }
        toml::Value::Table(inner) => Value::Table(table(lua, inner)?),
    })
}

impl Vm {
    /// Adds the calls that stay usable after `init`, apart from `log` and `rewrite`.
    pub(super) fn api(&self, api: &Table, folder: &Path, config: toml::Table) -> mlua::Result<()> {
        api.set("api", API)?;
        api.set("config", table(&self.lua, config)?)?;
        self.add_read(api, folder)?;
        self.add_mount(api, folder)?;
        self.add_every(api)
    }

    fn add_read(&self, api: &Table, folder: &Path) -> mlua::Result<()> {
        let root = folder.to_path_buf();
        let budget = self.budget.clone();
        api.set(
            "read",
            self.lua.create_function(move |lua, name: String| {
                let path = inside(&root, &name).ok_or_else(|| {
                    mlua::Error::runtime("read path must be a normal relative path")
                })?;
                let bytes = budget
                    .file(|| read(&path, READ_LIMIT))
                    .map_err(|e| mlua::Error::runtime(format!("read {name:?}: {e}")))?;
                lua.create_string(bytes)
            })?,
        )?;
        let root = folder.to_path_buf();
        let budget = self.budget.clone();
        api.set(
            "toml",
            self.lua.create_function(move |lua, name: String| {
                let path = inside(&root, &name).ok_or_else(|| {
                    mlua::Error::runtime("toml path must be a normal relative path")
                })?;
                table(lua, budget.file(|| parse_toml(&path, &name))?)
            })?,
        )
    }

    fn add_mount(&self, api: &Table, folder: &Path) -> mlua::Result<()> {
        let folder = folder.to_path_buf();
        let mounts = self.mounts.clone();
        let dirty = self.dirty.clone();
        let budget = self.budget.clone();
        api.set(
            "mount",
            self.lua
                .create_function(move |_, (name, on): (String, Value)| {
                    // Luau truthiness would turn a forgotten argument into `false`.
                    let Value::Boolean(on) = on else {
                        return Err(mlua::Error::runtime("mount needs true or false"));
                    };
                    if budget.file(|| mounts.borrow_mut().set(&folder, &name, on))? {
                        dirty.set(true);
                    }
                    Ok(())
                })?,
        )
    }

    fn add_every(&self, api: &Table) -> mlua::Result<()> {
        let timers = self.timers.clone();
        api.set(
            "every",
            self.lua
                .create_function(move |lua, (seconds, function): (f64, Function)| {
                    // Also refuses NaN and infinity.
                    if !(0.1..=86_400.0).contains(&seconds) {
                        return Err(mlua::Error::runtime("every needs 0.1 to 86400 seconds"));
                    }
                    let period = Duration::from_secs_f64(seconds);
                    let id = timers.borrow_mut().start(period, function)?;
                    // `ctx.every` returns the function that stops this timer.
                    let timers: Rc<RefCell<Timers>> = timers.clone();
                    lua.create_function(move |_, ()| {
                        timers.borrow_mut().active.retain(|timer| timer.id != id);
                        Ok(())
                    })
                })?,
        )
    }

    pub(super) fn next_tick(&self) -> Option<Instant> {
        self.timers.borrow().active.iter().map(|t| t.next).min()
    }

    /// Runs the timers that are due, each at most once.
    pub(super) fn tick(&self, publish: impl Fn()) {
        let now = Instant::now();
        let due: Vec<_> = self
            .timers
            .borrow()
            .active
            .iter()
            .filter(|timer| timer.next <= now)
            .map(|timer| timer.id)
            .collect();
        for id in due {
            // Looked up again: an earlier callback may have stopped it. Not borrowed during the call.
            let function = self
                .timers
                .borrow_mut()
                .active
                .iter_mut()
                .find(|timer| timer.id == id)
                .map(|timer| {
                    timer.next = Instant::now() + timer.period;
                    timer.function.clone()
                });
            if let Some(function) = function {
                self.call("every", &publish, || function.call::<()>(()));
            }
        }
    }
}
