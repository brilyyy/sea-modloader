//! Starts and stops the rain or the snow at a minute of the match. The setters are the game's own, called
//! on its thread that moves the ball. The picture follows at once when that is also the thread on which
//! the game shows and hides the rain, else at the next change of camera.

use crate::fade::{self, Fade};
use sea_sdk::{Host, code, memory};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering},
    },
    thread::{self, ThreadId},
    time::Instant,
};

/// The ball update's call before its state branches, and the load of the game's object after it.
const CALL: &str = "48 8b cb c6 43 18 00 e8 ?? ?? ?? ?? 48 8b 05 ?? ?? ?? ?? 48 8b a8 70 02 00 00";

static ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
/// Where the game keeps the pointer to its root object.
static GLOBAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
/// The game's two setters that its own later rain calls: falling or not, and the wetness of the pitch.
static FALLING: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static WETNESS: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
/// Where the game keeps the pointer to its effects.
static EFFECTS: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// The scene function's calls that show or hide the three parts of the rain; the first one is at +8.
const SHOW: &str = "45 8b c5 33 d2 48 8b cb e8 ?? ?? ?? ?? 45 8b c5 ba 0f 00 00 00 48 8b cb e8";
/// The function of those calls: it puts a command in a queue.
static MASK: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
/// The thread the game was last seen calling it on. It is not known whether the queue takes commands
/// from two threads, so no other one may.
static MASK_THREAD: Mutex<Option<ThreadId>> = Mutex::new(None);

/// The updates of the ball a picture has waited for the thread above; [`NOT_WAITING`] when none does.
static WAITING: AtomicU32 = AtomicU32::new(NOT_WAITING);
const NOT_WAITING: u32 = u32::MAX;
/// The game made its call since the waiting began.
static GAME_SHOWED: AtomicBool = AtomicBool::new(false);

/// The match minute, `u32::MAX` outside a playing period.
static MINUTE: AtomicU32 = AtomicU32::new(u32::MAX);
/// Whether it rains, not snows, at the last update of the ball.
static RAINING: AtomicBool = AtomicBool::new(false);
/// How much of it falls in a match the plan holds, 0 to 1: the bits of an `f32`, else `NaN`.
static AMOUNT: AtomicU32 = AtomicU32::new(f32::NAN.to_bits());
static PLAN: Mutex<Plan> = Mutex::new(Plan {
    changes: Vec::new(),
    logged: None,
    waits: None,
    lines: Vec::new(),
    fade: Fade::new(),
    last: None,
});

/// A minute of the match, and whether it falls from then on.
pub type Change = (u32, bool);

struct Plan {
    changes: Vec<Change>,
    /// The last change in the log: the game undoes them at restarts, and they are made again.
    logged: Option<Change>,
    /// The change whose picture waits.
    waits: Option<Change>,
    lines: Vec<String>,
    fade: Fade,
    /// When the ball was updated last.
    last: Option<Instant>,
}

/// The getter of the effects: it loads them, and creates them when there are none.
const EFFECTS_LOAD: &str = "48 83 ec 38 48 c7 44 24 20 fe ff ff ff 48 8b 05 ?? ?? ?? ?? 48 85 c0 75 34 c7 44 24 40 01 00 00 00 45 33 c0 ba 58 0d 00 00";

/// The last of `changes` up to `minute`.
pub fn due(changes: &[Change], minute: u32) -> Option<Change> {
    changes.iter().rev().find(|c| c.0 <= minute).copied()
}

/// What the game sends for the rain, as `(kind, off)` in its order. `mode` is that of the camera's scene,
/// `count` the number beside it.
pub fn masks(falls: bool, mode: u32, count: i32) -> [(u32, u32); 3] {
    const HIDDEN: u32 = u32::MAX;
    let mode = if mode == 1 && count >= 60 { 0 } else { mode };
    let (near, other) = match mode {
        _ if !falls => (HIDDEN, HIDDEN),
        2 => (HIDDEN, HIDDEN),
        0 => (0, HIDDEN),
        _ => (HIDDEN, 0),
    };
    [(0, near), (15, near), (1, other)]
}

type Mask = unsafe extern "system" fn(usize, u32, u32) -> usize;

/// In place of the first of the game's calls.
#[allow(unsafe_code)]
unsafe extern "system" fn mask(rain: usize, kind: u32, off: u32) -> usize {
    // SAFETY: stored before the call was sent here.
    let Some(original) = (unsafe { memory::original::<Mask>(&MASK) }) else {
        return 0;
    };
    if let Ok(mut seen) = MASK_THREAD.lock() {
        *seen = Some(thread::current().id());
    }
    GAME_SHOWED.store(true, Ordering::Relaxed);
    // SAFETY: the arguments as they came.
    unsafe { original(rain, kind, off) }
}

/// Makes the game's three calls, so that the picture follows now. An error says why it waits for the
/// next change of camera.
///
/// # Safety
/// On a game thread, with `effects` the game's effects object.
#[allow(unsafe_code)]
unsafe fn show(effects: usize) -> Result<(), &'static str> {
    // SAFETY: the pointer is the function the game's call went to.
    let Some(mask) = (unsafe { memory::original::<Mask>(&MASK) }) else {
        return Err("its code was not found");
    };
    match MASK_THREAD.lock().ok().and_then(|seen| *seen) {
        None => return Err("the game's call was not seen yet"),
        Some(seen) if seen != thread::current().id() => return Err("another thread"),
        Some(_) => {}
    }
    // SAFETY: reads; a bad address gives `None`, and then nothing is sent.
    let sent = unsafe {
        let pointer = |at: usize| memory::peek::<usize>(at).filter(|&p| p != 0);
        let rain = pointer(effects + 0xaa0).and_then(|p| pointer(p + 8));
        let scene = memory::peek::<i32>(effects + 0xa20).filter(|s| (0..19).contains(s));
        let row = scene.map(|s| effects + s as usize * 0x88);
        let mode = row.and_then(|r| memory::peek::<u32>(r + 0x60));
        let count = row.and_then(|r| memory::peek::<i32>(r + 0x88));
        let falls = memory::peek::<u8>(effects + 0xd18);
        rain.zip(mode).zip(count).zip(falls)
    };
    let Some((((rain, mode), count), falls)) = sent else {
        return Err("no effects to tell");
    };
    for (kind, off) in masks(falls != 0, mode, count) {
        // SAFETY: the game's function with the arguments the scene function gives it, on its thread.
        unsafe { mask(rain, kind, off) };
    }
    Ok(())
}

/// One update of the ball later for a picture that waits. `game`: the game made its call since; `show`
/// tries ours. The line for the log once the waiting has ended.
pub fn waited(
    waiting: &mut Option<u32>,
    game: bool,
    show: impl FnOnce() -> bool,
) -> Option<String> {
    let updates = waiting.as_mut()?;
    *updates = updates.saturating_add(1).min(NOT_WAITING - 1);
    let updates = *updates;
    let line = if game {
        format!("the game showed it itself, {updates} updates later")
    } else if show() {
        format!("shown {updates} updates later")
    } else {
        return None;
    };
    *waiting = None;
    Some(line)
}

/// The minute of Sea's `score` event. Stoppage time counts to the last minute of its period, because
/// the next period begins below it.
pub fn clock(period: Option<&str>, minute: Option<u32>) -> Option<u32> {
    let last = match period? {
        "first_half" => 44,
        "second_half" => 89,
        "extra_first_half" => 104,
        "extra_second_half" => 119,
        _ => return None,
    };
    minute.map(|m| m.min(last))
}

pub fn set_minute(minute: Option<u32>) {
    // No change fades across a break.
    if minute.is_none()
        && let Ok(mut plan) = PLAN.lock()
    {
        plan.fade.prev = None;
    }
    MINUTE.store(minute.unwrap_or(u32::MAX), Ordering::Relaxed);
}

/// How much of the planned rain or snow falls, 0 to 1; `None` when the plan holds nothing.
pub fn amount() -> Option<f32> {
    Some(f32::from_bits(AMOUNT.load(Ordering::Relaxed))).filter(|a| a.is_finite())
}

/// Nothing is dimmed, and no picture waits.
fn let_go() {
    WAITING.store(NOT_WAITING, Ordering::Relaxed);
    AMOUNT.store(f32::NAN.to_bits(), Ordering::Relaxed);
    fade::set_level(1.0);
}

pub fn raining() -> bool {
    RAINING.load(Ordering::Relaxed)
}

/// The changes of this match, in order. False: the game's code was not found.
pub fn plan(changes: Vec<Change>) -> bool {
    if let Ok(mut plan) = PLAN.lock() {
        plan.changes = changes;
        plan.logged = None;
        plan.fade = Fade::default();
        let_go();
    }
    !WETNESS.load(Ordering::Relaxed).is_null() && !ORIGINAL.load(Ordering::Relaxed).is_null()
}

/// Brings the weather to what the plan wants. It writes only what differs.
///
/// # Safety
/// On the game thread that updates the ball, with `weather` the weather object of the match.
#[allow(unsafe_code)]
unsafe fn change(weather: usize, falling: bool, minute: u32) {
    let Ok(mut plan) = PLAN.lock() else { return };
    let plan = &mut *plan;
    let dt = plan
        .last
        .replace(Instant::now())
        .map_or(0.0, |last| last.elapsed().as_secs_f32());
    let (on, level) = plan
        .fade
        .step(&plan.changes, minute, falling, dt, fade::seconds());
    let Some(change) = due(&plan.changes, minute) else {
        return let_go();
    };
    AMOUNT.store(level.to_bits(), Ordering::Relaxed);
    fade::set_level(level);
    // The next change ends the waiting of the one before.
    if plan.waits != Some(change) {
        WAITING.store(NOT_WAITING, Ordering::Relaxed);
    }
    if on == falling {
        let mut waiting = Some(WAITING.load(Ordering::Relaxed)).filter(|&w| w != NOT_WAITING);
        let game = GAME_SHOWED.load(Ordering::Relaxed);
        let line = waited(&mut waiting, game, || {
            // SAFETY: a read that gives `None` for a bad address, then `show` on the ball's thread.
            unsafe {
                let effects = memory::peek::<usize>(EFFECTS.load(Ordering::Relaxed) as usize);
                effects.is_some_and(|e| e != 0 && show(e).is_ok())
            }
        });
        WAITING.store(waiting.unwrap_or(NOT_WAITING), Ordering::Relaxed);
        plan.lines
            .extend(line.map(|line| format!("minute {minute}: {line}")));
        return;
    }
    type Falling = unsafe extern "system" fn(usize, u8);
    type Wetness = unsafe extern "system" fn(usize, u32);
    // SAFETY: the game's functions with the arguments its own later rain gives them; reads of bad
    // addresses give `None`.
    let shown = unsafe {
        let (Some(set_falling), Some(set_wetness)) = (
            memory::original::<Falling>(&FALLING),
            memory::original::<Wetness>(&WETNESS),
        ) else {
            return;
        };
        set_falling(weather, u8::from(on));
        // The pitch stays wet when it stops.
        if on {
            set_wetness(weather, 2);
        }
        let effects = memory::peek::<usize>(EFFECTS.load(Ordering::Relaxed) as usize).unwrap_or(0);
        if effects != 0 {
            memory::poke(effects + 0xd18, u8::from(on));
            show(effects)
        } else {
            Err("no effects to tell")
        }
    };
    if shown == Err("another thread") {
        GAME_SHOWED.store(false, Ordering::Relaxed);
        WAITING.store(0, Ordering::Relaxed);
        plan.waits = Some(change);
    } else {
        WAITING.store(NOT_WAITING, Ordering::Relaxed);
    }
    // A fade out that sets the rain again is not the change starting.
    if on == change.1 && plan.logged.replace(change) != Some(change) {
        let what = if on { "starts" } else { "stops" };
        let when = match shown {
            Ok(()) => "at once".to_string(),
            Err(why) => format!("at the next change of camera ({why})"),
        };
        plan.lines
            .push(format!("minute {minute}: it {what}, shown {when}"));
    }
}

type Update = unsafe extern "system" fn(usize, usize, usize, usize) -> u64;

#[allow(unsafe_code)]
unsafe extern "system" fn update(a: usize, b: usize, c: usize, d: usize) -> u64 {
    // SAFETY: stored before the call was sent here.
    let Some(original) = (unsafe { memory::original::<Update>(&ORIGINAL) }) else {
        return 0;
    };
    // SAFETY: the arguments as they came; the reads after it give `None` for a bad address.
    unsafe {
        let result = original(a, b, c, d);
        let minute = MINUTE.load(Ordering::Relaxed);
        if minute != u32::MAX {
            let hop = |at: usize| memory::peek::<usize>(at).unwrap_or(0);
            let weather = hop(hop(GLOBAL.load(Ordering::Relaxed) as usize) + 0x2c0);
            let kind = memory::peek::<u8>(weather + 0x12);
            if let (Some(1 | 2), Some(falling)) = (kind, memory::peek::<u8>(weather + 0x85)) {
                change(weather, falling != 0, minute);
                let falling = memory::peek::<u8>(weather + 0x85).is_some_and(|f| f != 0);
                RAINING.store(kind == Some(1) && falling, Ordering::Relaxed);
            } else {
                RAINING.store(false, Ordering::Relaxed);
                let_go();
            }
        }
        result
    }
}

#[allow(unsafe_code)]
pub fn install(host: &Host) {
    // SAFETY: only finds and reads inside what was found; then one whole call, and the detour passes
    // its arguments on.
    let hooked = unsafe { addresses(host).and_then(|()| host.find(CALL)) }.and_then(|at| {
        let mut disp = [0; 4];
        // SAFETY: inside the pattern just found.
        unsafe { host.read(at + 15, &mut disp)? };
        let global = (at + 19).wrapping_add_signed(i32::from_le_bytes(disp) as isize);
        GLOBAL.store(global as *mut (), Ordering::Relaxed);
        let detour: Update = update;
        // SAFETY: the call at +7 of the pattern.
        unsafe { host.patch_call(at + 7, &code::abs_jump(detour as usize), &ORIGINAL) }
    });
    if let Err(e) = hooked {
        host.log(&format!("no changes by the minute, no thunder: {}", e.0));
        return;
    }
    // SAFETY: finds one whole call; the detour has its arguments and passes them on.
    let shows = unsafe { host.find(SHOW) }.and_then(|at| {
        let detour: Mask = mask;
        // SAFETY: the call at +8 of the pattern.
        unsafe { host.patch_call(at + 8, &code::abs_jump(detour as usize), &MASK) }
    });
    if let Err(e) = shows {
        host.log(&format!(
            "rain is shown only at the next change of camera: {}",
            e.0
        ));
    }
}

/// The setters are the two calls after the dice of the later rain.
///
/// # Safety
/// Only finds and reads; the pattern of the dice must be unchanged around its calls.
#[allow(unsafe_code)]
unsafe fn addresses(host: &Host) -> Result<(), sea_sdk::Error> {
    // SAFETY: reads inside the code that was found.
    unsafe {
        let dice = host.find(crate::rain::DICE)?;
        for (at, to) in [(dice + 10, &FALLING), (dice + 23, &WETNESS)] {
            let mut call = [0; 5];
            host.read(at, &mut call)?;
            let target = code::call_target(at, &call)
                .ok_or_else(|| sea_sdk::Error("no call after the dice".into()))?;
            to.store(target as *mut (), Ordering::Relaxed);
        }
        let load = host.find(EFFECTS_LOAD)?;
        let mut disp = [0; 4];
        host.read(load + 16, &mut disp)?;
        let effects = (load + 20).wrapping_add_signed(i32::from_le_bytes(disp) as isize);
        EFFECTS.store(effects as *mut (), Ordering::Relaxed);
    }
    Ok(())
}

pub fn log(host: &Host) {
    let lines = PLAN.lock().map(|mut plan| std::mem::take(&mut plan.lines));
    for line in lines.unwrap_or_default() {
        host.log(&line);
    }
}
