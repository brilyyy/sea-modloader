//! `ctx.game.video`: what happens in `movie_decide` and the movie factory (MOVIEINTRO.md). Plain
//! logic over [`Game`], so that it is tested without the game; `video_hook` is the Windows side.
//!
//! `movie_decide` answers "offmovie" (show the video whose number is set) or "proceed". For a rule
//! of a mod Sea answers "offmovie" and, only while the factory makes the movie, sets the number to
//! the unused path table entry 2d, whose path it points at the rule's video.
#![forbid(unsafe_code)]

use super::record;
use sea_script::Fixture;
use std::{collections::HashMap, ffi::CStr, sync::Arc};

/// The global with the object whose `+48` is the database, and the fixtures in that.
pub const ROOT: usize = 0x0370_5e10;
const DATABASE: usize = 0x48;
const SCHEDULE: usize = 0x0160_38a8;
/// The global with the object that holds the video's number, and the number in it.
pub const MOVIE_OBJECT: usize = 0x036f_9dc0;
pub const NUMBER: usize = 0x1d5c0;
/// Entry 2d of the path table (24 bytes each): no code of the game chooses it.
const ENTRY_NUMBER: u32 = 0x2d;
pub const ENTRY: usize = 0x034a_ac30 + 0x18 * ENTRY_NUMBER as usize;
/// Its bytes after the path: may be skipped, no semaphores, padding, 1500 ms, no loop.
pub const ENTRY_FLAGS: [u8; 9] = [1, 0, 0, 0, 0xdc, 0x05, 0, 0, 0];
pub const ENTRY_PATH: &CStr = c"cpk_dat/common/menu/movie/emp.usm";
/// The kind of the flow check, in its object.
const KIND: usize = 0x88;
/// Modes whose video step is the one before the main menu (kind 1): Master League, Become a Legend.
const PRE_MAIN: [u32; 2] = [9, 10];
/// The reset values of the schedule fields.
const NO_LEG: u32 = 3;
const NO_STAGE: u32 = 0x37;
const NO_FIXTURE: u32 = 0xffff;

/// What the logic needs from the running game.
pub trait Game {
    /// Fills `out` from `address`, `false` if that memory cannot be read.
    fn read(&self, address: usize, out: &mut [u8]) -> bool;
    /// Writes plain data; `false`, with nothing written, if the memory is not writable.
    fn write(&mut self, address: usize, data: &[u8]) -> bool;
    /// The mapped game mode.
    fn mode(&self) -> Option<u32>;
    /// The game's `own_match`: the user plays a match now.
    fn own_match(&mut self) -> bool;
    /// The game's `current_fixture`: the match id, or `ffff`.
    fn current_fixture(&mut self, schedule: usize) -> u32;
    /// The mod and video path for the match.
    fn video(&self, m: &Fixture) -> Option<(Arc<str>, Arc<str>)>;
}

/// A video that `movie_decide` asked for and the factory has yet to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub id: Arc<str>,
    pub path: Arc<str>,
    pub fixture: Fixture,
}

/// One leaked C string per different path: the game keeps the pointer for a while, and there are
/// only as many as mods name.
#[derive(Default)]
pub struct Strings(HashMap<Arc<str>, &'static CStr>);

impl Strings {
    fn keep(&mut self, path: &Arc<str>) -> Option<usize> {
        if let Some(string) = self.0.get(path) {
            return Some(string.as_ptr() as usize);
        }
        let string = std::ffi::CString::new(format!("cpk_dat/{path}")).ok()?;
        let string: &'static CStr = Box::leak(string.into_boxed_c_str());
        self.0.insert(path.clone(), string);
        Some(string.as_ptr() as usize)
    }

    fn has(&self, address: usize) -> bool {
        self.0.values().any(|s| s.as_ptr() as usize == address)
    }
}

fn bytes<const N: usize>(game: &impl Game, address: usize, what: &str) -> Result<[u8; N], String> {
    let mut out = [0; N];
    if game.read(address, &mut out) {
        Ok(out)
    } else {
        Err(format!("{what} cannot be read"))
    }
}

fn pointer(game: &impl Game, address: usize, what: &str) -> Result<usize, String> {
    match usize::from_le_bytes(bytes(game, address, what)?) {
        0 => Err(format!("{what} is null")),
        pointer => Ok(pointer),
    }
}

/// The address of the number, once it and entry 2d are as expected.
fn target(game: &impl Game, strings: &Strings, base: usize) -> Result<usize, String> {
    let number = pointer(game, base + MOVIE_OBJECT, "the movie object")? + NUMBER;
    bytes::<4>(game, number, "the video number")?;
    let flags: [u8; 9] = bytes(game, base + ENTRY + 8, "path table entry 2d")?;
    if flags[..2] != ENTRY_FLAGS[..2] || flags[4..] != ENTRY_FLAGS[4..] {
        return Err(format!(
            "path table entry 2d has unexpected flags {flags:?}"
        ));
    }
    let path = pointer(game, base + ENTRY, "the path of entry 2d")?;
    let original = ENTRY_PATH.to_bytes_with_nul();
    let mut found = vec![0; original.len()];
    if !(strings.has(path) || game.read(path, &mut found) && found == original) {
        return Err("path table entry 2d has an unexpected path".into());
    }
    Ok(number)
}

/// After the game's `movie_decide` for the flow check `this` has written `out`: the video of a
/// rule, with `out` then saying "offmovie". `None` leaves the game's answer. An error changed
/// nothing.
pub fn decide(
    game: &mut impl Game,
    strings: &Strings,
    base: usize,
    this: usize,
    out: usize,
) -> Result<Option<Pending>, String> {
    // An MSVC std::string: 16 bytes of text, length, capacity.
    let text: [u8; 32] = bytes(game, out, "the answer")?;
    let word = |at: usize| u64::from_le_bytes(text[at..at + 8].try_into().unwrap());
    let (length, capacity) = (word(16), word(24));
    if capacity != 15 {
        return Err(format!("the answer has capacity {capacity}, not 15"));
    }
    // "skip" and anything new stay.
    if !matches!(
        (length, &text[..9]),
        (7, [b'p', b'r', b'o', b'c', b'e', b'e', b'd', 0, _])
            | (8, [b'o', b'f', b'f', b'm', b'o', b'v', b'i', b'e', 0])
    ) {
        return Ok(None);
    }
    let [kind] = bytes(game, this + KIND, "the kind of the check")?;
    if kind > 1 {
        return Err(format!("the check has unknown kind {kind}"));
    }
    let mode = game.mode().ok_or("the game mode cannot be read")?;
    // Each mode has one video step; the other one only passes.
    if (kind == 1) != PRE_MAIN.contains(&mode) || !game.own_match() {
        return Ok(None);
    }
    let root = pointer(game, base + ROOT, "the game's root object")?;
    let database = pointer(game, root + DATABASE, "the database")?;
    let id = game.current_fixture(database + SCHEDULE);
    if id == NO_FIXTURE {
        return Ok(None);
    }
    // The match record, filled at the start of the day (`record::current`).
    let m = pointer(game, root + 0x50, "the match manager")? + 0x35960;
    let half = |game: &_, at| bytes(game, m + at, "the match record").map(u16::from_le_bytes);
    let word = |game: &_, at| bytes(game, m + at, "the match record").map(u32::from_le_bytes);
    // A record of another match: nothing is known about this one.
    if u32::from(half(game, record::MATCH_ID)?) != id {
        return Ok(None);
    }
    let [home, away] = record::TEAMS;
    let fixture = Fixture {
        tournament: Some(u32::from(half(game, record::TOURNAMENT)?)).filter(|&t| t != 0xffff),
        stage: Some(word(game, record::STAGE)?).filter(|&s| s != NO_STAGE),
        leg: Some(word(game, record::LEG)?).filter(|&l| l != NO_LEG),
        home: record::team_id(word(game, home)?),
        away: record::team_id(word(game, away)?),
    };
    let Some((id, path)) = game.video(&fixture) else {
        return Ok(None);
    };
    // Before "offmovie": afterwards the game shows a video whatever the factory finds.
    target(game, strings, base)?;
    let mut answer = text;
    answer[..9].copy_from_slice(b"offmovie\0");
    answer[16..24].copy_from_slice(&8u64.to_le_bytes());
    if !game.write(out, &answer[..24]) {
        return Err("the answer cannot be written".into());
    }
    Ok(Some(Pending { id, path, fixture }))
}

/// The number to put back once the factory has made the movie.
#[derive(Debug, PartialEq, Eq)]
pub struct Restore {
    at: usize,
    number: [u8; 4],
}

/// Before the factory: points entry 2d at the video and chooses it.
pub fn choose(
    game: &mut impl Game,
    strings: &mut Strings,
    base: usize,
    pending: &Pending,
) -> Result<Restore, String> {
    let at = target(game, strings, base)?;
    let number = bytes(game, at, "the video number")?;
    let path = strings.keep(&pending.path).ok_or("the path has a NUL")?;
    if !game.write(base + ENTRY, &path.to_le_bytes()) {
        return Err("path table entry 2d cannot be written".into());
    }
    if !game.write(at, &ENTRY_NUMBER.to_le_bytes()) {
        return Err("the video number cannot be written".into());
    }
    Ok(Restore { at, number })
}

/// After the factory: the later videos of the game use the number that was there.
pub fn restore(game: &mut impl Game, restore: Restore) -> bool {
    game.write(restore.at, &restore.number)
}

impl Pending {
    pub fn line(&self) -> String {
        let number = |n: Option<u32>| n.map_or_else(|| "-".into(), |n| n.to_string());
        let Fixture {
            tournament,
            stage,
            leg,
            ..
        } = self.fixture;
        format!(
            "video: {} shows {} (tournament {}, stage {}, leg {})",
            self.id,
            self.path,
            number(tournament),
            number(stage),
            number(leg)
        )
    }
}

#[cfg(test)]
mod tests;
