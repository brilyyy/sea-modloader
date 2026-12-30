//! Hooks on the three game functions that fill and clear the match record. After each, Sea copies
//! the record and reports `match_info`; after the settings are copied it also applies
//! `ctx.game.rule`. With `[sea.probe] match` it logs what it sees.

use super::{
    history::{FileSlot, History},
    kit_hook,
    match_info::{Mode, Site, Snapshot, Tracker},
    poll,
    record::{self, current, read},
    rules::{self, IMAGE, Replaced},
};
use crate::{
    cpk::prepare,
    last_error,
    patch::{
        MAX_PATH, hook, memory,
        signatures::{MATCH, TITLE_UPDATE},
    },
};
use sea_script::{CHOICES, Decided};
use std::{
    fs::File,
    io::{self, Write},
    panic::catch_unwind,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicPtr, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError},
    System::Threading::GetCurrentThreadId,
};

/// The global with the object that holds the game mode, the offset of the mode index in it, and the
/// table that maps an index to a mode.
const MODE_OBJECT: usize = 0x03704e38;
const MODE_INDEX: usize = 0xf0;
const MODE_TABLE: usize = 0x034fc9c0;
const MODE_COUNT: u32 = 0x3d;

type Copy = unsafe extern "system" fn(usize, usize) -> usize;
type TitleUpdate = unsafe extern "system" fn(usize, u32) -> usize;
static TITLE: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
type Reset = unsafe extern "system" fn(usize);
static TEAM: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static SETTINGS: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static RESET: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
/// All three hooks are in and none has panicked.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static STATE: OnceLock<State> = OnceLock::new();

struct State {
    base: usize,
    log: File,
    probe: bool,
    /// `[sea.probe] pretend`, for `rules`; `seen.tracker` has its own copy.
    pretend: Option<(u16, u32)>,
    /// A refused rule write was logged.
    refused: AtomicBool,
    replaced: Mutex<Option<Replaced>>,
    // One lock so that reading, deciding and handing over keep the order of the two game threads.
    seen: Mutex<Seen>,
}

#[derive(Default)]
struct Seen {
    tracker: Tracker,
    history: History,
}

pub fn install(
    base: usize,
    log: &File,
    probe: bool,
    pretend: Option<(u16, u32)>,
) -> io::Result<()> {
    let mut seen = Seen::default();
    seen.tracker.pretend = pretend;
    STATE
        .set(State {
            base,
            log: log.try_clone()?,
            probe,
            pretend,
            refused: AtomicBool::new(false),
            replaced: Mutex::default(),
            seen: Mutex::new(seen),
        })
        .map_err(|_| io::Error::other("match hooks already initialized"))?;
    for (sig, (detour, original)) in MATCH.iter().zip([
        (copy_team as Copy as usize, &TEAM),
        (copy_settings as Copy as usize, &SETTINGS),
        (reset_match as Reset as usize, &RESET),
    ]) {
        // hook::install verifies the full signature at its RVA before patching.
        // SAFETY: read from the game: each site's MS x64 ABI and prologue.
        unsafe { hook::install(base, sig, detour, original) }
            .map_err(|e| io::Error::other(format!("{}: {e}", sig.name)))?;
    }
    ACTIVE.store(true, Ordering::Release);
    if let Err(e) = poll::start(base, log, probe) {
        let _ = (&*log).write_all(format!("state poll not started: {e}\n").as_bytes());
    } else {
        // SAFETY: title_update takes the title object in RCX and an integer in EDX.
        if let Err(e) = unsafe {
            hook::install(
                base,
                &TITLE_UPDATE,
                title_update as TitleUpdate as usize,
                &TITLE,
            )
        } {
            let _ = writeln!(&*log, "title badge hook unavailable: {e}");
        }
    }
    Ok(())
}

unsafe extern "system" fn title_update(this: usize, input: u32) -> usize {
    use crate::overlay::present;
    // Both acceptance paths set +9c before this next update, including skip-intro.
    if present::badge() && last_error::preserve(|| read(this, 0x9c)) == Some(1u32.to_le_bytes()) {
        present::set_badge(false);
    }
    // SAFETY: hook::install publishes the matching trampoline before redirecting this call.
    unsafe {
        let original: TitleUpdate = std::mem::transmute(TITLE.load(Ordering::Acquire));
        original(this, input)
    }
}

/// The poll thread's part of `match_info`: the kits. Read under the same lock as the hooks use,
/// so an old state never follows a newer one.
pub fn refresh_kits() {
    guarded(|| {
        let state = STATE.get()?;
        let host = prepare::host()?;
        let mut seen = state.seen.lock().unwrap();
        let m = current(state.base)?;
        let after = snapshot(m, &[0])?;
        if let Some(info) = seen.tracker.kits(&after) {
            host.emit_match(info);
        }
        Some(())
    });
}

/// The probe's line for a file the game is about to load.
pub fn file(path: usize) {
    guarded(|| {
        let state = STATE.get()?;
        if !state.probe {
            return None;
        }
        let log = &state.log;
        let (ms, tid) = stamp();
        let FileSlot {
            generation,
            n,
            total,
            at_limit,
        } = state.seen.lock().unwrap().history.file()?;
        let mut buf = [0; MAX_PATH];
        let name = String::from_utf8_lossy(memory::path(path, &mut buf));
        let line = format!(
            "match_file ms={ms} tid={tid} generation={generation} n={n} total={total} path={name:?}\n"
        );
        let _ = (&*log).write_all(line.as_bytes());
        if at_limit {
            let _ = (&*log).write_all(b"match_file limit reached\n");
        }
        Some(())
    });
}

/// The time in milliseconds and the thread id, as every probe line starts.
pub fn stamp() -> (u128, u32) {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    // SAFETY: no preconditions.
    (ms, unsafe { GetCurrentThreadId() })
}

unsafe extern "system" fn copy_team(dest: usize, src: usize) -> usize {
    // SAFETY: the trampoline is published before redirecting the verified entry.
    let result = unsafe {
        let original: Copy = std::mem::transmute(TEAM.load(Ordering::Acquire));
        original(dest, src)
    };
    last_error::preserve(|| {
        guarded(|| observe("copy_team", Site::Team, dest, &record::TEAMS, None));
        poll::committed("copy_team", dest, &record::TEAMS, false);
    });
    result
}

unsafe extern "system" fn copy_settings(dest: usize, src: usize) -> usize {
    // SAFETY: the trampoline is published before redirecting the verified entry.
    let result = unsafe {
        let original: Copy = std::mem::transmute(SETTINGS.load(Ordering::Acquire));
        original(dest, src)
    };
    let copied = [record::SETTINGS_COPY];
    last_error::preserve(|| {
        // First, so that `match_info` reports what the rules wrote.
        guarded(|| apply_rules(dest));
        guarded(|| observe("copy_stadium_settings", Site::Settings, dest, &copied, None));
        poll::committed("copy_stadium_settings", dest, &copied, true);
    });
    result
}

unsafe extern "system" fn reset_match(dest: usize) {
    // SAFETY: thread-local error, restored before the original call.
    let incoming = unsafe { GetLastError() };
    let before =
        guarded(|| STATE.get()?.probe.then(|| snapshot(dest, &[0]))?).filter(|s| s.mode.is_some());
    // SAFETY: restore the incoming thread-local error before calling the trampoline.
    unsafe {
        SetLastError(incoming);
        let original: Reset = std::mem::transmute(RESET.load(Ordering::Acquire));
        original(dest);
    }
    last_error::preserve(|| {
        guarded(|| {
            let state = STATE.get()?;
            if current(state.base)? == dest {
                kit_hook::forget();
                *state.replaced.lock().unwrap() = None;
            }
            Some(())
        });
        guarded(|| observe("reset_match", Site::Reset, dest, &[0], before));
    });
}

/// Runs `work` unless the hooks are off; a panic turns them off.
fn guarded<T>(work: impl FnOnce() -> Option<T> + std::panic::UnwindSafe) -> Option<T> {
    if !ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    match catch_unwind(work) {
        Ok(result) => result,
        Err(_) => {
            if ACTIVE.swap(false, Ordering::AcqRel)
                && let Some(state) = STATE.get()
            {
                let _ = (&state.log).write_all(b"match hooks disabled: panic\n");
            }
            None
        }
    }
}

/// Copies the record after the hooked function `name` wrote to `dest`, reports a change of
/// `match_info` and logs the probe's line. `offsets` are the places in the record that `dest` may
/// be: the function is also called on other memory.
fn observe(
    name: &str,
    site: Site,
    dest: usize,
    offsets: &[usize],
    before: Option<Snapshot>,
) -> Option<()> {
    let state = STATE.get()?;
    let (ms, tid) = stamp();
    let (after, generation) = {
        let mut seen = state.seen.lock().unwrap();
        let after = snapshot(dest, offsets)?;
        if let Some(info) = seen.tracker.update(site, &after)
            && let Some(host) = prepare::host()
        {
            host.emit_match(info);
        }
        // The probe logs a reset only with the state before it.
        if !state.probe || after.mode.is_none() || (site == Site::Reset && before.is_none()) {
            return Some(());
        }
        (after, seen.history.record(before, after)?)
    };
    let line = if let Some(before) = before {
        format!(
            "match ms={ms} tid={tid} site={name} generation={generation} before=[{before}] after=[{after}]\n"
        )
    } else {
        format!("match ms={ms} tid={tid} site={name} generation={generation} {after}\n")
    };
    let _ = (&state.log).write_all(line.as_bytes());
    Some(())
}

/// A copy of the record, if `dest` is one of the `offsets` in it.
fn snapshot(dest: usize, offsets: &[usize]) -> Option<Snapshot> {
    let State { base, probe, .. } = STATE.get()?;
    let m = current(*base)?;
    if !offsets
        .iter()
        .any(|&offset| m.checked_add(offset) == Some(dest))
    {
        return None;
    }
    let half = |offset| read(m, offset).map(u16::from_le_bytes);
    let word = |offset| read(m, offset).map(u32::from_le_bytes);
    let [home, away] = record::TEAMS;
    let [first, second, third, fourth] = record::KIT_KEYS;
    let result = Snapshot {
        teams: [word(home)?, word(away)?],
        match_id: half(record::MATCH_ID)?,
        tournament: half(record::TOURNAMENT)?,
        leg: word(record::LEG)?,
        stage: word(record::STAGE)?,
        choice: half(record::STADIUM_CHOICE)?,
        stadium: word(record::SETTINGS_COPY)?,
        conditions: {
            let [time, weather, season] = record::MATCH_CONDITIONS;
            [
                word(time)?,
                word(weather)?,
                word(season)?,
                word(record::WEATHER_VARIANT)?,
            ]
        },
        ground: {
            let [grass, pitch] = record::PITCH_STATE;
            [word(grass)?, word(pitch)?]
        },
        kits: [word(first)?, word(second)?, word(third)?, word(fourth)?],
        mode: if *probe { mode(*base) } else { None },
    };
    // The singleton may have changed while copying the fields.
    (current(*base)? == m).then_some(result)
}

// For the probe and the videos: an unreadable mode object must not hide the match.
pub(super) fn mode(base: usize) -> Option<Mode> {
    let mode_object = memory::word(base.checked_add(MODE_OBJECT)?).ok()?;
    if mode_object == 0 {
        return None;
    }
    let index = u32::from_le_bytes(read(mode_object, MODE_INDEX)?);
    let entry = if index < MODE_COUNT {
        index as usize
    } else {
        0
    };
    let mapped = u32::from_le_bytes(read(base, MODE_TABLE + entry * 0x10)?);
    Some(Mode { index, mapped })
}

/// `ctx.game.rule` at the commit of the match settings: `dest` is S. All or nothing.
fn apply_rules(dest: usize) -> Option<()> {
    let state = STATE.get()?;
    let host = prepare::host()?;
    let m = current(state.base)?;
    if m.checked_add(record::SETTINGS_COPY) != Some(dest) {
        return None;
    }
    let image: [u8; IMAGE] = read(m, 0)?;
    // The singleton may have changed while it was copied.
    if current(state.base)? != m {
        return None;
    }
    let Some(mut committed) = rules::committed(&image) else {
        kit_hook::forget();
        return None;
    };
    let mut replaced = state.replaced.lock().unwrap();
    if let Some(replaced) = &*replaced {
        replaced.restore(&mut committed);
    }
    // After `restore`, and before everything that keeps the match.
    rules::pretend(&mut committed, state.pretend);
    let decided = host.game_rules(&committed);
    kit_hook::commit(&committed, &decided);
    let result = write_rules(m, &image, &decided).inspect(|_| {
        *replaced = Replaced::new(&committed, &decided);
    });
    log_rules(state, committed.choice, result)
}

/// Writes the settings into the live record; returns what changed.
fn write_rules(m: usize, image: &[u8; IMAGE], decided: &Decided) -> Result<Vec<String>, String> {
    let plan = rules::plan(image, decided)?;
    let writes: Vec<_> = plan
        .writes
        .iter()
        .map(|w| (m + w.offset, &w.bytes[..w.width]))
        .collect();
    // SAFETY: fields of the live match record, checked against their ranges by `rules::plan`; the
    // game's thread that commits them is this one.
    unsafe { memory::write_data(&writes) }.map_err(|e| e.to_string())?;
    Ok(plan.changes)
}

/// A refusal is logged once, a change every time.
fn log_rules(state: &State, choice: u32, result: Result<Vec<String>, String>) -> Option<()> {
    let choice = usize::try_from(choice).ok();
    let choice = choice.and_then(|at| CHOICES.get(at)).unwrap_or(&"unset");
    let line = match result {
        Ok(changes) if changes.is_empty() => return Some(()),
        Ok(changes) => format!("game rule: {} (menu {choice})\n", changes.join(", ")),
        Err(e) if !state.refused.swap(true, Ordering::Relaxed) => {
            format!("game rule not applied: {e}\n")
        }
        Err(_) => return None,
    };
    let _ = (&state.log).write_all(line.as_bytes());
    Some(())
}
