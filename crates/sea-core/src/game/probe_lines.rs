//! The text of the log-only probes. The state probe: the settings and kit keys of the match record
//! (offsets: SETTINGS.md and KITS.md), written by `poll`. The uniform and demo probe: the calls
//! `badge_probe` sees (BADGES.md).
#![forbid(unsafe_code)]

use super::record;
use std::{collections::HashSet, fmt::Write};

/// Bytes of the match record M that the settings and kit keys live in: up to the home team.
pub const RECORD: usize = record::TEAMS[0];

fn read(m: &[u8; RECORD], offset: usize, width: usize) -> u32 {
    let mut bytes = [0; 4];
    bytes[..width].copy_from_slice(&m[offset..offset + width]);
    u32::from_le_bytes(bytes)
}

/// A field and the values SETTINGS.md gives it.
#[derive(Clone, Copy)]
struct Field {
    offset: usize,
    width: usize,
    min: u32,
    max: u32,
}

const fn f(offset: usize, width: usize, min: u32, max: u32) -> Field {
    Field {
        offset,
        width,
        min,
        max,
    }
}

const ANY: u32 = u32::MAX;

#[rustfmt::skip]
const HEADER: [Field; 21] = [
    f(0x08, 2, 0, ANY), f(0x0a, 2, 0, ANY), f(0x0c, 4, 0, 3), f(0x10, 4, 0, ANY), f(0x18, 4, 0, 6),
    f(0x1c, 1, 1, 30), f(0x1d, 1, 0, 1), f(0x2c, 1, 0, 1), f(0x2f, 1, 0, 1), f(0x31, 1, 0, 6),
    f(0x32, 1, 0, 1), f(0x33, 1, 0, ANY), f(0x34, 2, 0, ANY), f(0x38, 4, 0, ANY), f(0x3c, 4, 0, 3),
    f(0x40, 4, 0, 2), f(0x44, 4, 0, ANY), f(0x48, 4, 0, 3), f(0x4c, 4, 0, 3), f(0x130, 4, 0, 4),
    f(0x134, 4, 0, 4),
];
/// The mirrored copy S = M+70, offsets relative to S.
#[rustfmt::skip]
const COPY: [Field; 6] = [
    f(0x00, 4, 0, ANY), f(0x04, 4, 0, ANY), f(0x08, 4, 0, 3), f(0x0c, 4, 0, ANY), f(0x74, 4, 0, 3),
    f(0x78, 4, 0, 3),
];

/// Appends `offset=value` for each field, `offset` relative to `start`.
fn fields(out: &mut String, m: &[u8; RECORD], start: usize, fields: &[Field]) {
    for (i, field) in fields.iter().enumerate() {
        let Field {
            offset,
            width,
            min,
            max,
        } = *field;
        let value = read(m, start + offset, width);
        let space = if i == 0 { "" } else { " " };
        let bad = if (min..=max).contains(&value) {
            ""
        } else {
            "!"
        };
        let _ = write!(out, "{space}{offset:x}={value}{bad}");
    }
}

/// `!` marks a value outside the range in SETTINGS.md.
pub fn settings(m: &[u8; RECORD]) -> String {
    let mut out = String::from("M[");
    fields(&mut out, m, 0, &HEADER);
    out += "] S[";
    fields(&mut out, m, record::SETTINGS_COPY, &COPY);
    out + "]"
}

/// The four selected uniform keys. `!` marks an ordinal or role outside KITS.md.
pub fn kits(m: &[u8; RECORD]) -> String {
    let mut out = String::new();
    let names = ["home", "away", "home_gk", "away_gk"];
    for (name, offset) in names.into_iter().zip(record::KIT_KEYS) {
        let key = read(m, offset, 4);
        let (team, ordinal) = (key >> 14, key & 0x7f);
        let (role, variant) = ((key >> 7) & 3, (key >> 9) & 0x1f);
        let bad_ordinal = if ordinal > 8 { "!" } else { "" };
        let bad_role = if role > 1 { "!" } else { "" };
        let space = if out.is_empty() { "" } else { " " };
        let _ = write!(
            out,
            "{space}{name}=[raw={key:#010x} team={team} ordinal={ordinal}{bad_ordinal} role={role}{bad_role} variant={variant}]"
        );
    }
    out
}

/// Lets each distinct line through once, up to a number of lines.
pub struct Once {
    seen: HashSet<String>,
    limit: usize,
}

impl Once {
    pub fn new(limit: usize) -> Self {
        Once {
            seen: HashSet::new(),
            limit,
        }
    }

    pub fn first(&mut self, line: &str) -> bool {
        if self.seen.len() >= self.limit || self.seen.contains(line) {
            return false;
        }
        self.seen.insert(line.to_owned())
    }
}

/// A badge id as the lines show it.
pub fn id(id: Option<u16>) -> String {
    number(id.map(u32::from))
}

fn number(value: Option<u32>) -> String {
    value.map_or_else(|| "?".into(), |v| v.to_string())
}

/// The arguments of `badge_ids` as the game passes them (only the low bits of each count), and the
/// two ids it wrote.
pub fn badge_ids(args: [usize; 7], ids: [Option<u16>; 2]) -> String {
    let [key, tournament, side, enable, sleeves, external, player_kit] = args;
    let [a, b] = ids.map(id);
    format!(
        "team_key={:#010x} tournament={} side={} enable={} sleeves={} external={} player_kit={} a={a} b={b}",
        key as u32,
        tournament as u32,
        side as u32,
        enable as u8,
        sleeves as u8,
        external as u8,
        player_kit as u8,
    )
}

pub fn armband_name(tournament: usize, style: usize, half: usize) -> String {
    format!(
        "tournament={} style={} half={}",
        tournament as u32, style as u32, half as u8
    )
}

/// The fields of the cutscene info that `demo_init` works from; `None` is unreadable.
#[derive(Clone, Copy, Default)]
pub struct Demo {
    pub tournament: Option<u32>,
    pub kind: Option<u32>,
    pub category: Option<u32>,
    pub round: Option<u32>,
    pub filled_by: Option<u32>,
}

pub fn demo_init(before: Option<u32>, after: Option<u32>, info: Demo) -> String {
    let scene = |id: Option<u32>| id.map_or_else(|| "?".into(), |id| format!("{id:#x}"));
    format!(
        "scene_before={} scene_after={} info[516e={} 5170={} 5174={} 5179={} 5228={}]",
        scene(before),
        scene(after),
        number(info.tournament),
        number(info.kind),
        number(info.category),
        number(info.round),
        number(info.filled_by),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(values: &[(usize, u32)]) -> [u8; RECORD] {
        let mut m = [0; RECORD];
        for &(offset, value) in values {
            m[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        m
    }

    #[test]
    fn settings_line() {
        let mut m = record(&[(0x38, 1), (0x3c, 9), (0x70, 54), (0xe8, 2), (0x134, 4)]);
        m[0x1c] = 7;
        m[0x0a] = 17;
        assert_eq!(
            settings(&m),
            "M[8=0 a=17 c=0 10=0 18=0 1c=7 1d=0 2c=0 2f=0 31=0 32=0 33=0 34=0 38=1 3c=9! 40=0 \
             44=0 48=0 4c=0 130=0 134=4] S[0=54 4=0 8=0 c=0 74=0 78=2]"
        );
        assert!(settings(&record(&[])).contains(" 1c=0! "));
    }

    #[test]
    fn once_each_up_to_the_limit() {
        let mut once = Once::new(2);
        assert!(once.first("a"));
        assert!(!once.first("a"));
        assert!(once.first("b"));
        assert!(!once.first("c"));
        assert!(!once.first("a"));
    }

    #[test]
    fn uniform_and_demo_lines() {
        // The upper bits of a slot are not part of the argument.
        let junk = 0xdead << 32;
        let args = [101 << 14, 16, 1, 1, 3, 0, 1].map(|v| v | junk);
        assert_eq!(
            badge_ids(args, [Some(100), None]),
            "team_key=0x00194000 tournament=16 side=1 enable=1 sleeves=3 external=0 player_kit=1 a=100 b=?"
        );
        assert_eq!(
            armband_name(junk | 33, 2, junk | 1),
            "tournament=33 style=2 half=1"
        );
        let info = Demo {
            tournament: Some(16),
            kind: Some(34),
            category: Some(32),
            round: Some(11),
            filled_by: None,
        };
        assert_eq!(
            demo_init(Some(0x70001), Some(0x70014), info),
            "scene_before=0x70001 scene_after=0x70014 info[516e=16 5170=34 5174=32 5179=11 5228=?]"
        );
    }

    #[test]
    fn kit_keys() {
        // Team 101 second shirt, team 107 GK variant 3, reset GK key, bad ordinal and role.
        let m = record(&[
            (0x120, 101 << 14 | 1),
            (0x124, 107 << 14 | 3 << 9 | 1 << 7),
            (0x128, 0xffff_c080),
            (0x12c, 2 << 7 | 9),
        ]);
        assert_eq!(
            kits(&m),
            "home=[raw=0x00194001 team=101 ordinal=1 role=0 variant=0] \
             away=[raw=0x001ac680 team=107 ordinal=0 role=1 variant=3] \
             home_gk=[raw=0xffffc080 team=262143 ordinal=0 role=1 variant=0] \
             away_gk=[raw=0x00000109 team=0 ordinal=9! role=2! variant=0]"
        );
    }
}
