//! Hooks on the functions that pick sleeve badges and the captain armband (BADGES.md): they apply
//! `ctx.game.uniform`, and with `[sea.probe] match` also log each call, as does a third, log-only hook
//! on the cutscene function. Each calls the original once.
//!
//! The detours take every argument as a whole register or stack slot, so that bits the callee does
//! not look at reach it as the caller left them.

use super::{
    match_hooks::stamp,
    probe_lines::{self, Demo, Once},
    record::read,
    uniform,
};
use crate::{
    cpk::prepare,
    last_error,
    patch::{
        hook, memory,
        signatures::{ARMBAND_NAME, BADGE_IDS, DEMO_INIT},
    },
};
use sea_script::Uniform;
use std::{
    fs::File,
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering},
    },
};

/// Different lines kept per uniform hook; later new ones are not logged.
const UNIFORM_LINES: usize = 256;
const DEMO_LINES: usize = 200;
/// Different replacements logged.
const REPLACED_LINES: usize = 64;
/// The global that the accessor 01f500d0 returns: the cutscene info. Read, not called, because
/// the accessor creates the object when there is none.
const DEMO_INFO: usize = 0x037f_5d50;

type BadgeIds = unsafe extern "system" fn(
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
) -> usize;
type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

static BADGE: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static ARMBAND: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static DEMO: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static STATE: OnceLock<State> = OnceLock::new();
/// Set after a panic.
static DEAD: AtomicBool = AtomicBool::new(false);
static DEMOS: AtomicUsize = AtomicUsize::new(0);

struct State {
    base: usize,
    log: File,
    probe: bool,
    replaced: Mutex<Once>,
    badges: Mutex<Once>,
    armbands: Mutex<Once>,
}

/// Installs the hooks, each on its own: one that fails is logged and the others stay. The cutscene
/// hook is only for the probe.
pub fn install(base: usize, log: &File, probe: bool) -> io::Result<()> {
    STATE
        .set(State {
            base,
            log: log.try_clone()?,
            probe,
            replaced: Mutex::new(Once::new(REPLACED_LINES)),
            badges: Mutex::new(Once::new(UNIFORM_LINES)),
            armbands: Mutex::new(Once::new(UNIFORM_LINES)),
        })
        .map_err(|_| io::Error::other("uniform hooks already initialized"))?;
    for (sig, detour, original) in [
        (&BADGE_IDS, badge_ids as BadgeIds as usize, &BADGE),
        (&ARMBAND_NAME, armband_name as Four as usize, &ARMBAND),
        (&DEMO_INIT, demo_init as Four as usize, &DEMO),
    ]
    .into_iter()
    .take(if probe { 3 } else { 2 })
    {
        let installed = catch_unwind(|| {
            // SAFETY: BADGES.md verified each site's MS x64 ABI and prologue.
            unsafe { hook::install(base, sig, detour, original) }
        })
        .unwrap_or_else(|_| Err(io::Error::other("install panic")));
        match installed {
            Ok(()) => line(&format!("uniform hook {} installed\n", sig.name)),
            Err(e) => line(&format!("uniform hook {} disabled: {e}\n", sig.name)),
        }
    }
    Ok(())
}

unsafe extern "system" fn badge_ids(
    key: usize,
    tournament: usize,
    side: usize,
    enable: usize,
    sleeves: usize,
    external: usize,
    player_kit: usize,
    a: usize,
    b: usize,
) -> usize {
    // SAFETY: the trampoline is published before redirecting the verified entry.
    let result = unsafe {
        let original: BadgeIds = std::mem::transmute(BADGE.load(Ordering::Acquire));
        original(
            key, tournament, side, enable, sleeves, external, player_kit, a, b,
        )
    };
    observe(|state| {
        // Before the replacement: the probe shows the game's choice.
        let ids = [a, b].map(|at| read(at, 0).map(u16::from_le_bytes));
        let set = setting();
        if state.probe {
            let args = [key, tournament, side, enable, sleeves, external, player_kit];
            let body = probe_lines::badge_ids(args, ids);
            // Equal calls are logged again once the setting differs.
            if first(&state.badges, &format!("{set:?} {body}")) {
                write("uniform", "badge_ids", &body);
            }
        }
        let to = uniform::sleeves(set, external as u8, player_kit as u8);
        let mut now = ids;
        let mut changed = false;
        for ((at, id), now) in [a, b].into_iter().zip(to).zip(&mut now) {
            if let Some(id) = id
                && memory::writable(at, 2)
            {
                // SAFETY: committed, writable memory: a result the game has just filled, on its
                // thread.
                unsafe { (at as *mut u16).write_unaligned(id) };
                *now = Some(id);
                changed = true;
            }
        }
        if changed {
            let [a, b] = ids.map(probe_lines::id);
            let [new_a, new_b] = now.map(probe_lines::id);
            replaced(
                state,
                &format!(
                    "uniform: side {} badges {a}/{b} -> {new_a}/{new_b}\n",
                    side as u32
                ),
            );
        }
    });
    result
}

/// `(std::string *out, tournament, style, half) -> out`.
unsafe extern "system" fn armband_name(
    out: usize,
    tournament: usize,
    style: usize,
    half: usize,
) -> usize {
    let mut passed = tournament;
    observe(|state| {
        let set = setting();
        if state.probe {
            let body = probe_lines::armband_name(tournament, style, half);
            if first(&state.armbands, &format!("{set:?} {body}")) {
                write("uniform", "armband_name", &body);
            }
        }
        passed = uniform::armband(set, tournament);
        match set.uefa_armband {
            Some(true) => replaced(state, "uniform: UEFA armband on\n"),
            Some(false) if passed != tournament => replaced(state, "uniform: UEFA armband off\n"),
            _ => {}
        }
    });
    // SAFETY: the trampoline is published before redirecting the verified entry.
    unsafe {
        let original: Four = std::mem::transmute(ARMBAND.load(Ordering::Acquire));
        original(out, passed, style, half)
    }
}

/// What the scripts ask for now.
fn setting() -> Uniform {
    prepare::host().map_or_else(Uniform::default, |host| host.uniform())
}

fn first(once: &Mutex<Once>, key: &str) -> bool {
    once.lock().unwrap().first(key)
}

fn replaced(state: &State, text: &str) {
    if first(&state.replaced, text) {
        line(text);
    }
}

/// `(object) -> bool`. The other three registers reach the virtual call it starts with.
unsafe extern "system" fn demo_init(object: usize, rdx: usize, r8: usize, r9: usize) -> usize {
    let mut before = None;
    observe(|_| before = scene(object));
    // SAFETY: the trampoline is published before redirecting the verified entry.
    let result = unsafe {
        let original: Four = std::mem::transmute(DEMO.load(Ordering::Acquire));
        original(object, rdx, r8, r9)
    };
    observe(|state| {
        if DEMOS.fetch_add(1, Ordering::Relaxed) < DEMO_LINES {
            let body = probe_lines::demo_init(before, scene(object), info(state.base));
            write("demo", "demo_init", &body);
        }
    });
    result
}

/// The scene id at `[[object+8]]`.
fn scene(object: usize) -> Option<u32> {
    let at = memory::word(object.checked_add(8)?).ok()?;
    read(at, 0).map(u32::from_le_bytes)
}

fn info(base: usize) -> Demo {
    let Some(info) = base
        .checked_add(DEMO_INFO)
        .and_then(|at| memory::word(at).ok())
        .filter(|&info| info != 0)
    else {
        return Demo::default();
    };
    let word = |offset| read(info, offset).map(u32::from_le_bytes);
    Demo {
        tournament: read(info, 0x516e).map(|b| u16::from_le_bytes(b).into()),
        kind: word(0x5170),
        category: word(0x5174),
        round: read::<1>(info, 0x5179).map(|[b]| b.into()),
        filled_by: word(0x5228),
    }
}

/// Runs `work` without changing the thread's last error; a panic turns the logging off.
fn observe(work: impl FnOnce(&State)) {
    if DEAD.load(Ordering::Relaxed) {
        return;
    }
    let Some(state) = STATE.get() else { return };
    last_error::preserve(|| {
        if catch_unwind(AssertUnwindSafe(|| work(state))).is_err() {
            DEAD.store(true, Ordering::Relaxed);
            line("uniform and demo hooks disabled: panic\n");
        }
    });
}

fn write(probe: &str, site: &str, body: &str) {
    let (ms, tid) = stamp();
    line(&format!(
        "{probe} probe ms={ms} tid={tid} site={site} {body}\n"
    ));
}

fn line(text: &str) {
    if let Some(state) = STATE.get() {
        let _ = (&state.log).write_all(text.as_bytes());
    }
}
