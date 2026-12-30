//! `ctx.game.rule`: what a script may ask for, and which rule wins.

use sea_script::{Committed, GAME_KEYS, Host, MatchInfo, Uniform};
use std::{
    fs,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

fn start(mods: &[(&str, &str)]) -> (tempfile::TempDir, Host, Receiver<String>) {
    let dir = tempfile::tempdir().unwrap();
    let mods: Vec<_> = mods
        .iter()
        .map(|(id, init)| {
            let folder = dir.path().join(id);
            fs::create_dir_all(&folder).unwrap();
            write(&folder, init);
            (id.to_string(), folder)
        })
        .collect();
    let (tx, rx) = mpsc::channel();
    let host = Host::start(mods, &[], &dir.path().join("data"), move |line| {
        let _ = tx.send(line.to_string());
    })
    .unwrap()
    .unwrap();
    (dir, host, rx)
}

fn write(folder: &std::path::Path, init: &str) {
    let source = format!("return {{init = function(ctx) {init} end}}");
    fs::write(folder.join("main.luau"), source).unwrap();
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(10)).unwrap()
}

const MATCH: Committed = Committed {
    home: 101,
    away: 107,
    tournament: Some(17),
    stadium: 54,
    season: 0,
    stage: None,
    choice: 2,
    time: 0,
};

fn decided(host: &Host, m: Committed) -> Vec<String> {
    host.game_rules(&m)
        .iter()
        .zip(GAME_KEYS)
        .filter_map(|(set, key)| {
            let (value, id) = set.as_ref()?;
            Some(format!("{key}={value} {id}"))
        })
        .collect()
}

#[test]
fn each_field_first_mod_then_last_call() {
    let (_dir, host, _rx) = start(&[
        (
            "a",
            "ctx.game.rule({tournament = 17}, {level = 1, minutes = 5})
             ctx.game.rule({}, {level = 3, grass = 2})",
        ),
        (
            "b",
            "ctx.game.rule({home = 101, away = 107}, {level = 6, stadium = 4, penalties = true})
             ctx.game.rule({stadium = 55}, {pitch = 1})",
        ),
    ]);
    assert_eq!(
        decided(&host, MATCH),
        [
            "stadium=4 b",
            "grass=2 a",
            "minutes=5 a",
            "level=3 a",
            "penalties=1 b"
        ]
    );
    let other = Committed {
        home: 107,
        away: 101,
        tournament: None,
        stadium: 55,
        season: 0,
        stage: None,
        choice: 2,
        time: 0,
    };
    assert_eq!(
        decided(&host, other),
        ["grass=2 a", "pitch=1 b", "level=3 a"]
    );
}

#[test]
fn season_condition_and_weather_names() {
    let (_dir, host, _rx) = start(&[(
        "a",
        "ctx.game.rule({season = 'summer'}, {weather = 'cloudy'})
         ctx.game.rule({season = 'winter'}, {weather = 'rain'})",
    )]);
    for (season, want) in [
        (0, &["weather=3 a"][..]),
        (1, &["weather=1 a"]),
        (2, &[]),
        (3, &[]),
    ] {
        assert_eq!(
            decided(&host, Committed { season, ..MATCH }),
            want,
            "{season}"
        );
    }
}

#[test]
fn values_replace_and_remove() {
    let (_dir, host, rx) = start(&[(
        "a",
        "ctx.game.rule({}, {time = 'night', weather = 'snow', injuries = false})
         ctx.game.rule({}, nil)
         ctx.game.rule({}, nil)
         ctx.game.rule({home = 101}, {grass = 1})
         ctx.game.rule({away = 107}, {pitch = 1})
         ctx.game.rule({home = 101}, {time = 'night', weather = 'snow', injuries = false})
         ctx.on('match_info', function()
             ctx.game.rule({away = 107}, nil)
             ctx.log('removed')
         end)",
    )]);
    assert_eq!(
        decided(&host, MATCH),
        [
            "time=1 a",
            "weather=2 a",
            // Snow brings winter.
            "season=1 a",
            "pitch=1 a",
            "injuries=0 a"
        ]
    );
    host.emit_match(MatchInfo::default());
    assert_eq!(next(&rx), "[a] removed");
    // Published when the callback returns.
    let end = Instant::now() + Duration::from_secs(10);
    while decided(&host, MATCH).len() != 4 {
        assert!(Instant::now() < end);
        thread::yield_now();
    }
}

#[test]
fn errors_name_the_key_and_change_nothing() {
    let cases = [
        ("{team = 1}, {}", "unknown key \"team\" in when"),
        ("{1}, {}", "unknown key"),
        ("{home = -1}, {}", "home must be"),
        ("{home = 1.5}, {}", "home must be"),
        (
            "{season = 'spring'}, {}",
            "season must be one of summer, winter",
        ),
        ("{season = 1}, {}", "season must be one of"),
        ("{tournament = '17'}, {}", "tournament must be"),
        ("{tournament = 65535}, {}", "tournament must be"),
        ("{}, {rain = 1}", "unknown key \"rain\" in set"),
        ("{}, {stadium = 0}", "stadium must be"),
        ("{}, {stadium = 65533}", "stadium must be"),
        ("{}, {time = 1}", "time must be one of day, night"),
        ("{}, {weather = 'fog'}", "weather must be one of"),
        ("{}, {season = 'spring'}", "season must be one of"),
        (
            "{}, {weather = 'snow', season = 'summer'}",
            "season must be winter",
        ),
        ("{}, {grass = 3}", "grass must be"),
        ("{}, {pitch = -1}", "pitch must be"),
        ("{}, {minutes = 0}", "minutes must be"),
        ("{}, {minutes = 31}", "minutes must be"),
        ("{}, {level = 7}", "level must be"),
        ("{}, {substitutions = 7}", "substitutions must be"),
        ("{}, {away_condition = 5}", "away_condition must be"),
        ("{}, {extra_time = 1}", "extra_time must be true or false"),
        ("{}, 1", ""),
        ("nil, {}", ""),
    ];
    let mut init = String::new();
    for (args, _) in cases {
        init += &format!("ctx.log(tostring(select(2, pcall(ctx.game.rule, {args}))))\n");
    }
    let (_dir, host, rx) = start(&[("a", &init)]);
    for (args, message) in cases {
        let line = next(&rx);
        assert!(line.contains(message), "{args}: {line}");
        assert!(line != "[a] nil", "{args}");
    }
    assert!(decided(&host, MATCH).is_empty());
}

#[test]
fn limit_and_reload() {
    let (dir, host, rx) = start(&[(
        "a",
        "for i = 1, 1000 do ctx.game.rule({home = i}, {level = 1}) end
         assert(not pcall(ctx.game.rule, {home = 1001}, {level = 1}))
         ctx.game.rule({home = 101}, {level = 2})
         ctx.game.rule({home = 1001}, nil)
         ctx.log('full')",
    )]);
    assert_eq!(next(&rx), "[a] full");
    assert_eq!(decided(&host, MATCH), ["level=2 a"]);
    write(&dir.path().join("a"), "ctx.log('empty')");
    assert_eq!(next(&rx), "[a] empty");
    assert_eq!(next(&rx), "[a] script reloaded");
    assert!(decided(&host, MATCH).is_empty());
}

#[test]
fn kit_keys() {
    let init = "ctx.game.rule({home = 101}, {home_kit = 1, away_kit = 9, home_gk_kit = 2, away_gk_kit = 3})
         for _, set in {{home_kit = 0}, {away_gk_kit = 10}, {home_collar = 901}, {home_tight = true}} do
             assert(not pcall(ctx.game.rule, {}, set))
         end
         ctx.log('ok')";
    let (_dir, host, rx) = start(&[("a", init)]);
    assert_eq!(next(&rx), "[a] ok");
    assert_eq!(
        decided(&host, MATCH),
        [
            "home_kit=1 a",
            "away_kit=9 a",
            "home_gk_kit=2 a",
            "away_gk_kit=3 a"
        ]
    );
}

fn camera_after(host: &Host, want: Option<[f32; 3]>) {
    let end = Instant::now() + Duration::from_secs(10);
    while host.camera() != want {
        assert!(Instant::now() < end, "{:?}", host.camera());
        thread::yield_now();
    }
}

#[test]
fn camera_priority_replace_and_reload() {
    let (dir, host, _rx) = start(&[
        (
            "a",
            "ctx.game.camera({distance = 1.5})
             ctx.on('match_info', function() ctx.game.camera(nil) end)",
        ),
        ("b", "ctx.game.camera({distance = 0.5, fov = 2})"),
    ]);
    // Per factor, the first mod that sets it.
    assert_eq!(host.camera(), Some([1.5, 1.0, 2.0]));
    host.emit_match(MatchInfo::default());
    camera_after(&host, Some([0.5, 1.0, 2.0]));
    write(&dir.path().join("b"), "");
    camera_after(&host, None);
}

#[test]
fn camera_errors_change_nothing() {
    let cases = [
        ("{zoom = 1}", "unknown key \"zoom\""),
        ("{distance = 0.4}", "distance must be"),
        ("{height = 2.1}", "height must be"),
        ("{fov = 0/0}", "fov must be"),
        ("{fov = '1'}", "fov must be"),
        ("{distance = 2, fov = 3}", "fov must be"),
        ("1", ""),
    ];
    let mut init = "ctx.game.camera({height = 0.5})\n".to_string();
    for (args, _) in cases {
        init += &format!("ctx.log(tostring(select(2, pcall(ctx.game.camera, {args}))))\n");
    }
    let (_dir, host, rx) = start(&[("a", &init)]);
    for (args, message) in cases {
        let line = next(&rx);
        assert!(line.contains(message), "{args}: {line}");
        assert!(line != "[a] nil", "{args}");
    }
    assert_eq!(host.camera(), Some([1.0, 0.5, 1.0]));
}

fn uniform_after(host: &Host, want: Uniform) {
    let end = Instant::now() + Duration::from_secs(10);
    while host.uniform() != want {
        assert!(Instant::now() < end, "{:?}", host.uniform());
        thread::yield_now();
    }
}

#[test]
fn uniform_priority_replace_and_reload() {
    let (dir, host, _rx) = start(&[
        (
            "a",
            "ctx.game.uniform({left = 0})
             ctx.on('match_info', function() ctx.game.uniform(nil) end)",
        ),
        (
            "b",
            "ctx.game.uniform({left = 98, right = 100, uefa_armband = false})",
        ),
    ]);
    // Per key, the first mod that sets it.
    let want = |left| Uniform {
        left: Some(left),
        right: Some(100),
        uefa_armband: Some(false),
    };
    assert_eq!(host.uniform(), want(0));
    host.emit_match(MatchInfo::default());
    uniform_after(&host, want(98));
    write(&dir.path().join("b"), "");
    uniform_after(&host, Uniform::default());
}

#[test]
fn uniform_errors_change_nothing() {
    let cases = [
        ("{sleeve = 1}", "unknown key \"sleeve\""),
        ("{left = -1}", "left must be"),
        ("{left = 101}", "left must be"),
        ("{right = 1.5}", "right must be"),
        ("{right = 0/0}", "right must be"),
        ("{right = '1'}", "right must be"),
        ("{uefa_armband = 1}", "uefa_armband must be"),
        ("{left = 2, right = 101}", "right must be"),
        ("1", ""),
    ];
    let mut init = "ctx.game.uniform({right = 7})\n".to_string();
    for (args, _) in cases {
        init += &format!("ctx.log(tostring(select(2, pcall(ctx.game.uniform, {args}))))\n");
    }
    let (_dir, host, rx) = start(&[("a", &init)]);
    for (args, message) in cases {
        let line = next(&rx);
        assert!(line.contains(message), "{args}: {line}");
        assert!(line != "[a] nil", "{args}");
    }
    let want = Uniform {
        right: Some(7),
        ..Default::default()
    };
    assert_eq!(host.uniform(), want);
}

#[test]
fn day_or_night() {
    let (_dir, host, _rx) = start(&[(
        "a",
        "ctx.game.rule({time = 'day'}, {grass = 0})
         ctx.game.rule({time = 'night'}, {grass = 1})",
    )]);
    let of = |time| decided(&host, Committed { time, ..MATCH });
    assert_eq!([of(0), of(1)], [["grass=0 a"], ["grass=1 a"]]);
    // Random is neither.
    assert!(of(2).is_empty());
}

#[test]
fn a_rule_for_random_and_one_for_each_time() {
    let (_dir, host, _rx) = start(&[(
        "a",
        "ctx.game.rule({}, {weather = 'fine', time = 'day'})
         ctx.game.rule({time = 'day'}, {weather = 'fine', time = 'day'})
         ctx.game.rule({time = 'night'}, {weather = 'rain', time = 'night'})",
    )]);
    let of = |time| decided(&host, Committed { time, ..MATCH });
    assert_eq!(of(0), ["time=0 a", "weather=0 a"]);
    assert_eq!(of(1), ["time=1 a", "weather=1 a"]);
    assert_eq!(of(2), of(0));
}

#[test]
fn competition_and_choice() {
    let (_dir, host, _rx) = start(&[(
        "a",
        "ctx.game.rule({competition = true}, {level = 1})
         ctx.game.rule({competition = false}, {level = 2})
         ctx.game.rule({choice = 'home'}, {grass = 0})
         ctx.game.rule({choice = 'random'}, {grass = 1})
         ctx.game.rule({choice = 'fixed'}, {grass = 2})",
    )]);
    // A tournament without a stage is an exhibition: two clubs of one league.
    assert_eq!(decided(&host, MATCH), ["grass=2 a", "level=2 a"]);
    let league = Committed {
        stage: Some(0),
        choice: 1,
        time: 0,
        ..MATCH
    };
    assert_eq!(decided(&host, league), ["grass=1 a", "level=1 a"]);
    assert_eq!(
        decided(&host, Committed { choice: 0, ..MATCH }),
        ["grass=0 a", "level=2 a"]
    );
    assert_eq!(
        decided(&host, Committed { choice: 3, ..MATCH }),
        ["level=2 a"]
    );
}
