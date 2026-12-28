//! The game's match record M: where it is, and the offsets in it that Sea reads and writes.
#![forbid(unsafe_code)]

#[cfg(windows)]
use crate::patch::memory;

pub const MATCH_ID: usize = 0x08;
pub const TOURNAMENT: usize = 0x0a;
pub const LEG: usize = 0x0c;
pub const STAGE: usize = 0x10;
/// Its reset value: no competition match.
pub const NO_STAGE: u32 = 0x37;
/// What the menu chose as stadium: an id, or a token such as random.
pub const STADIUM_CHOICE: usize = 0x34;
/// S, the copy of the settings that the match reads. It starts with the stadium id.
pub const SETTINGS_COPY: usize = 0x70;
/// Time, weather and season as the match reads them, in S.
#[cfg_attr(not(windows), expect(dead_code))]
pub const MATCH_CONDITIONS: [usize; 3] = [0x74, 0x78, 0x7c];
/// Grass length and pitch condition in S.
#[cfg_attr(not(windows), expect(dead_code))]
pub const PITCH_STATE: [usize; 2] = [0xe4, 0xe8];
/// The rain or snow variant, which S lacks: weather 1 with variant 0 is cloudy.
pub const WEATHER_VARIANT: usize = 0x40;
/// The uniform keys: home, away, then the two goalkeepers.
pub const KIT_KEYS: [usize; 4] = [0x120, 0x124, 0x128, 0x12c];
/// The team words of home and away.
pub const TEAMS: [usize; 2] = [0x138, 0x7c8];
/// Each side's list of the kits its team has.
#[cfg_attr(not(windows), expect(dead_code))]
pub const KIT_TABLES: [usize; 2] = [0x710, 0xda0];

/// The id in a team word of an unset team.
pub const NO_TEAM: u32 = 0x3ffff;

/// The id in the upper bits of a team word, `None` if unset.
pub fn team_id(word: u32) -> Option<u32> {
    Some(word >> 14).filter(|&id| id != NO_TEAM)
}

/// The address of M, while the game has one.
#[cfg(windows)]
pub fn current(base: usize) -> Option<usize> {
    let root = memory::word(base.checked_add(0x03705e10)?).ok()?;
    if root == 0 {
        return None;
    }
    let manager = memory::word(root.checked_add(0x50)?).ok()?;
    if manager == 0 {
        return None;
    }
    manager.checked_add(0x35960)
}

/// `N` bytes at `base + offset`, if they can be read.
#[cfg(windows)]
pub fn read<const N: usize>(base: usize, offset: usize) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    memory::read(base.checked_add(offset)?, &mut bytes).ok()?;
    Some(bytes)
}
