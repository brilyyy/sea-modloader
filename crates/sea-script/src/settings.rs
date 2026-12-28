//! `ctx.settings`: a list of sliders, toggles and choices on the mod's overlay page. The values
//! live in the store under their keys; `ctx.store` reads and writes them through [`Settings`].

use crate::{
    ui::{LINE_LIMIT, TEXT_LIMIT, key_code},
    vm::Vm,
};
use mlua::{Function, Table, Value};
use std::{fmt::Write, rc::Rc, sync::Arc};

/// With the next two, the list and its hint always fit a page.
const ITEM_LIMIT: usize = 32;
/// Bytes of a key or a label.
const NAME_LIMIT: usize = 48;
/// Bytes of one value of a choice.
const CHOICE_LIMIT: usize = 24;
/// Steps from one end of a slider to the other.
const STEP_LIMIT: f64 = 10_000.0;
/// Rows the list keeps however long the script's text is.
const MIN_ROWS: usize = 3;

enum Kind {
    Slider { min: f64, max: f64, step: f64 },
    Toggle,
    Choice(Vec<String>),
}

struct Item {
    key: String,
    label: String,
    kind: Kind,
    default: toml::Value,
}

/// What one `ctx.settings` call set up, empty without it.
#[derive(Default)]
pub(crate) struct Settings {
    items: Vec<Item>,
    selected: usize,
    function: Option<Function>,
    /// `ctx.overlay.is_open`.
    pub(crate) is_open: Option<Rc<dyn Fn() -> bool>>,
}

fn error(message: impl std::fmt::Display) -> mlua::Error {
    mlua::Error::runtime(format!("settings: {message}"))
}

/// A number as `ctx.store` saves it, with 0 for -0.
fn number(n: f64) -> toml::Value {
    crate::ui::number(n + 0.0)
}

fn as_number(value: &toml::Value) -> Option<f64> {
    match value {
        toml::Value::Integer(n) => Some(*n as f64),
        toml::Value::Float(n) => Some(*n),
        _ => None,
    }
}

/// The last step of a slider, counted from `min`.
fn top(min: f64, max: f64, step: f64) -> f64 {
    ((max - min) / step + 1e-9).floor()
}

/// `min + n * step`, rounded to the digits `min` and `step` are written with.
fn grid(min: f64, step: f64, n: f64) -> f64 {
    let digits = |x: f64| x.to_string().split_once('.').map_or(0, |(_, d)| d.len());
    let digits = digits(min).max(digits(step));
    let exact = min + n * step;
    format!("{exact:.digits$}").parse().unwrap_or(exact)
}

impl Item {
    /// `value` as this setting holds it, `None` if it cannot.
    fn accept(&self, value: &toml::Value) -> Option<toml::Value> {
        match &self.kind {
            &Kind::Slider { min, max, step } => {
                let v = as_number(value).filter(|v| (min..=max).contains(v))?;
                let n = ((v - min) / step).round().min(top(min, max, step));
                Some(number(grid(min, step, n)))
            }
            Kind::Toggle => value.as_bool().map(toml::Value::Boolean),
            Kind::Choice(values) => {
                let v = value.as_str().filter(|v| values.iter().any(|a| a == v))?;
                Some(v.into())
            }
        }
    }

    fn value(&self, stored: Option<&toml::Value>) -> toml::Value {
        let stored = stored.and_then(|value| self.accept(value));
        stored.unwrap_or_else(|| self.default.clone())
    }

    /// The value one press of Left (`-1`) or Right (`1`) from `now`.
    fn step(&self, now: &toml::Value, by: isize) -> toml::Value {
        match &self.kind {
            &Kind::Slider { min, max, step } => {
                let at = ((as_number(now).unwrap_or(min) - min) / step).round();
                let n = (at + by as f64).clamp(0.0, top(min, max, step));
                number(grid(min, step, n))
            }
            Kind::Toggle => toml::Value::Boolean(now.as_bool() != Some(true)),
            Kind::Choice(values) => {
                let at = values.iter().position(|v| Some(v.as_str()) == now.as_str());
                let len = values.len() as isize;
                let next = (at.unwrap_or(0) as isize + by).rem_euclid(len);
                values[next as usize].as_str().into()
            }
        }
    }

    fn shown(&self, value: &toml::Value) -> String {
        match value {
            toml::Value::Boolean(on) => if *on { "on" } else { "off" }.into(),
            toml::Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }
}

/// A non-empty string without control characters, of at most `limit` bytes.
fn name(value: Value, what: &str, limit: usize) -> mlua::Result<String> {
    if let Value::String(text) = &value
        && let Ok(text) = text.to_str()
        && !text.is_empty()
        && text.len() <= limit
        && !text.chars().any(char::is_control)
    {
        return Ok(text.to_owned());
    }
    Err(error(format!(
        "{what} must be a string of 1 to {limit} bytes on one line"
    )))
}

/// The entries of an array of 1 to `limit`.
fn array(value: Value, what: &str, limit: usize) -> mlua::Result<Vec<Value>> {
    let bad = || error(format!("{what} must be a list of 1 to {limit} entries"));
    let Value::Table(table) = value else {
        return Err(bad());
    };
    let len = table.raw_len();
    if len == 0 || len > limit || table.pairs::<Value, Value>().count() != len {
        return Err(bad());
    }
    (1..=len).map(|i| table.raw_get(i)).collect()
}

fn item(table: Table) -> mlua::Result<Item> {
    let key = name(table.raw_get("key")?, "key", NAME_LIMIT)?;
    let fail = |message: &str| error(format!("{key:?}: {message}"));
    let kind: String = match table.raw_get::<Value>("type")? {
        Value::String(kind) => kind.to_str()?.to_owned(),
        _ => return Err(fail("type must be slider, toggle or choice")),
    };
    let fields: &[&str] = match kind.as_str() {
        "slider" => &["min", "max", "step"],
        "toggle" => &[],
        "choice" => &["values"],
        _ => return Err(fail("type must be slider, toggle or choice")),
    };
    for pair in table.pairs::<Value, Value>() {
        let (field, _) = pair?;
        let field = field.to_string()?;
        let common = ["key", "label", "type", "default"];
        if !common.contains(&&*field) && !fields.contains(&&*field) {
            return Err(fail(&format!("unknown field {field:?} for a {kind}")));
        }
    }
    let label = match table.raw_get("label")? {
        Value::Nil => key.clone(),
        label => name(label, "label", NAME_LIMIT)?,
    };
    let finite = |field: &str| match table.raw_get(field)? {
        Value::Integer(n) => Ok(n as f64),
        Value::Number(n) if n.is_finite() => Ok(n),
        _ => Err(fail(&format!("{field} must be a finite number"))),
    };
    let default: Value = table.raw_get("default")?;
    let (kind, default) = match kind.as_str() {
        "slider" => {
            let (min, max, step) = (finite("min")?, finite("max")?, finite("step")?);
            let default = finite("default")?;
            if min >= max {
                return Err(fail("min must be below max"));
            }
            if step <= 0.0 {
                return Err(fail("step must be above 0"));
            }
            if (max - min) / step > STEP_LIMIT {
                return Err(fail("more than 10000 steps from min to max"));
            }
            if !(min..=max).contains(&default) {
                return Err(fail("default is outside min to max"));
            }
            let n = ((default - min) / step).round();
            if n > top(min, max, step) || (grid(min, step, n) - default).abs() > step * 1e-6 {
                return Err(fail("default is not min plus a number of steps"));
            }
            (Kind::Slider { min, max, step }, number(grid(min, step, n)))
        }
        "toggle" => {
            let Value::Boolean(on) = default else {
                return Err(fail("default must be true or false"));
            };
            (Kind::Toggle, toml::Value::Boolean(on))
        }
        _ => {
            let mut values: Vec<String> = Vec::new();
            for value in array(table.raw_get("values")?, "values", ITEM_LIMIT)? {
                let value = name(value, "a value", CHOICE_LIMIT)?;
                if values.contains(&value) {
                    return Err(fail(&format!("value {value:?} is there twice")));
                }
                values.push(value);
            }
            let default = name(default, "default", CHOICE_LIMIT)?;
            if !values.contains(&default) {
                return Err(fail("default is not one of the values"));
            }
            (Kind::Choice(values), default.into())
        }
    };
    Ok(Item {
        key,
        label,
        kind,
        default,
    })
}

impl Settings {
    /// `ctx.settings`. A bad list changes nothing.
    pub(crate) fn define(&mut self, list: Value, function: Option<Function>) -> mlua::Result<()> {
        if !self.items.is_empty() {
            return Err(error("already set up"));
        }
        let mut items: Vec<Item> = Vec::new();
        for entry in array(list, "the list", ITEM_LIMIT)? {
            let Value::Table(table) = entry else {
                return Err(error("each entry must be a table"));
            };
            let item = item(table)?;
            if items.iter().any(|other| other.key == item.key) {
                return Err(error(format!("key {:?} is there twice", item.key)));
            }
            items.push(item);
        }
        self.items = items;
        self.function = function;
        Ok(())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn find(&self, key: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.key == key)
    }

    /// What `ctx.store.get` gives for `key`, `None` if it is not a setting.
    pub(crate) fn get(&self, key: &str, stored: Option<&toml::Value>) -> Option<toml::Value> {
        self.find(key).map(|item| item.value(stored))
    }

    /// What `ctx.store.set` saves for `key`, unchanged if it is not a setting.
    pub(crate) fn check(
        &self,
        key: &str,
        value: Option<toml::Value>,
    ) -> mlua::Result<Option<toml::Value>> {
        let (Some(item), Some(value)) = (self.find(key), &value) else {
            return Ok(value);
        };
        let accepted = item.accept(value);
        let refused = || error(format!("{key:?} cannot be {}", item.shown(value)));
        accepted.map(Some).ok_or_else(refused)
    }

    /// The key codes of Up, Down, Left and Right.
    pub(crate) fn keys() -> [u8; 4] {
        ["Up", "Down", "Left", "Right"].map(|name| key_code(name).unwrap_or_default())
    }

    /// Whether the key `code` is the list's now, and not the script's.
    pub(crate) fn takes(&self, code: u8) -> bool {
        !self.is_empty()
            && Self::keys().contains(&code)
            && self.is_open.as_ref().is_some_and(|is_open| is_open())
    }

    /// Keeps the selected line of the VM this one replaces.
    pub(crate) fn select_as(&mut self, old: &Settings) {
        let key = old.items.get(old.selected).map(|item| &item.key);
        let at = self.items.iter().position(|item| Some(&item.key) == key);
        self.selected = at.unwrap_or(0);
    }

    /// The page: the script's `text`, then the list.
    pub(crate) fn page(
        &self,
        text: Option<&str>,
        stored: impl Fn(&str) -> Option<toml::Value>,
    ) -> Arc<str> {
        let width = self.items.iter().map(|i| i.label.chars().count()).max();
        let width = width.unwrap_or(0) + 2;
        // Lines of the text, a blank one and the hint are not for rows.
        let used = text.map_or(0, |text| text.lines().count() + 1) + 1;
        let rows = LINE_LIMIT.saturating_sub(used).max(MIN_ROWS);
        let rows = rows.min(self.items.len());
        let first = self.selected / rows * rows;
        let mut list = String::new();
        for (at, item) in self.items.iter().enumerate().skip(first).take(rows) {
            let mark = if at == self.selected { '>' } else { ' ' };
            let value = item.shown(&item.value(stored(&item.key).as_ref()));
            let _ = writeln!(list, "{mark} {:width$}{value}", item.label);
        }
        list.push_str("{key:Up}/{key:Down} choose, {key:Left}/{key:Right} change");
        if rows < self.items.len() {
            let _ = write!(list, " ({} of {})", self.selected + 1, self.items.len());
        }
        let Some(text) = text else {
            return list.into();
        };
        // The list comes first for room; a text that does not fit ends in "...".
        let room = TEXT_LIMIT.saturating_sub(list.len() + 2);
        let lines = LINE_LIMIT - rows - 2;
        let mut page = String::new();
        if text.len() <= room && text.lines().count() <= lines {
            page.push_str(text.strip_suffix('\n').unwrap_or(text));
            page.push('\n');
        } else {
            for line in text.lines().take(lines.saturating_sub(1)) {
                if page.len() + line.len() + 1 + "...\n".len() > room {
                    break;
                }
                page.push_str(line);
                page.push('\n');
            }
            page.push_str("...\n");
        }
        page.push('\n');
        page.push_str(&list);
        page.into()
    }
}

impl Vm {
    /// The overlay page of this script.
    pub(crate) fn shown_page(&self) -> Option<Arc<str>> {
        let text = self.page.borrow().clone();
        let settings = self.settings.borrow();
        if settings.is_empty() {
            return text;
        }
        let store = self.store.borrow();
        Some(settings.page(text.as_deref(), |key| store.get(key).cloned()))
    }

    /// One press of a key that [`Settings::takes`].
    pub(crate) fn settings_key(&self, code: u8, publish: impl Fn()) {
        self.call("settings", &publish, || {
            let [up, down, left, _] = Settings::keys();
            let changed = {
                let mut settings = self.settings.borrow_mut();
                let len = settings.items.len();
                if code == up || code == down {
                    let by = if code == up { len - 1 } else { 1 };
                    settings.selected = (settings.selected + by) % len;
                    self.dirty.set(true);
                    return Ok(());
                }
                let item = &settings.items[settings.selected];
                let now = item.value(self.store.borrow().get(&item.key));
                let next = item.step(&now, if code == left { -1 } else { 1 });
                if next == now {
                    return Ok(());
                }
                self.store
                    .borrow_mut()
                    .set(item.key.clone(), Some(next.clone()))?;
                (item.key.clone(), next, settings.function.clone())
            };
            self.dirty.set(true);
            // Nothing is borrowed: the function may use the store.
            let (key, value, function) = changed;
            match function {
                Some(function) => {
                    let value = crate::ui::to_lua(&self.lua, Some(&value))?;
                    function.call::<()>((key, value))
                }
                None => Ok(()),
            }
        });
    }
}
