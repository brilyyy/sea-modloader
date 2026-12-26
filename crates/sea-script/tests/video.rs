//! `ctx.game.video`.

use sea_script::{Fixture, Host};
use std::{
    fs,
    path::Path,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

fn start(mods: &[&str], fill: impl Fn(&Path, &str)) -> (tempfile::TempDir, Host, Receiver<String>) {
    let dir = tempfile::tempdir().unwrap();
    let mods: Vec<_> = mods
        .iter()
        .map(|id| {
            let folder = dir.path().join(id);
            fs::create_dir_all(&folder).unwrap();
            fill(&folder, id);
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

fn script(folder: &Path, init: &str) {
    let source = format!("return {{init = function(ctx) {init} end}}");
    fs::write(folder.join("main.luau"), source).unwrap();
}

fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "{what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// The first matchday of tournament 17, whose id the game showed, with Arsenal and Aston Villa.
const MATCH: Fixture = Fixture {
    tournament: Some(17),
    stage: Some(0),
    leg: Some(0),
    home: Some(101),
    away: Some(107),
};

fn video(host: &Host, m: Fixture) -> Option<String> {
    let (id, path) = host.video(&m)?;
    Some(format!("{id} {path}"))
}

#[test]
fn every_condition_first_mod_last_call() {
    let (_dir, host, _rx) = start(&["a", "b"], |folder, id| {
        script(
            folder,
            if id == "a" {
                "ctx.game.video({tournament = 17, stage = 0, leg = 0, home = 101, away = 107}, 'movie/intro/en1.usm')"
            } else {
                "ctx.game.video({}, 'movie/intro/en2.usm')
                 ctx.game.video({stage = 46}, [[movie\\intro\\spac.USM]])
                 ctx.game.video({stage = 46}, 'movie/intro/enc.usm')"
            },
        )
    });
    assert_eq!(video(&host, MATCH).unwrap(), "a movie/intro/en1.usm");
    // Each condition of mod a on its own, then unknown values.
    for other in [
        Fixture {
            tournament: Some(18),
            ..MATCH
        },
        Fixture {
            stage: Some(1),
            ..MATCH
        },
        Fixture {
            leg: Some(1),
            ..MATCH
        },
        Fixture {
            home: Some(107),
            ..MATCH
        },
        Fixture {
            away: Some(101),
            ..MATCH
        },
        Fixture {
            tournament: None,
            ..MATCH
        },
        Fixture { leg: None, ..MATCH },
        Fixture::default(),
    ] {
        assert_eq!(
            video(&host, other).unwrap(),
            "b movie/intro/en2.usm",
            "{other:?}"
        );
    }
    let knockout = Fixture {
        stage: Some(46),
        ..MATCH
    };
    assert_eq!(video(&host, knockout).unwrap(), "b movie/intro/enc.usm");
}

#[test]
fn bad_calls_remove_limit_and_reload() {
    let (dir, host, rx) = start(&["a"], |folder, _| {
        script(
            folder,
            r#"for _, call in {
                   {{stage = 55.5}, "a.usm"}, {{leg = 3}, "a.usm"}, {{tournament = 65535}, "a.usm"},
                   {{stadium = 1}, "a.usm"}, {{}, "../a.usm"}, {{}, "/a.usm"}, {{}, "c:/a.usm"},
                   {{}, "a.bin"}, {{}, "é.usm"}, {{}, string.rep("a", 500) .. ".usm"}, {{}, 5},
               } do
                   local ok, problem = pcall(ctx.game.video, call[1], call[2])
                   assert(not ok and string.find(tostring(problem), "game.video: "), tostring(call[2]))
               end
               for i = 1, 1000 do ctx.game.video({home = i}, "a.usm") end
               assert(not pcall(ctx.game.video, {home = 1001}, "a.usm"))
               ctx.game.video({home = 1}, "b.usm")
               ctx.game.video({home = 2}, nil)
               ctx.game.video({home = 2}, nil)
               ctx.log("done")"#,
        )
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).unwrap(),
        "[a] done"
    );
    let at = |home| {
        video(
            &host,
            Fixture {
                home: Some(home),
                ..MATCH
            },
        )
    };
    until("published", || at(1).as_deref() == Some("a b.usm"));
    assert_eq!(at(2), None);
    assert_eq!(at(3).unwrap(), "a a.usm");
    script(&dir.path().join("a"), "ctx.game.video({home = 2}, 'c.usm')");
    until("reload", || at(2).as_deref() == Some("a c.usm"));
    assert_eq!(at(3), None);
}
