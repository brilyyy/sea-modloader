//! Polls the keys that scripts and the overlay use, on the `sea-keys` thread. Keys are not hidden
//! from the game.

#[cfg(windows)]
use crate::pad;
#[cfg(windows)]
use sea_script::Host;
use sea_script::Keys;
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

#[cfg(windows)]
pub fn run(overlay_key: Option<u8>, log: impl Fn(&str)) {
    // None without scripts: then only the overlay key is polled.
    let host = crate::cpk::prepare::host();
    let mut armed = Default::default();
    // Loaded once, when a script first uses a `PAD_` name. `Some(None)`: there is no XInput.
    let mut pads: Option<Option<pad::Pads>> = None;
    loop {
        thread::sleep(Duration::from_millis(20));
        let scripts = host.map(Host::keys).unwrap_or_default();
        let mut used = scripts;
        if let Some(key) = overlay_key {
            add(&mut used, key);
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
            if overlay_key == Some(code) {
                crate::overlay::present::toggle(host.map_or(0, Host::page_count));
            }
            if let Some(host) = host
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
