//! The kit numbers of `ctx.game.rule`: decided at the commit, written at the entry of
//! `load_match` while it is in state 0. `kits` says which key to write.

use super::{
    kits::{self, Slot, TABLE},
    record::{self, current, read},
};
use crate::{
    last_error,
    patch::{hook, memory, signatures::KIT_LOAD},
};
use sea_script::{Committed, Decided, GAME_KEYS, SETTINGS};
use std::{
    fs::File,
    io::{self, Write},
    panic::catch_unwind,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU64, Ordering},
    },
};

/// The byte of the loader object that holds its state.
const LOAD_STATE: usize = 0x29;
/// The bit of [`LOGGED`] for a refused write; bits 0..=3 are the slots.
const WRITE_FAILED: u8 = 1 << 4;

type Load = unsafe extern "system" fn(usize, usize) -> usize;
static ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static STATE: OnceLock<State> = OnceLock::new();
/// Set after a panic.
static DEAD: AtomicBool = AtomicBool::new(false);
/// [`kits::pack`] of the last commit.
static RULES: AtomicU64 = AtomicU64::new(0);
/// What was already logged in this match, so that each problem is logged once.
static LOGGED: AtomicU8 = AtomicU8::new(0);

struct State {
    base: usize,
    log: File,
}

pub fn install(base: usize, log: &File) -> io::Result<()> {
    STATE
        .set(State {
            base,
            log: log.try_clone()?,
        })
        .map_err(|_| io::Error::other("kit hook already initialized"))?;
    // SAFETY: KITS-CHANGE.md verified the MS x64 ABI (loader, passed through) and the prologue.
    unsafe { hook::install(base, &KIT_LOAD, load as Load as usize, &ORIGINAL) }
}

/// Keeps what the rules ask of this match. Without the hook it is never read.
pub fn commit(m: &Committed, decided: &Decided) {
    RULES.store(kits::pack(m.home, m.away, decided), Ordering::Release);
    LOGGED.store(0, Ordering::Relaxed);
    if STATE.get().is_some() {
        let wanted = kits::describe(decided);
        if !wanted.is_empty() {
            line(&format!("game rule kits: {}\n", wanted.join(", ")));
        }
    }
}

/// The match is over or cancelled.
pub fn forget() {
    RULES.store(0, Ordering::Release);
}

unsafe extern "system" fn load(loader: usize, passed: usize) -> usize {
    if !DEAD.load(Ordering::Relaxed) {
        last_error::preserve(|| {
            if catch_unwind(|| apply(loader)).is_err() {
                DEAD.store(true, Ordering::Relaxed);
                line("game rule kits disabled: panic\n");
            }
        });
    }
    // SAFETY: the trampoline is published before redirecting the verified entry.
    unsafe {
        let original: Load = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
        original(loader, passed)
    }
}

/// Writes the kit keys of the live match before the loader reads them. `None` if there is nothing
/// to do or the record cannot be read.
fn apply(loader: usize) -> Option<()> {
    let rules = RULES.load(Ordering::Acquire);
    if rules == 0 || read(loader, LOAD_STATE)? != [0u8] {
        return None;
    }
    let base = STATE.get()?.base;
    let m = current(base)?;
    let word = |offset| read(m, offset).map(u32::from_le_bytes);
    let [home, away] = record::TEAMS;
    let teams = [word(home)?, word(away)?];
    let [first, second, third, fourth] = record::KIT_KEYS;
    let keys = [word(first)?, word(second)?, word(third)?, word(fourth)?];
    let [home, away] = record::KIT_TABLES;
    let tables: [[u8; TABLE]; 2] = [read(m, home)?, read(m, away)?];
    // The singleton may have changed while the fields were read.
    if current(base)? != m {
        return None;
    }
    for (slot, outcome) in kits::plan(rules, teams, keys, &tables)
        .into_iter()
        .enumerate()
    {
        let name = GAME_KEYS[SETTINGS + slot];
        match outcome {
            Slot::Keep => {}
            Slot::Write(key) => write_key(m + record::KIT_KEYS[slot], name, keys[slot], key),
            Slot::Refused(why) => {
                if first_time(1 << slot) {
                    line(&format!("game rule not applied: {name}: {why}\n"));
                }
            }
        }
    }
    Some(())
}

fn write_key(address: usize, name: &str, old: u32, new: u32) {
    // SAFETY: a key of the live match record, checked by `kits::plan`; the loader reads it only
    // after this call, on this thread.
    let written = unsafe { memory::write_data(&[(address, &new.to_le_bytes())]) };
    match written {
        // A key holds the kit number less one.
        Ok(()) => line(&format!(
            "game rule: {name} {}->{}\n",
            (old & 0x7f) + 1,
            (new & 0x7f) + 1
        )),
        Err(e) if first_time(WRITE_FAILED) => {
            line(&format!("game rule not applied: {name}: {e}\n"));
        }
        Err(_) => {}
    }
}

fn first_time(bit: u8) -> bool {
    LOGGED.fetch_or(bit, Ordering::Relaxed) & bit == 0
}

fn line(text: &str) {
    if let Some(state) = STATE.get() {
        let _ = (&state.log).write_all(text.as_bytes());
    }
}
