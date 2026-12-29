//! A page of settings for the overlay: rows that scroll, the help of the selected one, and a safe save.
//!
//! Bind [`KEYS`], give each key to [`press`], change the config with [`Item::apply`], build the page with
//! [`window`], [`help`] and [`page`], and show it with [`Host::overlay`](crate::Host::overlay).

use std::path::Path;

/// The keys that [`press`] reads. Bind them with [`Host::bind`](crate::Host::bind).
pub const KEYS: [&str; 15] = [
    "Up", "Down", "Left", "Right", "6", "7", "8", "9", "0", "Enter", "PageUp", "PageDown", "Minus",
    "Home", "End",
];

/// What a key does on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Up,
    Down,
    Step {
        dir: i32,
        big: bool,
    },
    /// Off or on.
    Set(bool),
    Save,
}

/// Reads one of [`KEYS`]: a row, a step, a big step (PageDown, PageUp), off (End, Minus), on (Home) or save.
pub fn press(key: &str) -> Option<Press> {
    let step = |dir, big| Some(Press::Step { dir, big });
    match key {
        "Up" | "6" => Some(Press::Up),
        "Down" | "7" => Some(Press::Down),
        "Left" | "8" => step(-1, false),
        "Right" | "9" => step(1, false),
        "PageDown" => step(-1, true),
        "PageUp" => step(1, true),
        "End" | "Minus" => Some(Press::Set(false)),
        "Home" => Some(Press::Set(true)),
        "0" | "Enter" => Some(Press::Save),
        _ => None,
    }
}

/// The row after Up or Down, wrapping.
pub fn select(selected: usize, up: bool, count: usize) -> usize {
    (selected + if up { count - 1 } else { 1 }) % count
}

/// Where a setting is in the config `C`.
pub type Get<C, T> = fn(&mut C) -> &mut T;

/// Changes a setting by one step: the direction, and whether it is a big one.
pub type Step<C> = Box<dyn Fn(&mut C, i32, bool)>;
/// Turns a setting off or on.
pub type Switching<C> = Box<dyn Fn(&mut C, bool)>;

/// What the keys do to a row.
pub enum Act<C> {
    Switch(Get<C, bool>),
    Num {
        get: Get<C, f32>,
        step: f64,
        big: f64,
        lo: f64,
        hi: f64,
        /// The value of off; `None`: off and on do nothing.
        off: Option<f64>,
        /// The other end of a from - to pair, and whether this row is the from.
        pair: Option<(Get<C, f32>, bool)>,
    },
    Other {
        step: Step<C>,
        set: Option<Switching<C>>,
    },
}

/// One row of the page, a setting of the config `C`.
pub struct Item<C> {
    /// Printed as `-- NAME` above the first row of it in the window; "" for none.
    pub section: &'static str,
    pub label: String,
    /// The value as shown. Takes `&mut` only so that one accessor serves reading too.
    pub text: Box<dyn Fn(&mut C) -> String>,
    pub help: String,
    pub act: Act<C>,
}

impl<C> Item<C> {
    /// Applies a step or off/on. `last` keeps the value this row had before off.
    pub fn apply(&self, cfg: &mut C, defaults: &mut C, press: Press, last: &mut Option<f32>) {
        match (&self.act, press) {
            (Act::Switch(get), Press::Step { dir, .. }) => *get(cfg) = dir > 0,
            (Act::Switch(get), Press::Set(on)) => *get(cfg) = on,
            (
                Act::Num {
                    get,
                    step,
                    big,
                    lo,
                    hi,
                    pair,
                    ..
                },
                Press::Step { dir, big: fast },
            ) => {
                let amount = f64::from(dir) * step * if fast { *big } else { 1.0 };
                let next = ((f64::from(*get(cfg)) + amount) * 1000.0 + 0.5).floor() / 1000.0;
                let next = next.clamp(*lo, *hi) as f32;
                *get(cfg) = next;
                if let Some((other, from)) = pair {
                    let other = other(cfg);
                    if if *from { next > *other } else { next < *other } {
                        *other = next;
                    }
                }
            }
            (
                Act::Num {
                    get,
                    step,
                    lo,
                    hi,
                    off: Some(off),
                    ..
                },
                Press::Set(on),
            ) => {
                let off = *off as f32;
                let value = get(cfg);
                if on {
                    if *value == off {
                        *value = last.unwrap_or(*get(defaults));
                        if *get(cfg) == off {
                            *get(cfg) = (f64::from(off) + step).clamp(*lo, *hi) as f32;
                        }
                    }
                } else if *value != off {
                    *last = Some(*value);
                    *value = off;
                }
            }
            (Act::Other { step, .. }, Press::Step { dir, big }) => step(cfg, dir, big),
            (Act::Other { set: Some(set), .. }, Press::Set(on)) => set(cfg, on),
            _ => {}
        }
    }
}

/// The window of nine rows around the selection, with their section lines.
pub fn window<C>(out: &mut Vec<String>, items: &[Item<C>], selected: usize, cfg: &mut C) {
    let first = selected
        .saturating_sub(4)
        .min(items.len().saturating_sub(9));
    let mut section = "";
    for (i, item) in items.iter().enumerate().skip(first).take(9) {
        if item.section != section {
            section = item.section;
            out.push(format!("-- {section}"));
        }
        out.push(line(i == selected, &item.label, &(item.text)(cfg)));
    }
}

/// One row, with an arrow on the selected one.
pub fn line(selected: bool, label: &str, value: &str) -> String {
    let mark = if selected { "-->" } else { "   " };
    format!("{mark} {label}: {value}")
}

/// A blank line and the help of a row, wrapped at 105.
pub fn help(out: &mut Vec<String>, help: &str) {
    out.push(String::new());
    let mut line = String::new();
    for word in help.split_whitespace() {
        if !line.is_empty() && line.len() + word.len() + 1 > 105 {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push(line);
    }
}

/// The lines as one page, cut at Sea's 40 lines and 4096 bytes: it shows nothing otherwise.
pub fn page(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines.iter().flat_map(|l| l.split('\n')).take(40) {
        if out.len() + line.len() + 1 > 4096 {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    out
}

/// `v` with at most `decimals` decimals and no zeros at the end.
pub fn number(v: f32, decimals: usize) -> String {
    let mut text = format!("{v:.decimals$}");
    if text.contains('.') {
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
    }
    text
}

/// `ON` or `off`.
pub fn onoff(v: bool) -> &'static str {
    if v { "ON" } else { "off" }
}

/// Writes `config.toml` through a temporary file and a rename.
pub fn save(folder: &Path, text: &str) -> Result<(), String> {
    let path = folder.join("config.toml");
    let tmp = folder.join("config.toml.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_window_and_off_on() {
        assert_eq!(press("PageDown"), Some(Press::Step { dir: -1, big: true }));
        assert_eq!(press("Minus"), Some(Press::Set(false)));
        assert_eq!(press("B"), None);
        assert_eq!(select(0, true, 5), 4);
        assert_eq!((number(1.50, 2), onoff(true)), ("1.5".into(), "ON"));
        let item = |label: &str| Item::<f32> {
            section: "S",
            label: label.into(),
            text: Box::new(|v| number(*v, 3)),
            help: String::new(),
            act: Act::Num {
                get: |v| v,
                step: 1.0,
                big: 5.0,
                lo: 0.0,
                hi: 8.0,
                off: Some(0.0),
                pair: None,
            },
        };
        let (mut v, mut def, mut last) = (3.0, 2.0, None);
        let row = item("a");
        for (key, want) in [
            (Press::Step { dir: 1, big: true }, 8.0),
            (Press::Set(false), 0.0),
            (Press::Set(true), 8.0),
        ] {
            row.apply(&mut v, &mut def, key, &mut last);
            assert_eq!(v, want);
        }
        let items: Vec<_> = (0..20).map(|i| item(&i.to_string())).collect();
        let mut out = Vec::new();
        window(&mut out, &items, 19, &mut v);
        assert_eq!(
            (out.len(), out[0].as_str(), out[9].as_str()),
            (10, "-- S", "--> 19: 8")
        );
        let mut out = Vec::new();
        help(&mut out, &"word ".repeat(100));
        assert!(out.iter().all(|l| l.len() <= 105) && out[1].starts_with("word"));
        assert_eq!(page(&vec!["x".into(); 60]).lines().count(), 40);
    }
}
