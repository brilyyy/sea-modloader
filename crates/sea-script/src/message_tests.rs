//! Messages and calls, between scripts and with closures in place of plugin DLLs.

use super::*;
use std::sync::mpsc::Receiver;

const WAIT: Duration = Duration::from_secs(10);
const FAST: Duration = Duration::from_millis(5);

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

/// An event as one line.
fn line(event: &PluginEvent) -> String {
    match event {
        PluginEvent::Message { from, name, value } => format!("message {from}:{name} {value}"),
        PluginEvent::Call {
            from, name, value, ..
        } => format!("call {from} {name} {value}"),
        PluginEvent::Reply { result, .. } => format!("reply {result:?}"),
        other => format!("{other:?}"),
    }
}

struct Mods(tempfile::TempDir);

impl Mods {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    /// `body` is that of `init`. Each version must differ in length, to be seen as changed.
    fn script(&self, id: &str, body: &str) {
        let folder = self.0.path().join(id);
        fs::create_dir_all(&folder).unwrap();
        let tmp = folder.join("tmp");
        fs::write(&tmp, format!("return {{init = function(ctx) {body} end}}")).unwrap();
        fs::rename(tmp, folder.join("main.luau")).unwrap();
    }

    fn host(&self, ids: &[&str], native: &[&str]) -> (Host, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let mods = ids
            .iter()
            .map(|id| (id.to_string(), self.0.path().join(id)))
            .collect();
        let native: Vec<_> = native.iter().map(|id| id.to_string()).collect();
        let log = move |line: &str| drop(tx.send(line.to_string()));
        let host = Host::spawn(mods, &native, &self.0.path().join("data"), log, FAST);
        (host.unwrap().unwrap(), rx)
    }
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(WAIT).expect("no line")
}

/// The next `n` lines, sorted: their order is not what is tested.
fn sorted(rx: &Receiver<String>, n: usize) -> Vec<String> {
    let mut lines: Vec<_> = (0..n).map(|_| next(rx)).collect();
    lines.sort();
    lines
}

fn quiet(rx: &Receiver<String>) {
    thread::sleep(FAST * 40);
    assert_eq!(rx.try_recv().ok(), None);
}

const REPORT: &str = "function(r, problem) ctx.log(`{r} {problem}`) end";

#[test]
fn what_init_sends_waits_for_all_mods() {
    let mods = Mods::new();
    // Sends before its receiver has loaded.
    mods.script(
        "a",
        &format!(
            "ctx.emit('hello', {{ id = 3 }})
             ctx.on('a:hello', function(v) ctx.log(`own {{v.id}}`) end)
             ctx.call('b', 'double', 21, {REPORT})"
        ),
    );
    mods.script(
        "b",
        "ctx.on('a:hello', function(v) ctx.log(`got {v.id}`) end)
         ctx.expose('double', function(n, from) ctx.log(from) return n * 2 end)",
    );
    let (_host, log) = mods.host(&["a", "b"], &[]);
    assert_eq!(
        sorted(&log, 4),
        ["[a] 42 nil", "[a] own 3", "[b] a", "[b] got 3"]
    );
    quiet(&log);
}

#[test]
fn a_failed_init_sends_and_registers_nothing() {
    let mods = Mods::new();
    mods.script(
        "a",
        "ctx.emit('x', 1, { keep = true })
         ctx.expose('f', function() end)
         error('broken')",
    );
    mods.script(
        "b",
        &format!(
            "ctx.on('a:x', function() ctx.log('never') end)
             ctx.call('a', 'f', nil, {REPORT})"
        ),
    );
    let (_host, log) = mods.host(&["a", "b"], &[]);
    assert!(next(&log).starts_with("[a] script disabled"));
    assert_eq!(next(&log), "[b] nil no such mod or function");
    quiet(&log);
}

#[test]
fn every_call_ends_once() {
    let mods = Mods::new();
    mods.script(
        "a",
        &format!(
            "local function f() end
             ctx.expose('value', function() return {{ 1, 'two', {{ three = true }} }} end)
             ctx.expose('broken', function() error('boom') end)
             ctx.expose('function', function() return f end)
             ctx.key('F5', function()
                 ctx.call('a', 'value', nil, function(r) ctx.log(`{{#r}} {{r[2]}} {{r[3].three}}`) end)
                 ctx.call('a', 'broken', nil, {REPORT})
                 ctx.call('a', 'function', nil, {REPORT})
                 ctx.call('a', 'missing', nil, {REPORT})
                 ctx.call('nobody', 'value', nil, {REPORT})
                 ctx.call('a', 'broken')
             end)"
        ),
    );
    let (host, log) = mods.host(&["a"], &[]);
    host.press(0x74);
    let lines = sorted(&log, 9);
    let has = |part: &str| lines.iter().filter(|line| line.contains(part)).count();
    assert_eq!(has("3 two true"), 1, "{lines:?}");
    // The handler's error is logged for the callee and given to the caller.
    assert_eq!(has("[a] expose broken: "), 2);
    assert_eq!(has("[a] nil runtime error: "), 2);
    assert_eq!(has("[a] expose function: "), 1);
    assert_eq!(has("a function cannot be sent"), 2);
    assert_eq!(has("nil no such mod or function"), 2);
    // Without a callback the problem is logged.
    assert_eq!(has("[a] call a:broken: "), 1);
    quiet(&log);
}

#[test]
fn values_are_checked() {
    let mods = Mods::new();
    mods.script(
        "a",
        "local function refused(value, why)
             local ok, problem = pcall(ctx.emit, 'x', value)
             assert(not ok and string.find(tostring(problem), why, 1, true), `{why}: {problem}`)
         end
         local cycle = {} cycle.self = cycle
         local deep = 1 for _ = 1, 17 do deep = { deep } end
         local wide = { 1 } for _ = 1, 15 do wide = { wide, wide, wide, wide } end
         refused(0/0, 'NaN and infinity')
         refused(1/0, 'NaN and infinity')
         refused(print or function() end, 'a function cannot be sent')
         refused(buffer.create(1), 'a buffer cannot be sent')
         refused(vector.create(1, 2, 3), 'a vector cannot be sent')
         refused(cycle, 'contains itself')
         refused(deep, 'more than 16 levels')
         refused(wide, 'larger than 64 KiB')
         refused(string.rep('x', 65536), 'larger than 64 KiB')
         refused(string.rep('\\0', 20000), 'larger than 64 KiB')
         refused('\\255', 'not UTF-8')
         refused({ ['\\255'] = 1 }, 'not UTF-8')
         refused({ 1, a = 2 }, 'both string and number keys')
         refused({ 1, nil, 3 }, 'holes')
         refused({ [2] = 1 }, 'holes')
         refused({ [1.5] = 1 }, 'table keys')
         refused({ [true] = 1 }, 'table keys')
         assert(not pcall(ctx.emit, 'a:b', 1))
         assert(not pcall(ctx.emit, '', 1))
         assert(not pcall(ctx.emit, 'x', 1, { other = true }))
         assert(not pcall(ctx.on, ':x', function() end))
         assert(not pcall(ctx.expose, 'a:b', function() end))
         local sixteen = 1 for _ = 1, 16 do sixteen = { sixteen } end
         ctx.on('a:x', function(v)
             if type(v) == 'table' then
                 ctx.log(`{next(v.empty)} {v.gone} {v.n / 2} {v.list[2]}`)
             else
                 ctx.log(type(v))
             end
         end)
         ctx.emit('x', sixteen) ctx.emit('x', nil) ctx.emit('x', 'text')
         ctx.emit('x', { empty = {}, gone = nil, n = 3, list = { 1, 2.5, nil } })",
    );
    let (_host, log) = mods.host(&["a"], &[]);
    // The table of 16 levels has no `empty`: its handler fails, which is fine.
    assert!(next(&log).starts_with("[a] a:x: "));
    assert_eq!(next(&log), "[a] nil");
    assert_eq!(next(&log), "[a] string");
    assert_eq!(next(&log), "[a] nil nil 1.5 2.5");
}

#[test]
fn kept_values_and_reloads() {
    let mods = Mods::new();
    mods.script(
        "a",
        "ctx.emit('one', 1, { keep = true })
         ctx.emit('two', 2, { keep = true })
         ctx.emit('event', 0)",
    );
    let listen = "for _, n in {'one', 'two', 'event'} do
         ctx.on(`a:{n}`, function(v) ctx.log(`{n} {v}`) end)
     end";
    mods.script("b", listen);
    let (_host, log) = mods.host(&["a", "b"], &[]);
    assert_eq!(sorted(&log, 3), ["[b] event 0", "[b] one 1", "[b] two 2"]);
    // A new listener gets the kept ones only.
    mods.script("b", &format!("{listen} ctx.log('again')"));
    let mut lines = sorted(&log, 4);
    assert_eq!(lines.pop().unwrap(), "[b] two 2");
    assert_eq!(lines, ["[b] again", "[b] one 1", "[b] script reloaded"]);
    // What the new version does not send again is gone.
    mods.script("a", "ctx.emit('one', 10, { keep = true })");
    assert_eq!(sorted(&log, 2), ["[a] script reloaded", "[b] one 10"]);
    mods.script("b", &format!("{listen} ctx.log('a third time')"));
    assert_eq!(
        sorted(&log, 3),
        ["[b] a third time", "[b] one 10", "[b] script reloaded"]
    );
    quiet(&log);
}

#[test]
fn reloads_of_caller_and_target() {
    let mods = Mods::new();
    mods.script(
        "a",
        &format!(
            "ctx.key('F5', function() ctx.call('p', 'later', 1, {REPORT}) ctx.log('called') end)"
        ),
    );
    fs::create_dir_all(mods.0.path().join("p")).unwrap();
    let (host, log) = mods.host(&["a", "p"], &["p"]);
    let (answer, when) = mpsc::channel::<()>();
    let (tx, seen) = mpsc::channel();
    let mut channels = Some((tx, when));
    host.start_plugins(
        |_| {},
        move |native| {
            let (tx, when) = channels.take().unwrap();
            native.expose("later", true).unwrap();
            let mut calls = Vec::new();
            boxed(native, move |native, event| {
                match event {
                    PluginEvent::Call { id, .. } => {
                        calls.push(id);
                        tx.send("call".to_string()).unwrap();
                    }
                    PluginEvent::Key(_) => {
                        when.recv_timeout(WAIT).unwrap();
                        for id in calls.drain(..) {
                            let over = native.reply(id, Ok("7")).is_err();
                            tx.send(format!("over {over}")).unwrap();
                        }
                    }
                    _ => {}
                }
                true
            })
            .inspect(|_| native.key("F6", true).unwrap())
        },
    )
    .unwrap();
    while !host.listens() {
        thread::yield_now();
    }
    let call = |host: &Host| {
        host.press(0x74);
        assert_eq!(next(&log), "[a] called");
        assert_eq!(next(&seen), "call");
    };
    // A version that fails keeps the old one and its pending call.
    call(&host);
    mods.script("a", "error('no')");
    assert!(next(&log).starts_with("[a] script reload failed"));
    host.press(0x75);
    answer.send(()).unwrap();
    assert_eq!(next(&seen), "over false");
    assert_eq!(next(&log), "[a] 7 nil");
    // A reload of the caller drops its callback.
    mods.script(
        "a",
        &format!(
            "ctx.key('F5', function() ctx.call('p', 'later', 2, {REPORT}) ctx.log('called') end) "
        ),
    );
    assert_eq!(next(&log), "[a] script reloaded");
    call(&host);
    mods.script("a", "ctx.log('new')  ");
    assert_eq!(next(&log), "[a] new");
    assert_eq!(next(&log), "[a] script reloaded");
    host.press(0x75);
    answer.send(()).unwrap();
    assert_eq!(next(&seen), "over true");
    quiet(&log);
}

#[test]
fn the_bus_ends_calls_to_a_full_or_reloaded_target() {
    use messages::{Bus, Item, Out, Side};
    let bus = Bus::new(vec!["a".into(), "p".into()], true);
    let (script, plugin) = ((0, Side::Script), (1, Side::Plugin));
    bus.loaded(Side::Script);
    bus.loaded(Side::Plugin);
    let expose = Out::Expose {
        name: "f".into(),
        on: true,
    };
    bus.post(script, vec![expose], false);
    let call = |id| Out::Call {
        id,
        to: "a".into(),
        name: "f".into(),
        value: "1".into(),
    };
    let calls = (0..=QUEUE_CAPACITY as u64).map(call).collect();
    bus.post(plugin, calls, false);
    let problem = || match bus.take(Side::Plugin) {
        Some((1, Item::Reply { id, answer })) => (id, answer.unwrap_err()),
        _ => panic!("no reply"),
    };
    assert_eq!(problem(), (QUEUE_CAPACITY as u64, "queue full".into()));
    bus.post(script, Vec::new(), true);
    let mut ended: Vec<_> = (0..QUEUE_CAPACITY).map(|_| problem()).collect();
    ended.sort();
    for (at, (id, why)) in ended.into_iter().enumerate() {
        assert_eq!((id, why.as_str()), (at as u64, "the mod reloaded"));
    }
    assert!(bus.take(Side::Plugin).is_none() && bus.take(Side::Script).is_none());
}

#[test]
fn plugins_and_scripts_talk() {
    let mods = Mods::new();
    mods.script(
        "a",
        &format!(
            "ctx.emit('setup', {{ 1, 2 }}, {{ keep = true }})
             ctx.expose('both', function() return 'script' end)
             ctx.on('p:state', function(v) ctx.log(`state {{v.on}} {{v.gone}}`) end)
             ctx.call('p', 'sum', {{ 1, 2, 3 }}, {REPORT})
             ctx.call('p', 'fail', 1, {REPORT})"
        ),
    );
    mods.script("p", "ctx.expose('both', function() return 'script' end)");
    let (host, log) = mods.host(&["a", "p"], &["p"]);
    let (tx, seen) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            for bad in ["{", "NaN", &"[".repeat(17), &" ".repeat(65537)] {
                assert!(native.emit("state", bad, false).is_err(), "{bad}");
            }
            assert!(native.listen("noname", true).is_err());
            assert!(native.expose("a:b", true).is_err());
            assert!(native.reply(99, Ok("1")).is_err());
            native.listen("a:setup", true).unwrap();
            native.expose("sum", true).unwrap();
            native.expose("fail", true).unwrap();
            native.expose("both", true).unwrap();
            native
                .emit("state", r#"{"on":true,"gone":null}"#, true)
                .unwrap();
            // Its own script half comes first.
            native.call("p", "both", "null").unwrap();
            native.call("a", "both", "null").unwrap();
            let tx = tx.clone();
            boxed(native, move |native, event| {
                if let PluginEvent::Call { id, name, .. } = &event {
                    let result = if *name == "sum" { Ok("6") } else { Err("bad") };
                    native.reply(*id, result).unwrap();
                    assert!(native.reply(*id, result).is_err());
                }
                tx.send(line(&event)).unwrap();
                true
            })
        },
    )
    .unwrap();
    assert_eq!(
        sorted(&seen, 5),
        [
            "call a fail 1",
            "call a sum [1,2,3]",
            "message a:setup [1,2]",
            r#"reply Ok("\"script\"")"#,
            r#"reply Ok("\"script\"")"#,
        ]
    );
    assert_eq!(
        sorted(&log, 3),
        ["[a] 6 nil", "[a] nil bad", "[a] state true nil"]
    );
}

#[test]
fn a_refused_plugin_sends_nothing_and_a_dead_one_fails_its_calls() {
    let mods = Mods::new();
    mods.script(
        "a",
        &format!(
            "ctx.on('r:x', function() ctx.log('never') end)
             ctx.call('r', 'f', 1, {REPORT})
             ctx.call('p', 'silent', 1, {REPORT})
             ctx.call('p', 'die', 1, {REPORT})
             ctx.key('F5', function() ctx.call('p', 'die', 1, {REPORT}) end)"
        ),
    );
    for id in ["r", "p"] {
        fs::create_dir_all(mods.0.path().join(id)).unwrap();
    }
    let (host, log) = mods.host(&["a", "r", "p"], &["r", "p"]);
    host.start_plugins(
        |_| {},
        |native| {
            if native.id == "r" {
                native.emit("x", "1", true).unwrap();
                native.expose("f", true).unwrap();
                return None;
            }
            native.expose("silent", true).unwrap();
            native.expose("die", true).unwrap();
            boxed(native, |_, event| {
                !matches!(event, PluginEvent::Call { name: "die", .. })
            })
        },
    )
    .unwrap();
    assert_eq!(
        sorted(&log, 3),
        [
            "[a] nil no such mod or function",
            "[a] nil the plugin is not running",
            "[a] nil the plugin is not running",
        ]
    );
    host.press(0x74);
    assert_eq!(next(&log), "[a] nil no such mod or function");
}

#[test]
fn a_call_without_an_answer_times_out_on_both_sides() {
    let mods = Mods::new();
    mods.script(
        "a",
        &format!(
            "ctx.expose('mute', function() return true end)
             ctx.key('F5', function() ctx.call('p', 'silent', 1, {REPORT}) end)"
        ),
    );
    fs::create_dir_all(mods.0.path().join("p")).unwrap();
    let (host, log) = mods.host(&["a", "p"], &["p"]);
    host.shared.bus.set_timeout(Duration::from_millis(100));
    let (tx, seen) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            native.expose("silent", true).unwrap();
            native.expose("mine", true).unwrap();
            // Its own call, which it never answers: no timer keeps the thread awake.
            native.call("p", "mine", "1").unwrap();
            let tx = tx.clone();
            boxed(native, move |_, event| {
                tx.send(line(&event)).unwrap();
                true
            })
        },
    )
    .unwrap();
    assert_eq!(next(&seen), "call p mine 1");
    assert_eq!(next(&seen), r#"reply Err("no answer in 10 s")"#);
    host.press(0x74);
    assert_eq!(next(&log), "[a] nil no answer in 10 s");
    quiet(&log);
}

#[test]
fn limits_are_errors_or_counted() {
    let mods = Mods::new();
    mods.script(
        "a",
        "ctx.on('a:x', function() end)
         ctx.key('F5', function()
             for _ = 1, 256 do ctx.call('a', 'none', nil, function() end) end
             local ok, problem = pcall(ctx.call, 'a', 'none')
             ctx.log(`{ok} {string.find(tostring(problem), 'call limit') ~= nil}`)
             for _ = 1, 300 do ctx.emit('x') end
         end)
         ctx.key('F6', function()
             for i = 1, 33 do ctx.emit(`k{i}`, i, { keep = true }) end
         end)",
    );
    let (host, log) = mods.host(&["a"], &[]);
    host.press(0x74);
    assert_eq!(
        sorted(&log, 2),
        ["[a] false true", "sea-script dropped 44 messages"]
    );
    host.press(0x75);
    assert_eq!(
        next(&log),
        "[a] emit k33: not kept, a mod keeps at most 32 values of 256 KiB in all"
    );
    quiet(&log);
}

#[test]
fn endless_answers_starve_nothing_and_do_not_hold_up_the_end() {
    let mods = Mods::new();
    mods.script(
        "a",
        "local n = 0
         local stop
         stop = ctx.every(0.1, function() stop() ctx.log('tick') end)
         ctx.on('file_loaded', function() ctx.log('file') end)
         ctx.on('match_info', function() ctx.log('match') end)
         ctx.on('b:pong', function(v) ctx.emit('ping', v) n += 1 end)
         ctx.on('p:pong', function(v) ctx.emit('far', v) end)
         ctx.key('F5', function() ctx.log('key') end)
         ctx.emit('ping', 1) ctx.emit('far', 1)",
    );
    mods.script("b", "ctx.on('a:ping', function(v) ctx.emit('pong', v) end)");
    fs::create_dir_all(mods.0.path().join("p")).unwrap();
    let (host, log) = mods.host(&["a", "b", "p"], &["p"]);
    let (tx, seen) = mpsc::channel();
    host.start_plugins(
        |_| {},
        move |native| {
            native.listen("a:far", true).unwrap();
            native.key("F6", true).unwrap();
            native.timer(Some(0.1)).unwrap();
            let tx = tx.clone();
            boxed(native, move |native, event| {
                match event {
                    PluginEvent::Message { value, .. } => {
                        native.emit("pong", value, false).unwrap();
                    }
                    other => drop(tx.send(line(&other))),
                }
                true
            })
        },
    )
    .unwrap();
    while !host.listens() {
        thread::yield_now();
    }
    host.press(0x74);
    host.press(0x75);
    host.emit_match(MatchInfo {
        home: Some(1),
        ..MatchInfo::default()
    });
    assert!(host.try_emit(Event {
        path: "x".into(),
        len: 1,
        replaced: false
    }));
    assert_eq!(
        sorted(&log, 4),
        ["[a] file", "[a] key", "[a] match", "[a] tick"]
    );
    let mut got = Vec::new();
    while !(got.iter().any(|l: &String| l == "Key(\"F6\")") && got.iter().any(|l| l == "Timer")) {
        got.push(next(&seen));
    }
    let (done, ended) = mpsc::channel();
    thread::spawn(move || {
        drop(host);
        done.send(()).unwrap();
    });
    ended
        .recv_timeout(Duration::from_secs(2))
        .expect("Host did not end");
}

#[test]
fn documentation_example() {
    let mods = Mods::new();
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let section = doc.split("## Messages and calls\n").nth(1).unwrap();
    for (n, id) in ["nets", "cup"].iter().enumerate() {
        let after = section.split("```luau\n").nth(n + 1).unwrap();
        fs::create_dir_all(mods.0.path().join(id)).unwrap();
        let source = after.split("```").next().unwrap();
        fs::write(mods.0.path().join(id).join("main.luau"), source).unwrap();
    }
    let (_host, log) = mods.host(&["cup", "nets"], &[]);
    assert_eq!(
        sorted(&log, 2),
        ["[cup] nets are now cup", "[nets] cup chose cup"]
    );
    quiet(&log);
}
