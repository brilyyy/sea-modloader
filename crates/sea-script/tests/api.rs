//! `ctx.mount`, `ctx.read`, `ctx.config`, `ctx.every` and `ctx.api`.

use sea_script::{Event, Host, MatchInfo};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

struct Scripts(tempfile::TempDir);

impl Scripts {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    /// Writes a file, `mod/...`, and returns where it is.
    fn file(&self, path: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn script(&self, id: &str, init: &str) {
        self.file(
            &format!("{id}/main.luau"),
            format!("return {{init = function(ctx) {init} end}}"),
        );
    }

    fn start(&self, ids: &[&str]) -> (Host, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let mods = ids
            .iter()
            .map(|id| (id.to_string(), self.path(id)))
            .collect();
        let log = move |line: &str| {
            let _ = tx.send(line.to_string());
        };
        let host = Host::start(mods, &[], &self.path("data"), log);
        (host.unwrap().unwrap(), rx)
    }
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(30)).unwrap()
}

fn event() -> Event {
    Event {
        path: "common/test.bin".into(),
        len: 1,
        replaced: false,
    }
}

fn overrides(host: &Host, path: &str) -> Vec<(&'static str, PathBuf)> {
    host.overrides(path)
}

#[test]
fn order_between_rules_mounts_and_mods() {
    let s = Scripts::new();
    let a1 = s.file("a/content/one/asset/ball", "1");
    let a2 = s.file("a/content/two/asset/BALL", "2");
    let a3 = s.file("a/content/rule", "3");
    let b1 = s.file("b/content/m/asset/ball", "4");
    let b2 = s.file("b/content/rule", "5");
    s.script(
        "a",
        "ctx.mount('content/one', true)
         ctx.mount('content\\\\two', true)
         ctx.mount('content/one', true) -- already on: keeps its place
         ctx.on('file_loaded', function()
             ctx.rewrite('asset/ball', 'content/rule')
             ctx.mount('content/two', false)
             ctx.mount('content/two', false)
             ctx.log('changed')
         end)",
    );
    s.script(
        "b",
        "ctx.rewrite('asset/ball', 'content/rule') ctx.mount('content/m', true)",
    );
    let (host, rx) = s.start(&["a", "b"]);
    // Every candidate, so an unusable file falls back to the next one.
    assert_eq!(
        overrides(&host, "\\asset\\Ball"),
        [
            ("rewrite", b2.clone()),
            ("mount", a2),
            ("mount", a1.clone()),
            ("mount", b1.clone()),
        ]
    );
    assert!(overrides(&host, "asset/other").is_empty());
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[a] changed");
    drop(rx);
    let end = Instant::now() + Duration::from_secs(10);
    let expected = [
        ("rewrite", a3),
        ("rewrite", b2),
        ("mount", a1),
        ("mount", b1),
    ];
    while overrides(&host, "asset/ball") != expected {
        assert!(Instant::now() < end, "{:?}", overrides(&host, "asset/ball"));
        thread::yield_now();
    }
}

#[test]
fn mount_reads_nothing_until_asked_and_refreshes() {
    let s = Scripts::new();
    s.file("a/content/dir/data.CPK", "x");
    s.file("a/content/later/x", "x");
    s.script(
        "a",
        "ctx.mount('content/dir', true)
         local n = 0
         ctx.on('file_loaded', function()
             n += 1
             if n == 1 then
                 ctx.mount('content/dir', false)
                 ctx.log('off')
             else
                 ctx.mount('content/dir', true)
                 ctx.mount('content/later', false) -- never on, but it exists
                 ctx.log('on')
             end
         end)",
    );
    let (host, rx) = s.start(&["a"]);
    // Written after the mount: nothing was read at that time.
    let old = s.file("a/content/dir/sub/old", "x");
    assert_eq!(overrides(&host, "sub/old"), [("mount", old.clone())]);
    assert!(overrides(&host, "data.cpk").is_empty());

    let new = s.file("a/content/dir/sub/new", "x");
    host.refresh_mounts();
    assert_eq!(overrides(&host, "sub/new"), [("mount", new.clone())]);
    fs::remove_file(&old).unwrap();
    host.refresh_mounts();
    assert!(overrides(&host, "sub/old").is_empty());

    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[a] off");
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[a] on");
    // The log line arrives before the callback ends and its mounts are published.
    let end = Instant::now() + Duration::from_secs(10);
    while overrides(&host, "sub/new") != [("mount", new.clone())] {
        assert!(Instant::now() < end, "not mounted again");
        thread::yield_now();
    }
}

#[test]
fn mount_refuses_paths() {
    let s = Scripts::new();
    s.file("a/content/file", "x");
    s.file("a/content/dir/x", "x");
    s.file("a/maps/x", "x");
    s.script(
        "a",
        "for _, path in {'', 'content', 'content/', 'content/.', 'maps', '/content/dir',
             'content/dir/', 'content//dir', 'content/../maps', 'content/./dir', 'C:/content/dir',
             'content/file', 'content/missing', 'content/d\\0r'} do
             for _, on in {true, false} do
                 local ok, err = pcall(ctx.mount, path, on)
                 assert(not ok and string.find(tostring(err), 'mount'), path)
             end
         end
         assert(not pcall(ctx.mount, 'content/dir'))
         assert(not pcall(ctx.mount, 'content/dir', 1))
         ctx.log('refused')",
    );
    let (host, rx) = s.start(&["a"]);
    assert_eq!(next(&rx), "[a] refused");
    assert!(overrides(&host, "x").is_empty());
}

#[test]
fn mount_has_no_file_limit() {
    let s = Scripts::new();
    for i in 0..=20_000 {
        s.file(&format!("a/content/full/{i}"), "");
    }
    s.script("a", "ctx.mount('content/full', true)");
    let (host, _rx) = s.start(&["a"]);
    assert_eq!(overrides(&host, "0").len(), 1);
    assert_eq!(overrides(&host, "20000").len(), 1);
}

#[test]
fn read_and_its_limits() {
    let s = Scripts::new();
    s.file("a/maps/teams.txt", "\u{feff}101, arsenal\n");
    s.file("a/full", vec![b'x'; 1 << 20]);
    s.file("a/over", vec![b'x'; (1 << 20) + 1]);
    s.file("a/raw", [0, 255]);
    s.file("outside", "secret");
    s.script(
        "a",
        "assert(ctx.api == 1)
         assert(ctx.read('maps/teams.txt') == '101, arsenal\\n')
         assert(ctx.read('maps\\\\teams.txt') == ctx.read('maps/teams.txt'))
         assert(#ctx.read('full') == 1048576)
         assert(ctx.read('raw') == '\\0\\255')
         for _, path in {'', 'over', 'missing', 'maps', '../outside', 'maps/../../outside',
             '/etc/hosts', 'C:/x', './full', 'maps//teams.txt'} do
             local ok, err = pcall(ctx.read, path)
             assert(not ok and string.find(tostring(err), 'read'), path)
         end
         ctx.on('file_loaded', function() ctx.log(ctx.read('maps/teams.txt')) end)",
    );
    let (host, rx) = s.start(&["a"]);
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[a] 101, arsenal ");
}

#[test]
fn config_values() {
    let s = Scripts::new();
    s.file(
        "a/config.toml",
        "\u{feff}name = 'x'\nn = 3\nf = 0.5\non = true\nwhen = 2026-12-23\nlist = [1, 2]\n[t]\nk = 'v'\n",
    );
    s.script(
        "a",
        "local c = ctx.config
         assert(c.name == 'x' and c.n == 3 and type(c.n) == 'number' and c.f == 0.5 and c.on)
         assert(c.when == '2026-12-23' and #c.list == 2 and c.list[2] == 2 and c.t.k == 'v')
         ctx.log('values')",
    );
    s.script("b", "assert(next(ctx.config) == nil) ctx.log('empty')");
    s.file("c/config.toml", "n = ");
    s.script("c", "ctx.log('never')");
    let (_host, rx) = s.start(&["a", "b", "c"]);
    assert_eq!(next(&rx), "[a] values");
    assert_eq!(next(&rx), "[b] empty");
    let error = next(&rx);
    assert!(
        error.starts_with("[c] script disabled: ") && error.contains("config.toml"),
        "{error}"
    );
}

#[test]
fn timers_repeat_stop_and_publish() {
    let s = Scripts::new();
    s.file("a/content/dir/x", "x");
    // Only timers: no events at all.
    s.script(
        "a",
        "local never = ctx.every(0.1, function() ctx.log('never') end)
         never() never()
         local once
         once = ctx.every(0.1, function()
             once()
             ctx.log('once')
         end)
         local n = 0
         local stop
         stop = ctx.every(0.2, function()
             n += 1
             if n == 1 then
                 ctx.mount('content/dir', true)
                 error('boom')
             end
             ctx.log('tick')
             if n == 4 then stop() end
         end)",
    );
    let (host, rx) = s.start(&["a"]);
    assert_eq!(next(&rx), "[a] once");
    let error = next(&rx);
    assert!(error.starts_with("[a] every: ") && error.contains("boom"));
    assert_eq!(next(&rx), "[a] tick");
    assert_eq!(overrides(&host, "x").len(), 1);
    assert_eq!(next(&rx), "[a] tick");
    assert_eq!(next(&rx), "[a] tick");
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
}

#[test]
fn timer_arguments_and_limit() {
    let s = Scripts::new();
    s.script(
        "a",
        "local function f() end
         for _, seconds in {0, 0.099, -1, 86401, 1/0, -1/0, 0/0} do
             assert(not pcall(ctx.every, seconds, f), tostring(seconds))
         end
         assert(not pcall(ctx.every, 1))
         ctx.every(86400, f)
         local stop
         for i = 2, 32 do stop = ctx.every(0.1, f) end
         assert(not pcall(ctx.every, 1, f))
         stop()
         ctx.every(1, f)
         ctx.log('limits')",
    );
    let (_host, rx) = s.start(&["a"]);
    assert_eq!(next(&rx), "[a] limits");
}

#[test]
fn timers_run_under_a_steady_flow_of_events() {
    let s = Scripts::new();
    s.script(
        "a",
        "ctx.on('file_loaded', function() end)
         local stop
         stop = ctx.every(0.1, function() stop() ctx.log('tick') end)",
    );
    let (host, rx) = s.start(&["a"]);
    let start = Instant::now();
    loop {
        host.try_emit(event());
        match rx.try_recv() {
            Ok(line) if line == "[a] tick" => break,
            _ => assert!(start.elapsed() < Duration::from_secs(10), "no tick"),
        }
    }
}

#[test]
fn documentation_mount_example() {
    let s = Scripts::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let block = |language: &str, n: usize| {
        let after = doc.split(&format!("```{language}\n")).nth(n).unwrap();
        after.split("```").next().unwrap()
    };
    s.file("example/maps/teams.txt", block("text", 1));
    let ball = "Asset/model/ball/ball.ftex";
    let replacement = s.file(&format!("example/content/arsenal/{ball}"), "ball");
    s.file("example/main.luau", block("luau", 4));
    let (host, _rx) = s.start(&["example"]);
    assert!(overrides(&host, ball).is_empty());
    let wait = |expected: usize| {
        let end = Instant::now() + Duration::from_secs(10);
        while overrides(&host, ball).len() != expected {
            assert!(Instant::now() < end);
            thread::yield_now();
        }
    };
    host.emit_match(MatchInfo {
        home: Some(101),
        ..Default::default()
    });
    wait(1);
    assert_eq!(overrides(&host, ball), [("mount", replacement)]);
    host.emit_match(MatchInfo::default());
    wait(0);
}

#[test]
fn documentation_shader_example() {
    let s = Scripts::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let (_, section) = doc.split_once("## Replacing a shader\n").unwrap();
    let (_, example) = section.split_once("```luau\n").unwrap();
    s.file("example/main.luau", example.split_once("```").unwrap().0);
    let file = s.file("example/content/flash.cso", "test");
    let (host, _rx) = s.start(&["example"]);
    assert_eq!(
        host.shaders(),
        &[("example".into(), "PesShaders/Draw2D_Flash.ps".into(), file)]
    );
}

#[test]
fn documentation_menu_example() {
    let s = Scripts::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let (_, section) = doc.split_once("## Changing a menu layout\n").unwrap();
    let (_, example) = section.split_once("```luau\n").unwrap();
    s.file("example/main.luau", example.split_once("```").unwrap().0);
    let (host, _rx) = s.start(&["example"]);
    assert_eq!(host.menus().len(), 2);
    for (_, edit) in host.menus() {
        assert_eq!(edit.file, "common/menu/general/teamselectmatch.bin");
        assert_eq!(edit.target, "teamSelectMatch:#3/teamSelect_home");
    }
}
