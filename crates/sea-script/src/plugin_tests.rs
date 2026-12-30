//! The plugin thread and the merge with scripts, with closures in place of DLLs.

use super::*;
use std::sync::mpsc::Receiver;

const WAIT: Duration = Duration::from_secs(5);

struct Fake<F>(Rc<Native>, F);

impl<F: FnMut(&Native, PluginEvent) -> bool> Receive for Fake<F> {
    fn receive(&mut self, event: PluginEvent) -> bool {
        (self.1)(&self.0, event)
    }
}

fn boxed(
    native: &Rc<Native>,
    handler: impl FnMut(&Native, PluginEvent) -> bool + 'static,
) -> Option<Box<dyn Receive>> {
    Some(Box::new(Fake(native.clone(), handler)))
}

struct Mods(tempfile::TempDir);

impl Mods {
    fn new(ids: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for id in ids {
            let content = dir.path().join(id).join("content/dir");
            fs::create_dir_all(&content).unwrap();
            fs::write(content.join("mounted"), id).unwrap();
            for name in ["one", "two"] {
                fs::write(content.with_file_name(name), name).unwrap();
            }
        }
        Self(dir)
    }

    fn file(&self, id: &str, name: &str) -> PathBuf {
        self.0.path().join(id).join("content").join(name)
    }

    fn host(&self, ids: &[&str], native: &[&str]) -> (Host, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let mods = ids
            .iter()
            .map(|id| (id.to_string(), self.0.path().join(id)))
            .collect();
        let native: Vec<_> = native.iter().map(|id| id.to_string()).collect();
        let log = move |line: &str| drop(tx.send(line.to_string()));
        let host = Host::start(mods, &native, &self.0.path().join("data"), log);
        (host.unwrap().unwrap(), rx)
    }
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(WAIT).expect("no event")
}

fn info(home: u32) -> MatchInfo {
    MatchInfo {
        home: Some(home),
        ..MatchInfo::default()
    }
}

fn file(path: &str) -> Event {
    Event {
        path: path.into(),
        len: 1,
        replaced: false,
    }
}

#[test]
fn script_comes_before_plugin_within_a_mod_and_mod_order_holds() {
    let mods = Mods::new(&["a", "b"]);
    fs::write(
        mods.0.path().join("b/main.luau"),
        r#"return {init = function(ctx)
            ctx.rewrite("x", "content/one")
            ctx.mount("content/dir", true)
            ctx.overlay.text("script")
            ctx.key("F2", function() end)
        end}"#,
    )
    .unwrap();
    let (host, _log) = mods.host(&["a", "b"], &["a", "b"]);
    let (tx, rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            native.rewrite("x", Some("content/two")).unwrap();
            native.mount("content/dir", true).unwrap();
            native.text(Some(&format!("plugin {}", native.id))).unwrap();
            native.key("F3", true).unwrap();
            // A marker: everything above is published before the next event arrives.
            let tx = tx.clone();
            boxed(native, move |native, _| {
                tx.send(native.id.clone()).unwrap();
                true
            })
        },
    )
    .unwrap();
    host.emit_match(info(1));
    assert_eq!([next(&rx), next(&rx)], ["a", "b"]);
    let paths = |name: &str| -> Vec<_> {
        let found = host.overrides(name);
        found.into_iter().map(|(_, path)| path).collect()
    };
    // Mod a has only its plugin, mod b its script first.
    assert_eq!(
        paths("x"),
        [
            mods.file("a", "two"),
            mods.file("b", "one"),
            mods.file("b", "two")
        ]
    );
    assert_eq!(paths("mounted").len(), 3);
    assert_eq!(paths("mounted")[0], mods.file("a", "dir/mounted"));
    assert_eq!(host.page_count(), 2);
    assert_eq!(&*host.page(0).unwrap().1, "plugin a");
    assert_eq!(&*host.page(1).unwrap().1, "script");
    let keys = host.keys();
    for code in [0x71, 0x72] {
        assert!(keys[usize::from(code / 64_u8)] & (1 << (code % 64)) != 0);
    }
}

#[test]
fn a_refused_plugin_publishes_nothing() {
    let mods = Mods::new(&["a", "b"]);
    let (host, _log) = mods.host(&["a", "b"], &["a", "b"]);
    let (tx, rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            native.text(Some(&native.id)).unwrap();
            if native.id == "a" {
                return None;
            }
            let tx = tx.clone();
            boxed(native, move |_, _| {
                tx.send("event".into()).unwrap();
                true
            })
        },
    )
    .unwrap();
    host.emit_match(info(1));
    next(&rx);
    assert_eq!(host.page_count(), 2);
    assert!(host.page(1).unwrap().1.starts_with("a: did not load\n"));
    assert_eq!(host.failed_plugins(), ["a".into()]);
    assert_eq!(&*host.page(0).unwrap().0, "b");
}

#[test]
fn a_blocked_plugin_keeps_a_bounded_queue_and_the_latest_match() {
    let mods = Mods::new(&["a"]);
    fs::write(
        mods.0.path().join("a/main.luau"),
        r#"return {init = function(ctx) ctx.on("match_info", function(m) ctx.log(`script {m.home}`) end) end}"#,
    )
    .unwrap();
    let (host, log) = mods.host(&["a"], &["a"]);
    let (tx, rx) = mpsc::channel();
    let (release, gate) = mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    let dropped = Arc::new(Mutex::new(Vec::new()));
    let lines = dropped.clone();
    host.start_plugins(
        move |line| lines.lock().unwrap().push(line.to_string()),
        move |native| {
            let (tx, gate) = (tx.clone(), gate.clone());
            boxed(native, move |_, event| {
                match event {
                    PluginEvent::FileLoaded(file) if file.path == "block" => {
                        tx.send("blocked".into()).unwrap();
                        gate.lock().unwrap().recv().unwrap();
                    }
                    PluginEvent::MatchInfo(m) => tx.send(format!("match {:?}", m.home)).unwrap(),
                    PluginEvent::FileLoaded(file) if file.path == "end" => {
                        tx.send("end".into()).unwrap()
                    }
                    _ => {}
                }
                true
            })
        },
    )
    .unwrap();
    while !host.listens() {
        thread::yield_now();
    }
    assert!(host.try_emit(file("block")));
    assert_eq!(next(&rx), "blocked");
    // Neither the game nor the script waits.
    let sent = (0..QUEUE_CAPACITY + 10)
        .filter(|_| host.try_emit(file("f")))
        .count();
    assert_eq!(sent, QUEUE_CAPACITY);
    for home in 1..=3 {
        host.emit_match(info(home));
    }
    while !next(&log).ends_with("script 3") {}
    release.send(()).unwrap();
    // Only the latest state, although its wake-up did not fit.
    assert_eq!(next(&rx), "match Some(3)");
    while !host.try_emit(file("end")) {
        thread::yield_now();
    }
    assert_eq!(next(&rx), "end");
    let lines = dropped.lock().unwrap();
    assert_eq!(*lines, ["sea-plugins dropped 10 file events"]);
}

#[test]
fn a_panic_or_a_stop_ends_events_for_that_plugin_only() {
    let mods = Mods::new(&["panic", "stop", "good"]);
    let ids = ["panic", "stop", "good"];
    let (host, _log) = mods.host(&ids, &ids);
    let (tx, rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            native.key("F5", true).unwrap();
            let tx = tx.clone();
            boxed(native, move |native, event| {
                let PluginEvent::Key(name) = event else {
                    return true;
                };
                assert_eq!(name, "F5");
                tx.send(native.id.clone()).unwrap();
                assert_ne!(native.id, "panic", "boom");
                native.id != "stop"
            })
        },
    )
    .unwrap();
    while !host.listens() {
        thread::yield_now();
    }
    // Not bound by anyone.
    host.press(0x41);
    host.press(0x74);
    assert_eq!([next(&rx), next(&rx), next(&rx)], ids);
    host.press(0x74);
    assert_eq!(next(&rx), "good");
}

#[test]
fn timer_repeats_and_stops() {
    let mods = Mods::new(&["a"]);
    let (host, _log) = mods.host(&["a"], &["a"]);
    let (tx, rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            for bad in [0.0, 0.09, f64::NAN, f64::INFINITY, 1e9] {
                assert!(native.timer(Some(bad)).is_err());
            }
            native.timer(Some(0.1)).unwrap();
            let tx = tx.clone();
            let mut ticks = 0;
            boxed(native, move |native, event| {
                if matches!(event, PluginEvent::Timer) {
                    ticks += 1;
                    tx.send(ticks.to_string()).unwrap();
                    if ticks == 2 {
                        native.timer(None).unwrap();
                    }
                }
                true
            })
        },
    )
    .unwrap();
    assert_eq!([next(&rx), next(&rx)], ["1", "2"]);
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
}

#[test]
fn services_keep_the_script_limits() {
    let mods = Mods::new(&["a"]);
    fs::write(mods.0.path().join("a/config.toml"), "n = 1").unwrap();
    let (host, _log) = mods.host(&["a"], &["a"]);
    let (tx, rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            assert_eq!(native.config().unwrap(), "n = 1");
            assert!(native.rewrite("a.cpk", Some("content/one")).is_err());
            assert!(native.rewrite("x", Some("../one")).is_err());
            assert!(native.mount("content", true).is_err());
            assert!(native.text(Some(&"x".repeat(4097))).is_err());
            assert!(native.key("Esc", true).is_err());
            tx.send("done".into()).unwrap();
            None
        },
    )
    .unwrap();
    assert_eq!(next(&rx), "done");
    assert!(!host.listens());
}

#[test]
fn only_listed_mods_get_a_plugin_thread() {
    let mods = Mods::new(&["a"]);
    let names = vec![("a".to_string(), mods.0.path().join("a"))];
    let data = mods.0.path().join("data");
    assert!(Host::start(names, &[], &data, |_| {}).unwrap().is_none());
}

/// A 1 x 1 PNG.
fn png(path: &std::path::Path) {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[0; 4]).unwrap();
    writer.finish().unwrap();
    fs::write(path, bytes).unwrap();
}

/// Starts plugin `ids` and runs `init` for each, then returns when their changes are published.
fn started(host: &Host, init: impl Fn(&Native) + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            init(native);
            let tx = tx.clone();
            boxed(native, move |_, _| {
                let _ = tx.send(());
                true
            })
        },
    )
    .unwrap();
    host.emit_match(info(1));
    rx.recv_timeout(WAIT).expect("no event");
}

#[test]
fn plugins_hear_of_every_change_once() {
    let mods = Mods::new(&["a"]);
    let (host, _log) = mods.host(&["a"], &["a"]);
    let (tx, rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            let tx = tx.clone();
            boxed(native, move |_, event| {
                if let PluginEvent::MatchInfo(m) = event {
                    tx.send(m).unwrap();
                }
                true
            })
        },
    )
    .unwrap();
    let mut m = info(1);
    for change in [
        |_: &mut MatchInfo| {},
        |m: &mut MatchInfo| m.stage = Some(53),
        |m: &mut MatchInfo| m.season = Some("winter"),
        |m: &mut MatchInfo| m.time = Some("night"),
        |m: &mut MatchInfo| m.weather = Some("snow"),
        |m: &mut MatchInfo| m.home_kit = Some(2),
        |m: &mut MatchInfo| m.leg = Some(1),
    ] {
        change(&mut m);
        host.emit_match(m);
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), m);
    }
    host.emit_match(m);
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
}

#[test]
fn served_leaves_out_the_asking_mod_and_keeps_the_order() {
    let mods = Mods::new(&["a", "b"]);
    // Mod a has both names, b only the old one.
    let folder = |id: &str, file: &str| match (id, file) {
        ("a", "dir/both") => "replace_cpk",
        _ => "livecpk",
    };
    let root = |id: &str, file: &str| {
        let path = mods.0.path().join(id).join(folder(id, file)).join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, id).unwrap();
        path
    };
    root("a", "dir/both");
    let both = root("b", "dir/both");
    root("a", "dir/own");
    let (host, _log) = mods.host(&["a", "b"], &["a"]);
    let roots = [("a", "replace_cpk"), ("a", "livecpk"), ("b", "livecpk")]
        .map(|(id, name)| mods.0.path().join(id).join(name));
    host.set_roots(Arc::new(sea_vfs::Vfs::new(roots.into())));
    let (tx, rx) = mpsc::channel();
    let empty = mods.file("b", "empty");
    fs::write(&empty, "").unwrap();
    host.start_plugins(
        |_| {},
        move |native| {
            native.rewrite("rule", Some("content/one")).unwrap();
            native.mount("content/dir", true).unwrap();
            assert_eq!(native.served("rule"), None);
            assert_eq!(native.served("mounted"), None);
            assert_eq!(native.served("dir/own"), None);
            tx.send(native.served("dir/both")).unwrap();
            None
        },
    )
    .unwrap();
    assert_eq!(rx.recv_timeout(WAIT).unwrap(), Some(both));

    // Another mod's rule and mount come first, a file that cannot be used is passed over.
    let (host, _log) = mods.host(&["a", "b"], &["a", "b"]);
    let (tx, rx) = mpsc::channel();
    let one = mods.file("a", "one");
    let mounted = mods.file("a", "dir/mounted");
    host.start_plugins(
        |_| {},
        move |native| {
            if native.id == "a" {
                native.rewrite("rule", Some("content/one")).unwrap();
                native.rewrite("broken", Some("content/two")).unwrap();
                fs::remove_file(native.folder.join("content/two")).unwrap();
                native.mount("content/dir", true).unwrap();
                return boxed(native, |_, _| true);
            }
            tx.send(["rule", "mounted", "broken", "x.cpk"].map(|path| native.served(path)))
                .unwrap();
            None
        },
    )
    .unwrap();
    assert_eq!(
        rx.recv_timeout(WAIT).unwrap(),
        [Some(one), Some(mounted), None, None]
    );
}

#[test]
fn page_open_follows_the_overlay() {
    static OPEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let mods = Mods::new(&["a", "b"]);
    fs::write(
        mods.0.path().join("b/main.luau"),
        r#"return {init = function(ctx)
            ctx.overlay.text("b")
            ctx.key("F5", function() ctx.log(`open {ctx.overlay.is_open()}`) end)
        end}"#,
    )
    .unwrap();
    let (host, log) = mods.host(&["a", "b"], &["a"]);
    host.set_open_page(|| OPEN.load(std::sync::atomic::Ordering::Relaxed));
    let (tx, rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            native.text(Some("a")).unwrap();
            native.key("F5", true).unwrap();
            let tx = tx.clone();
            boxed(native, move |native, event| {
                if matches!(event, PluginEvent::Key(_)) {
                    tx.send(native.page_open()).unwrap();
                }
                true
            })
        },
    )
    .unwrap();
    while !host.listens() {
        thread::yield_now();
    }
    for (open, a, b) in [(0, false, false), (1, true, false), (2, false, true)] {
        OPEN.store(open, std::sync::atomic::Ordering::Relaxed);
        host.press(0x74);
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), a);
        assert_eq!(next(&log), format!("[b] open {b}"));
    }
}

#[test]
fn images_of_plugins_and_of_the_open_page_only() {
    let mods = Mods::new(&["a"]);
    png(&mods.file("a", "a.png"));
    fs::write(
        mods.0.path().join("a/main.luau"),
        r#"return {init = function(ctx)
            ctx.overlay.image("content/a.png", {x = 0.5, page = true})
            for _, bad in {{page = 1}, {enable = 1}, {other = true}, {x = 2}} do
                assert(not pcall(ctx.overlay.image, "content/a.png", bad))
            end
        end}"#,
    )
    .unwrap();
    let (host, _log) = mods.host(&["a"], &["a"]);
    started(&host, |native| {
        let at = Placement {
            y: 0.25,
            width: Some(0.5),
            ..Placement::default()
        };
        native.image("content/a.png", Some(at)).unwrap();
        native
            .image(
                "content/a.png",
                Some(Placement {
                    enable: false,
                    ..at
                }),
            )
            .unwrap();
        native.image("content/a.png", Some(at)).unwrap();
        for bad in [
            Placement { x: 1.5, ..at },
            Placement { y: f32::NAN, ..at },
            Placement {
                width: Some(0.0),
                ..at
            },
        ] {
            assert!(native.image("content/a.png", Some(bad)).is_err());
        }
        assert!(native.image("content/one", Some(at)).is_err());
        assert!(native.image("content/../x.png", Some(at)).is_err());
        native.image("content/none.png", None).unwrap();
    });
    let images = host.images();
    let seen: Vec<_> = images
        .iter()
        .map(|s| (s.x, s.y, s.page.as_deref()))
        .collect();
    // The script's is on top of the plugin's.
    assert_eq!(seen, [(0.0, 0.25, None), (0.5, 0.0, Some("a"))]);
}

#[test]
fn wildcard_rules() {
    let mods = Mods::new(&["a", "b"]);
    fs::write(
        mods.0.path().join("a/main.luau"),
        r##"return {init = function(ctx)
            ctx.rewrite("face/*/#Win/suit.fmdl", "content/one")
            ctx.rewrite("face/2/#Win/suit.fmdl", "")
            ctx.rewrite("face/3/#Win/suit.fmdl", "content/two")
            ctx.rewrite("face/*/#Win/gone.fmdl", "content/one")
            ctx.rewrite("face/*/#Win/gone.fmdl", nil)
            for _, bad in {"face/*", "face/a*/x", "face/*a/x", "*/*/x"} do
                assert(not pcall(ctx.rewrite, bad, "content/one"), bad)
            end
            assert(not pcall(ctx.rewrite, "*/x", ""))
        end}"##,
    )
    .unwrap();
    let (host, _log) = mods.host(&["a", "b"], &["a", "b"]);
    started(&host, |native| {
        if native.id == "a" {
            // The script's empty rule keeps this wildcard away too.
            let source = r"FACE\*\#win\suit.fmdl";
            native.rewrite(source, Some("content/two")).unwrap();
        } else {
            native
                .rewrite("face/2/#Win/suit.fmdl", Some("content/two"))
                .unwrap();
            native
                .rewrite("face/*/#Win/suit.fmdl", Some("content/one"))
                .unwrap();
        }
    });
    let paths = |name: &str| -> Vec<_> {
        let found = host.overrides(name);
        found.into_iter().map(|(_, path)| path).collect()
    };
    let (a1, a2) = (mods.file("a", "one"), mods.file("a", "two"));
    let (b1, b2) = (mods.file("b", "one"), mods.file("b", "two"));
    assert_eq!(
        paths("face/1/#Win/suit.fmdl"),
        [a1.clone(), a2.clone(), b1.clone()]
    );
    // Not from mod a's wildcard: the next mod.
    assert_eq!(paths("face/2/#Win/suit.fmdl"), [b2, b1.clone()]);
    // An exact rule beats the wildcards of its mod.
    assert_eq!(paths("Face/3/#Win/suit.fmdl"), [a2.clone(), a1, a2, b1]);
    for name in [
        "face/#Win/suit.fmdl",
        "face/1/2/#Win/suit.fmdl",
        "face/1/#Win/gone.fmdl",
        "other/1/#Win/suit.fmdl",
    ] {
        assert!(paths(name).is_empty(), "{name}");
    }
}

fn silent_wav() -> Vec<u8> {
    let data = [0u8; 4000];
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    for field in [1u16, 1] {
        wav.extend(field.to_le_bytes());
    }
    wav.extend(8000u32.to_le_bytes());
    wav.extend(16000u32.to_le_bytes());
    for field in [2u16, 16] {
        wav.extend(field.to_le_bytes());
    }
    wav.extend(b"data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(data);
    wav
}

#[test]
fn a_plugin_has_the_score_sound_store_and_game_calls() {
    let mods = Mods::new(&["a", "b"]);
    fs::write(mods.0.path().join("a/content/s.wav"), silent_wav()).unwrap();
    fs::write(
        mods.0.path().join("a/main.luau"),
        r#"return {init = function(ctx)
            ctx.game.camera({ distance = 1.5 })
            ctx.game.video({ stage = 1 }, "movie/script.usm")
            ctx.store.set("who", "script")
        end}"#,
    )
    .unwrap();
    let (host, _log) = mods.host(&["a", "b"], &["a", "b"]);
    let voices = host.take_sounds().unwrap();
    assert!(!host.listens_score());
    let (tx, rx) = mpsc::channel();
    let score = Score {
        home: Some(2),
        ..Score::default()
    };
    // Before the plugins load: replayed to them.
    host.emit_score(score);
    host.start_plugins(
        |_| {},
        move |native| {
            if native.id == "b" {
                // Refused: what it started stops, and nothing it set is kept.
                native.store_set("k", "1").unwrap();
                native.game("camera", r#"{"height": 0.5}"#).unwrap();
                return None;
            }
            assert_eq!(native.store_get("who"), None);
            for (key, json) in [("n", "3"), ("x", "0.5"), ("s", "\"t\""), ("b", "true")] {
                native.store_set(key, json).unwrap();
                assert_eq!(native.store_get(key).as_deref(), Some(json), "{key}");
            }
            native.store_set("b", "null").unwrap();
            assert_eq!(native.store_get("b"), None);
            assert!(
                native
                    .store_set("k", "[1]")
                    .unwrap_err()
                    .contains("store takes")
            );
            assert!(native.store_set("k", "x").unwrap_err().contains("not JSON"));
            let big = format!("\"{}\"", "x".repeat(70_000));
            assert!(native.store_set("k", &big).unwrap_err().contains("64 KiB"));

            let wrong = |kind: &str, json: &str, part: &str| {
                let error = native.game(kind, json).unwrap_err();
                assert!(error.contains(part), "{kind} {json}: {error}");
            };
            wrong(
                "camera",
                r#"{"distance": 3}"#,
                "distance must be a number from 0.5 to 2",
            );
            wrong("uniform", r#"{"left": 101}"#, "from 0 to 100");
            wrong(
                "rule",
                r#"{"when": {}, "set": {"minutes": 31}}"#,
                "from 1 to 30",
            );
            wrong(
                "rule",
                r#"{"when": {}, "sett": {}}"#,
                "unknown key \"sett\"",
            );
            wrong("rule", r#"{"set": {}}"#, "");
            wrong(
                "video",
                r#"{"when": {}, "path": "../a.usm"}"#,
                "relative ASCII",
            );
            wrong("sky", "null", "unknown game call");
            wrong("camera", "nothing", "not JSON");

            let camera = r#"{"distance": 0.5, "fov": 2}"#;
            native.game("camera", camera).unwrap();
            native.game("uniform", r#"{"right": 99}"#).unwrap();
            let rule = r#"{"when": {"home": 101}, "set": {"minutes": 20}}"#;
            native.game("rule", rule).unwrap();
            for (stage, path) in [(1, "movie/plugin.usm"), (2, "movie/two.usm")] {
                let video = format!(r#"{{"when": {{"stage": {stage}}}, "path": "{path}"}}"#);
                native.game("video", &video).unwrap();
            }

            assert!(
                native
                    .sound("content/s.wav", 2.0)
                    .unwrap_err()
                    .contains("volume")
            );
            assert!(native.sound("s.wav", 1.0).unwrap_err().contains("content/"));
            let ids: Vec<_> = (0..9)
                .map(|_| native.sound("content/s.wav", 1.0).unwrap())
                .collect();
            assert!(
                native
                    .stop_sound(ids[0], 61.0)
                    .unwrap_err()
                    .contains("fade")
            );
            native.stop_sound(ids[0], 0.0).unwrap();
            // The ninth was ignored.
            native.stop_sound(ids[8], 0.0).unwrap();

            let tx = tx.clone();
            boxed(native, move |_, event| {
                match event {
                    PluginEvent::Score(score) => tx.send(format!("{:?}", score.home)).unwrap(),
                    PluginEvent::MatchInfo(m) => tx.send(format!("{:?}", m.home_kit)).unwrap(),
                    _ => {}
                }
                true
            })
        },
    )
    .unwrap();
    assert_eq!(next(&rx), "Some(2)");
    assert!(host.listens_score());
    // A kit alone is news.
    for kit in [1, 2] {
        host.emit_match(MatchInfo {
            home_kit: Some(kit),
            ..MatchInfo::default()
        });
        assert_eq!(next(&rx), format!("Some({kit})"));
    }

    let stopped: Vec<_> = voices.try_iter().map(|voice| voice.stopped()).collect();
    assert_eq!(stopped.len(), 8);
    assert_eq!(stopped.iter().filter(|&&stopped| stopped).count(), 1);
    // The script's distance, the plugin's field of view.
    assert_eq!(host.camera(), Some([1.5, 1.0, 2.0]));
    assert_eq!(host.uniform().right, Some(99));
    let decided = host.game_rules(&Committed {
        home: 101,
        away: 1,
        tournament: None,
        stadium: 1,
        season: 0,
        stage: None,
        choice: 2,
        time: 0,
    });
    let minutes = GAME_KEYS.iter().position(|&key| key == "minutes").unwrap();
    assert_eq!(decided[minutes].as_ref().map(|d| d.0), Some(20));
    let video = |stage| {
        let fixture = Fixture {
            stage: Some(stage),
            ..Fixture::default()
        };
        host.video(&fixture).map(|(_, path)| path.to_string())
    };
    assert_eq!(video(1).as_deref(), Some("movie/script.usm"));
    assert_eq!(video(2).as_deref(), Some("movie/two.usm"));
    let data = mods.0.path().join("data");
    let script = fs::read_to_string(data.join("a.toml")).unwrap();
    let plugin = fs::read_to_string(data.join("plugin/a.toml")).unwrap();
    assert!(script.contains("who") && !script.contains("n = 3"));
    assert!(plugin.contains("n = 3") && !plugin.contains("who"));
    assert!(!data.join("plugin/b.toml").exists());
}

/// A block `sea:env` as `sea-core` holds it: written once, so a test sees when it is emptied.
fn written() -> &'static sea_sdk::abi::SharedBlock {
    let block: &sea_sdk::abi::SharedBlock = Box::leak(Box::default());
    block.seq.store(2, std::sync::atomic::Ordering::Relaxed);
    block
}

fn emptied(block: &sea_sdk::abi::SharedBlock) -> bool {
    block.seq.load(std::sync::atomic::Ordering::Relaxed) % 2 == 1
}

#[test]
fn a_weather_engine_sends_as_sea_and_leaves_nothing_behind() {
    static REFUSED: std::sync::OnceLock<&sea_sdk::abi::SharedBlock> = std::sync::OnceLock::new();
    static PANICKED: std::sync::OnceLock<&sea_sdk::abi::SharedBlock> = std::sync::OnceLock::new();
    let mods = Mods::new(&["refused", "engine", "second", "reader"]);
    fs::write(
        mods.0.path().join("reader/main.luau"),
        r#"return {init = function(ctx)
            ctx.on("sea:env", function(v) ctx.log(`script {v.wind}`) end)
            assert(not pcall(ctx.emit, "sea:env", 1))
        end}"#,
    )
    .unwrap();
    let ids = ["refused", "engine", "second", "reader"];
    let (tx, rx) = mpsc::channel();
    let log = move |line: &str| drop(tx.send(line.to_string()));
    let folders = ids.map(|id| (id.to_string(), mods.0.path().join(id)));
    let native: Vec<_> = ids.map(String::from).into();
    let host = Host::start(folders.into(), &native, &mods.0.path().join("data"), log);
    let host = host.unwrap().unwrap();
    let (tx, plugin_rx) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            let tx = tx.clone();
            match &*native.id {
                "refused" => {
                    let block = REFUSED.get_or_init(written);
                    native.claim_env(|| REFUSED.get().unwrap().clear()).unwrap();
                    assert!(!emptied(block));
                    native.emit("sea:env", r#"{"wind": 9}"#, true).unwrap();
                    None
                }
                // The name is free again.
                "engine" => {
                    assert!(emptied(REFUSED.get().unwrap()));
                    PANICKED.get_or_init(written);
                    native
                        .claim_env(|| PANICKED.get().unwrap().clear())
                        .unwrap();
                    assert_eq!(native.block_name("sea:env", true).as_deref(), Ok("sea:env"));
                    assert!(native.block_name("a:env", true).is_err());
                    native.emit("sea:env", r#"{"wind": 3}"#, true).unwrap();
                    native.key("F2", true).unwrap();
                    boxed(native, |_, event| !matches!(event, PluginEvent::Key(_)))
                }
                "second" => {
                    let refused = native.claim_env(|| {}).unwrap_err();
                    assert_eq!(refused, "sea:env is published by the mod engine already");
                    assert!(native.emit("sea:env", "{}", false).is_err());
                    boxed(native, |_, _| true)
                }
                _ => {
                    native.listen("sea:env", true).unwrap();
                    native.key("F3", true).unwrap();
                    boxed(native, move |native, event| {
                        match event {
                            PluginEvent::Message { from, name, value } => {
                                tx.send(format!("{from}:{name} {value}")).unwrap()
                            }
                            // Listening again gives the kept one.
                            PluginEvent::Key(_) => {
                                native.listen("sea:env", false).unwrap();
                                native.listen("sea:env", true).unwrap();
                            }
                            _ => {}
                        }
                        true
                    })
                }
            }
        },
    )
    .unwrap();
    let script = |wanted: &str| while !next(&rx).contains(wanted) {};
    assert_eq!(next(&plugin_rx), r#"sea:env {"wind": 3}"#);
    script("script 3");
    host.press(0x72);
    assert_eq!(next(&plugin_rx), r#"sea:env {"wind": 3}"#);
    assert!(!emptied(PANICKED.get().unwrap()));
    // The engine gets no more events.
    host.press(0x71);
    assert_eq!(next(&plugin_rx), "sea:env {}");
    assert!(emptied(PANICKED.get().unwrap()));
    script("script nil");
    host.press(0x72);
    assert_eq!(next(&plugin_rx), "sea:env {}");
}
