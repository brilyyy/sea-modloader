//! `ctx.overlay`, `ctx.key` and `ctx.store`.

use sea_script::{Host, key_code, key_name};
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

    fn file(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn script(&self, id: &str, init: &str) {
        self.file(
            &format!("mods/{id}/main.luau"),
            format!("return {{init = function(ctx) {init} end}}"),
        );
    }

    /// Returns after every `init` and its store write.
    fn start(&self, ids: &[&str]) -> (Host, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let mods = ids
            .iter()
            .map(|id| (id.to_string(), self.path(&format!("mods/{id}"))))
            .collect();
        let log = move |line: &str| {
            let _ = tx.send(line.to_string());
        };
        let host = Host::start(mods, &[], &self.path("data"), log);
        (host.unwrap().unwrap(), rx)
    }

    fn data(&self, id: &str) -> String {
        fs::read_to_string(self.path(&format!("data/{id}.toml"))).unwrap()
    }
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(30)).unwrap()
}

fn texts(host: &Host) -> Vec<(String, String)> {
    (0..host.page_count())
        .map(|i| host.page(i).unwrap())
        .map(|(id, text)| (id.to_string(), text.to_string()))
        .collect()
}

fn page(id: &str, text: &str) -> (String, String) {
    (id.into(), text.into())
}

fn has_key(host: &Host, name: &str) -> bool {
    let code = key_code(name).unwrap();
    host.keys()[usize::from(code / 64)] & (1 << (code % 64)) != 0
}

fn press(host: &Host, name: &str) {
    host.press(key_code(name).unwrap());
}

#[test]
fn key_names() {
    for (name, code) in [("F1", 0x70), ("F12", 0x7b), ("A", 65), ("0", 48)] {
        assert_eq!(key_code(name), Some(code), "{name}");
    }
    for name in ["Insert", "Delete", "Home", "End", "PageUp", "PageDown"] {
        assert!(key_code(name).is_some(), "{name}");
    }
    for name in ["Up", "Down", "Left", "Right", "Space"] {
        assert!(key_code(name).is_some(), "{name}");
    }
    for (name, code) in [
        ("Backspace", 8),
        ("Enter", 13),
        ("Escape", 27),
        ("Minus", 189),
    ] {
        assert_eq!(key_code(name), Some(code), "{name}");
    }
    for name in [
        "", "F0", "F13", "F01", "F+1", "a", "f1", "space", "AB", "Esc", "é",
    ] {
        assert_eq!(key_code(name), None, "{name}");
    }
}

#[test]
fn overlay_pages_in_mod_order_with_limits() {
    let s = Scripts::new();
    s.script("z", "ctx.overlay.text('last')");
    s.script("none", "ctx.overlay.text('x') ctx.overlay.text(nil)");
    s.script(
        "a",
        r#"
        ctx.overlay.text(string.rep("x", 4096))
        ctx.overlay.text(string.rep("l\n", 40))
        for _, bad in {string.rep("x", 4097), string.rep("l\n", 41), "\255"} do
            ctx.log(tostring(pcall(ctx.overlay.text, bad)))
        end
        ctx.overlay.text("first")
        "#,
    );
    let (host, rx) = s.start(&["a", "none", "z"]);
    for _ in 0..3 {
        assert_eq!(next(&rx), "[a] false");
    }
    assert_eq!(texts(&host), [page("a", "first"), page("z", "last")]);
    assert_eq!(host.page(2), None);
}

#[test]
fn keys_reach_every_mod_and_can_be_replaced() {
    let s = Scripts::new();
    s.script(
        "a",
        r#"
        ctx.key("F6", function() ctx.log("never") end)
        ctx.key("F6", function()
            ctx.log("a")
            ctx.overlay.text("pressed")
            ctx.key("F6", nil)
            ctx.key("G", function() ctx.log("g") end)
        end)
        ctx.log(tostring(pcall(ctx.key, "Esc", function() end)))
        "#,
    );
    s.script(
        "b",
        "ctx.key('F6', function() ctx.log('b') error('boom') end)",
    );
    let (host, rx) = s.start(&["a", "b"]);
    assert_eq!(next(&rx), "[a] false");
    assert!(has_key(&host, "F6") && !has_key(&host, "G"));
    press(&host, "F7");
    press(&host, "F6");
    assert_eq!(next(&rx), "[a] a");
    assert_eq!(next(&rx), "[b] b");
    assert!(next(&rx).starts_with("[b] key: "));
    // `a` removed its handler, `b` keeps the key in use.
    press(&host, "F6");
    assert_eq!(next(&rx), "[b] b");
    assert!(next(&rx).starts_with("[b] key: "));
    assert!(has_key(&host, "F6") && has_key(&host, "G"));
    assert_eq!(texts(&host), [page("a", "pressed")]);
    press(&host, "G");
    assert_eq!(next(&rx), "[a] g");
}

#[test]
fn key_handlers_have_the_callback_budget() {
    let s = Scripts::new();
    s.script("a", "ctx.key('A', function() while true do end end)");
    let (host, rx) = s.start(&["a"]);
    let start = Instant::now();
    press(&host, "A");
    assert!(next(&rx).contains("budget"));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn file_work_cannot_keep_a_loop_running() {
    let s = Scripts::new();
    s.script(
        "a",
        "ctx.key('A', function() while true do ctx.read('main.luau') end end)",
    );
    let (host, rx) = s.start(&["a"]);
    press(&host, "A");
    assert!(next(&rx).contains("budget"));
}

#[test]
fn store_round_trip_and_ids_with_slashes() {
    let s = Scripts::new();
    s.script(
        "add-on/my.mod",
        r#"
        ctx.log(`{ctx.store.get("s")} {ctx.store.get("i")} {ctx.store.get("f")} {ctx.store.get("b")}`)
        ctx.store.set("s", "text é")
        ctx.store.set("i", -7)
        ctx.store.set("f", 0.5)
        ctx.store.set("b", false)
        ctx.store.set("gone", 1)
        ctx.store.set("gone", nil)
        for _, bad in {0/0, 1/0, {}, function() end, "\255"} do
            ctx.log(tostring(pcall(ctx.store.set, "bad", bad)))
        end
        "#,
    );
    let (host, rx) = s.start(&["add-on/my.mod"]);
    assert_eq!(next(&rx), "[add-on/my.mod] nil nil nil nil");
    for _ in 0..5 {
        assert_eq!(next(&rx), "[add-on/my.mod] false");
    }
    drop(host);
    assert!(!s.data("add-on/my.mod").contains("gone"));
    assert!(!s.path("data/add-on/my.mod.toml.tmp").exists());
    let (_host, rx) = s.start(&["add-on/my.mod"]);
    assert_eq!(next(&rx), "[add-on/my.mod] text é -7 0.5 false");
}

#[test]
fn store_is_written_after_callbacks_and_not_after_a_failed_init() {
    let s = Scripts::new();
    s.script(
        "a",
        "ctx.key('A', function() ctx.store.set('n', 1) ctx.log('set') error('x') end)",
    );
    s.script("b", "ctx.store.set('n', 1) error('no')");
    let (host, rx) = s.start(&["a", "b"]);
    assert!(next(&rx).starts_with("[b] script disabled"));
    assert!(!s.path("data").exists());
    press(&host, "A");
    assert_eq!(next(&rx), "[a] set");
    assert!(next(&rx).starts_with("[a] key: "));
    // Saved before the error was logged.
    assert_eq!(s.data("a"), "n = 1\n");
}

#[test]
fn store_limit_and_broken_files() {
    let s = Scripts::new();
    s.script(
        "full",
        r#"
        ctx.store.set("a", string.rep("x", 40000))
        ctx.log(tostring(pcall(ctx.store.set, "b", string.rep("x", 40000))))
        ctx.log(tostring(ctx.store.get("b")))
        ctx.store.set("c", 1)
        "#,
    );
    s.script(
        "broken",
        r#"
        ctx.log(tostring(ctx.store.get("a")))
        ctx.log(tostring(pcall(ctx.store.set, "a", 1)))
        "#,
    );
    s.file("data/broken.toml", "a = ");
    let (host, rx) = s.start(&["full", "broken"]);
    assert_eq!(next(&rx), "[full] false");
    assert_eq!(next(&rx), "[full] nil");
    assert!(next(&rx).starts_with("[broken] store: "));
    assert_eq!(next(&rx), "[broken] nil");
    assert_eq!(next(&rx), "[broken] false");
    drop(host);
    assert_eq!(s.data("broken"), "a = ");
    let full = s.data("full");
    assert!(full.len() < 65536 && full.contains("c = 1"));
}

#[test]
fn store_broken_after_loading_is_kept() {
    let s = Scripts::new();
    s.script(
        "a",
        "ctx.key('A', function() ctx.store.set('n', 1) ctx.log('set') end)",
    );
    let (host, rx) = s.start(&["a"]);
    s.file("data/a.toml", "broken =");
    press(&host, "A");
    assert_eq!(next(&rx), "[a] set");
    assert!(next(&rx).starts_with("[a] store: "));
    assert_eq!(s.data("a"), "broken =");
}

#[test]
fn documentation_overlay_example() {
    let s = Scripts::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let section = doc
        .split("## Overlay, keys and saved values")
        .nth(1)
        .unwrap();
    let source = section.split("```luau\n").nth(1).unwrap();
    s.file(
        "mods/example/main.luau",
        source.split("```").next().unwrap(),
    );
    for count in 0..2 {
        let (host, _rx) = s.start(&["example"]);
        let shows = |n: u32| [page("example", &format!("F6 pressed {n} times"))];
        assert_eq!(texts(&host), shows(count));
        press(&host, "F6");
        let end = Instant::now() + Duration::from_secs(10);
        while texts(&host) != shows(count + 1) {
            assert!(Instant::now() < end);
            thread::yield_now();
        }
    }
}

#[test]
fn key_names_round_trip() {
    let named: Vec<_> = (0..=255).filter_map(|c| Some((c, key_name(c)?))).collect();
    assert!(
        named
            .iter()
            .all(|(code, name)| key_code(name) == Some(*code))
    );
    // Letters, digits, F1 to F12, and the table.
    assert_eq!(named.len(), 26 + 10 + 12 + 31);
}
