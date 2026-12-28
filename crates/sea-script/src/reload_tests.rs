//! Reload with real files. A unit test so the poll interval can be short without a public option.

use super::*;
use std::{fs::File, sync::mpsc::Receiver, time::UNIX_EPOCH};

const FAST: Duration = Duration::from_millis(5);
const RELOADED: &str = "[a] script reloaded";
const PATH: &str = "asset/ball";

struct Scripts(tempfile::TempDir, Cell<u64>);

impl Scripts {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap(), Cell::new(0))
    }

    fn folder(&self, id: &str) -> PathBuf {
        self.0.path().join(id)
    }

    /// Atomic, with an mtime that differs for every save even within one filesystem tick.
    fn write(&self, id: &str, source: &str) {
        let content = self.folder(id).join("content");
        fs::create_dir_all(&content).unwrap();
        for name in ["one", "two"] {
            fs::write(content.join(name), name).unwrap();
        }
        let tmp = self.folder(id).join("tmp");
        fs::write(&tmp, source).unwrap();
        self.1.set(self.1.get() + 1);
        let time = UNIX_EPOCH + Duration::from_secs(1_000_000 + self.1.get());
        File::options()
            .write(true)
            .open(&tmp)
            .unwrap()
            .set_modified(time)
            .unwrap();
        fs::rename(tmp, self.folder(id).join("main.luau")).unwrap();
    }

    fn start(&self, ids: &[&str]) -> (Host, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let mods = ids
            .iter()
            .map(|id| (id.to_string(), self.folder(id)))
            .collect();
        let log = move |line: &str| {
            let _ = tx.send(line.to_string());
        };
        let host = Host::spawn(mods, &[], &self.0.path().join("data"), log, FAST);
        (host.unwrap().unwrap(), rx)
    }

    fn target(&self, id: &str, name: &str) -> Option<PathBuf> {
        Some(self.folder(id).join("content").join(name))
    }
}

fn script(body: &str) -> String {
    format!("return {{init = function(ctx) {body} end}}")
}

fn rule(path: &str, file: &str) -> String {
    format!("ctx.rewrite('{path}', 'content/{file}') ")
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(10)).unwrap()
}

/// Gives the worker many polls, then asserts that it said nothing.
fn quiet(rx: &Receiver<String>) {
    thread::sleep(FAST * 20);
    assert_eq!(rx.try_recv().ok(), None);
}

fn event() -> Event {
    Event {
        path: "common/test.bin".into(),
        len: 1,
        replaced: false,
    }
}

#[test]
fn new_version_replaces_handlers_and_rules() {
    let s = Scripts::new();
    s.write(
        "a",
        &script(&(rule(PATH, "one") + &rule("asset/old", "one"))),
    );
    let (host, rx) = s.start(&["a"]);
    quiet(&rx); // Nothing changed, nothing reloaded.
    s.write(
        "a",
        &script(&(rule(PATH, "two") + "ctx.on('file_loaded', function() ctx.log('new') end)")),
    );
    assert_eq!(next(&rx), RELOADED);
    assert_eq!(top(&host, PATH), s.target("a", "two"));
    assert_eq!(top(&host, "asset/old"), None);
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[a] new");
    quiet(&rx);
}

#[test]
fn broken_versions_change_nothing() {
    let s = Scripts::new();
    s.write(
        "a",
        &script(&(rule(PATH, "one") + "ctx.on('file_loaded', function() ctx.log('old') end)")),
    );
    let (host, rx) = s.start(&["a"]);
    let changes = rule(PATH, "two") + &rule("asset/new", "two");
    for (source, reason) in [
        ("return {".to_string(), "syntax error"),
        (script(&(changes.clone() + "error('boom')")), "boom"),
        (script(&(changes + "while true do end")), "budget exceeded"),
    ] {
        s.write("a", &source);
        let line = next(&rx);
        assert!(
            line.starts_with("[a] script reload failed: ") && line.contains(reason),
            "{line}"
        );
        quiet(&rx); // Tried once per change.
        assert_eq!(top(&host, PATH), s.target("a", "one"));
        assert_eq!(top(&host, "asset/new"), None);
        assert!(host.try_emit(event()));
        assert_eq!(next(&rx), "[a] old");
    }
}

#[test]
fn failed_start_and_missing_file() {
    let s = Scripts::new();
    s.write("a", "return {");
    let (host, rx) = s.start(&["a"]);
    assert!(next(&rx).starts_with("[a] script disabled: "));
    assert!(!host.listens() && !host.listens_match());
    s.write("a", &script(&rule(PATH, "one")));
    assert_eq!(next(&rx), RELOADED);
    assert_eq!(top(&host, PATH), s.target("a", "one"));

    fs::remove_file(s.folder("a").join("main.luau")).unwrap();
    quiet(&rx);
    assert_eq!(top(&host, PATH), s.target("a", "one"));
    s.write("a", &script(&rule(PATH, "two")));
    assert_eq!(next(&rx), RELOADED);
    assert_eq!(top(&host, PATH), s.target("a", "two"));
}

#[test]
fn order_state_and_match_delivery() {
    let s = Scripts::new();
    let report =
        "local n = 0 ctx.on('match_info', function(m) n += 1 ctx.log(`{n} {m.home}`) end) ";
    s.write("a", &script(&(rule(PATH, "one") + report)));
    s.write("b", &script(&(rule(PATH, "one") + report)));
    let (host, rx) = s.start(&["a", "b"]);
    host.emit_match(MatchInfo {
        home: Some(101),
        ..Default::default()
    });
    assert_eq!(next(&rx), "[a] 1 101");
    assert_eq!(next(&rx), "[b] 1 101");

    // A rule set from the current state is there as soon as the new version is.
    s.write(
        "a",
        &script(
            "ctx.on('match_info', function(m)
                 ctx.log(`new {m.home}`)
                 ctx.rewrite('asset/ball', 'content/two')
             end)",
        ),
    );
    assert_eq!(next(&rx), "[a] new 101");
    assert_eq!(next(&rx), RELOADED);
    quiet(&rx); // `b` got nothing.
    assert_eq!(top(&host, PATH), s.target("a", "two"));

    host.emit_match(MatchInfo::default());
    assert_eq!(next(&rx), "[a] new nil");
    assert_eq!(next(&rx), "[b] 2 nil"); // `b` kept its state.
}

#[test]
fn first_subscription_through_reload() {
    let s = Scripts::new();
    s.write("a", &script(""));
    let (host, rx) = s.start(&["a"]);
    assert!(!host.listens() && !host.listens_match());
    assert!(!host.try_emit(event()));
    host.emit_match(MatchInfo {
        home: Some(7),
        ..Default::default()
    });
    // Let the worker take the state while nobody listens.
    thread::sleep(FAST * 20);
    s.write(
        "a",
        &script(
            "ctx.on('match_info', function(m) ctx.log(`home {m.home}`) end)
             ctx.on('file_loaded', function() ctx.log('file') end)",
        ),
    );
    assert_eq!(next(&rx), "[a] home 7");
    assert_eq!(next(&rx), RELOADED);
    assert!(host.listens() && host.listens_match());
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[a] file");

    s.write("a", &script(""));
    assert_eq!(next(&rx), RELOADED);
    assert!(!host.listens() && !host.listens_match());
}

#[test]
fn score_replay_on_reload() {
    let s = Scripts::new();
    s.write("a", &script(""));
    let (host, rx) = s.start(&["a"]);
    assert!(!host.listens_score());
    host.emit_score(Score {
        home: Some(1),
        ..Default::default()
    });
    // Let the worker take the state while nobody listens.
    thread::sleep(FAST * 20);
    let report = "ctx.on('score', function(m) ctx.log(`home {m.home}`) end)";
    s.write("a", &script(report));
    assert_eq!(next(&rx), "[a] home 1");
    assert_eq!(next(&rx), RELOADED);
    assert!(host.listens_score());
    quiet(&rx); // No event without a change.

    s.write("a", &script(""));
    assert_eq!(next(&rx), RELOADED);
    assert!(!host.listens_score());
}

#[test]
fn reload_gets_a_fresh_log_budget() {
    let s = Scripts::new();
    let spam = script("for i = 1, 110 do ctx.log('x') end");
    s.write("a", &spam);
    let (_host, rx) = s.start(&["a"]);
    let check = || {
        for _ in 0..LOG_LIMIT {
            assert_eq!(next(&rx), "[a] x");
        }
        assert_eq!(next(&rx), "[a] log limit reached");
    };
    check();
    s.write("a", &spam);
    check();
    assert_eq!(next(&rx), RELOADED);
}

#[test]
fn reload_under_a_steady_flow_of_events() {
    let s = Scripts::new();
    let handler = "ctx.on('file_loaded', function() end)";
    s.write("a", &script(handler));
    let (host, rx) = s.start(&["a"]);
    s.write("a", &script(&(rule(PATH, "one") + handler)));
    let start = Instant::now();
    let line = loop {
        host.try_emit(event());
        match rx.try_recv() {
            Ok(line) if !line.contains("dropped") => break line,
            _ => assert!(start.elapsed() < Duration::from_secs(10), "no reload"),
        }
    };
    assert_eq!(line, RELOADED);
    assert_eq!(top(&host, PATH), s.target("a", "one"));
}

/// The file the game would get first.
fn top(host: &Host, path: &str) -> Option<PathBuf> {
    host.overrides(path)
        .into_iter()
        .next()
        .map(|(_, file)| file)
}

#[test]
fn reload_drops_mounts_and_timers() {
    let s = Scripts::new();
    fs::create_dir_all(s.folder("a").join("content/dir")).unwrap();
    fs::write(s.folder("a").join("content/dir/x"), "x").unwrap();
    s.write(
        "a",
        &script("ctx.mount('content/dir', true) ctx.every(0.1, function() ctx.log('old') end)"),
    );
    let (host, rx) = s.start(&["a"]);
    assert!(top(&host, "x").is_some());
    assert_eq!(next(&rx), "[a] old");
    s.write("a", &script(""));
    while next(&rx) != RELOADED {}
    assert_eq!(top(&host, "x"), None);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(rx.try_recv().ok(), None);
}

#[test]
fn config_reloads_the_script() {
    let s = Scripts::new();
    s.write("a", &script("ctx.log(`n {ctx.config.n}`)"));
    let (_host, rx) = s.start(&["a"]);
    assert_eq!(next(&rx), "[a] n nil");
    let config = s.folder("a").join("config.toml");
    let reloaded = |line: &str| {
        assert_eq!(next(&rx), line);
        assert_eq!(next(&rx), RELOADED);
    };
    // Atomic: a plain write is seen as two changes, first empty, then complete. The lengths differ,
    // so the change is seen even within one filesystem tick.
    let save = |text: &str| {
        let tmp = s.folder("a").join("tmp");
        fs::write(&tmp, text).unwrap();
        fs::rename(tmp, &config).unwrap();
    };
    save("n = 1");
    reloaded("[a] n 1");
    save("n = 22");
    reloaded("[a] n 22");
    save("n = broken");
    let line = next(&rx);
    assert!(
        line.starts_with("[a] script reload failed: ") && line.contains("config.toml"),
        "{line}"
    );
    quiet(&rx);
    fs::remove_file(&config).unwrap();
    reloaded("[a] n nil");
}

#[test]
fn reload_drops_pages_and_keys_and_keeps_the_store() {
    let s = Scripts::new();
    s.write(
        "a",
        &script("ctx.overlay.text('old') ctx.key('F6', function() end) ctx.store.set('n', 1)"),
    );
    let (host, rx) = s.start(&["a"]);
    assert_eq!(host.page_count(), 1);
    assert_ne!(host.keys(), [0; 4]);
    s.write("a", &script("ctx.log(`n {ctx.store.get('n')}`)"));
    assert_eq!(next(&rx), "[a] n 1");
    assert_eq!(next(&rx), RELOADED);
    assert_eq!(host.page_count(), 0);
    assert_eq!(host.keys(), [0; 4]);
}

#[test]
fn required_files_reload_the_script() {
    let s = Scripts::new();
    fs::create_dir_all(s.folder("a")).unwrap();
    // The lengths differ, so a change is seen even within one filesystem tick.
    let save = |text: &str| {
        let tmp = s.folder("a").join("tmp2");
        fs::write(&tmp, text).unwrap();
        fs::rename(tmp, s.folder("a").join("lib.luau")).unwrap();
    };
    s.write("a", &script("ctx.log(require('./lib'))"));
    // Missing when the game starts.
    let (_host, rx) = s.start(&["a"]);
    assert!(next(&rx).starts_with("[a] script disabled: "));
    quiet(&rx);
    save("return 'one'");
    assert_eq!(next(&rx), "[a] one");
    assert_eq!(next(&rx), RELOADED);
    quiet(&rx);
    save("return 'broken' ..");
    assert!(next(&rx).starts_with("[a] script reload failed: "));
    quiet(&rx); // Tried once per change.
    save("return 'three'");
    assert_eq!(next(&rx), "[a] three");
    assert_eq!(next(&rx), RELOADED);
}

/// The session limit is 64 bytes in unit tests.
#[test]
fn a_reload_does_not_reset_what_was_written() {
    let s = Scripts::new();
    let provide =
        |byte: char, len: usize| format!("ctx.provide('asset/ball', ('{byte}'):rep({len})) ");
    s.write("a", &script(&provide('a', 40)));
    let (host, rx) = s.start(&["a"]);
    let first = top(&host, PATH).unwrap();
    // The same content again, after a reload, costs nothing: 24 bytes are still free.
    let again = provide('a', 40) + &provide('b', 24) + &provide('a', 40);
    s.write("a", &script(&again));
    assert_eq!(next(&rx), RELOADED);
    assert_eq!(top(&host, PATH).unwrap(), first);
    s.write(
        "a",
        &script(
            "local ok, err = pcall(ctx.provide, 'asset/ball', 'c')
             assert(not ok and string.find(tostring(err), '1 GiB'), tostring(err))
             assert(ctx.served('asset/ball') == nil)
             ctx.provide('asset/ball', ('b'):rep(24))
             ctx.provide('asset/ball', 'd')",
        ),
    );
    let line = next(&rx);
    assert!(
        line.contains("script reload failed") && line.contains("1 GiB"),
        "{line}"
    );
    assert_eq!(top(&host, PATH).unwrap(), first);
    let cached = fs::read_dir(s.0.path().join("cache/a")).unwrap();
    assert_eq!(cached.count(), 2);
}

#[test]
fn provided_files_survive_a_failed_reload() {
    let s = Scripts::new();
    s.write("a", &script("ctx.provide('asset/ball', 'old')"));
    let (host, rx) = s.start(&["a"]);
    let old = top(&host, PATH).unwrap();
    s.write(
        "a",
        &script("ctx.provide('asset/ball', 'new') error('boom')"),
    );
    assert!(next(&rx).contains("boom"));
    assert_eq!(top(&host, PATH).unwrap(), old);
    assert_eq!(fs::read(&old).unwrap(), b"old");
    s.write("a", &script("ctx.provide('asset/ball', 'newer')"));
    assert_eq!(next(&rx), RELOADED);
    assert_eq!(fs::read(top(&host, PATH).unwrap()).unwrap(), b"newer");
    assert_eq!(fs::read(&old).unwrap(), b"old");
}

#[test]
fn shaders_only_in_init_and_frozen_at_start() {
    let s = Scripts::new();
    let body = r#"
        local name = "PesShaders/Test.ps"
        local file = "content/test.cso"
        for _, bad in {"Test.ps", "a/b/c.vs", "a/.vs", "a/b.cs"} do
            assert(not pcall(ctx.shader, bad, file))
        end
        for _, bad in {"test.cso", "content/../test.cso", "content/one", "content/missing.cso"} do
            assert(not pcall(ctx.shader, name, bad))
        end
        for i = 1, 256 do ctx.shader("FxShaders/" .. i .. ".vs", file) end
        assert(not pcall(ctx.shader, name, file))
        for i = 1, 256 do ctx.shader("FxShaders/" .. i .. ".vs", nil) end
        ctx.shader(name, file)
        ctx.on("file_loaded", function()
            if not pcall(ctx.shader, name, nil) then ctx.log("closed") end
        end)
    "#;
    for id in ["b", "a"] {
        s.write(id, &script(body));
        fs::write(s.folder(id).join("content/test.cso"), "test").unwrap();
    }
    let (host, rx) = s.start(&["b", "a"]);
    let expected = ["b", "a"].map(|id| {
        (
            id.to_owned(),
            "PesShaders/Test.ps".to_owned(),
            s.target(id, "test.cso").unwrap(),
        )
    });
    assert_eq!(host.shaders(), expected);
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[b] closed");
    assert_eq!(next(&rx), "[a] closed");
    s.write("a", &script(""));
    assert!(next(&rx).contains("next start"));
    assert_eq!(next(&rx), RELOADED);
    s.write("a", &script(body));
    assert_eq!(next(&rx), RELOADED);
    assert_eq!(host.shaders(), expected);
}

#[test]
fn menus_only_in_init_and_frozen_at_start() {
    let s = Scripts::new();
    let body = r#"
        local file = "COMMON/menu/A.bin"
        local move, scale = ctx.ui.move, ctx.ui.scale
        local t = "root/@1"
        for _, bad in {"other/menu/a.bin","common/a.bin","common/menu/../a.bin","eng/menu/a.txt"} do
            assert(not pcall(move, bad, t, 1, 2))
        end
        for _, bad in {0/0, math.huge, -4097, 4097} do
            assert(not pcall(move, file, t, 0, bad))
        end
        assert(not pcall(scale, file, t, 0, 1))
        assert(not pcall(scale, file, t, 1, 101))
        assert(not pcall(move, file, t, 1, nil))
        assert(not pcall(move, file, t, "1", 2))
        for i = 1, 1024 do move(file, "root/@" .. i, 1, 2) end
        assert(not pcall(scale, file, t, 1, 1))
        move("common/menu/a.bin", t, -4096, 4096)
        for i = 2, 1024 do move(file, "root/@" .. i, nil) end
        scale("eng/menu/b.bin", t, 1, 1)
        scale("eng/menu/b.bin", t, nil, nil)
        scale(file, t, 0.01, 100)
        ctx.on("file_loaded", function()
            if not pcall(move, file, t, nil) then ctx.log("closed") end
        end)
    "#;
    s.write("a", &script(body));
    let (host, rx) = s.start(&["a"]);
    assert_eq!(host.menus().len(), 2);
    assert_eq!(host.menus()[0].1.file, "common/menu/a.bin");
    assert_eq!(
        host.menus()[0].1.action,
        sea_ui::Action::Move(-4096., 4096.)
    );
    assert_eq!(host.menus()[1].1.action, sea_ui::Action::Scale(0.01, 100.));
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[a] closed");
    s.write("a", &script(""));
    assert!(next(&rx).contains("common/menu/a.bin: menu edits change at the next start"));
    assert_eq!(next(&rx), RELOADED);
    s.write("a", &script(body));
    assert_eq!(next(&rx), RELOADED);
    assert_eq!(host.menus().len(), 2);
}
