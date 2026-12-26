//! Controller buttons as `VK_GAMEPAD_*` key codes, from XInput loaded at run time. Also compiled
//! into `examples/overlay.rs`, so it uses nothing of the crate.

use sea_script::Keys;

pub const FIRST: u8 = 0xc3;
#[cfg_attr(not(windows), expect(dead_code))]
pub const LAST: u8 = 0xda;

/// The keys of one controller's state. Triggers count from half way.
fn keys(buttons: u16, left_trigger: u8, right_trigger: u8) -> Keys {
    // XInput button bit and key code.
    const BUTTONS: [(u16, u8); 14] = [
        (0x1000, 0xc3), // A
        (0x2000, 0xc4), // B
        (0x4000, 0xc5), // X
        (0x8000, 0xc6), // Y
        (0x0200, 0xc7), // RB
        (0x0100, 0xc8), // LB
        (0x0001, 0xcb), // up
        (0x0002, 0xcc), // down
        (0x0004, 0xcd), // left
        (0x0008, 0xce), // right
        (0x0010, 0xcf), // start
        (0x0020, 0xd0), // back
        (0x0040, 0xd1), // left stick
        (0x0080, 0xd2), // right stick
    ];
    let mut keys = Keys::default();
    let triggers = [(left_trigger, 0xc9), (right_trigger, 0xca)];
    let down = BUTTONS
        .iter()
        .filter(|(bit, _)| buttons & bit != 0)
        .map(|&(_, code)| code)
        .chain(
            triggers
                .iter()
                .filter(|&&(travel, _)| travel >= 128)
                .map(|&(_, code)| code),
        );
    for code in down {
        keys[usize::from(code / 64)] |= 1 << (code % 64);
    }
    keys
}

#[cfg(windows)]
pub use xinput::Pads;

#[cfg(windows)]
mod xinput {
    use super::{Keys, keys};
    use std::time::{Duration, Instant};
    use windows_sys::{
        Win32::{
            System::LibraryLoader::{GetProcAddress, LoadLibraryW},
            UI::Input::XboxController::XINPUT_STATE,
        },
        s, w,
    };

    type GetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;
    /// Asking for an absent controller is slow.
    const RETRY: Duration = Duration::from_secs(2);

    pub struct Pads {
        get: GetState,
        /// When each of the four may be asked again.
        next: [Instant; 4],
    }

    impl Pads {
        pub fn load() -> Result<Self, &'static str> {
            for name in [w!("xinput1_4.dll"), w!("xinput9_1_0.dll")] {
                // SAFETY: a system DLL, kept loaded for the process lifetime.
                let module = unsafe { LoadLibraryW(name) };
                if module.is_null() {
                    continue;
                }
                // SAFETY: a loaded module and a constant name.
                if let Some(get) = unsafe { GetProcAddress(module, s!("XInputGetState")) } {
                    // SAFETY: the documented signature of the export.
                    let get = unsafe {
                        std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(get)
                    };
                    return Ok(Self {
                        get,
                        next: [Instant::now(); 4],
                    });
                }
            }
            Err("no XInput")
        }

        /// What is held down on any controller.
        pub fn poll(&mut self) -> Keys {
            let mut all = Keys::default();
            let now = Instant::now();
            for (index, next) in (0..).zip(&mut self.next) {
                if now < *next {
                    continue;
                }
                let mut state = XINPUT_STATE::default();
                // SAFETY: a valid index and output.
                if unsafe { (self.get)(index, &mut state) } != 0 {
                    *next = now + RETRY;
                    continue;
                }
                let pad = state.Gamepad;
                let down = keys(pad.wButtons, pad.bLeftTrigger, pad.bRightTrigger);
                for (all, down) in all.iter_mut().zip(down) {
                    *all |= down;
                }
            }
            all
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_and_triggers() {
        let codes = |k: Keys| -> Vec<u8> {
            (0..=255u8)
                .filter(|&c| k[usize::from(c / 64)] & (1 << (c % 64)) != 0)
                .collect()
        };
        assert_eq!(codes(keys(0, 127, 127)), [0u8; 0]);
        assert_eq!(codes(keys(0, 128, 255)), [0xc9, 0xca]);
        // Every button bit XInput defines, each with its own code.
        assert_eq!(codes(keys(0xf3ff, 0, 0)).len(), 14);
        assert_eq!(codes(keys(0x1000, 0, 0)), [FIRST]);
    }
}
