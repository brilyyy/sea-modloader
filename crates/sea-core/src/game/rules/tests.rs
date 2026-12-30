use super::*;
use std::sync::Arc;

fn put(m: &mut [u8; IMAGE], Target { offset, width }: Target, value: u32) {
    m[offset..offset + width].copy_from_slice(&value.to_le_bytes()[..width]);
}

/// An exhibition at Kick Off: tournament 17, stadium 54, summer day.
fn record() -> [u8; IMAGE] {
    let mut m = [0; IMAGE];
    for (offset, width, value) in [
        (0x0a, 2, 17),
        (0x18, 4, 2),
        (0x1c, 1, 10),
        (0x34, 2, 0xfffd),
        (0x40, 4, 2),
        (0x70, 4, 54),
        (0x138, 4, 101 << 14 | 0x3ffd),
        (0x7c8, 4, 107 << 14 | 0x3ffd),
    ] {
        put(&mut m, at(offset, width), value);
    }
    m
}

fn decided(values: &[(&str, u32)]) -> Decided {
    let id: Arc<str> = "a".into();
    let mut decided = Decided::default();
    for &(key, value) in values {
        let at = GAME_KEYS.iter().position(|&k| k == key).unwrap();
        decided[at] = Some((value, id.clone()));
    }
    decided
}

fn apply(m: &mut [u8; IMAGE], plan: &Plan) {
    for w in &plan.writes {
        m[w.offset..w.offset + w.width].copy_from_slice(&w.bytes[..w.width]);
    }
}

#[test]
fn committed_match() {
    let mut m = record();
    let c = committed(&m).unwrap();
    assert_eq!(
        (c.home, c.away, c.tournament, c.stadium, c.season),
        (101, 107, Some(17), 54, 0)
    );
    // The record has the home ground token; random and a fixed id.
    assert_eq!(c.choice, 0);
    for (value, want) in [(0xfffe, 1), (47, 2), (0xffff, 3)] {
        put(&mut m, CHOICE, value);
        assert_eq!(committed(&m).unwrap().choice, want);
    }
    put(&mut m, CHOICE, 0xfffd);
    put(&mut m, at(0x0a, 2), 0xffff);
    assert_eq!(committed(&m).unwrap().tournament, None);
    put(&mut m, at(0x7c8, 4), u32::MAX);
    assert!(committed(&m).is_none());
}

#[test]
fn two_commits() {
    let mut m = record();
    // As logged in the game: the choice is right, S still has the reset stadium.
    put(&mut m, CHOICE, 47);
    put(&mut m, at(0x70, 4), 29);
    let first = committed(&m).unwrap();
    assert_eq!(first.stadium, 47);
    let rule = decided(&[("stadium", 4)]);
    let written = plan(&m, &rule).unwrap();
    apply(&mut m, &written);
    let replaced = Replaced::new(&first, &rule).unwrap();
    // The second commit, whether or not the game copies its own stadium over S again.
    for s in [4, 47] {
        put(&mut m, at(0x70, 4), s);
        let mut second = committed(&m).unwrap();
        replaced.restore(&mut second);
        assert_eq!(second.stadium, 47);
    }
    // Other teams, or another choice in the menu.
    let mut other = Committed {
        home: 5,
        stadium: 4,
        ..first
    };
    replaced.restore(&mut other);
    assert_eq!(other.stadium, 4);
    let mut other = Committed {
        stadium: 9,
        ..first
    };
    replaced.restore(&mut other);
    assert_eq!(other.stadium, 9);
    assert!(Replaced::new(&first, &decided(&[("grass", 1)])).is_none());
}

#[test]
fn both_copies() {
    let mut m = record();
    let values = [
        ("stadium", 4),
        ("time", 1),
        ("weather", 2),
        ("season", 1),
        ("grass", 2),
        ("pitch", 1),
        ("minutes", 30),
        ("level", 6),
        ("injuries", 1),
        ("extra_time", 1),
        ("penalties", 1),
        ("substitutions", 6),
        ("home_condition", 4),
        ("away_condition", 3),
    ];
    let p = plan(&m, &decided(&values)).unwrap();
    apply(&mut m, &p);
    let mut want = record();
    #[rustfmt::skip]
    let changed = [
        (0x70, 4, 4), (0x34, 2, 4), (0x38, 4, 1), (0x74, 4, 1), (0x3c, 4, 2), (0x78, 4, 2),
        (0x44, 4, 1), (0x7c, 4, 1), (0x48, 4, 2), (0xe4, 4, 2), (0x4c, 4, 1), (0xe8, 4, 1),
        (0x1c, 1, 30), (0x18, 4, 6), (0x1d, 1, 1), (0x2c, 1, 1), (0x2f, 1, 1), (0x31, 1, 6),
        (0x130, 4, 4), (0x134, 4, 3),
    ];
    for (offset, width, value) in changed {
        put(&mut want, at(offset, width), value);
    }
    assert_eq!(m, want);
    assert_eq!(p.changes.len(), values.len());
    assert_eq!(p.changes[0], "stadium 54->4 (a)");
    // A second commit of the same values changes nothing.
    let again = plan(&m, &decided(&values)).unwrap();
    assert!(again.writes.is_empty() && again.changes.is_empty());
    assert!(plan(&m, &Decided::default()).unwrap().writes.is_empty());
}

#[test]
fn every_weather_over_every_weather() {
    // fine, rain, snow, cloudy, rain_later, snow_later as (weather, variant), in the order of the script's names.
    let pairs = [(0, 0), (1, 2), (2, 2), (1, 0), (1, 1), (2, 1)];
    for from in pairs {
        for (name, to) in (0..).zip(pairs) {
            let mut m = record();
            for (offset, value) in [(0x3c, from.0), (0x78, from.0), (0x40, from.1)] {
                put(&mut m, at(offset, 4), value);
            }
            let p = plan(&m, &decided(&[("weather", name), ("season", 1)])).unwrap();
            apply(&mut m, &p);
            let got = [at(0x3c, 4), at(0x78, 4), VARIANT].map(|t| get(&m, t));
            assert_eq!(got, [to.0, to.0, to.1], "{from:?} to {name}");
        }
    }
    // Only the variant differs, and both do.
    let mut m = record();
    put(&mut m, at(0x3c, 4), 1);
    put(&mut m, at(0x78, 4), 1);
    let p = plan(&m, &decided(&[("weather", 3)])).unwrap();
    assert_eq!(p.changes, ["weather variant 2->0 (a)"]);
    let p = plan(&m, &decided(&[("weather", 0)])).unwrap();
    assert_eq!(p.changes, ["weather 1->0 and weather variant 2->0 (a)"]);
}

#[test]
fn unexpected_variant() {
    let mut m = record();
    put(&mut m, VARIANT, 3);
    assert_eq!(
        plan(&m, &decided(&[("time", 1), ("weather", 1)]))
            .err()
            .unwrap(),
        "weather has an unexpected value 3 at M+40"
    );
}

#[test]
fn season_before_the_rule() {
    let m = record();
    let first = committed(&m).unwrap();
    let rule = decided(&[("season", 1)]);
    let replaced = Replaced::new(&first, &rule).unwrap();
    let mut second = Committed { season: 1, ..first };
    replaced.restore(&mut second);
    assert_eq!((second.season, second.stadium), (0, 54));
}

#[test]
fn the_time_before_the_rule() {
    let mut m = record();
    let first = committed(&m).unwrap();
    assert_eq!(first.time, 0);
    let rule = decided(&[("time", 1)]);
    let written = plan(&m, &rule).unwrap();
    apply(&mut m, &written);
    let mut second = committed(&m).unwrap();
    assert_eq!(second.time, 1);
    Replaced::new(&first, &rule).unwrap().restore(&mut second);
    assert_eq!(second.time, 0);
}

#[test]
fn no_snow_in_summer() {
    // Two rules: the season of one, the snow of another.
    let m = record();
    let p = plan(&m, &decided(&[("weather", 2), ("season", 0)])).unwrap();
    assert!(p.writes.is_empty());
    assert_eq!(p.changes, ["weather of a ignored: snow needs winter"]);
    // Summer over the game's own snow.
    let mut m = record();
    put(&mut m, at(0x78, 4), 2);
    put(&mut m, at(0x7c, 4), 1);
    let p = plan(&m, &decided(&[("season", 0)])).unwrap();
    assert!(p.writes.is_empty());
}

#[test]
fn all_or_nothing() {
    let mut m = record();
    put(&mut m, at(0xe8, 4), 9);
    let wanted = decided(&[("stadium", 4), ("pitch", 1)]);
    assert_eq!(
        plan(&m, &wanted).err().unwrap(),
        "pitch has an unexpected value 9 at M+e8"
    );
    // No resolved stadium to replace.
    put(&mut m, at(0x70, 4), 0xffff);
    assert!(plan(&m, &decided(&[("stadium", 4)])).is_err());
    put(&mut m, at(0x70, 4), 54);
    // A field that no rule touches may hold anything.
    assert!(plan(&m, &decided(&[("stadium", 4)])).is_ok());
}

#[test]
fn pretended() {
    let exhibition = Committed {
        home: 101,
        away: 107,
        tournament: None,
        stadium: 54,
        season: 0,
        stage: None,
        choice: 2,
        time: 0,
    };
    let after = |mut m: Committed, set| {
        pretend(&mut m, set);
        (m.tournament, m.stage)
    };
    assert_eq!(after(exhibition, None), (None, None));
    assert_eq!(after(exhibition, Some((4, 53))), (Some(4), Some(53)));
    let league = Committed {
        tournament: Some(17),
        ..exhibition
    };
    assert_eq!(after(league, Some((4, 53))), (Some(4), Some(53)));
    let real = Committed {
        stage: Some(0),
        ..league
    };
    assert_eq!(after(real, Some((4, 53))), (Some(17), Some(0)));
}

#[test]
fn the_choice_before_the_rule() {
    for (token, choice) in [(0xfffd, 0), (0xfffe, 1)] {
        let mut m = record();
        put(&mut m, CHOICE, token);
        let first = committed(&m).unwrap();
        let rule = decided(&[("stadium", 4)]);
        let written = plan(&m, &rule).unwrap();
        apply(&mut m, &written);
        // The rule wrote a fixed stadium over the token.
        let mut second = committed(&m).unwrap();
        assert_eq!(second.choice, FIXED);
        Replaced::new(&first, &rule).unwrap().restore(&mut second);
        assert_eq!((second.choice, second.stadium), (choice, 54));
        // Another stadium picked in the menu stays fixed.
        put(&mut m, CHOICE, 9);
        let mut other = committed(&m).unwrap();
        Replaced::new(&first, &rule).unwrap().restore(&mut other);
        assert_eq!((other.choice, other.stadium), (FIXED, 9));
    }
}
