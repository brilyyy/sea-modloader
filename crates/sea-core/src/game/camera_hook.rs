//! `ctx.game.camera` in play: a post-hook of InplayCamera::update.

use super::camera::{self, FRAME};
use crate::{
    cpk::prepare,
    last_error,
    patch::{hook, memory, signatures::CAMERA},
};
use std::{
    fs::File,
    io::{self, Write},
    panic::catch_unwind,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicPtr, Ordering},
    },
};

type Update = unsafe extern "system" fn(usize, usize) -> usize;
static ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static LOG: OnceLock<File> = OnceLock::new();
/// Set after a panic.
static DEAD: AtomicBool = AtomicBool::new(false);
/// A frame that could not be written was logged.
static REFUSED: AtomicBool = AtomicBool::new(false);

pub fn install(base: usize, log: &File) -> io::Result<()> {
    LOG.set(log.try_clone()?)
        .map_err(|_| io::Error::other("camera hook already initialized"))?;
    // SAFETY: read from the game: the MS x64 ABI (plugin, output camera) and the prologue.
    unsafe { hook::install(base, &CAMERA, update as Update as usize, &ORIGINAL) }
}

unsafe extern "system" fn update(plugin: usize, out: usize) -> usize {
    // SAFETY: the trampoline is published before redirecting the verified entry.
    let result = unsafe {
        let original: Update = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
        original(plugin, out)
    };
    if !DEAD.load(Ordering::Relaxed) && catch_unwind(|| apply(out)).is_err() {
        DEAD.store(true, Ordering::Relaxed);
        line("game camera disabled: panic\n");
    }
    result
}

/// Changes the camera record at `out` as the scripts ask, if they ask.
fn apply(out: usize) {
    let Some(factors) = prepare::host().and_then(|host| host.camera()) else {
        return;
    };
    last_error::preserve(|| {
        if memory::writable(out, FRAME) {
            // SAFETY: committed, writable memory: the record the game has just filled, on its
            // thread.
            unsafe {
                let frame = (out as *mut [u8; FRAME]).read_unaligned();
                if let Some(next) = camera::adjust(&frame, factors) {
                    (out as *mut [u8; FRAME]).write_unaligned(next);
                }
            }
        } else if !REFUSED.swap(true, Ordering::Relaxed) {
            line("game camera not applied: not writable memory\n");
        }
    });
}

fn line(text: &str) {
    if let Some(mut log) = LOG.get() {
        let _ = log.write_all(text.as_bytes());
    }
}
