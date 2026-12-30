//! Lights up the scene for a moment: the exposure of the camera, which the game computes for every frame
//! and the shaders of sun, lamps, sky and players multiply their light with, is higher during a flash.
//! Nothing stays. The shaders of the scoreboard and the menus do not read it.

use sea_sdk::{Host, memory};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicPtr, AtomicU32, Ordering},
    },
    time::Instant,
};

/// The start of the function that computes the exposure of a camera.
const START: &str = "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 60 0f 29 74 24 50 48 8b 05 ?? ?? ?? ?? 48 33 c4 \
    48 89 44 24 40 48 8b f9 48 8b f2 0f 57 c0 0f 57 f6 0f 29 32 48 81 c1";
/// Seconds after which nothing is left of a flash.
const LENGTH: f32 = 1.0;
/// What the brightest moment adds, in parts of the light that is there: the bits of an `f32`.
static LIGHT: AtomicU32 = AtomicU32::new(1.25f32.to_bits());

static ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
/// Since when, and how strong, 0 to 1.
static FLASH: Mutex<Option<(Instant, f32)>> = Mutex::new(None);

/// The light `t` seconds into a flash, 0 to 1. Two strokes only: more than three in a second can cause
/// seizures.
pub fn light(t: f32) -> f32 {
    let stroke = |at: f32, peak: f32, fall: f32| {
        if t < at {
            0.0
        } else {
            peak * (-(t - at) / fall).exp()
        }
    };
    if (0.0..LENGTH).contains(&t) {
        stroke(0.0, 1.0, 0.07).max(stroke(0.2, 0.7, 0.15))
    } else {
        0.0
    }
}

pub fn flash(strength: f32) {
    if let Ok(mut flash) = FLASH.lock() {
        *flash = Some((Instant::now(), strength));
    }
}

pub fn set_light(add: f32) {
    LIGHT.store(add.to_bits(), Ordering::Relaxed);
}

type Exposure = unsafe extern "system" fn(usize, usize) -> usize;

/// `out` gets four floats: the exposure divided by a scale, the scale, the exposure, and one that is no light.
#[allow(unsafe_code)]
unsafe extern "system" fn exposure(camera: usize, out: usize) -> usize {
    // SAFETY: stored before the function was sent here.
    let Some(original) = (unsafe { memory::original::<Exposure>(&ORIGINAL) }) else {
        return out;
    };
    // SAFETY: the arguments as they came.
    let result = unsafe { original(camera, out) };
    // A frame without the flash is better than one that waits.
    let flash = FLASH.try_lock().ok().and_then(|flash| *flash);
    let now = flash.map_or(0.0, |(since, strength)| {
        strength * light(since.elapsed().as_secs_f32())
    });
    if now > 0.0 {
        for address in [out, out + 8] {
            // SAFETY: the caller's own four floats, just filled.
            unsafe {
                if let Some(value) = memory::peek::<f32>(address) {
                    let add = f32::from_bits(LIGHT.load(Ordering::Relaxed));
                    memory::poke(address, value * (1.0 + now * add));
                }
            }
        }
    }
    result
}

#[allow(unsafe_code)]
pub fn install(host: &Host) {
    // SAFETY: the start of the only match, whole instructions without a jump or a call, and the detour
    // has the arguments of the function.
    let hooked = unsafe {
        host.find(START)
            .and_then(|at| host.hook(at, START, exposure as Exposure as *const (), &ORIGINAL))
    };
    if let Err(e) = hooked {
        host.log(&format!("no lightning: {}", e.0));
    }
}
