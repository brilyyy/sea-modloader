use sea_script::{Event, Host, MatchInfo, Score};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    thread::{self, ThreadId},
    time::Duration,
};
use tempfile::TempDir;

struct Scripts(TempDir);

impl Scripts {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn write(&self, id: &str, source: &str) {
        let folder = self.0.path().join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("main.luau"), source).unwrap();
    }

    fn mods(&self, ids: &[&str]) -> Vec<(String, PathBuf)> {
        ids.iter()
            .map(|id| (id.to_string(), self.0.path().join(id)))
            .collect()
    }

    fn start(&self, ids: &[&str]) -> (Option<Host>, Receiver<(ThreadId, String)>) {
        let (tx, rx) = mpsc::channel();
        let host = Host::start(
            self.mods(ids),
            &[],
            &self.0.path().join("data"),
            move |message| {
                tx.send((thread::current().id(), message.to_string()))
                    .unwrap();
            },
        )
        .unwrap();
        (host, rx)
    }
}

fn next(rx: &Receiver<(ThreadId, String)>) -> String {
    rx.recv_timeout(Duration::from_secs(5)).unwrap().1
}

fn event() -> Event {
    Event {
        path: "common/test.bin".into(),
        len: 42,
        replaced: true,
    }
}

#[test]
fn mod_order_and_isolation_skip_failed_module() {
    let scripts = Scripts::new();
    scripts.write(
        "z",
        r#"
        shared = "z"
        return {init = function(ctx)
            ctx.log(shared)
            ctx.on("file_loaded", function() ctx.log(shared) end)
        end}
        "#,
    );
    scripts.write(
        "broken",
        r#"
        return {init = function(ctx)
            ctx.on("file_loaded", function() ctx.log("bad callback") end)
            error("bad init")
        end}
        "#,
    );
    scripts.write(
        "a",
        r#"
        assert(shared == nil)
        shared = "a"
        return {init = function(ctx)
            ctx.log(shared)
            ctx.on("file_loaded", function() ctx.log(shared) end)
        end}
        "#,
    );
    scripts.write("inactive", "error('inactive')");
    let (host, rx) = scripts.start(&["z", "missing", "broken", "a"]);
    assert_eq!(next(&rx), "[z] z");
    let error = next(&rx);
    assert!(error.starts_with("[broken]") && error.contains("bad init"));
    assert_eq!(next(&rx), "[a] a");
    assert!(host.unwrap().try_emit(event()));
    assert_eq!(next(&rx), "[z] z");
    assert_eq!(next(&rx), "[a] a");
}

#[test]
fn no_subscribers_and_sandbox() {
    let scripts = Scripts::new();
    assert!(scripts.start(&["missing"]).0.is_none());
    scripts.write(
        "sandbox",
        r#"
        assert(io == nil)
        assert(os == nil or os.execute == nil)
        assert(loadstring == nil)
        assert(print == nil and warn == nil)
        return {init = function(ctx)
            assert(not pcall(function() table.insert = nil end))
            assert(not pcall(function() ctx.on("tick", function() end) end))
            ctx.log("sandbox ok")
        end}
        "#,
    );
    let (host, rx) = scripts.start(&["sandbox"]);
    // A later version of the script may subscribe.
    assert!(host.is_some());
    assert_eq!(next(&rx), "[sandbox] sandbox ok");
}

#[test]
fn callbacks_survive_error_timeout_and_oom() {
    let scripts = Scripts::new();
    scripts.write(
        "callbacks",
        r#"
        return {init = function(ctx)
            ctx.log("init")
            ctx.on("file_loaded", function() error("callback failed") end)
            ctx.on("file_loaded", function() while true do end end)
            ctx.on("file_loaded", function() buffer.create(64 * 1024 * 1024) end)
            ctx.on("file_loaded", function(event)
                assert(event.path == "common/test.bin")
                assert(event.len == 42 and event.replaced)
                ctx.log("file received")
            end)
        end}
        "#,
    );
    let (host, rx) = scripts.start(&["callbacks"]);
    let (worker, message) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(message, "[callbacks] init");
    assert_ne!(worker, thread::current().id());
    assert!(host.unwrap().try_emit(event()));
    assert!(next(&rx).contains("callback failed"));
    assert!(next(&rx).contains("budget exceeded"));
    assert!(next(&rx).to_lowercase().contains("memory"));
    let (callback_thread, message) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(callback_thread, worker);
    assert_eq!(message, "[callbacks] file received");
}

#[test]
fn garbage_after_oom_is_freed() {
    let scripts = Scripts::new();
    scripts.write(
        "hog",
        r#"
        return {init = function(ctx)
            local calls = 0
            ctx.on("file_loaded", function()
                calls += 1
                if calls == 1 then
                    local t = {}
                    while true do t[#t + 1] = buffer.create(1024 * 1024) end
                elseif calls <= 100 then
                    local s = string.rep("y", 64 * 1024) .. calls
                    if calls == 100 then ctx.log("recovered " .. #s) end
                end
            end)
        end}
        "#,
    );
    let (host, rx) = scripts.start(&["hog"]);
    let host = host.unwrap();
    for _ in 0..100 {
        assert!(host.try_emit(event()));
    }
    assert!(next(&rx).contains("not enough memory"));
    assert_eq!(next(&rx), "[hog] recovered 65539");
}

#[test]
fn log_cap() {
    let scripts = Scripts::new();
    scripts.write(
        "spam",
        r#"
        return {init = function(ctx)
            for i = 1, 110 do ctx.log(string.rep("x", 2048)) end
        end}
        "#,
    );
    let (_host, rx) = scripts.start(&["spam"]);
    for _ in 0..100 {
        assert_eq!(next(&rx), format!("[spam] {}", "x".repeat(1024)));
    }
    assert_eq!(next(&rx), "[spam] log limit reached");
    assert!(rx.try_recv().is_err());
}

#[test]
fn full_queue_returns_immediately() {
    let scripts = Scripts::new();
    scripts.write(
        "queue",
        r#"
        return {init = function(ctx)
            ctx.on("file_loaded", function() ctx.log("received") end)
        end}
        "#,
    );
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (log_tx, log_rx) = mpsc::channel();
    let first = std::cell::Cell::new(true);
    let host = Host::start(
        scripts.mods(&["queue"]),
        &[],
        &scripts.0.path().join("data"),
        move |message| {
            if first.replace(false) {
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            log_tx.send(message.to_string()).unwrap();
        },
    )
    .unwrap()
    .unwrap();
    assert!(host.try_emit(event()));
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    for _ in 0..256 {
        assert!(host.try_emit(event()));
    }
    assert!(!host.try_emit(event()));
    release_tx.send(()).unwrap();
    drop(host);
    assert!(log_rx.try_iter().any(|line| line.contains("dropped 1")));
}

#[test]
fn documentation_example() {
    let scripts = Scripts::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let example = doc
        .split("```luau\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let replacement = content(&scripts, "example");
    scripts.write("example", example);
    let (host, rx) = scripts.start(&["example"]);
    assert_eq!(next(&rx), "[example] ready");
    let host = host.unwrap();
    assert_eq!(top(&host, "asset/model/ball/ball.ftex"), Some(replacement));
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[example] common/test.bin (42 bytes)");
}

fn content(scripts: &Scripts, id: &str) -> PathBuf {
    let folder = scripts.0.path().join(id).join("content");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("ball.ftex");
    fs::write(&path, b"ball").unwrap();
    path
}

#[test]
fn rewrite_priority_removal_and_callback_error() {
    let scripts = Scripts::new();
    let first = content(&scripts, "first");
    let second = content(&scripts, "second");
    content(&scripts, "broken");
    scripts.write(
        "broken",
        r#"
        return {init = function(ctx)
            ctx.rewrite("asset/ball.ftex", "content/ball.ftex")
            error("bad init")
        end}
    "#,
    );
    scripts.write(
        "first",
        r#"
        return {init = function(ctx)
            ctx.rewrite("Asset/ball.ftex", "content/ball.ftex")
            ctx.on("file_loaded", function()
                ctx.rewrite("ASSET\\BALL.FTEX", nil)
                ctx.rewrite("new/file", "content\\ball.ftex")
                error("after change")
            end)
        end}
    "#,
    );
    scripts.write(
        "second",
        r#"
        return {init = function(ctx)
            ctx.rewrite("asset/ball.ftex", "content/ball.ftex")
        end}
    "#,
    );
    let (host, rx) = scripts.start(&["broken", "first", "second"]);
    let host = host.unwrap();
    assert!(host.listens());
    assert!(next(&rx).contains("bad init"));
    assert_eq!(top(&host, "ASSET\\BALL.FTEX"), Some(first.clone()));
    assert!(top(&host, "new/file").is_none());
    assert!(host.try_emit(event()));
    assert!(next(&rx).contains("after change"));
    assert_eq!(top(&host, "asset/ball.ftex"), Some(second));
    assert_eq!(top(&host, "NEW\\FILE"), Some(first));
}

#[test]
fn rewrite_only_and_invalid_paths() {
    let scripts = Scripts::new();
    let path = content(&scripts, "rules");
    fs::write(scripts.0.path().join("rules/outside"), b"outside").unwrap();
    scripts.write("rules", r#"
        return {init = function(ctx)
            for _, source in {"", ".", "/", "/absolute", "\\absolute", "C:/absolute",
                "../x", "a/../b", "a.CpK", "a.cpk/", string.rep("a", 512), "x\0y"} do
                local ok, err = pcall(ctx.rewrite, source, "content/ball.ftex")
                assert(not ok and string.find(tostring(err), "source"), source)
                assert(not pcall(ctx.rewrite, source, nil))
            end
            for _, target in {"content", "content/", "content/.", "content/../outside",
                "content//ball.ftex", "content/./ball.ftex", "outside", "/content/ball.ftex",
                "C:/content/ball.ftex", "content/missing", "content/ball.ftex\0", "content/ball.ftex:stream"} do
                local ok, err = pcall(ctx.rewrite, "asset/ball.ftex", target)
                assert(not ok and string.find(tostring(err), "target"), target)
            end
            ctx.rewrite("asset/ball.ftex", "content/ball.ftex")
            ctx.rewrite("ASSET\\BALL.FTEX", "content/ball.ftex")
        end}
    "#);
    let (host, rx) = scripts.start(&["rules"]);
    let host = host.unwrap_or_else(|| panic!("{}", next(&rx)));
    assert!(!host.listens());
    assert!(!host.try_emit(event()));
    assert_eq!(top(&host, "asset/ball.ftex"), Some(path));
}

#[test]
fn rewrite_bulk_and_cap() {
    let scripts = Scripts::new();
    let path = content(&scripts, "bulk");
    scripts.write(
        "bulk",
        r#"
        return {init = function(ctx)
            local count = 0
            local function add()
                for i = 1, 100 do
                    count += 1
                    ctx.rewrite("asset/" .. count, "content/ball.ftex")
                end
            end
            add()
            ctx.on("file_loaded", function()
                if count < 10000 then
                    add()
                else
                    assert(not pcall(ctx.rewrite, "overflow", "content/ball.ftex"))
                    ctx.rewrite("asset/1", "content/ball.ftex")
                    ctx.rewrite("asset/1", nil)
                    ctx.rewrite("overflow", "content/ball.ftex")
                    error("cap checked")
                end
            end)
        end}
    "#,
    );
    let (host, rx) = scripts.start(&["bulk"]);
    let host = host.unwrap_or_else(|| panic!("{}", next(&rx)));
    assert_eq!(top(&host, "asset/100"), Some(path.clone()));
    for _ in 0..100 {
        assert!(host.try_emit(event()));
    }
    assert!(next(&rx).contains("cap checked"));
    assert_eq!(top(&host, "asset/10000"), Some(path.clone()));
    assert_eq!(top(&host, "overflow"), Some(path));
    assert!(top(&host, "asset/1").is_none());
}

#[test]
fn rewrite_ten_thousand_in_init() {
    let scripts = Scripts::new();
    let path = content(&scripts, "many");
    scripts.write(
        "many",
        r#"
        return {init = function(ctx)
            for i = 1, 10000 do ctx.rewrite("asset/" .. i, "content/ball.ftex") end
        end}
    "#,
    );
    let start = std::time::Instant::now();
    let (host, rx) = scripts.start(&["many"]);
    let host = host.unwrap_or_else(|| panic!("{}", next(&rx)));
    println!("10,000 rules: {:?}", start.elapsed());
    assert_eq!(top(&host, "asset/10000"), Some(path));
}

#[cfg(unix)]
#[test]
fn rewrite_follows_symlinked_content() {
    let scripts = Scripts::new();
    content(&scripts, "real");
    scripts.write(
        "link",
        r#"return {init = function(ctx) ctx.rewrite("a", "content/ball.ftex") end}"#,
    );
    let link = scripts.0.path().join("link/content");
    std::os::unix::fs::symlink(scripts.0.path().join("real/content"), &link).unwrap();
    let (host, _rx) = scripts.start(&["link"]);
    assert_eq!(top(&host.unwrap(), "a"), Some(link.join("ball.ftex")));
}

fn chosen(home: u32) -> MatchInfo {
    MatchInfo {
        home: Some(home),
        away: Some(107),
        tournament: Some(17),
        stadium: Some(54),
        ..MatchInfo::default()
    }
}

fn wait_until(done: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(5), "timed out");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn match_info_only_payload_and_error() {
    let scripts = Scripts::new();
    scripts.write(
        "match",
        r#"
        return {init = function(ctx)
            ctx.on("match_info", function() error("first failed") end)
            ctx.on("match_info", function(m)
                if m.stadium == nil then
                    assert(m.home == nil and m.away == nil and m.tournament == nil)
                    ctx.log("empty")
                else
                    ctx.log(`{m.home} {m.away} {m.tournament} {m.stadium}`)
                end
            end)
        end}
        "#,
    );
    let (host, rx) = scripts.start(&["match"]);
    let host = host.unwrap();
    assert!(host.listens_match() && !host.listens());
    assert!(!host.try_emit(event()));
    host.emit_match(chosen(101));
    let error = next(&rx);
    assert!(
        error.starts_with("[match] match_info: ") && error.contains("first failed"),
        "{error}"
    );
    assert_eq!(next(&rx), "[match] 101 107 17 54");
    host.emit_match(MatchInfo::default());
    assert!(next(&rx).contains("first failed"));
    assert_eq!(next(&rx), "[match] empty");
}

#[test]
fn match_info_stage_and_kits() {
    let scripts = Scripts::new();
    scripts.write(
        "match",
        r#"return {init = function(ctx)
            ctx.on("match_info", function(m)
                ctx.log(`{m.leg} {m.stage} {m.home_kit} {m.away_kit} {m.home_gk_kit} {m.away_gk_kit}`)
            end)
        end}"#,
    );
    let (host, rx) = scripts.start(&["match"]);
    let host = host.unwrap();
    host.emit_match(chosen(101));
    assert_eq!(next(&rx), "[match] nil nil nil nil nil nil");
    host.emit_match(MatchInfo {
        leg: Some(1),
        stage: Some(53),
        home_kit: Some(1),
        away_kit: Some(2),
        home_gk_kit: Some(3),
        away_gk_kit: Some(4),
        ..chosen(101)
    });
    assert_eq!(next(&rx), "[match] 1 53 1 2 3 4");
}

#[test]
fn file_loaded_only_ignores_match_info() {
    let scripts = Scripts::new();
    scripts.write(
        "files",
        r#"return {init = function(ctx)
            ctx.on("file_loaded", function() ctx.log("file") end)
        end}"#,
    );
    let (host, rx) = scripts.start(&["files"]);
    let host = host.unwrap();
    assert!(host.listens() && !host.listens_match());
    host.emit_match(chosen(101));
    assert!(host.try_emit(event()));
    drop(host);
    assert_eq!(
        rx.try_iter().map(|(_, line)| line).collect::<Vec<_>>(),
        ["[files] file"]
    );
}

#[test]
fn latest_match_info_survives_a_full_queue() {
    let scripts = Scripts::new();
    scripts.write(
        "queue",
        r#"
        return {init = function(ctx)
            ctx.on("file_loaded", function() ctx.log("file") end)
            ctx.on("match_info", function(m) ctx.log(`match {m.home}`) end)
        end}
        "#,
    );
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (log_tx, log_rx) = mpsc::channel();
    let first = std::cell::Cell::new(true);
    let host = Host::start(
        scripts.mods(&["queue"]),
        &[],
        &scripts.0.path().join("data"),
        move |message| {
            if first.replace(false) {
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            log_tx.send(message.to_string()).unwrap();
        },
    )
    .unwrap()
    .unwrap();
    assert!(host.try_emit(event()));
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    for _ in 0..256 {
        assert!(host.try_emit(event()));
    }
    host.emit_match(chosen(1));
    host.emit_match(chosen(2));
    release_tx.send(()).unwrap();
    drop(host);
    let lines: Vec<_> = log_rx.try_iter().collect();
    assert_eq!(lines[..2], ["[queue] file", "[queue] match 2"]);
    assert_eq!(lines.iter().filter(|l| l.contains("match")).count(), 1);
    // The lost wake-up is not a dropped file_loaded event.
    assert!(!lines.iter().any(|l| l.contains("dropped")));
}

#[test]
fn documentation_match_info_example() {
    let scripts = Scripts::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let example = doc
        .split("```luau\n")
        .nth(2)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let replacement = content(&scripts, "example");
    scripts.write("example", example);
    let host = scripts.start(&["example"]).0.unwrap();
    let path = "asset/model/ball/ball.ftex";
    host.emit_match(chosen(101));
    wait_until(|| top(&host, path) == Some(replacement.clone()));
    host.emit_match(MatchInfo::default());
    wait_until(|| top(&host, path).is_none());
}

fn goals(home: u32, period: &'static str, minute: Option<u32>) -> Score {
    Score {
        home: Some(home),
        away: Some(0),
        period: Some(period),
        minute,
        ..Score::default()
    }
}

const REPORT: &str = r#"ctx.on("score", function(s)
    ctx.log(`{s.home}-{s.away} {s.home_penalties}-{s.away_penalties} {s.period} {s.minute}`)
end)"#;

#[test]
fn score_payload_and_nils() {
    let scripts = Scripts::new();
    scripts.write(
        "score",
        &format!("return {{init = function(ctx) {REPORT} end}}"),
    );
    let (host, rx) = scripts.start(&["score"]);
    let host = host.unwrap();
    assert!(host.listens_score() && !host.listens_match() && !host.listens());
    host.emit_score(goals(2, "first_half", Some(45)));
    assert_eq!(next(&rx), "[score] 2-0 nil-nil first_half 45");
    host.emit_score(Score {
        home_penalties: Some(4),
        away_penalties: Some(1),
        ..goals(3, "finished", None)
    });
    assert_eq!(next(&rx), "[score] 3-0 4-1 finished nil");
    host.emit_score(Score::default());
    assert_eq!(next(&rx), "[score] nil-nil nil-nil nil nil");
}

#[test]
fn latest_score_survives_a_busy_script() {
    let scripts = Scripts::new();
    scripts.write(
        "busy",
        &format!("return {{init = function(ctx) ctx.on('file_loaded', function() ctx.log('file') end) {REPORT} end}}"),
    );
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (log_tx, log_rx) = mpsc::channel();
    let first = std::cell::Cell::new(true);
    let host = Host::start(
        scripts.mods(&["busy"]),
        &[],
        &scripts.0.path().join("data"),
        move |message| {
            if first.replace(false) {
                entered_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            log_tx.send(message.to_string()).unwrap();
        },
    )
    .unwrap()
    .unwrap();
    assert!(host.try_emit(event()));
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    host.emit_score(goals(1, "first_half", Some(1)));
    host.emit_score(goals(2, "first_half", Some(2)));
    release_tx.send(()).unwrap();
    drop(host);
    let lines: Vec<_> = log_rx.try_iter().collect();
    assert_eq!(lines, ["[busy] file", "[busy] 2-0 nil-nil first_half 2"]);
}

#[test]
fn documentation_score_example() {
    let scripts = Scripts::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let example = doc
        .split("```luau\n")
        .nth(3)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    scripts.write("example", example);
    let host = scripts.start(&["example"]).0.unwrap();
    let text = || host.page(0).map(|(_, text)| text.to_string());
    host.emit_score(goals(2, "second_half", Some(67)));
    wait_until(|| text().as_deref() == Some("2 - 0  67'"));
    host.emit_score(Score::default());
    wait_until(|| text().is_none());
}

/// The file the game would get first.
fn top(host: &Host, path: &str) -> Option<PathBuf> {
    host.overrides(path)
        .into_iter()
        .next()
        .map(|(_, file)| file)
}

/// As some editors on Windows save a file.
#[test]
fn byte_order_mark_and_crlf() {
    let scripts = Scripts::new();
    let text = "\u{feff}return {\r\n    init = function(ctx)\r\n        ctx.log('ready')\r\n    end,\r\n}\r\n";
    scripts.write("bom", text);
    let (_host, log) = scripts.start(&["bom"]);
    let (_, line) = log.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(line, "[bom] ready");
}

#[test]
fn first_mod_of_the_documents() {
    for text in [
        include_str!("../../../README.md"),
        include_str!("../../../docs/GUIDE.md"),
    ] {
        first_mod(text);
    }
}

fn first_mod(text: &str) {
    let scripts = Scripts::new();
    let example = text
        .split("```luau\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    scripts.write("example", example);
    let host = scripts.start(&["example"]).0.unwrap();
    let decided = |home| {
        let rules = host.game_rules(&sea_script::Committed {
            home,
            away: 107,
            tournament: None,
            stadium: 29,
            season: 0,
            stage: None,
            choice: 2,
            time: 0,
        });
        rules.iter().flatten().count()
    };
    // Night, snow and the winter that snow needs.
    assert_eq!((decided(101), decided(102)), (3, 0));
    host.emit_score(goals(2, "second_half", Some(67)));
    wait_until(|| host.page(0).is_some_and(|(_, text)| &*text == "2 - 0"));
}
