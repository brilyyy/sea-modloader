//! The poll thread for the `score` event, the kits of `match_info` and the state probe. Never
//! writes game memory.

use super::{
    counter,
    match_hooks::{refresh_kits, stamp},
    probe_lines::{self, RECORD},
    record::{current, read},
    state::{State, update},
};
use crate::overlay::present;
use crate::{cpk::prepare, patch::memory};
use sea_script::Score;
use std::{
    fs::File,
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// Globals of the clock object and of the object that owns the match data.
const CLOCK_ROOT: usize = 0x036f_3dc8;
const MATCH_OWNER_ROOT: usize = 0x036f_4178;
/// In the clock object: the phase, and the two parts of the clock.
const PHASE: usize = 0x1168;
const CLOCK_OFFSET: usize = 0x1174;
const CLOCK_TIME: usize = 0x1178;

static POLL: OnceLock<Poll> = OnceLock::new();
/// Set after a panic.
static DEAD: AtomicBool = AtomicBool::new(false);

struct Poll {
    base: usize,
    log: File,
    /// Without the probe nothing is logged but a panic.
    probe: bool,
}

pub fn start(base: usize, log: &File, probe: bool) -> io::Result<()> {
    POLL.set(Poll {
        base,
        log: log.try_clone()?,
        probe,
    })
    .map_err(|_| io::Error::other("state poll already started"))?;
    thread::Builder::new()
        .name("sea-state".into())
        .spawn(|| guarded(poll))?;
    present::set_badge(true);
    Ok(())
}

/// Called by the copy detours after the original: shows which of the two comes first.
pub fn committed(site: &str, dest: usize, offsets: &[usize], with_settings: bool) {
    guarded(|| {
        let Some(&Poll {
            base, probe: true, ..
        }) = POLL.get()
        else {
            return;
        };
        let Some((m, bytes)) = match_record(base) else {
            return;
        };
        if !offsets
            .iter()
            .any(|&offset| m.checked_add(offset) == Some(dest))
        {
            return;
        }
        if with_settings {
            write("settings", site, &probe_lines::settings(&bytes));
        }
        write("kits", site, &probe_lines::kits(&bytes));
    });
}

/// Runs `work` unless the poll is off; a panic turns it off.
fn guarded(work: impl FnOnce()) {
    if DEAD.load(Ordering::Acquire) {
        return;
    }
    if catch_unwind(AssertUnwindSafe(work)).is_err()
        && !DEAD.swap(true, Ordering::AcqRel)
        && let Some(poll) = POLL.get()
    {
        let _ = (&poll.log).write_all(b"state poll disabled: panic\n");
    }
}

/// The probe lines last written, so that only changes are logged.
#[derive(Default)]
struct Written {
    settings: String,
    kits: String,
    state: Option<(State, Instant)>,
}

fn poll() {
    let Some(&Poll { base, probe, .. }) = POLL.get() else {
        return;
    };
    let mut written = Written::default();
    let mut score = Score::default();
    // Counter blocks that could not be decoded.
    let mut dropped = 0;
    while !DEAD.load(Ordering::Acquire) {
        if probe && let Some((_, bytes)) = match_record(base) {
            log_record(&bytes, &mut written);
        }
        refresh_kits();
        // Asked every time: a reload may subscribe later.
        let host = prepare::host().filter(|host| host.listens_score());
        let badge = present::badge();
        if badge && let Some(host) = prepare::host() {
            crate::overlay::set_failed(&host.failed_plugins());
        }
        if (probe || badge || host.is_some())
            && let Some(state) = sample(base, &mut dropped)
        {
            // Fallback if the title hook missed the transition or could not install.
            if badge && state.score().is_some_and(|score| score.minute.is_some()) {
                present::set_badge(false);
            }
            if let Some(host) = host
                && let Some(next) = update(&mut score, &state)
            {
                host.emit_score(next);
            }
            let last = written.state.as_ref();
            let since = last.map_or(Duration::ZERO, |(_, at)| at.elapsed());
            if probe && state.due(last.map(|(state, _)| state), since) {
                write("state", "poll", &format!("{state} dropped={dropped}"));
                written.state = Some((state, Instant::now()));
            }
        }
        thread::sleep(Duration::from_millis(500));
    }
}

fn log_record(bytes: &[u8; RECORD], written: &mut Written) {
    for (kind, body, last) in [
        (
            "settings",
            probe_lines::settings(bytes),
            &mut written.settings,
        ),
        ("kits", probe_lines::kits(bytes), &mut written.kits),
    ] {
        if *last != body {
            write(kind, "poll", &body);
            *last = body;
        }
    }
}

fn write(kind: &str, site: &str, body: &str) {
    let Some(poll) = POLL.get() else { return };
    let (ms, tid) = stamp();
    let line = format!("{kind} ms={ms} tid={tid} site={site} {body}\n");
    let _ = (&poll.log).write_all(line.as_bytes());
}

/// The address of the match record and a copy of its first part.
fn match_record(base: usize) -> Option<(usize, [u8; RECORD])> {
    let m = current(base)?;
    let bytes = read(m, 0)?;
    (current(base)? == m).then_some((m, bytes))
}

/// The objects a sample reads from. 0 means null or unreadable.
#[derive(Clone, Copy, PartialEq)]
struct Pointers {
    clock_object: usize,
    match_owner: usize,
    match_data: usize,
}

fn pointers(base: usize) -> Pointers {
    // The game computes the clock object in 0041b6b0. It caches the result at +270 but keeps
    // clearing it.
    let owner = hop(hop(base, CLOCK_ROOT), 0x268);
    let clock_object = match hop(owner, 0x10) {
        0 => 0,
        data => data.saturating_add(8),
    };
    let match_owner = hop(base, MATCH_OWNER_ROOT);
    Pointers {
        clock_object,
        match_owner,
        match_data: hop(match_owner, 0xbd08),
    }
}

// A non-null pointer at `address + offset`, else 0. Unreadable counts as null: the game may free the
// match data without clearing a pointer to it, and then the match must still end for the scripts.
fn hop(address: usize, offset: usize) -> usize {
    if address == 0 {
        return 0;
    }
    address
        .checked_add(offset)
        .and_then(|at| memory::word(at).ok())
        .unwrap_or(0)
}

/// None when the pointers or the phase changed while the fields were read.
fn sample(base: usize, dropped: &mut u64) -> Option<State> {
    let found = pointers(base);
    let Pointers {
        clock_object,
        match_owner,
        match_data,
    } = found;
    let mut state = State {
        clock_object,
        match_data,
        ..State::default()
    };
    if clock_object != 0 {
        let phase = || read(clock_object, PHASE).map(u32::from_le_bytes);
        state.phase = phase();
        let offset = read(clock_object, CLOCK_OFFSET).map(f32::from_le_bytes);
        let time = counter_at(clock_object, CLOCK_TIME, dropped).map(f32::from_bits);
        state.clock = time.zip(offset).map(|(time, offset)| time + offset);
        if phase() != state.phase {
            return None;
        }
    }
    // A second way to the match data, to check the first. The game's accessor 0041b790 adds 8 to
    // this pointer, it does not follow another one.
    let owner = hop(hop(match_owner, 0xbd20), 0x10);
    state.cross = (match_data != 0 && owner != 0).then(|| owner.checked_add(8) == Some(match_data));
    if match_data != 0 {
        for (side, goals) in state.goals.iter_mut().enumerate() {
            for (period, goals) in goals.iter_mut().enumerate() {
                // One block per period, in one of two team records.
                let offset = 0x750d0 + side * 0x59650 + 0x59530 + period * 0x20;
                *goals = counter_at(match_data, offset, dropped);
            }
        }
    }
    (pointers(base) == found).then_some(state)
}

/// The value of the counter block at `address + offset`; counts the failures.
fn counter_at(address: usize, offset: usize, dropped: &mut u64) -> Option<u32> {
    let value = address
        .checked_add(offset)
        .and_then(|at| read(at, 0))
        .and_then(|bytes| counter::decode(&bytes));
    *dropped += u64::from(value.is_none());
    value
}
