//! Hooks on `movie_decide` and the movie factory: the Windows side of [`super::video`]. Each calls
//! the original once.

use super::{
    match_hooks,
    probe_lines::Once,
    video::{self, Game, Pending, Strings},
};
use crate::{
    cpk::prepare,
    last_error,
    patch::{
        hook, memory,
        signatures::{CURRENT_FIXTURE, MOVIE_DECIDE, MOVIE_FACTORY, OWN_MATCH, Signature},
    },
};
use sea_script::Fixture;
use std::{
    fs::File,
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicPtr, Ordering},
    },
};

type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
static DECIDE: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static FACTORY: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static STATE: OnceLock<State> = OnceLock::new();
/// Set after a panic.
static DEAD: AtomicBool = AtomicBool::new(false);

struct State {
    base: usize,
    log: File,
    // Both functions are thought to run in the menu's task; not proven.
    videos: Mutex<Videos>,
}

struct Videos {
    pending: Option<Pending>,
    strings: Strings,
    /// Each refusal is logged once: `movie_decide` runs twice per step.
    refused: Once,
}

pub fn install(base: usize, log: &File) -> io::Result<()> {
    for sig in [&OWN_MATCH, &CURRENT_FIXTURE] {
        verify(base, sig)?;
    }
    STATE
        .set(State {
            base,
            log: log.try_clone()?,
            videos: Mutex::new(Videos {
                pending: None,
                strings: Strings::default(),
                refused: Once::new(16),
            }),
        })
        .map_err(|_| io::Error::other("video hooks already initialized"))?;
    // The factory first: without the other hook it has nothing to do, while `movie_decide`
    // without it would show the wrong video.
    for (sig, detour, original) in [
        (&MOVIE_FACTORY, factory as Four as usize, &FACTORY),
        (&MOVIE_DECIDE, decide as Four as usize, &DECIDE),
    ] {
        // SAFETY: MOVIEINTRO.md verified each site's MS x64 ABI and prologue.
        unsafe { hook::install(base, sig, detour, original) }
            .map_err(|e| io::Error::other(format!("{}: {e}", sig.name)))?;
    }
    line("video hooks installed");
    Ok(())
}

/// The bytes of a function that is only called.
fn verify(base: usize, sig: &Signature) -> io::Result<()> {
    let mut bytes = vec![0; sig.len()];
    memory::read(base + sig.rva, &mut bytes)?;
    if sig.matches(&bytes).next() != Some(0) {
        return Err(io::Error::other(format!("{}: signature changed", sig.name)));
    }
    Ok(())
}

/// `(this, std::string *out) -> out`. The other two registers go on as they came.
unsafe extern "system" fn decide(this: usize, out: usize, r8: usize, r9: usize) -> usize {
    // SAFETY: the trampoline is published before redirecting the verified entry.
    let result = unsafe {
        let original: Four = std::mem::transmute(DECIDE.load(Ordering::Acquire));
        original(this, out, r8, r9)
    };
    observe(|state, videos| {
        // A factory that never came leaves nothing behind.
        videos.pending = None;
        let mut game = Live { base: state.base };
        match video::decide(&mut game, &videos.strings, state.base, this, out) {
            Ok(pending) => videos.pending = pending,
            Err(e) => refuse(videos, &e),
        }
    });
    result
}

/// `(std::string *name, u8 *) -> Movie *`.
unsafe extern "system" fn factory(name: usize, flag: usize, r8: usize, r9: usize) -> usize {
    let mut chosen = None;
    observe(|state, videos| {
        let Some(pending) = videos.pending.take() else {
            return;
        };
        let mut game = Live { base: state.base };
        match video::choose(&mut game, &mut videos.strings, state.base, &pending) {
            Ok(restore) => {
                line(&pending.line());
                chosen = Some(restore);
            }
            Err(e) => refuse(videos, &e),
        }
    });
    // SAFETY: the trampoline is published before redirecting the verified entry. No lock is held.
    let result = unsafe {
        let original: Four = std::mem::transmute(FACTORY.load(Ordering::Acquire));
        original(name, flag, r8, r9)
    };
    if let Some(restore) = chosen {
        observe(|state, videos| {
            if !video::restore(&mut Live { base: state.base }, restore) {
                refuse(videos, "the video number cannot be put back");
            }
        });
    }
    result
}

fn refuse(videos: &mut Videos, why: &str) {
    if videos.refused.first(why) {
        line(&format!("video not shown: {why}"));
    }
}

/// Runs `work` under the lock without changing the thread's last error; a panic turns the videos
/// off.
fn observe(work: impl FnOnce(&State, &mut Videos)) {
    if DEAD.load(Ordering::Relaxed) {
        return;
    }
    let Some(state) = STATE.get() else { return };
    last_error::preserve(|| {
        let locked = catch_unwind(AssertUnwindSafe(|| {
            work(state, &mut state.videos.lock().unwrap());
        }));
        if locked.is_err() {
            DEAD.store(true, Ordering::Relaxed);
            line("video hooks disabled: panic");
        }
    });
}

fn line(text: &str) {
    if let Some(state) = STATE.get() {
        let _ = (&state.log).write_all(format!("{text}\n").as_bytes());
    }
}

struct Live {
    base: usize,
}

impl Game for Live {
    fn read(&self, address: usize, out: &mut [u8]) -> bool {
        memory::read(address, out).is_ok()
    }

    fn write(&mut self, address: usize, data: &[u8]) -> bool {
        // SAFETY: `video` writes only the answer the game has just filled on this thread, the
        // video's number and the pointer of the unused table entry, each checked before.
        unsafe { memory::write_data(&[(address, data)]) }.is_ok()
    }

    fn mode(&self) -> Option<u32> {
        match_hooks::mode(self.base).map(|mode| mode.mapped)
    }

    fn own_match(&mut self) -> bool {
        // SAFETY: the signature was verified at install; `movie_decide` itself calls it like
        // this, on this thread. It answers in AL.
        let result = unsafe {
            let own_match: unsafe extern "system" fn() -> usize =
                std::mem::transmute(self.base + OWN_MATCH.rva);
            own_match()
        };
        result as u8 != 0
    }

    fn current_fixture(&mut self, schedule: usize) -> u32 {
        // SAFETY: as `own_match`; `schedule` is the one `movie_decide` passes.
        let result = unsafe {
            let current_fixture: unsafe extern "system" fn(usize) -> usize =
                std::mem::transmute(self.base + CURRENT_FIXTURE.rva);
            current_fixture(schedule)
        };
        result as u32
    }

    fn video(&self, m: &Fixture) -> Option<(Arc<str>, Arc<str>)> {
        prepare::host()?.video(m)
    }
}
