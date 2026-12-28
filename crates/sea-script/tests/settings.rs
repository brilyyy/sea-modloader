//! `ctx.settings`.

use sea_script::{Host, key_code};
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

    fn file(&self, path: &str, text: &str) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn script(&self, init: &str) {
        let text = format!("return {{init = function(ctx) {init} end}}");
        self.file("a/main.luau", &text);
    }

    /// One mod, `a`, whose page is on screen if `open`.
    fn start(&self, open: bool) -> (Host, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let log = move |line: &str| {
            let _ = tx.send(line.to_string());
        };
        let mods = vec![("a".to_string(), self.path("a"))];
        let host = Host::start(mods, &[], &self.path("data"), log);
        let host = host.unwrap().unwrap();
        host.set_open_page(if open { || 1 } else { || 0 });
        (host, rx)
    }

    fn data(&self) -> String {
        fs::read_to_string(self.path("data/a.toml")).unwrap_or_default()
    }
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(30)).unwrap()
}

fn press(host: &Host, name: &str) {
    host.press(key_code(name).unwrap());
}

fn page(host: &Host) -> String {
    host.page(0).map_or_else(String::new, |p| p.1.to_string())
}

fn wait(host: &Host, what: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    while !page(host).contains(what) {
        assert!(Instant::now() < end, "{}", page(host));
        thread::yield_now();
    }
}

const LIST: &str = r#"{
    { key = "volume", label = "Volume", type = "slider", min = 0, max = 1, step = 0.1, default = 0.2 },
    { key = "night", type = "toggle", default = false },
    { key = "style", label = "Style", type = "choice", values = { "a", "b" }, default = "a" },
}"#;

#[test]
fn page_keys_callback_and_saved_values() {
    let s = Scripts::new();
    s.script(&format!(
        "ctx.key('Left', function() ctx.log('own') end)
         ctx.settings({LIST}, function(key, value)
             ctx.log(`{{key}}={{value}} {{ctx.store.get(key) == value}}`)
         end)"
    ));
    let (host, rx) = s.start(true);
    let hint = "{key:Up}/{key:Down} choose, {key:Left}/{key:Right} change";
    assert_eq!(
        page(&host),
        format!("> Volume  0.2\n  night   off\n  Style   a\n{hint}")
    );
    // Nothing is stored for what was only shown.
    assert_eq!(s.data(), "");
    press(&host, "Right");
    assert_eq!(next(&rx), "[a] volume=0.3 true");
    // Shown and saved once the function has returned.
    wait(&host, "> Volume  0.3\n");
    let end = Instant::now() + Duration::from_secs(10);
    while s.data() != "volume = 0.3\n" {
        assert!(Instant::now() < end, "{}", s.data());
        thread::yield_now();
    }
    // The end of a slider: no change, no call.
    for _ in 0..3 {
        press(&host, "Left");
    }
    for value in ["0.2", "0.1", "0"] {
        assert_eq!(next(&rx), format!("[a] volume={value} true"));
    }
    press(&host, "Left");
    press(&host, "Up");
    wait(&host, "> Style");
    press(&host, "Right");
    assert_eq!(next(&rx), "[a] style=b true");
    press(&host, "Right");
    assert_eq!(next(&rx), "[a] style=a true");
    press(&host, "Down");
    press(&host, "Down");
    press(&host, "Left");
    assert_eq!(next(&rx), "[a] night=true true");
    wait(&host, "> night   on\n");
}

#[test]
fn closed_page_leaves_the_keys_to_the_script() {
    let s = Scripts::new();
    s.script(&format!(
        "ctx.key('Right', function() ctx.log('own') end) ctx.settings({LIST})"
    ));
    let (host, rx) = s.start(false);
    press(&host, "Right");
    assert_eq!(next(&rx), "[a] own");
    assert!(page(&host).starts_with("> Volume  0.2\n"));
    let code = key_code("Up").unwrap();
    assert!(host.keys()[usize::from(code / 64)] & (1 << (code % 64)) != 0);
}

#[test]
fn store_and_page_agree() {
    let s = Scripts::new();
    s.file("data/a.toml", "volume = 7\nnight = 'yes'\nstyle = 'b'\n");
    s.script(&format!(
        r#"
        local function read()
            ctx.log(`{{ctx.store.get("volume")}} {{ctx.store.get("night")}} {{ctx.store.get("style")}}`)
        end
        ctx.settings({LIST})
        read()
        ctx.store.set("volume", 0.68)
        ctx.store.set("night", true)
        ctx.store.set("style", nil)
        read()
        for key, bad in {{ volume = 2, night = 1, style = "c" }} do
            assert(not pcall(ctx.store.set, key, bad))
        end
        read()
        "#
    ));
    let (host, rx) = s.start(true);
    assert_eq!(next(&rx), "[a] 0.2 false b");
    assert_eq!(next(&rx), "[a] 0.7 true a");
    assert_eq!(next(&rx), "[a] 0.7 true a");
    assert!(page(&host).starts_with("> Volume  0.7\n  night   on\n  Style   a\n"));
    assert_eq!(s.data(), "night = true\nvolume = 0.7\n");
}

#[test]
fn bad_lists() {
    let s = Scripts::new();
    s.script(
        r#"
        local function try(list)
            local ok, problem = pcall(ctx.settings, list)
            ctx.log(if ok then "ok" else tostring(problem))
        end
        local function slider(t)
            local s = { key = "k", type = "slider", min = 0, max = 1, step = 0.5, default = 0 }
            for k, v in t do s[k] = v end
            return { s }
        end
        try({})
        try({ 1 })
        try({ { key = "", type = "toggle", default = true } })
        try({ { key = "k", type = "knob", default = true } })
        try({ { key = "k", type = "toggle", default = 1 } })
        try({ { key = "k", type = "toggle", default = true, min = 1 } })
        try({ { key = "k", type = "toggle", default = true }, { key = "k", type = "toggle", default = true } })
        try(slider({ max = 0 }))
        try(slider({ step = 0 }))
        try(slider({ min = 0/0 }))
        try(slider({ step = 0.00001 }))
        try(slider({ default = 2 }))
        try(slider({ default = 0.3 }))
        try(slider({ label = string.rep("x", 49) }))
        try({ { key = "k", type = "choice", values = { "a", "a" }, default = "a" } })
        try({ { key = "k", type = "choice", values = { "a" }, default = "b" } })
        try({ { key = "k", type = "choice", values = {}, default = "b" } })
        local many = {}
        for i = 1, 33 do many[i] = { key = `k{i}`, type = "toggle", default = true } end
        try(many)
        try(slider({}))
        try(slider({}))
        "#,
    );
    let (_host, rx) = s.start(true);
    for part in [
        "1 to 32 entries",
        "must be a table",
        "key must be",
        "type must be",
        "true or false",
        "unknown field \"min\"",
        "there twice",
        "min must be below",
        "step must be above",
        "min must be a finite",
        "10000 steps",
        "outside",
        "number of steps",
        "label must be",
        "there twice",
        "not one of",
        "values must be a list",
        "1 to 32 entries",
        "ok",
        "already",
    ] {
        let line = next(&rx);
        assert!(line.contains(part), "{part}: {line}");
    }
}

#[test]
fn long_text_and_long_lists_fit_the_page() {
    let s = Scripts::new();
    s.script(
        r#"
        local list = {}
        for i = 1, 32 do list[i] = { key = `k{i}`, type = "toggle", default = false } end
        ctx.settings(list)
        ctx.overlay.text(string.rep(string.rep("x", 100) .. "\n", 40))
        "#,
    );
    let (host, _rx) = s.start(true);
    let shown = page(&host);
    assert!(shown.len() <= 4096 && shown.lines().count() <= 40);
    assert!(shown.contains("x\n...\n\n> k1 ") && shown.ends_with("(1 of 32)"));
    // Three rows are left, and they follow the selected one.
    for _ in 0..3 {
        press(&host, "Down");
    }
    wait(&host, "> k4 ");
    assert!(!page(&host).contains("k3 ") && page(&host).ends_with("(4 of 32)"));
}

#[test]
fn reload_keeps_the_values_and_the_line() {
    let s = Scripts::new();
    s.script(&format!("ctx.settings({LIST})"));
    let (host, rx) = s.start(true);
    press(&host, "Down");
    press(&host, "Right");
    wait(&host, "> night   on");
    s.script(&format!("ctx.settings({LIST}) local _changed = true"));
    assert_eq!(next(&rx), "[a] script reloaded");
    assert!(page(&host).contains("> night   on"));
}

#[test]
fn documentation_settings_example() {
    let s = Scripts::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let section = doc.split("## Settings page").nth(1).unwrap();
    let block = |language: &str| {
        let after = section.split(&format!("```{language}\n")).nth(1).unwrap();
        after.split("```").next().unwrap()
    };
    s.file("a/main.luau", block("luau"));
    let (host, _rx) = s.start(true);
    // The document shows the default keys.
    let mut shown = page(&host);
    for (tag, key) in [("Up", "I"), ("Down", "K"), ("Left", "J"), ("Right", "L")] {
        shown = shown.replace(&format!("{{key:{tag}}}"), key);
    }
    assert_eq!(shown, block("text").trim_end());
}
