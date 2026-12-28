//! Presses the ball together when it is kicked or hit, along the force, and lets it spring back.
//! Only the picture changes, never the physics.
#![deny(unsafe_op_in_unsafe_fn)]

mod hits;
mod physics;
mod settings;

use hits::Balls;
use physics::Dents;
use sea_sdk::{Error, Event, Host, Plugin, export_plugin};
use settings::Settings;
use std::{
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicPtr, Ordering::*},
    },
    time::{Duration, Instant},
};

/// SHA-256 of the original exe of the only build these addresses were read from.
const BUILD: &str = "8d4c47cdba44723b286a9297911e2583ac0b6d0e18d1701fc6085e03428de3b9";

/// `(ball, position, quaternion, f32)`: a match, a replay or a scene moves its ball.
const UPDATE: &str = "48 8b c4 53 48 81 ec b0 00 00 00 0f 29 70 e8 0f 29 78 d8 44 0f 29 40 c8";
const UPDATE_RVA: usize = 0x01eb_e030;
/// `(node, matrix)`: the renderer's ball gets its place. The call is after the bytes a hook moves.
const PLACE: &str =
    "48 89 5c 24 08 57 48 83 ec 20 48 8b fa 48 8b d9 e8 ?? ?? ?? ?? 80 7b 34 00 74 08";
const PLACE_RVA: usize = 0x01a1_7a40;

type Update = unsafe extern "C" fn(usize, *const [f32; 3], *const [f32; 4], f32) -> usize;
type Place = unsafe extern "C" fn(usize, *const Matrix) -> usize;

static UPDATE_ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static PLACE_ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// The dents, whether the shader makes the flat side, and the start of the clock, set before the hooks.
static SETUP: OnceLock<(Dents, bool, Instant)> = OnceLock::new();
static BALLS: Mutex<Balls> = Mutex::new(Balls::NEW);

/// Metres, from the ball models.
const RADIUS: f32 = 0.108;
/// The deepest dent, so that the ball never folds.
const DEEPEST: f32 = 0.9 * RADIUS;

/// Tells `shader/ball.hlsl` that this is a dented ball, and from which side: a scale of 1.001 to
/// 1.006, for the axis of the model that `n` is closest to and its sign. `None`: not a plain turn
/// of the ball, so the shader could not tell.
fn mark(m: &Matrix, n: [f32; 3]) -> Option<Matrix> {
    let dot = |a: &[f32; 4], b: &[f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut out = *m;
    let along: [f32; 3] = std::array::from_fn(|i| dot(&m.0[i], &[n[0], n[1], n[2], 0.0]));
    let axis = (0..3).max_by(|&a, &b| along[a].abs().total_cmp(&along[b].abs()))?;
    let number = axis + if along[axis] < 0.0 { 4 } else { 1 };
    for row in &mut out.0[..3] {
        let length = dot(row, row).sqrt();
        if (length - 1.0).abs() > 0.01 {
            return None;
        }
        let scale = (1.0 + 0.001 * number as f32) / length;
        row[..3].iter_mut().for_each(|v| *v *= scale);
    }
    Some(out)
}

/// Held for some comparisons of numbers only: game threads wait here for each other.
fn balls() -> MutexGuard<'static, Balls> {
    BALLS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Rows are the axes, the last one is the position. The game reads it with aligned loads.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct Matrix([[f32; 4]; 4]);

/// Makes the ball `length` times as long along the unit vector `n` of the world. It gets no wider:
/// real balls do not. The side that `n` points away from stays where it is.
fn squash(m: &Matrix, n: [f32; 3], length: f32) -> Matrix {
    let mut out = *m;
    for row in &mut out.0[..3] {
        let along = (row[0] * n[0] + row[1] * n[1] + row[2] * n[2]) * (length - 1.0);
        for (v, n) in row.iter_mut().zip(n) {
            *v += along * n;
        }
    }
    for (v, n) in out.0[3].iter_mut().zip(n) {
        *v -= (1.0 - length) * RADIUS * n;
    }
    out
}

unsafe extern "C" fn update(
    ball: usize,
    at: *const [f32; 3],
    turn: *const [f32; 4],
    value: f32,
) -> usize {
    if let Some((_, _, start)) = SETUP.get() {
        // SAFETY: the game's own pointer; its function reads the same three numbers.
        let at = unsafe { at.read_unaligned() };
        balls().moved(ball, at, start.elapsed().as_secs_f32());
    }
    // SAFETY: Sea stored the original, of this signature, before it redirected the function here.
    let original: Update = unsafe { std::mem::transmute(UPDATE_ORIGINAL.load(Acquire)) };
    // SAFETY: the game's own arguments.
    unsafe { original(ball, at, turn, value) }
}

unsafe extern "C" fn place(node: usize, matrix: *const Matrix) -> usize {
    // SAFETY: as in `update`.
    let original: Place = unsafe { std::mem::transmute(PLACE_ORIGINAL.load(Acquire)) };
    // SAFETY: the game's own pointer; its function copies the same 64 bytes with aligned loads.
    let round = unsafe { matrix.read() };
    let [x, y, z, _] = round.0[3];
    let dent = SETUP.get().and_then(|(dents, flat, start)| {
        let (n, change, age) = balls().hit([x, y, z], start.elapsed().as_secs_f32())?;
        let depth = dents.depth(change, age).min(DEEPEST);
        (depth > 0.0).then_some((n, depth, *flat))
    });
    if let Some((n, depth, flat)) = dent {
        let marked = flat.then(|| mark(&round, n)).flatten();
        let pressed = squash(
            marked.as_ref().unwrap_or(&round),
            n,
            1.0 - depth / (2.0 * RADIUS),
        );
        // SAFETY: an aligned matrix that outlives the call; the function copies it.
        unsafe { original(node, &pressed) }
    } else {
        // SAFETY: the game's own arguments.
        unsafe { original(node, matrix) }
    }
}

struct Deform {
    logged: u32,
}

impl Plugin for Deform {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        if let Event::Timer = event {
            let (hits, list) = {
                let balls = balls();
                (balls.seen.0, balls.list)
            };
            for i in self.logged..hits {
                let (time, ball, height, before, after, change) = list[i as usize % 32];
                host.log(&format!("hit {time:.2} s ball {ball:x} height {height:.2} speed {before:.1} to {after:.1} change {change:.1}"));
            }
            self.logged = hits;
        }
    }
}

fn start(host: &Host) -> Result<Deform, Error> {
    if host.build() != BUILD {
        return Err(Error(format!("unknown game build {}", host.build())));
    }
    let settings = Settings::parse(host.config(), &mut |line| host.log(line));
    // SAFETY: only searches, in the verified build.
    let (at_update, at_place) = unsafe { (host.find(UPDATE)?, host.find(PLACE)?) };
    if at_update.wrapping_sub(UPDATE_RVA) != at_place.wrapping_sub(PLACE_RVA) {
        return Err(Error("the functions are not where they should be".into()));
    }
    host.timer(Some(Duration::from_secs(1)))?;
    host.log(&format!("{settings:?}"));
    let dents = Dents::new(settings.pressure, settings.slow, settings.strength);
    let _ = SETUP.set((dents, settings.flat, Instant::now()));
    // SAFETY: the verified build, and detours with the ABI of the two functions. They do not
    // panic, unwind or use `Host`.
    unsafe {
        host.hook(
            at_place,
            PLACE,
            place as Place as *const (),
            &PLACE_ORIGINAL,
        )?;
        // The first hook stays, so a failure here must not refuse the plugin.
        if let Err(e) = host.hook(
            at_update,
            UPDATE,
            update as Update as *const (),
            &UPDATE_ORIGINAL,
        ) {
            host.log(&format!("the ball stays round: {e}"));
        }
    }
    Ok(Deform { logged: 0 })
}

export_plugin!(|host: &Host| match start(host) {
    Ok(deform) => Some(deform),
    Err(e) => {
        host.log(&e.0);
        None
    }
});

#[cfg(test)]
mod tests;
