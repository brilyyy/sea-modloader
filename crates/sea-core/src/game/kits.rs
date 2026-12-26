//! The kit keys of `ctx.game.rule`: what is kept from the commit and which key may be written
//! (KITS-CHANGE.md). Plain data.
#![forbid(unsafe_code)]

use super::record::NO_TEAM;
use sea_script::{Decided, GAME_KEYS, SETTINGS};

/// The team record T+5d8: ten entries of eight bytes, one per kit the team has.
pub const TABLE: usize = 80;
/// Where [`pack`] puts the away team id and the first kit number.
const AWAY_SHIFT: u32 = 18;
const NUMBERS_SHIFT: usize = 36;

/// The kit rules of one match in one word: the two team ids (18 bits each), then four bits per
/// slot with the kit number, 0 for no rule. 0 without any kit rule.
pub fn pack(home: u32, away: u32, decided: &Decided) -> u64 {
    let mut numbers = 0;
    for (slot, setting) in decided[SETTINGS..].iter().enumerate() {
        if let Some((number, _)) = setting {
            numbers |= u64::from(*number) << (4 * slot);
        }
    }
    if numbers == 0 {
        return 0;
    }
    u64::from(home) | u64::from(away) << AWAY_SHIFT | numbers << NUMBERS_SHIFT
}

/// `name number (mod)` of each kit rule, for the log.
pub fn describe(decided: &Decided) -> Vec<String> {
    GAME_KEYS
        .iter()
        .zip(decided)
        .skip(SETTINGS)
        .filter_map(|(key, setting)| {
            let (number, id) = setting.as_ref()?;
            Some(format!("{key} {number} ({id})"))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// No rule, another match, or the key already has the number.
    Keep,
    Write(u32),
    /// The team of the key is not the side's, or it lacks that kit.
    Refused(&'static str),
}

/// `teams` are the team words of M, `keys` its four uniform keys, `tables` T+5d8 of each side.
pub fn plan(rules: u64, teams: [u32; 2], keys: [u32; 4], tables: &[[u8; TABLE]; 2]) -> [Slot; 4] {
    let ids = teams.map(|word| word >> 14);
    let ruled = [rules, rules >> AWAY_SHIFT].map(|bits| bits as u32 & NO_TEAM);
    let same_match = ids == ruled;
    std::array::from_fn(|slot| {
        let number = (rules >> (NUMBERS_SHIFT + 4 * slot)) as u32 & 0xf;
        if !same_match || !(1..=9).contains(&number) {
            return Slot::Keep;
        }
        let (side, keeper) = (slot % 2, slot / 2);
        let key = keys[slot];
        let ordinal = number - 1;
        if key >> 14 != ids[side] || ids[side] == NO_TEAM {
            return Slot::Refused("the chosen kit is not the team's");
        }
        if key & 0x7f == ordinal {
            return Slot::Keep;
        }
        let variant = (key >> 9) & 0x1f;
        let has = tables[side].as_chunks::<8>().0.iter().any(|entry| {
            u32::from(entry[0] >> 4) == ordinal
                && u32::from(entry[0] & 0xf) == variant
                && usize::from(entry[1] & 1) == keeper
        });
        if has {
            Slot::Write(key & !0x7f | ordinal)
        } else {
            Slot::Refused("the team has no such kit")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn decided(values: &[(&str, u32)]) -> Decided {
        let id: Arc<str> = "a".into();
        let mut decided = Decided::default();
        for &(key, value) in values {
            let at = GAME_KEYS.iter().position(|&k| k == key).unwrap();
            decided[at] = Some((value, id.clone()));
        }
        decided
    }

    /// Kits 1 and 2 outfield, kit 1 and 2 goalkeeper, variant 0.
    fn table() -> [u8; TABLE] {
        let mut t = [0; TABLE];
        for (entry, (ordinal, keeper)) in
            t.as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip([(0, 0), (1, 0), (0, 1), (1, 1)])
        {
            entry[0] = ordinal << 4;
            entry[1] = keeper;
        }
        t
    }

    const TEAMS: [u32; 2] = [101 << 14 | 0x3ffd, 107 << 14 | 0x3ffd];
    const KEYS: [u32; 4] = [101 << 14, 107 << 14, 101 << 14 | 0x80, 107 << 14 | 0x80];

    #[test]
    fn only_the_ordinal() {
        let values = [("home_kit", 2), ("away_gk_kit", 2), ("minutes", 30)];
        let rules = pack(101, 107, &decided(&values));
        let tables = [table(); 2];
        let want = [
            Slot::Write(101 << 14 | 1),
            Slot::Keep,
            Slot::Keep,
            Slot::Write(107 << 14 | 0x80 | 1),
        ];
        assert_eq!(plan(rules, TEAMS, KEYS, &tables), want);
        // Written once: the same frame again changes nothing.
        let after = [101 << 14 | 1, KEYS[1], KEYS[2], 107 << 14 | 0x81];
        assert_eq!(plan(rules, TEAMS, after, &tables), [Slot::Keep; 4]);
        // Another match than the committed one.
        assert_eq!(
            plan(rules, [TEAMS[1], TEAMS[0]], KEYS, &tables),
            [Slot::Keep; 4]
        );
        assert_eq!(pack(101, 107, &decided(&[("minutes", 30)])), 0);
        assert_eq!(plan(0, TEAMS, KEYS, &tables), [Slot::Keep; 4]);
        assert_eq!(
            describe(&decided(&values)),
            ["home_kit 2 (a)", "away_gk_kit 2 (a)"]
        );
    }

    #[test]
    fn refused() {
        let tables = [table(); 2];
        let first = |number, key: u32| {
            let rules = pack(101, 107, &decided(&[("home_kit", number)]));
            plan(rules, TEAMS, [key, KEYS[1], KEYS[2], KEYS[3]], &tables)[0]
        };
        let lacks = Slot::Refused("the team has no such kit");
        let other = Slot::Refused("the chosen kit is not the team's");
        assert_eq!(first(3, KEYS[0]), lacks);
        // The team has kit 2, but not in this variant.
        assert_eq!(first(2, KEYS[0] | 1 << 9), lacks);
        assert_eq!(first(2, KEYS[1]), other);
        // The reset key.
        assert_eq!(first(2, 0xffff_c000), other);
    }
}
