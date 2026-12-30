//! Rain and snow come and go slowly: the game's own two opacities are multiplied by a level while it
//! draws, and put back after. Nothing stays changed in the game's objects.

use crate::change::{self, Change};
use sea_sdk::{Host, memory};
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

/// The update of the drops and flakes; `this + 0x684` is a factor on the opacity of all of them.
const DROPS: &str = "4c 8b dc 55 53 48 8d 6c 24 88 48 81 ec 78 01 00 00 48 8b 05 ?? ?? ?? ?? 48 33 c4 48 89 45 b0 49 89 73 10 48 8b d9 49 89";
/// The update of the layer on the screen; `this + 0x10` leads to its four corners.
const SCREEN: &str = "48 8b c4 55 56 57 41 54 41 55 41 56 41 57 48 81 ec 00 01 00 00 48 c7 44 24 20 fe ff ff ff 48 89 58 10 0f 29 70 b8";
/// The bytes a hook moves of each: whole instructions without an address.
const DROPS_HEAD: usize = 17;
const SCREEN_HEAD: usize = 21;
/// The most a step of the level counts, in seconds: a pause then moves it no further.
const STEP: f32 = 0.1;

/// What the two updates multiply with, 0 to 1: the bits of an `f32`.
static LEVEL: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
/// Seconds of play for the whole way; 0 without the hooks.
static SECONDS: AtomicU32 = AtomicU32::new(0);
static DROPS_ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static SCREEN_ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// Where the level is, from one update of the ball to the next.
#[derive(Default)]
pub struct Fade {
    /// The match minute of the last update; `None` after a break.
    pub prev: Option<u32>,
    /// The change that was due then.
    seen: Option<Change>,
    fading: bool,
    level: f32,
}

impl Fade {
    pub const fn new() -> Self {
        Self {
            prev: None,
            seen: None,
            fading: false,
            level: 0.0,
        }
    }

    /// Whether it has to fall in the game now, and the level. `falling` is what the game has, `dt` the
    /// seconds since the last update, `seconds` those of the whole way.
    pub fn step(
        &mut self,
        changes: &[Change],
        minute: u32,
        falling: bool,
        dt: f32,
        seconds: f32,
    ) -> (bool, f32) {
        let prev = self.prev.replace(minute);
        let Some(change) = change::due(changes, minute) else {
            (self.seen, self.fading, self.level) = (None, false, 1.0);
            return (falling, 1.0);
        };
        let on = change.1;
        if self.seen != Some(change) {
            // Only a change whose minute has just come fades, and a stop only with something falling
            // to take away.
            self.fading = (on || falling || self.fading)
                && seconds > 0.0
                && prev.is_some_and(|p| p < change.0);
            self.seen = Some(change);
        }
        // After a break, or the clock went back: a restart. The game taking it away at a dead ball
        // does not end a fade.
        if prev.is_none_or(|p| minute < p) {
            self.fading = false;
        }
        let end = f32::from(u8::from(on));
        if self.fading {
            let step = dt.clamp(0.0, STEP) / seconds;
            self.level = if on {
                (self.level + step).min(end)
            } else {
                (self.level - step).max(end)
            };
            self.fading = self.level != end;
        } else {
            self.level = end;
        }
        // It falls on while it fades out.
        (on || self.fading, self.level)
    }
}

pub fn seconds() -> f32 {
    f32::from_bits(SECONDS.load(Ordering::Relaxed))
}

pub fn set_level(level: f32) {
    LEVEL.store(level.to_bits(), Ordering::Relaxed);
}

fn level() -> f32 {
    f32::from_bits(LEVEL.load(Ordering::Relaxed))
}

/// Calls `original` with the factors at `places` multiplied by the level, and puts them back.
///
/// # Safety
/// On the game thread, with addresses of the object that `original` updates.
#[allow(unsafe_code)]
unsafe fn dimmed(places: impl Iterator<Item = usize>, original: impl FnOnce() -> u64) -> u64 {
    let level = level();
    if level >= 1.0 {
        return original();
    }
    let mut old = [None; 4];
    for (slot, at) in old.iter_mut().zip(places) {
        // SAFETY: a read and a write that give `None` or do nothing for a bad address.
        unsafe {
            if let Some(value) = memory::peek::<f32>(at) {
                memory::poke(at, value * level);
                *slot = Some((at, value));
            }
        }
    }
    let result = original();
    for (at, value) in old.into_iter().flatten() {
        // SAFETY: the value that was there.
        unsafe { memory::poke(at, value) };
    }
    result
}

type Updating = unsafe extern "system" fn(usize, f32) -> u64;

#[allow(unsafe_code)]
unsafe extern "system" fn drops(this: usize, dt: f32) -> u64 {
    // SAFETY: stored before the function was sent here.
    let Some(original) = (unsafe { memory::original::<Updating>(&DROPS_ORIGINAL) }) else {
        return 0;
    };
    // SAFETY: the arguments as they came.
    unsafe { dimmed(std::iter::once(this + 0x684), || original(this, dt)) }
}

#[allow(unsafe_code)]
unsafe extern "system" fn screen(this: usize, dt: f32) -> u64 {
    // SAFETY: stored before the function was sent here.
    let Some(original) = (unsafe { memory::original::<Updating>(&SCREEN_ORIGINAL) }) else {
        return 0;
    };
    // SAFETY: a plain read; 0 before the layer is built.
    let built = unsafe { memory::peek::<usize>(this + 0x10) }.filter(|&p| p != 0);
    let corners = built
        .into_iter()
        .flat_map(|p| (0..4).map(move |i| p + i * 0x50 + 0x1c));
    // SAFETY: the arguments as they came.
    unsafe { dimmed(corners, || original(this, dt)) }
}

/// `seconds` of play for a fade; without the hooks a change is at once.
#[allow(unsafe_code)]
pub fn install(host: &Host, seconds: f32) {
    let hook = |pattern: &str, head: usize, detour: Updating, original| {
        // Three characters a byte.
        let head = &pattern[..3 * head - 1];
        // SAFETY: the start of the only match, whole instructions without an address, and the detour
        // has the arguments of the function.
        unsafe {
            host.find(pattern)
                .and_then(|at| host.hook(at, head, detour as *const (), original))
        }
    };
    let hooked = hook(DROPS, DROPS_HEAD, drops, &DROPS_ORIGINAL)
        .and_then(|()| hook(SCREEN, SCREEN_HEAD, screen, &SCREEN_ORIGINAL));
    match hooked {
        Ok(()) => SECONDS.store(seconds.to_bits(), Ordering::Relaxed),
        Err(e) => host.log(&format!("rain and snow do not fade: {}", e.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFF_AT_5: [Change; 2] = [(0, true), (5, false)];
    const ON_AT_5: [Change; 2] = [(0, false), (5, true)];

    /// Updates of 0.1 s at a minute with a fade of 1 s; the game has what was last said.
    fn run(fade: &mut Fade, changes: &[Change], minute: u32, falling: &mut bool, n: usize) -> f32 {
        let mut level = 0.0;
        for _ in 0..n {
            (*falling, level) = fade.step(changes, minute, *falling, 0.1, 1.0);
        }
        level
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn on_at_a_minute() {
        let (mut fade, mut falling) = (Fade::default(), false);
        // A new match begins at its end value.
        assert_eq!(run(&mut fade, &ON_AT_5, 4, &mut falling, 1), 0.0);
        assert!(!falling);
        assert!(near(run(&mut fade, &ON_AT_5, 5, &mut falling, 3), 0.3));
        assert!(falling);
        assert_eq!(run(&mut fade, &ON_AT_5, 6, &mut falling, 8), 1.0);
    }

    #[test]
    fn off_only_at_the_end() {
        let (mut fade, mut falling) = (Fade::default(), true);
        assert_eq!(run(&mut fade, &OFF_AT_5, 4, &mut falling, 1), 1.0);
        assert!(near(run(&mut fade, &OFF_AT_5, 5, &mut falling, 3), 0.7));
        assert!(falling);
        assert_eq!(run(&mut fade, &OFF_AT_5, 6, &mut falling, 8), 0.0);
        assert!(!falling);
    }

    #[test]
    fn back_in_the_middle() {
        let changes = [(0, false), (5, true), (6, false)];
        let (mut fade, mut falling) = (Fade::default(), false);
        run(&mut fade, &changes, 4, &mut falling, 1);
        assert!(near(run(&mut fade, &changes, 5, &mut falling, 4), 0.4));
        assert!(near(run(&mut fade, &changes, 6, &mut falling, 1), 0.3));
        assert!(falling);
    }

    #[test]
    fn a_pause_and_a_break() {
        let (mut fade, mut falling) = (Fade::default(), false);
        run(&mut fade, &ON_AT_5, 4, &mut falling, 1);
        // One update after a pause of a minute counts as one step.
        let (_, level) = fade.step(&ON_AT_5, 5, false, 60.0, 1.0);
        assert!(near(level, 0.1));
        // After half time the state is there at once.
        fade.prev = None;
        assert_eq!(fade.step(&ON_AT_5, 45, true, 0.1, 1.0), (true, 1.0));
    }

    #[test]
    fn undone_by_a_restart() {
        let (mut fade, mut falling) = (Fade::default(), false);
        run(&mut fade, &ON_AT_5, 4, &mut falling, 1);
        run(&mut fade, &ON_AT_5, 5, &mut falling, 20);
        // The game has its own state again.
        assert_eq!(fade.step(&ON_AT_5, 7, false, 0.1, 1.0), (true, 1.0));
    }

    #[test]
    fn the_game_takes_it_away_in_a_fade() {
        // Out: it falls again and the level goes on to 0.
        let (mut fade, mut falling) = (Fade::default(), true);
        run(&mut fade, &OFF_AT_5, 4, &mut falling, 1);
        run(&mut fade, &OFF_AT_5, 5, &mut falling, 3);
        let (on, level) = fade.step(&OFF_AT_5, 5, false, 0.1, 1.0);
        assert!(on && near(level, 0.6));
        falling = on;
        assert_eq!(run(&mut fade, &OFF_AT_5, 6, &mut falling, 8), 0.0);
        assert!(!falling);
        // In: it rises on.
        let (mut fade, mut falling) = (Fade::default(), false);
        run(&mut fade, &ON_AT_5, 4, &mut falling, 1);
        run(&mut fade, &ON_AT_5, 5, &mut falling, 3);
        let (on, level) = fade.step(&ON_AT_5, 5, false, 0.1, 1.0);
        assert!(on && near(level, 0.4));
    }

    #[test]
    fn a_stop_with_nothing_falling_starts_nothing() {
        let mut fade = Fade::default();
        fade.step(&OFF_AT_5, 4, false, 0.1, 1.0);
        assert_eq!(fade.step(&OFF_AT_5, 5, false, 0.1, 1.0), (false, 0.0));
    }

    #[test]
    fn a_restart_in_a_fade() {
        let (mut fade, mut falling) = (Fade::default(), false);
        run(&mut fade, &ON_AT_5, 4, &mut falling, 1);
        run(&mut fade, &ON_AT_5, 6, &mut falling, 3);
        // The clock went back.
        assert_eq!(fade.step(&ON_AT_5, 5, false, 0.1, 1.0), (true, 1.0));
    }

    #[test]
    fn without_hooks_at_once() {
        let mut fade = Fade::default();
        fade.step(&OFF_AT_5, 4, true, 0.1, 0.0);
        assert_eq!(fade.step(&OFF_AT_5, 5, true, 0.1, 0.0), (false, 0.0));
    }
}
