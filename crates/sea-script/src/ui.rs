//! `ctx.overlay.text`, `ctx.key` and `ctx.store`: the overlay page, the key handlers and the values
//! a mod saves between runs.

use crate::{api::read, vm::Vm};
use mlua::{Function, Lua, Table, Value};
use std::{
    cell::RefCell,
    fs::{self, File},
    io::{self, Write},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

/// Bytes and lines of one overlay page.
pub(crate) const TEXT_LIMIT: usize = 4096;
pub(crate) const LINE_LIMIT: usize = 40;
/// Bytes of one mod's data file.
const STORE_LIMIT: usize = 64 * 1024;
/// Largest integer a Luau number holds exactly.
const EXACT: f64 = 9_007_199_254_740_992.0;

const NAMES: [(&str, u8); 31] = [
    ("Backspace", 0x08),
    ("Enter", 0x0d),
    ("Escape", 0x1b),
    ("Space", 0x20),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Insert", 0x2d),
    ("Delete", 0x2e),
    // The key right of 0, not the numpad's.
    ("Minus", 0xbd),
    // `VK_GAMEPAD_*`: the DLL reads these from XInput.
    ("PAD_A", 0xc3),
    ("PAD_B", 0xc4),
    ("PAD_X", 0xc5),
    ("PAD_Y", 0xc6),
    ("PAD_RB", 0xc7),
    ("PAD_LB", 0xc8),
    ("PAD_LT", 0xc9),
    ("PAD_RT", 0xca),
    ("PAD_UP", 0xcb),
    ("PAD_DOWN", 0xcc),
    ("PAD_LEFT", 0xcd),
    ("PAD_RIGHT", 0xce),
    ("PAD_START", 0xcf),
    ("PAD_BACK", 0xd0),
    ("PAD_LS", 0xd1),
    ("PAD_RS", 0xd2),
];

/// The Windows virtual-key code of a key name accepted by `ctx.key` and `[sea.overlay] key`.
pub fn key_code(name: &str) -> Option<u8> {
    if let &[c @ (b'A'..=b'Z' | b'0'..=b'9')] = name.as_bytes() {
        return Some(c);
    }
    if let Some(n) = name.strip_prefix('F') {
        // Not `parse` alone: it also takes "+1" and "01".
        return (1..=12u8).find(|i| i.to_string() == n).map(|i| 0x6f + i);
    }
    let named = NAMES.iter().find(|(known, _)| *known == name);
    named.map(|&(_, code)| code)
}

/// The name [`key_code`] takes for `code`.
pub fn key_name(code: u8) -> Option<String> {
    match code {
        b'A'..=b'Z' | b'0'..=b'9' => Some(char::from(code).into()),
        0x70..=0x7b => Some(format!("F{}", code - 0x6f)),
        _ => {
            let named = NAMES.iter().find(|&&(_, known)| known == code);
            named.map(|&(name, _)| name.into())
        }
    }
}

/// `ctx.overlay.text`: whether the page changed.
pub(super) fn set_page(page: &mut Option<Arc<str>>, text: Option<String>) -> mlua::Result<bool> {
    if let Some(text) = &text
        && (text.len() > TEXT_LIMIT || text.lines().count() > LINE_LIMIT)
    {
        return Err(mlua::Error::runtime(
            "overlay text is over 4096 bytes or 40 lines",
        ));
    }
    if page.as_deref() == text.as_deref() {
        return Ok(false);
    }
    *page = text.map(Arc::from);
    Ok(true)
}

/// One mod's saved values.
pub(crate) struct Store {
    path: PathBuf,
    /// `None` for a broken file: it is never overwritten.
    values: Option<toml::Table>,
    dirty: bool,
}

/// The values in a data file, empty without the file.
fn load(path: &std::path::Path) -> Result<toml::Table, String> {
    match read(path, STORE_LIMIT) {
        Ok(bytes) => String::from_utf8(bytes)
            .map_err(|e| e.to_string())
            .and_then(|text| toml::from_str(&text).map_err(|e| e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(toml::Table::new()),
        Err(e) => Err(e.to_string()),
    }
}

impl Store {
    pub(super) fn open(path: PathBuf, log: &dyn Fn(&str)) -> Self {
        let values = load(&path)
            .inspect_err(|e| {
                log(&format!(
                    "store: {path:?} is broken and stays as it is: {e}"
                ))
            })
            .ok();
        Self {
            path,
            values,
            dirty: false,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&toml::Value> {
        self.values.as_ref()?.get(key)
    }

    pub(crate) fn set(&mut self, key: String, value: Option<toml::Value>) -> mlua::Result<()> {
        let values = self
            .values
            .as_mut()
            .ok_or_else(|| mlua::Error::runtime("store: the data file is broken"))?;
        if values.get(&key) == value.as_ref() {
            return Ok(());
        }
        let Some(value) = value else {
            values.remove(&key);
            self.dirty = true;
            return Ok(());
        };
        let old = values.insert(key.clone(), value);
        let size = toml::to_string(values)
            .map_err(mlua::Error::external)?
            .len();
        if size > STORE_LIMIT {
            match old {
                Some(old) => values.insert(key, old),
                None => values.remove(&key),
            };
            return Err(mlua::Error::runtime("store limit reached (64 KiB)"));
        }
        self.dirty = true;
        Ok(())
    }

    /// Writes changes through a temporary file, so a crash cannot leave half a file.
    pub(super) fn save(&mut self) -> Result<(), String> {
        let Some(values) = self.values.as_ref().filter(|_| self.dirty) else {
            return Ok(());
        };
        self.dirty = false;
        // It may have been broken by hand since it was loaded.
        load(&self.path)?;
        let text = toml::to_string(values).map_err(|e| e.to_string())?;
        // Appended, not `with_extension`: ids may contain dots.
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        let write = || {
            fs::create_dir_all(self.path.parent().unwrap())?;
            let mut file = File::create(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, &self.path)
        };
        write().map_err(|e: io::Error| e.to_string())
    }
}

impl Vm {
    /// Adds `ctx.overlay`, `ctx.key` and `ctx.store`.
    pub(super) fn ui(&self, api: &Table) -> mlua::Result<()> {
        self.add_overlay(api)?;
        self.add_key(api)?;
        self.add_store(api)
    }

    fn add_overlay(&self, api: &Table) -> mlua::Result<()> {
        let page = self.page.clone();
        let dirty = self.dirty.clone();
        let overlay = self.lua.create_table()?;
        overlay.set(
            "text",
            self.lua.create_function(move |_, text: Option<String>| {
                if set_page(&mut page.borrow_mut(), text)? {
                    dirty.set(true);
                }
                Ok(())
            })?,
        )?;
        api.set("overlay", overlay)
    }

    fn add_key(&self, api: &Table) -> mlua::Result<()> {
        let keys = self.keys.clone();
        let dirty = self.dirty.clone();
        api.set(
            "key",
            self.lua
                .create_function(move |_, (name, function): (String, Option<Function>)| {
                    let code = key_code(&name)
                        .ok_or_else(|| mlua::Error::runtime(format!("unknown key {name:?}")))?;
                    match function {
                        Some(function) => drop(keys.borrow_mut().insert(code, function)),
                        None => drop(keys.borrow_mut().remove(&code)),
                    }
                    dirty.set(true);
                    Ok(())
                })?,
        )
    }

    fn add_store(&self, api: &Table) -> mlua::Result<()> {
        let store = self.lua.create_table()?;
        let values: Rc<RefCell<Store>> = self.store.clone();
        let settings = self.settings.clone();
        store.set(
            "get",
            self.lua.create_function(move |lua, key: String| {
                let store = values.borrow();
                let value = store.get(&key);
                // A setting reads as its page shows it, also when nothing usable is stored.
                match settings.borrow().get(&key, value) {
                    Some(value) => to_lua(lua, Some(&value)),
                    None => to_lua(lua, value),
                }
            })?,
        )?;
        let values = self.store.clone();
        let settings = self.settings.clone();
        let dirty = self.dirty.clone();
        store.set(
            "set",
            self.lua
                .create_function(move |_, (key, value): (String, Value)| {
                    let settings = settings.borrow();
                    let value = settings.check(&key, to_toml(value)?)?;
                    // The page may show the key.
                    if !settings.is_empty() {
                        dirty.set(true);
                    }
                    values.borrow_mut().set(key, value)
                })?,
        )?;
        api.set("store", store)
    }
}

/// A saved value as Luau sees it. Tables and dates, only possible by hand edit, are `nil`.
pub(crate) fn to_lua(lua: &Lua, value: Option<&toml::Value>) -> mlua::Result<Value> {
    Ok(match value {
        Some(toml::Value::String(s)) => Value::String(lua.create_string(s)?),
        Some(toml::Value::Integer(n)) => Value::Number(*n as f64),
        Some(toml::Value::Float(n)) => Value::Number(*n),
        Some(toml::Value::Boolean(b)) => Value::Boolean(*b),
        _ => Value::Nil,
    })
}

/// What `ctx.store.set` saves. `None` removes the key.
fn to_toml(value: Value) -> mlua::Result<Option<toml::Value>> {
    Ok(match value {
        Value::Nil => None,
        Value::Boolean(b) => Some(toml::Value::Boolean(b)),
        Value::Integer(n) => Some(toml::Value::Integer(n)),
        Value::Number(n) if n.is_finite() => Some(number(n)),
        Value::String(s) => Some(toml::Value::String(s.to_str()?.to_owned())),
        _ => return Err(refused_value()),
    })
}

/// How a finite number is saved: without ".0" when whole and exact.
pub(crate) fn number(n: f64) -> toml::Value {
    if n.fract() == 0.0 && n.abs() <= EXACT {
        toml::Value::Integer(n as i64)
    } else {
        toml::Value::Float(n)
    }
}

pub(crate) fn refused_value() -> mlua::Error {
    mlua::Error::runtime("store takes strings, finite numbers, booleans and nil")
}
