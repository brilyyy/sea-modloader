//! What `ctx.game.uniform` changes in the calls of `badge_ids` and `armband_name` (BADGES.md).
#![forbid(unsafe_code)]

use sea_script::Uniform;

/// The one tournament, in the uniform code's numbering, that has the UEFA armband.
const UEFA: u32 = 0x21;

/// The ids to write over the two results of `badge_ids`, left then right; `None` keeps the
/// game's. Referees (no player kit, or an external uniform) stay without.
pub fn sleeves(set: Uniform, external: u8, player_kit: u8) -> [Option<u16>; 2] {
    if external != 0 || player_kit == 0 {
        return [None; 2];
    }
    [set.left, set.right].map(|id| id.map(u16::from))
}

/// The tournament argument to pass to `armband_name`.
pub fn armband(set: Uniform, tournament: usize) -> usize {
    match set.uefa_armband {
        Some(true) => UEFA as usize,
        // Only the low half of the slot is the argument.
        Some(false) if tournament as u32 == UEFA => 0,
        _ => tournament,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_hooks_change() {
        let none = Uniform::default();
        let both = Uniform {
            left: Some(98),
            right: Some(0),
            uefa_armband: None,
        };
        assert_eq!(sleeves(both, 0, 1), [Some(98), Some(0)]);
        assert_eq!(sleeves(both, 1, 1), [None; 2]);
        assert_eq!(sleeves(both, 0, 0), [None; 2]);
        assert_eq!(sleeves(none, 0, 1), [None; 2]);
        let right = Uniform {
            right: Some(99),
            ..none
        };
        assert_eq!(sleeves(right, 0, 1), [None, Some(99)]);

        let armband_of = |uefa_armband, tournament| {
            let set = Uniform {
                uefa_armband,
                ..none
            };
            armband(set, tournament)
        };
        let junk = 0xdead << 32;
        assert_eq!(armband_of(Some(true), 10), 0x21);
        assert_eq!(armband_of(Some(false), junk | 0x21), 0);
        assert_eq!(armband_of(Some(false), 10), 10);
        assert_eq!(armband_of(None, junk | 0x21), junk | 0x21);
    }
}
