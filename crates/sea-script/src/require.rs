//! `require("./name")`: a `.luau` file of the mod, relative to the file that asks. Each file of
//! a script gets an environment of its own, and with it its own `require`.

use crate::{
    api::{READ_LIMIT, read},
    vm::{Budget, Stamp, stamp},
};
use mlua::{Lua, Table, Value, chunk::ChunkMode};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

/// Files being loaded at once: each level uses the thread's stack.
const DEPTH_LIMIT: usize = 32;

/// The files a script has asked for, each as it was then, also when it was missing: a change
/// reloads the script.
pub(crate) type Watch = Rc<RefCell<HashMap<PathBuf, Stamp>>>;

/// The modules of one VM.
pub(crate) struct Modules {
    budget: Rc<Budget>,
    pub(crate) folder: PathBuf,
    pub(crate) watch: Watch,
    /// By path in the mod's folder.
    pub(crate) loaded: RefCell<HashMap<String, Value>>,
    /// The files being run now, outermost first.
    pub(crate) running: RefCell<Vec<String>>,
}

impl Modules {
    pub(crate) fn new(folder: PathBuf, watch: Watch, budget: Rc<Budget>) -> Rc<Self> {
        Rc::new(Self {
            budget,
            folder,
            watch,
            loaded: RefCell::default(),
            running: RefCell::default(),
        })
    }
}

/// The globals of a file in the folder `at` of the mod: its own, which fall back to the sandbox's.
pub(crate) fn environment(
    lua: &Lua,
    modules: &Rc<Modules>,
    at: Vec<String>,
) -> mlua::Result<Table> {
    let env = lua.create_table()?;
    let meta = lua.create_table()?;
    meta.set("__index", lua.globals())?;
    meta.set("__metatable", false)?;
    env.set_metatable(Some(meta))?;
    let modules = modules.clone();
    env.set(
        "require",
        lua.create_function(move |lua, name: String| require(lua, &modules, &at, &name))?,
    )?;
    Ok(env)
}

/// The parts of the file `name` means in the folder `at`, `None` if it is not allowed.
fn resolve(at: &[String], name: &str) -> Option<Vec<String>> {
    if !name.starts_with("./") && !name.starts_with("../") {
        return None;
    }
    let mut parts = at.to_vec();
    for (i, part) in name.split(['/', '\\']).enumerate() {
        match part {
            "." if i == 0 => {}
            ".." => drop(parts.pop()?),
            "" | "." => return None,
            _ if part.contains([':', '\0']) => return None,
            _ => parts.push(part.into()),
        }
    }
    let last = name.rsplit(['/', '\\']).next();
    if matches!(last, Some("." | "..")) {
        return None;
    }
    parts.last_mut()?.push_str(".luau");
    Some(parts)
}

fn require(lua: &Lua, modules: &Rc<Modules>, at: &[String], name: &str) -> mlua::Result<Value> {
    let error = |e: String| mlua::Error::runtime(format!("require {name:?}: {e}"));
    let mut parts = resolve(at, name)
        .ok_or_else(|| error("must start with ./ or ../ and stay in the mod's folder".into()))?;
    let key = parts.join("/");
    if let Some(value) = modules.loaded.borrow().get(&key) {
        return Ok(value.clone());
    }
    {
        let running = modules.running.borrow();
        if let Some(start) = running.iter().position(|file| *file == key) {
            let cycle = running[start..].join(" -> ");
            return Err(error(format!("cycle: {cycle} -> {key}")));
        }
        if running.len() >= DEPTH_LIMIT {
            return Err(error("more than 32 files require each other".into()));
        }
    }
    let path = parts
        .iter()
        .fold(modules.folder.clone(), |p, part| p.join(part));
    // Before reading, so an edit during loading is seen later.
    let seen = modules.budget.file(|| stamp(&path));
    modules
        .watch
        .borrow_mut()
        .entry(path.clone())
        .or_insert(seen);
    let source = modules
        .budget
        .file(|| read(&path, READ_LIMIT))
        .map_err(|e| error(format!("{key}: {e}")))?;
    parts.pop();
    let env = environment(lua, modules, parts)?;
    modules.running.borrow_mut().push(key.clone());
    let value = lua
        .load(source)
        .set_name(path.to_string_lossy())
        .set_mode(ChunkMode::Text)
        .set_environment(env)
        .eval::<Value>();
    modules.running.borrow_mut().pop();
    let value = value?;
    modules.loaded.borrow_mut().insert(key, value.clone());
    Ok(value)
}
