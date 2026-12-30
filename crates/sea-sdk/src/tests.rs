//! Both sides of the ABI in one process, with a host made of Rust functions.

use crate::{Event, Host, MatchInfo, Plugin, abi::*};
use std::{
    cell::RefCell,
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr::{null, null_mut},
};

thread_local!(static LOG: RefCell<Vec<String>> = RefCell::default());

fn logged() -> Vec<String> {
    LOG.with(|log| log.take())
}

unsafe extern "C" fn log(_: *mut c_void, message: Str) {
    // SAFETY: borrowed for the call.
    let message = unsafe { message.get() }.to_string();
    LOG.with_borrow_mut(|log| log.push(message));
}
unsafe extern "C" fn text(_: *mut c_void) -> Str {
    Str::new("text")
}
unsafe extern "C" fn refuse(error: *mut Str) -> u32 {
    // SAFETY: the SDK passes a valid output.
    unsafe { error.write(Str::new("no")) };
    REFUSED
}
unsafe extern "C" fn rewrite(_: *mut c_void, _: Str, _: Str, e: *mut Str) -> u32 {
    // SAFETY: passed on.
    unsafe { refuse(e) }
}
unsafe extern "C" fn flag(_: *mut c_void, _: Str, _: u32, _: *mut Str) -> u32 {
    OK
}
unsafe extern "C" fn overlay(_: *mut c_void, _: Str, _: *mut Str) -> u32 {
    OK
}
unsafe extern "C" fn timer(_: *mut c_void, seconds: f64, _: *mut Str) -> u32 {
    LOG.with_borrow_mut(|log| log.push(format!("timer {}", seconds > 0.0)));
    OK
}
unsafe extern "C" fn find(_: *mut c_void, _: Str, _: *mut usize, _: *mut Str) -> u32 {
    OK
}
unsafe extern "C" fn read(_: *mut c_void, _: usize, _: *mut u8, _: usize, _: *mut Str) -> u32 {
    OK
}
unsafe extern "C" fn write(_: *mut c_void, _: usize, _: *const u8, _: usize, _: *mut Str) -> u32 {
    OK
}
unsafe extern "C" fn hook(
    _: *mut c_void,
    _: usize,
    _: Str,
    _: usize,
    _: *const std::sync::atomic::AtomicPtr<()>,
    _: *mut Str,
) -> u32 {
    OK
}

unsafe extern "C" fn served(_: *mut c_void, path: Str, file: *mut Str) -> u32 {
    // SAFETY: borrowed for the call, and the SDK passes a valid output.
    unsafe {
        if path.get() != "modded" {
            return REFUSED;
        }
        file.write(Str::new("elsewhere"));
    }
    OK
}
unsafe extern "C" fn page_open(_: *mut c_void) -> u32 {
    1
}
unsafe extern "C" fn image(_: *mut c_void, _: Str, o: *const ImageRecord, _: *mut Str) -> u32 {
    // SAFETY: null or a whole record.
    let o = unsafe { o.as_ref() }.map(|o| (o.size, o.flags, o.x, o.y, o.width));
    LOG.with_borrow_mut(|log| log.push(format!("{o:?}")));
    OK
}

unsafe extern "C" fn emit(_: *mut c_void, n: Str, j: Str, keep: u32, _: *mut Str) -> u32 {
    // SAFETY: borrowed for the call.
    let line = unsafe { format!("emit {} {} {keep}", n.get(), j.get()) };
    LOG.with_borrow_mut(|log| log.push(line));
    OK
}
unsafe extern "C" fn call(
    _: *mut c_void,
    _: Str,
    _: Str,
    _: Str,
    id: *mut u64,
    _: *mut Str,
) -> u32 {
    // SAFETY: the SDK passes a valid output.
    unsafe { id.write(7) };
    OK
}
unsafe extern "C" fn reply(_: *mut c_void, id: u64, failed: u32, t: Str, _: *mut Str) -> u32 {
    // SAFETY: borrowed for the call.
    let line = unsafe { format!("reply {id} {failed} {}", t.get()) };
    LOG.with_borrow_mut(|log| log.push(line));
    OK
}

unsafe extern "C" fn sound(_: *mut c_void, p: Str, volume: f64, id: *mut u64, _: *mut Str) -> u32 {
    // SAFETY: borrowed for the call, and the SDK passes a valid output.
    let line = unsafe {
        id.write(9);
        format!("sound {} {volume}", p.get())
    };
    LOG.with_borrow_mut(|log| log.push(line));
    OK
}
unsafe extern "C" fn stop_sound(_: *mut c_void, id: u64, fade: f64, _: *mut Str) -> u32 {
    LOG.with_borrow_mut(|log| log.push(format!("stop {id} {fade}")));
    OK
}
unsafe extern "C" fn store_get(_: *mut c_void, key: Str, json: *mut Str) -> u32 {
    // SAFETY: borrowed for the call, and the SDK passes a valid output.
    unsafe {
        if key.get() != "kept" {
            return REFUSED;
        }
        json.write(Str::new("1"));
    }
    OK
}
unsafe extern "C" fn store_set(_: *mut c_void, k: Str, j: Str, _: *mut Str) -> u32 {
    // SAFETY: borrowed for the call.
    let line = unsafe { format!("set {} {}", k.get(), j.get()) };
    LOG.with_borrow_mut(|log| log.push(line));
    OK
}
unsafe extern "C" fn game(_: *mut c_void, k: Str, j: Str, _: *mut Str) -> u32 {
    // SAFETY: borrowed for the call.
    let line = unsafe { format!("game {} {}", k.get(), j.get()) };
    LOG.with_borrow_mut(|log| log.push(line));
    OK
}

unsafe extern "C" fn shared(
    _: *mut c_void,
    _: Str,
    _: u32,
    block: *mut *const SharedBlock,
    _: *mut Str,
) -> u32 {
    static BLOCK: SharedBlock = SharedBlock::new();
    // SAFETY: the SDK passes a valid output.
    unsafe { block.write(&BLOCK) };
    OK
}

unsafe extern "C" fn typing(_: *mut c_void, _: u32) {}

unsafe extern "C" fn patch(
    _: *mut c_void,
    _: usize,
    _: Str,
    _: *const u8,
    _: usize,
    _: *mut Str,
) -> u32 {
    crate::abi::OK
}

unsafe extern "C" fn near(
    _: *mut c_void,
    _: usize,
    _: *const u8,
    _: usize,
    _: *mut usize,
    _: *mut Str,
) -> u32 {
    crate::abi::OK
}

fn record() -> HostRecord {
    HostRecord {
        size: size_of::<HostRecord>() as u32,
        version: VERSION,
        ctx: null_mut(),
        log,
        config: text,
        folder: text,
        rewrite,
        mount: flag,
        overlay,
        key: flag,
        timer,
        build: text,
        find,
        read,
        write,
        hook,
        served,
        page_open,
        image,
        emit,
        listen: flag,
        expose: flag,
        call,
        reply,
        sound,
        stop_sound,
        store_get,
        store_set,
        game,
        shared,
        typing,
        patch,
        near,
    }
}

struct Echo;

impl Plugin for Echo {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        assert!(!matches!(event, Event::Key("boom")), "boom");
        host.log(&format!("{event:?}"));
    }
}

crate::export_plugin!(|host: &Host| {
    match host.config() {
        "text" => Some(Echo),
        _ => None,
    }
});

fn load(host: &HostRecord) -> (u32, *const PluginRecord) {
    let mut out = null();
    // SAFETY: a whole record and a valid output.
    (unsafe { sea_plugin(host, &mut out) }, out)
}

#[test]
fn layout_is_fixed() {
    assert_eq!(size_of::<Str>(), 16);
    assert_eq!(size_of::<HostRecord>(), 16 + 30 * 8);
    assert_eq!(offset_of!(HostRecord, ctx), 8);
    assert_eq!(offset_of!(HostRecord, log), 16);
    assert_eq!(offset_of!(HostRecord, config), 24);
    assert_eq!(offset_of!(HostRecord, folder), 32);
    assert_eq!(offset_of!(HostRecord, rewrite), 40);
    assert_eq!(offset_of!(HostRecord, mount), 48);
    assert_eq!(offset_of!(HostRecord, overlay), 56);
    assert_eq!(offset_of!(HostRecord, key), 64);
    assert_eq!(offset_of!(HostRecord, timer), 72);
    assert_eq!(offset_of!(HostRecord, build), 80);
    assert_eq!(offset_of!(HostRecord, find), 88);
    assert_eq!(offset_of!(HostRecord, read), 96);
    assert_eq!(offset_of!(HostRecord, write), 104);
    assert_eq!(offset_of!(HostRecord, hook), 112);
    assert_eq!(offset_of!(HostRecord, served), 120);
    assert_eq!(offset_of!(HostRecord, page_open), 128);
    assert_eq!(offset_of!(HostRecord, image), 136);
    assert_eq!(offset_of!(HostRecord, emit), 144);
    assert_eq!(offset_of!(HostRecord, listen), 152);
    assert_eq!(offset_of!(HostRecord, expose), 160);
    assert_eq!(offset_of!(HostRecord, call), 168);
    assert_eq!(offset_of!(HostRecord, reply), 176);
    assert_eq!(offset_of!(HostRecord, sound), 184);
    assert_eq!(offset_of!(HostRecord, stop_sound), 192);
    assert_eq!(offset_of!(HostRecord, store_get), 200);
    assert_eq!(offset_of!(HostRecord, store_set), 208);
    assert_eq!(offset_of!(HostRecord, game), 216);
    assert_eq!(offset_of!(HostRecord, shared), 224);
    assert_eq!(offset_of!(HostRecord, typing), 232);
    assert_eq!(offset_of!(HostRecord, patch), 240);
    assert_eq!(offset_of!(HostRecord, near), 248);
    assert_eq!(size_of::<SharedBlock>(), 128);
    assert_eq!(size_of::<EventRecord>(), 160);
    assert_eq!(offset_of!(EventRecord, grass), 152);
    assert_eq!(offset_of!(EventRecord, leg), 116);
    assert_eq!(offset_of!(EventRecord, home_penalties), 136);
    assert_eq!(offset_of!(EventRecord, minute), 148);
    assert_eq!(offset_of!(EventRecord, from), 72);
    assert_eq!(offset_of!(EventRecord, value), 88);
    assert_eq!(offset_of!(EventRecord, id), 104);
    assert_eq!(offset_of!(EventRecord, failed), 112);
    assert_eq!(offset_of!(EventRecord, stage), 56);
    assert_eq!(offset_of!(EventRecord, season), 60);
    assert_eq!(offset_of!(EventRecord, time), 64);
    assert_eq!(offset_of!(EventRecord, weather), 68);
    assert_eq!(size_of::<ImageRecord>(), 20);
    assert_eq!(offset_of!(EventRecord, kind), 4);
    assert_eq!(offset_of!(EventRecord, known), 8);
    assert_eq!(offset_of!(EventRecord, home), 12);
    assert_eq!(offset_of!(EventRecord, away), 16);
    assert_eq!(offset_of!(EventRecord, tournament), 20);
    assert_eq!(offset_of!(EventRecord, stadium), 24);
    assert_eq!(offset_of!(EventRecord, replaced), 28);
    assert_eq!(offset_of!(EventRecord, len), 32);
    assert_eq!(offset_of!(EventRecord, text), 40);
    assert_eq!(size_of::<PluginRecord>(), 24);
    assert_eq!(offset_of!(PluginRecord, plugin), 8);
    assert_eq!(offset_of!(PluginRecord, event), 16);
}

#[test]
fn record_sizes_and_versions() {
    #[repr(C)]
    struct Larger(HostRecord, u64);
    let mut larger = Larger(record(), 7);
    larger.0.size = size_of::<Larger>() as u32;
    // SAFETY: as long as its size says.
    assert!(unsafe { host_record((&raw const larger).cast()) }.is_ok());
    assert_eq!(load(&larger.0).0, OK);

    let mut small = record();
    small.size -= 8;
    // SAFETY: a whole record that claims less.
    let got = unsafe { host_record(&small) }.err();
    assert_eq!(got, Some(Refusal::TooSmall(small.size)));
    assert_eq!(load(&small).0, WRONG_VERSION);
    // Only the size is read from a tiny one.
    let tiny = 4u32;
    // SAFETY: four bytes, as it says.
    let got = unsafe { host_record((&raw const tiny).cast()) }.err();
    assert_eq!(got, Some(Refusal::TooSmall(4)));

    let mut newer = record();
    newer.version = VERSION + 1;
    assert_eq!(load(&newer).0, OK);
    newer.version = VERSION + (1 << 16);
    assert_eq!(load(&newer).0, WRONG_VERSION);
}

/// As [`records_still_hold_what_abi_1_0_reads`], for 1.1.
#[test]
fn records_still_hold_what_abi_1_1_reads() {
    assert_eq!(offset_of!(HostRecord, emit), 16 + 16 * 8);
    assert_eq!(offset_of!(EventRecord, from), 72);
    let old = PluginRecord {
        size: size_of::<PluginRecord>() as u32,
        version: 1 << 16 | 1,
        plugin: null_mut(),
        event: Some(event_1_1),
    };
    unsafe extern "C" fn event_1_1(_: *mut c_void, _: *const EventRecord) -> u32 {
        OK
    }
    // SAFETY: a whole record.
    assert!(unsafe { plugin_record(&old) }.is_ok());
}

#[test]
fn what_1_2_added() {
    let host = Host::test(record());
    host.emit("n", "[1]", true).unwrap();
    host.listen("a:n", true).unwrap();
    host.expose("f", true).unwrap();
    assert_eq!(host.call("a", "f", "1"), Ok(7));
    host.reply(3, Ok("2")).unwrap();
    host.reply(4, Err("no")).unwrap();
    assert_eq!(logged(), ["emit n [1] 1", "reply 3 0 2", "reply 4 1 no"]);

    let (_, out) = load(&record());
    // SAFETY: just returned.
    let (record, event) = unsafe { plugin_record(out) }.unwrap();
    let mut sent = EventRecord::new(MESSAGE);
    (sent.from, sent.text, sent.value) = (Str::new("a"), Str::new("n"), Str::new("1"));
    // SAFETY: the plugin's own function and data, one thread.
    let send = |e: &EventRecord| unsafe { event(record.plugin, e) };
    assert_eq!(send(&sent), OK);
    (sent.kind, sent.id) = (CALL, 5);
    assert_eq!(send(&sent), OK);
    (sent.kind, sent.failed) = (REPLY, 1);
    assert_eq!(send(&sent), OK);
    assert_eq!(
        logged(),
        [
            r#"Message { from: "a", name: "n", value: "1" }"#,
            r#"Call { id: 5, from: "a", name: "n", value: "1" }"#,
            r#"Reply { id: 5, result: Err("1") }"#,
        ]
    );
}

#[test]
fn what_1_2_added_for_parity() {
    let host = Host::test(record());
    assert_eq!(host.sound("content/a.wav", 0.5), Ok(9));
    host.stop_sound(9, std::time::Duration::from_secs(2))
        .unwrap();
    assert_eq!(host.store_get("kept"), Some("1".into()));
    assert_eq!(host.store_get("other"), None);
    host.store_set("k", "true").unwrap();
    host.game_rule("{}").unwrap();
    host.camera("null").unwrap();
    host.uniform("null").unwrap();
    host.video("{}").unwrap();
    assert_eq!(
        logged(),
        [
            "sound content/a.wav 0.5",
            "stop 9 2",
            "set k true",
            "game rule {}",
            "game camera null",
            "game uniform null",
            "game video {}",
        ]
    );

    let (_, out) = load(&record());
    // SAFETY: just returned.
    let (record, event) = unsafe { plugin_record(out) }.unwrap();
    let mut info = EventRecord::new(MATCH_INFO);
    info.known = LEG | HOME_KIT | AWAY_GK_KIT;
    (info.leg, info.home_kit, info.away_gk_kit) = (0, 2, 3);
    let mut score = EventRecord::new(SCORE);
    score.known = HOME | AWAY | MINUTE;
    (score.home, score.away, score.minute, score.period) = (2, 1, 45, 2);
    // SAFETY: the plugin's own function and data, one thread.
    let send = |e: &EventRecord| unsafe { event(record.plugin, e) };
    assert_eq!(send(&info), OK);
    assert_eq!(send(&score), OK);
    let info = Event::MatchInfo(MatchInfo {
        leg: Some(0),
        home_kit: Some(2),
        away_gk_kit: Some(3),
        ..MatchInfo::default()
    });
    let score = Event::Score(crate::Score {
        home: Some(2),
        away: Some(1),
        minute: Some(45),
        period: Some("first_half"),
        ..crate::Score::default()
    });
    assert_eq!(logged(), [format!("{info:?}"), format!("{score:?}")]);
}

/// What a plugin built with ABI 1.0 does with the records of this one: its `known` wants at
/// least its own sizes and the major version, its `event` likewise.
#[test]
fn records_still_hold_what_abi_1_0_reads() {
    const HOST_1_0: usize = 16 + 13 * 8;
    const EVENT_1_0: usize = 56;
    assert!(size_of::<HostRecord>() >= HOST_1_0 && size_of::<EventRecord>() >= EVENT_1_0);
    assert_eq!(offset_of!(HostRecord, served), HOST_1_0);
    assert_eq!(offset_of!(EventRecord, stage), EVENT_1_0);
    assert_eq!(MAJOR, 1);
    // Its plugin record says 1.0, and Sea accepts that.
    let old = PluginRecord {
        size: size_of::<PluginRecord>() as u32,
        version: 1 << 16,
        plugin: null_mut(),
        event: Some(event_1_0),
    };
    unsafe extern "C" fn event_1_0(_: *mut c_void, _: *const EventRecord) -> u32 {
        OK
    }
    // SAFETY: a whole record.
    assert!(unsafe { plugin_record(&old) }.is_ok());
}

#[test]
fn what_1_1_added() {
    let host = Host::test(record());
    assert_eq!(host.served("modded"), Some("elsewhere".into()));
    assert_eq!(host.served("other"), None);
    assert!(host.page_open());
    let at = crate::Image {
        x: 0.5,
        width: Some(0.25),
        page: true,
        ..crate::Image::default()
    };
    host.image("content/a.png", Some(at)).unwrap();
    host.image("content/a.png", None).unwrap();
    assert_eq!(logged(), ["Some((20, 3, 0.5, 0.0, 0.25))", "None"]);
    host.image(
        "content/a.png",
        Some(crate::Image {
            enable: false,
            ..at
        }),
    )
    .unwrap();
    assert_eq!(logged(), ["Some((20, 7, 0.5, 0.0, 0.25))"]);

    let (_, out) = load(&record());
    // SAFETY: just returned.
    let (record, event) = unsafe { plugin_record(out) }.unwrap();
    let mut info = EventRecord::new(MATCH_INFO);
    info.known = STAGE;
    (info.stage, info.season, info.time, info.weather) = (0, 2, 1, 4);
    // SAFETY: the plugin's own function and data, one thread.
    assert_eq!(unsafe { event(record.plugin, &info) }, OK);
    let want = Event::MatchInfo(MatchInfo {
        stage: Some(0),
        season: Some("winter"),
        time: Some("day"),
        weather: Some("snow"),
        ..MatchInfo::default()
    });
    // A name of a newer Sea is unknown, not wrong.
    (info.known, info.season, info.time, info.weather) = (0, 9, 0, 0);
    // SAFETY: as above.
    assert_eq!(unsafe { event(record.plugin, &info) }, OK);
    let unknown = Event::MatchInfo(MatchInfo::default());
    assert_eq!(logged(), [format!("{want:?}"), format!("{unknown:?}")]);
}

#[test]
fn a_plugin_record_is_checked() {
    let good = PluginRecord {
        size: size_of::<PluginRecord>() as u32,
        version: VERSION,
        plugin: null_mut(),
        event: Some(dummy),
    };
    unsafe extern "C" fn dummy(_: *mut c_void, _: *const EventRecord) -> u32 {
        OK
    }
    let check = |record: &PluginRecord| {
        // SAFETY: a whole record that claims at most its size.
        unsafe { plugin_record(record) }.err()
    };
    assert_eq!(check(&good), None);
    let small = PluginRecord { size: 16, ..good };
    assert_eq!(check(&small), Some(Refusal::TooSmall(16)));
    let none = PluginRecord {
        event: None,
        ..good
    };
    assert_eq!(check(&none), Some(Refusal::Missing));
    let other = PluginRecord {
        version: 2 << 16,
        ..good
    };
    assert_eq!(check(&other), Some(Refusal::Version(2 << 16)));
    // SAFETY: null is allowed.
    assert!(unsafe { plugin_record(null()) }.is_err());
}

#[test]
fn a_constructor_can_refuse_or_panic() {
    unsafe extern "C" fn empty(_: *mut c_void) -> Str {
        Str::EMPTY
    }
    let mut host = record();
    host.config = empty;
    let (status, out) = load(&host);
    assert!(status == REFUSED && out.is_null());

    let mut out = null();
    // SAFETY: a whole record and a valid output.
    let status = unsafe { crate::entry::<Echo>(&record(), &mut out, |_| panic!("in new {}", 1)) };
    assert!(status == PANIC && out.is_null());
    assert_eq!(logged(), ["panic: in new 1"]);
}

#[test]
fn events_are_decoded_and_a_panic_ends_them() {
    let (status, out) = load(&record());
    assert_eq!(status, OK);
    // SAFETY: just returned.
    let (record, event) = unsafe { plugin_record(out) }.unwrap();
    // SAFETY: the plugin's own function and data, one thread.
    let send = |e: &EventRecord| unsafe { event(record.plugin, e) };

    let mut info = EventRecord::new(MATCH_INFO);
    info.known = HOME | TOURNAMENT;
    (info.home, info.away, info.tournament) = (101, 9, 86);
    assert_eq!(send(&info), OK);
    let want = Event::MatchInfo(MatchInfo {
        home: Some(101),
        tournament: Some(86),
        ..MatchInfo::default()
    });
    assert_eq!(logged(), [format!("{want:?}")]);

    let mut file = EventRecord::new(FILE_LOADED);
    (file.len, file.replaced, file.text) = (7, 1, Str::new("a/b"));
    assert_eq!(send(&file), OK);
    assert_eq!(
        logged(),
        [r#"FileLoaded { path: "a/b", len: 7, replaced: true }"#]
    );

    // A shorter record and an unknown kind are ignored.
    let mut short = EventRecord::new(TIMER);
    short.size = 40;
    assert_eq!(send(&short), OK);
    assert_eq!(send(&EventRecord::new(99)), OK);
    assert!(logged().is_empty());

    let mut key = EventRecord::new(KEY);
    key.text = Str::new("boom");
    assert_eq!(send(&key), PANIC);
    assert_eq!(logged(), ["panic: boom"]);
    assert_eq!(send(&EventRecord::new(TIMER)), PANIC);
    assert!(logged().is_empty());
}

#[test]
fn errors_and_the_timer() {
    let host = Host::test(record());
    assert_eq!(host.rewrite("a", None).unwrap_err().0, "no");
    host.timer(None).unwrap();
    host.timer(Some(std::time::Duration::ZERO)).unwrap();
    assert_eq!(logged(), ["timer false", "timer true"]);
}

#[test]
fn shared_values_and_fallbacks() {
    let host = Host::test(record());
    let air = host.shared(crate::env::TOPIC).unwrap();
    let mut out = host.publish("env").unwrap();
    assert_eq!((air.version(), air.get::<2>()), (0, None));
    assert_eq!(air.get_or([1.0, 2.0]), [1.0, 2.0]);
    out.set(&[5.0, f32::NAN]);
    assert_eq!(air.version(), 2);
    assert_eq!(air.get_or([1.0, 2.0, 3.0]), [5.0, 2.0, 3.0]);
    // A write in the middle: no torn values, the fallback instead.
    static HALF: SharedBlock = SharedBlock::new();
    HALF.seq.store(3, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(crate::Shared::new(&HALF).get::<1>(), None);
}

#[test]
fn a_cleared_block_reads_as_empty_until_the_next_write() {
    static BLOCK: SharedBlock = SharedBlock::new();
    let shared = crate::Shared::new(&BLOCK);
    BLOCK.clear();
    assert_eq!((shared.version(), shared.get::<1>()), (0, None));
    crate::Publisher::new(&BLOCK).set(&[5.0]);
    assert_eq!(shared.get::<1>(), Some([5.0]));
    let before = shared.version();
    BLOCK.clear();
    BLOCK.clear();
    assert_eq!(shared.get::<1>(), None);
    assert_eq!(shared.get_or([1.0]), [1.0]);
    // A new writer goes on from there, so no number comes twice.
    crate::Publisher::new(&BLOCK).set(&[7.0]);
    assert_eq!(shared.get::<1>(), Some([7.0]));
    assert!(shared.version() > before);
}

#[test]
fn a_reader_on_another_thread_never_sees_half_a_write() {
    static BLOCK: SharedBlock = SharedBlock::new();
    let mut out = crate::Publisher::new(&BLOCK);
    out.set(&[0.0; SHARED_VALUES]);
    let reader = std::thread::spawn(|| {
        let shared = crate::Shared::new(&BLOCK);
        for _ in 0..100_000 {
            if let Some(v) = shared.get::<SHARED_VALUES>() {
                assert!(v.iter().all(|&x| x == v[0]), "{v:?}");
            }
        }
    });
    for i in 0..100_000 {
        out.set(&[i as f32; SHARED_VALUES]);
    }
    reader.join().unwrap();
}

#[test]
fn standard_keys_have_their_names() {
    for nav in crate::Nav::ALL {
        assert_eq!(crate::Nav::from_key(nav.key()), Some(nav));
    }
    assert_eq!(crate::Nav::from_key("I"), None);
}

/// Reads and patches this process, like Sea does the game, and puts code at a fixed address.
#[test]
fn a_call_is_sent_to_a_stub() {
    unsafe extern "C" fn copy(
        _: *mut c_void,
        at: usize,
        out: *mut u8,
        n: usize,
        _: *mut Str,
    ) -> u32 {
        // SAFETY: the test's own bytes, and the SDK's output of that length.
        unsafe { std::ptr::copy(at as *const u8, out, n) };
        OK
    }
    unsafe extern "C" fn close(
        _: *mut c_void,
        anchor: usize,
        _: *const u8,
        _: usize,
        out: *mut usize,
        _: *mut Str,
    ) -> u32 {
        // SAFETY: the SDK passes a valid output.
        unsafe { out.write(anchor + 0x105) };
        OK
    }
    unsafe extern "C" fn change(
        _: *mut c_void,
        at: usize,
        pattern: Str,
        new: *const u8,
        n: usize,
        _: *mut Str,
    ) -> u32 {
        // SAFETY: the test's own bytes, a borrowed pattern and a valid input.
        unsafe {
            let old = std::slice::from_raw_parts(at as *const u8, n);
            assert!(crate::memory::matches(pattern.get(), old));
            std::ptr::copy(new, at as *mut u8, n);
        }
        OK
    }
    let host = Host::test(HostRecord {
        read: copy,
        near: close,
        patch: change,
        ..record()
    });
    let mut code = [0xe8u8, 0x10, 0, 0, 0, 0x90];
    let site = code.as_mut_ptr() as usize;
    let original = std::sync::atomic::AtomicPtr::new(null_mut());
    // SAFETY: bytes of the test that nothing runs.
    let target = unsafe { host.patch_call(site, &[0xc3], &original) }.unwrap();
    assert_eq!(target, site + 5 + 0x10);
    assert_eq!(original.into_inner() as usize, target);
    assert_eq!(code, [0xe8, 0, 1, 0, 0, 0x90]);
    let other = [0x90u8; 6];
    let unused = std::sync::atomic::AtomicPtr::new(null_mut());
    // SAFETY: as above.
    assert!(unsafe { host.patch_call(other.as_ptr() as usize, &[0xc3], &unused) }.is_err());
}
