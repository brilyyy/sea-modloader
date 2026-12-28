//! Polls the keys that scripts and the overlay use, on the `sea-keys` thread. Keys are not hidden
//! from the game.

use crate::overlay::Turn;
#[cfg(windows)]
use crate::pad;
#[cfg(windows)]
use sea_script::Host;
use sea_script::{Keys, key_code};
#[cfg(windows)]
use std::{thread, time::Duration};
#[cfg(windows)]
use windows_sys::Win32::{
    System::Threading::GetCurrentProcessId,
    UI::{
        Input::KeyboardAndMouse::GetAsyncKeyState,
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
};

/// Whether the set has the virtual-key `code`.
pub fn has(keys: &Keys, code: u8) -> bool {
    keys[usize::from(code / 64)] & (1 << (code % 64)) != 0
}

pub fn add(keys: &mut Keys, code: u8) {
    keys[usize::from(code / 64)] |= 1 << (code % 64);
}

/// The keys in `used` that went down since the last call. A key counts only after it was seen up,
/// so clearing `armed` (focus lost) means a held key does not fire.
pub fn presses(armed: &mut Keys, used: Keys, down: impl Fn(u8) -> bool) -> Vec<u8> {
    let mut pressed = Vec::new();
    let mut next = Keys::default();
    for code in (0..=255).filter(|&code| has(&used, code)) {
        if !down(code) {
            add(&mut next, code);
        } else if has(armed, code) {
            pressed.push(code);
        }
    }
    *armed = next;
    pressed
}

/// `[sea.overlay]`: the keys of the overlay, as virtual-key codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controls {
    /// Opens and closes. Without `prev` and `next` it goes through the pages instead.
    pub key: u8,
    pub prev: Option<u8>,
    pub next: Option<u8>,
    /// While a page is open: a press of the first is given to mods as the second.
    pub remap: Vec<(u8, u8)>,
}

impl Default for Controls {
    fn default() -> Self {
        let code = |name| key_code(name).expect("a key name");
        let remap = [
            ("I", "Up"),
            ("J", "Left"),
            ("K", "Down"),
            ("L", "Right"),
            ("Y", "PageUp"),
            ("H", "PageDown"),
            ("N", "Minus"),
            ("M", "Home"),
        ];
        Self {
            key: code("Space"),
            prev: Some(code("U")),
            next: Some(code("O")),
            remap: remap.map(|(from, to)| (code(from), code(to))).into(),
        }
    }
}

impl Controls {
    fn pages(&self) -> bool {
        self.prev.is_some() || self.next.is_some()
    }

    /// Every key that has to be polled for the overlay itself.
    fn used(&self, keys: &mut Keys) {
        add(keys, self.key);
        for code in self.prev.into_iter().chain(self.next) {
            add(keys, code);
        }
        for &(from, _) in &self.remap {
            add(keys, from);
        }
    }

    /// What the overlay does with a press of `code`, and the key the mods get for it. `open`: a
    /// page is on screen. `typing`: that page takes keys as they are.
    pub fn translate(&self, code: u8, open: bool, typing: bool) -> (Option<Turn>, Option<u8>) {
        if code == self.key {
            let turn = if self.pages() {
                Turn::Toggle
            } else {
                Turn::Cycle
            };
            return (Some(turn), Some(code));
        }
        if !open || typing {
            return (None, Some(code));
        }
        if self.prev == Some(code) {
            return (Some(Turn::Previous), None);
        }
        if self.next == Some(code) {
            return (Some(Turn::Next), None);
        }
        if let Some(&(_, to)) = self.remap.iter().find(|&&(from, _)| from == code) {
            return (None, Some(to));
        }
        // The keys that were moved away stay with the game alone.
        let moved = self.remap.iter().any(|&(_, to)| to == code);
        (None, (!moved).then_some(code))
    }
}

#[cfg(windows)]
pub fn run(overlay: Option<Controls>, log: impl Fn(&str)) {
    // None without scripts: then only the overlay key is polled.
    let host = crate::cpk::prepare::host();
    let mut armed = Default::default();
    // Loaded once, when a script first uses a `PAD_` name. `Some(None)`: there is no XInput.
    let mut pads: Option<Option<pad::Pads>> = None;
    loop {
        thread::sleep(Duration::from_millis(20));
        let scripts = host.map(Host::keys).unwrap_or_default();
        let mut used = scripts;
        if let Some(controls) = &overlay {
            controls.used(&mut used);
        }
        if used == Keys::default() || !focused() {
            armed = Default::default();
            continue;
        }
        // Buttons are only asked for when something uses one.
        let mut buttons = Keys::default();
        if (pad::FIRST..=pad::LAST).any(|code| has(&used, code)) {
            let pads = pads.get_or_insert_with(|| {
                pad::Pads::load()
                    .inspect_err(|e| log(&format!("controller keys unavailable: {e}")))
                    .ok()
            });
            if let Some(pads) = pads {
                buttons = pads.poll();
            }
        }
        let down = |code: u8| {
            if (pad::FIRST..=pad::LAST).contains(&code) {
                has(&buttons, code)
            } else {
                // SAFETY: any virtual-key code is accepted.
                unsafe { GetAsyncKeyState(code.into()) < 0 }
            }
        };
        for code in presses(&mut armed, used, down) {
            let (turn, code) = match &overlay {
                Some(controls) => {
                    let open = crate::overlay::present::open_page() != 0;
                    controls.translate(code, open, host.is_some_and(Host::typing))
                }
                None => (None, Some(code)),
            };
            if let Some(turn) = turn {
                crate::overlay::present::turn(turn, host.map_or(0, Host::page_count));
            }
            if let (Some(host), Some(code)) = (host, code)
                && has(&scripts, code)
            {
                host.press(code);
            }
        }
    }
}

#[cfg(windows)]
fn focused() -> bool {
    let mut process = 0;
    // SAFETY: a null or stale window only leaves `process` at 0.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut process);
        process == GetCurrentProcessId()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_controls_remap_only_an_open_page() {
        let c = Controls::default();
        let k = |name| key_code(name).unwrap();
        assert_eq!(
            c.translate(k("Space"), false, false),
            (Some(Turn::Toggle), Some(k("Space")))
        );
        assert_eq!(c.translate(k("I"), false, false), (None, Some(k("I"))));
        assert_eq!(c.translate(k("I"), true, false), (None, Some(k("Up"))));
        assert_eq!(
            c.translate(k("H"), true, false),
            (None, Some(k("PageDown")))
        );
        assert_eq!(c.translate(k("Up"), true, false), (None, None));
        assert_eq!(c.translate(k("Up"), false, false), (None, Some(k("Up"))));
        assert_eq!(
            c.translate(k("U"), true, false),
            (Some(Turn::Previous), None)
        );
        assert_eq!(c.translate(k("O"), true, false), (Some(Turn::Next), None));
        assert_eq!(
            c.translate(k("Enter"), true, false),
            (None, Some(k("Enter")))
        );
        // A box the player types in gets its letters.
        assert_eq!(c.translate(k("I"), true, true), (None, Some(k("I"))));
        let old = Controls {
            key: k("F1"),
            prev: None,
            next: None,
            remap: Vec::new(),
        };
        assert_eq!(old.translate(k("F1"), true, false).0, Some(Turn::Cycle));
        assert_eq!(old.translate(k("Up"), true, false), (None, Some(k("Up"))));
    }

    #[test]
    fn key_edges() {
        let mut used = Keys::default();
        add(&mut used, 0x70);
        add(&mut used, 200);
        let mut armed = Keys::default();
        let mut step = |down: bool| presses(&mut armed, used, |_| down);
        // Held when first seen: no press.
        assert!(step(true).is_empty());
        assert!(step(false).is_empty());
        assert_eq!(step(true), [0x70, 200]);
        assert!(step(true).is_empty());
        assert!(step(false).is_empty());
        assert_eq!(step(true).len(), 2);
        // A key that is no longer used is forgotten.
        presses(&mut armed, Keys::default(), |_| false);
        assert_eq!(armed, Keys::default());
    }
}
