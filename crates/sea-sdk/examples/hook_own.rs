//! The `unsafe` services, against the functions of `crates/sea-core/examples/plugin.rs`: not a plugin
//! for the game. Finds a function and a marker, reads and writes it, and hooks the function. It also
//! calls everything ABI 1.2 added and logs what comes back.
#![deny(unsafe_op_in_unsafe_fn)]

use sea_sdk::{Error, Event, Host, Image, Plugin, Shared, env, export_plugin};
use std::sync::{
    OnceLock,
    atomic::{AtomicPtr, Ordering},
};

type Target = extern "C" fn(u64) -> u64;
static ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
/// `sea:env`, which the detour adds, so that the loader sees what a game thread reads.
static ENV: OnceLock<Shared> = OnceLock::new();

extern "C" fn detour(n: u64) -> u64 {
    // SAFETY: Sea stored the original before it redirected the function here.
    let original: Target = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    let [extra] = ENV.get().map_or([0.0], |env| env.get_or([0.0]));
    original(n) + 1000 + extra as u64
}

struct HookOwn;

impl Plugin for HookOwn {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        match event {
            Event::Key("F7") => panic!("asked to"),
            Event::Message { from, name, value } => {
                host.log(&format!("message {from}:{name} {value}"));
            }
            Event::Call {
                id,
                from,
                name,
                value,
            } => {
                host.log(&format!("call {name} {value} from {from}"));
                if let Err(e) = host.reply(id, Ok(value)) {
                    host.log(&e.0);
                }
            }
            Event::Reply { result, .. } => host.log(&format!("reply {result:?}")),
            Event::MatchInfo(m) => host.log(&format!("match {m:?}")),
            Event::Score(score) => host.log(&format!("score {score:?}")),
            Event::Timer => {
                host.log("tick");
                let _ = host.timer(None);
            }
            Event::FileLoaded { path, .. } => {
                host.log(&format!("file {path}, page open {}", host.page_open()));
            }
            _ => {}
        }
    }
}

fn start(host: &Host) -> Result<(), Error> {
    host.log(&format!(
        "build {} config {:?}",
        host.build(),
        host.config()
    ));
    // SAFETY: the loader built these bytes for this test. Nothing else runs them now, and the
    // marker is only read after the plugin is loaded.
    unsafe {
        let marker = host.find("9e 37 79 b9 7f 4a 7c 15 ?? f3 9c c0 60 5c ed c8")?;
        let mut byte = [0];
        host.read(marker + 8, &mut byte)?;
        host.write(marker + 8, &[byte[0] + 1])?;
        host.log(&format!("marker was {}", byte[0]));

        // mov rax, imm64 / 8 bytes of nop
        let pattern = "48 b8 ef be 0d f0 0d f0 ad ba 0f 1f 84 00 00 00 00 00";
        let target = host.find(pattern)?;
        host.hook(target, pattern, detour as Target as *const (), &ORIGINAL)?;
        host.log("hooked");
    }
    for bad in ["zz", "de ad be ef de ad be ef 01 02 03"] {
        // SAFETY: only searches.
        if let Err(e) = unsafe { host.find(bad) } {
            host.log(&format!("find: {e}"));
        }
    }
    // SAFETY: an unmapped address, refused without a write.
    if let Err(e) = unsafe { host.write(16, &[0]) } {
        host.log(&format!("write: {e}"));
    }
    let name = |path: &str| {
        let file = host.served(path);
        file.and_then(|file| Some(file.file_name()?.to_string_lossy().into_owned()))
    };
    host.log(&format!(
        "served {:?} {:?}",
        name("a/theirs"),
        name("a/own")
    ));
    host.overlay(Some("hooked"))?;
    let at = Image {
        x: 0.5,
        width: Some(0.25),
        page: true,
        ..Image::default()
    };
    host.image("content/a.png", Some(at))?;
    host.image("content/none.png", None)?;
    if let Err(e) = host.image("content/a.png", Some(Image { x: 2.0, ..at })) {
        host.log(&format!("image: {e}"));
    }
    parity(host)?;
    shared(host)?;
    host.bind("F7", true)?;
    host.timer(Some(std::time::Duration::from_millis(100)))
}

/// What ABI 1.4 added.
fn shared(host: &Host) -> Result<(), Error> {
    let numbers = host.shared("hooker:numbers")?;
    let mut out = host.publish("numbers")?;
    out.set(&[1.5]);
    host.log(&format!("shared {:?}", numbers.get_or([0.0, 2.5])));
    if let Err(e) = host.publish("numbers") {
        host.log(&format!("publish: {e}"));
    }
    // This plugin is the weather engine of the test, until it panics.
    let _ = ENV.set(host.shared(env::TOPIC)?);
    host.publish(env::TOPIC)?.set(&[2000.0]);
    Ok(())
}

/// What ABI 1.2 added; the answers that are events are logged in `event`.
fn parity(host: &Host) -> Result<(), Error> {
    host.listen("hooker:said", true)?;
    host.expose("echo", true)?;
    host.emit("said", "[1]", true)?;
    host.call("hooker", "echo", "2")?;
    host.call("hooker", "none", "0")?;
    host.store_set("n", "7")?;
    host.log(&format!("store {:?}", host.store_get("n")));
    let sound = host.sound("content/a.wav", 0.5)?;
    host.stop_sound(sound, std::time::Duration::ZERO)?;
    host.game_rule(r#"{"when": {"home": 101}, "set": {"minutes": 20}}"#)?;
    host.camera(r#"{"distance": 1.5}"#)?;
    host.uniform(r#"{"right": 99}"#)?;
    host.video(r#"{"when": {"stage": 1}, "path": "movie/a.usm"}"#)?;
    if let Err(e) = host.camera(r#"{"distance": 9}"#) {
        host.log(&format!("refused: {e}"));
    }
    Ok(())
}

/// Changes the function and refuses, so that Sea takes both changes back.
fn refuse(host: &Host) -> Result<(), Error> {
    if let Err(e) = host.publish(env::TOPIC) {
        host.log(&format!("publish: {e}"));
    }
    // mov rax, imm64 / 8 bytes of nop / add rax, rcx / ret
    let pattern = "48 b8 0d f0 fe ca 0d f0 ad ba 0f 1f 84 00 00 00 00 00 48 01 c8 c3";
    // SAFETY: the loader built these bytes for this test, and nothing else runs them now.
    unsafe {
        let target = host.find(pattern)?;
        let page = host.near(target, &[0xc3])?;
        let mut byte = [0];
        host.read(page, &mut byte)?;
        host.log(&format!(
            "near {byte:x?}, in reach {}",
            target.abs_diff(page) < i32::MAX as usize
        ));
        // `sub` for `add`.
        host.patch(target + 18, "48 01 c8", &[0x48, 0x29, 0xc8])?;
        if let Err(e) = host.patch(target + 18, "48 01 c8", &[0x90; 3]) {
            host.log(&format!("patch: {e}"));
        }
        host.hook(
            target,
            &pattern[..18 * 3 - 1],
            detour as Target as *const (),
            &ORIGINAL,
        )?;
        let call: Target = std::mem::transmute(target);
        host.log(&format!("changed {:x}", call(1)));
    }
    Err(Error("refused as asked".into()))
}

export_plugin!(|host: &Host| match if host.config() == "refuse = true" {
    refuse(host)
} else {
    start(host)
} {
    Ok(()) => Some(HookOwn),
    Err(e) => {
        host.log(&e.0);
        None
    }
});
