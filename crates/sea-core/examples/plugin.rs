//! Checks the plugin loader without the game: the real loading code, `sea_script` and two plugins.
//! Next to the exe it needs `match_log.dll` (`plugins/match-log`) and `hook_own.dll` (an example of
//! `sea-sdk`); it writes `plugin.log` there. With the argument `1.0` or `1.1` the two DLLs are ones
//! built with that ABI, and only what it had is checked.

#[cfg(windows)]
#[path = "../src/patch/mod.rs"]
#[allow(dead_code)]
mod patch;
#[cfg(windows)]
#[path = "../src/plugin/mod.rs"]
mod plugin;

fn main() {
    #[cfg(windows)]
    if let Err(e) = app::run() {
        app::say(&format!("FAIL {e}"));
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod app {
    use super::plugin;
    use sea_script::{Committed, Event, Fixture, GAME_KEYS, Host, MatchInfo, Score};
    use std::{
        arch::naked_asm,
        fs,
        hint::black_box,
        io::Write,
        path::PathBuf,
        sync::{Arc, Mutex},
        thread,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::Memory::{
        MEMORY_BASIC_INFORMATION, PAGE_READONLY, VirtualQuery,
    };

    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    /// `hook_own` finds this, adds one to the ninth byte and leaves the page read-only.
    #[used]
    static MARKER: [u8; 16] = [
        0x9e, 0x37, 0x79, 0xb9, 0x7f, 0x4a, 0x7c, 0x15, 42, 0xf3, 0x9c, 0xc0, 0x60, 0x5c, 0xed,
        0xc8,
    ];

    /// The function `hook_own` hooks: a prologue of known bytes, then the argument is added.
    #[unsafe(naked)]
    extern "C" fn target(n: u64) -> u64 {
        naked_asm!(
            "mov rax, 0xbaadf00df00dbeef",
            ".byte 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00",
            "add rax, rcx",
            "ret",
        )
    }
    const BASE: u64 = 0xbaad_f00d_f00d_beef;

    /// What the plugin that refuses to load changes first.
    #[unsafe(naked)]
    extern "C" fn spare(n: u64) -> u64 {
        naked_asm!(
            "mov rax, 0xbaadf00dcafef00d",
            ".byte 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00",
            "add rax, rcx",
            "ret",
        )
    }
    const SPARE: u64 = 0xbaad_f00d_cafe_f00d;

    fn folder() -> PathBuf {
        std::env::current_exe().unwrap().parent().unwrap().into()
    }

    pub fn say(line: &str) {
        println!("{line}");
        let file = fs::File::options()
            .create(true)
            .append(true)
            .open(folder().join("plugin.log"));
        if let Ok(mut file) = file {
            let _ = writeln!(file, "{line}");
        }
    }

    fn check(ok: bool, what: &str) -> Result<()> {
        if !ok {
            return Err(what.into());
        }
        say(&format!("ok {what}"));
        Ok(())
    }

    type Lines = Arc<Mutex<Vec<String>>>;

    fn logger(lines: &Lines) -> impl Fn(&str) + Send + 'static {
        let lines = lines.clone();
        move |line| {
            say(&format!("  {line}"));
            lines.lock().unwrap().push(line.into());
        }
    }

    fn count(lines: &Lines, part: &str) -> usize {
        let lines = lines.lock().unwrap();
        lines.iter().filter(|line| line.contains(part)).count()
    }

    fn until(lines: &Lines, part: &str, times: usize) -> Result<()> {
        let start = Instant::now();
        while count(lines, part) < times {
            if start.elapsed() > Duration::from_secs(5) {
                return Err(format!("no log line with {part:?}").into());
            }
            thread::sleep(Duration::from_millis(10));
        }
        say(&format!("ok {part}"));
        Ok(())
    }

    /// Half a second of silence, mono 8 kHz.
    fn silent_wav() -> Vec<u8> {
        let fields: [u32; 4] = [16, 1 | 1 << 16, 8000, 16000];
        let data = [0u8; 8000];
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(fields.iter().flat_map(|field| field.to_le_bytes()));
        wav.extend((2u32 | 16 << 16).to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        wav
    }

    pub fn run() -> Result<()> {
        // The ABI the two DLLs were built with: 0, 1 or 2 for 1.x.
        let abi = match std::env::args().nth(1).as_deref() {
            Some("1.0") => 0,
            Some("1.1") => 1,
            _ => 2,
        };
        let here = folder();
        let _ = fs::remove_file(here.join("plugin.log"));
        // Never outlive a hang.
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(60));
            say("FAIL timeout");
            std::process::exit(2);
        });
        let root = here.join("plugin-test");
        let _ = fs::remove_dir_all(&root);
        let ids = ["example", "hooker", "garbage", "noentry", "refuser"];
        let mut mods = Vec::new();
        for id in ids {
            let folder = root.join("mods").join(id);
            fs::create_dir_all(&folder)?;
            mods.push((id.to_string(), folder));
        }
        fs::copy(here.join("match_log.dll"), mods[0].1.join("plugin.dll"))?;
        fs::copy(here.join("hook_own.dll"), mods[1].1.join("plugin.dll"))?;
        fs::write(mods[1].1.join("config.toml"), "a = 1")?;
        fs::write(mods[2].1.join("plugin.dll"), "not a DLL")?;
        // For `served`: a file of another mod and one of the asking mod's own.
        let roots = [0, 1].map(|at| mods[at].1.join("replace_cpk"));
        for (root, file) in [(&roots[0], "a/theirs"), (&roots[1], "a/own")] {
            fs::create_dir_all(root.join("a"))?;
            fs::write(root.join(file), "x")?;
        }
        fs::create_dir_all(mods[1].1.join("content"))?;
        fs::write(
            mods[1].1.join("content/a.png"),
            include_bytes!("../assets/logo.png"),
        )?;
        fs::write(mods[1].1.join("content/a.wav"), silent_wav())?;
        let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("no SystemRoot")?);
        fs::copy(
            system.join("System32").join("version.dll"),
            mods[3].1.join("plugin.dll"),
        )?;

        fs::copy(here.join("hook_own.dll"), mods[4].1.join("plugin.dll"))?;
        fs::write(mods[4].1.join("config.toml"), "refuse = true")?;
        let spared = black_box(spare as extern "C" fn(u64) -> u64);
        check(spared(1) == SPARE + 1, "spare before the hook")?;

        let call = black_box(target as extern "C" fn(u64) -> u64);
        check(call(1) == BASE + 1, "target before the hook")?;
        let lines = Lines::default();
        let native: Vec<_> = ids.map(String::from).into();
        let host =
            Host::start(mods, &native, &root.join("data"), logger(&lines))?.ok_or("no host")?;
        host.set_roots(Arc::new(sea_vfs::Vfs::new(roots.into())));
        // As if the overlay showed the second page: the hooker's, once both have text.
        host.set_open_page(|| 2);
        let voices = host.take_sounds().ok_or("no sounds")?;
        host.start_plugins(logger(&lines), plugin::load)?;

        until(&lines, "[example] match_log ready", 1)?;
        until(&lines, "[hooker] plugin loaded", 1)?;
        until(&lines, "[garbage] plugin refused: not loaded", 1)?;
        until(
            &lines,
            "[noentry] plugin refused: no sea_plugin entry point",
            1,
        )?;
        until(&lines, "[hooker] build 8d4c47cd", 1)?;
        check(count(&lines, "config \"a = 1\"") == 1, "config text")?;
        until(&lines, "[hooker] marker was 42", 1)?;
        until(&lines, "[hooker] hooked", 1)?;
        until(&lines, "[hooker] find: invalid pattern \"zz\"", 1)?;
        until(&lines, "[hooker] find: 0 matches", 1)?;
        until(&lines, "[hooker] write: not writable memory", 1)?;
        // What `hook_own` publishes as `sea:env`; the older ones do not.
        let env = if abi >= 2 { 2000 } else { 0 };
        check(
            call(1) == BASE + 1001 + env,
            "the hook runs, and the original under it",
        )?;
        // SAFETY: a static of our own, read again after the plugin wrote it.
        let byte = unsafe { std::ptr::read_volatile(&MARKER[8]) };
        check(byte == 43, "write reached read-only memory")?;
        let mut info = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: our own address and a whole descriptor.
        unsafe { VirtualQuery(MARKER.as_ptr().cast(), &mut info, size_of_val(&info)) };
        check(info.Protect == PAGE_READONLY, "protection restored")?;

        // The DLLs of an older ABI have no such changes to take back.
        if abi >= 2 {
            until(&lines, "[refuser] near [c3], in reach true", 1)?;
            until(
                &lines,
                "[refuser] patch: the bytes are not the expected ones",
                1,
            )?;
            until(
                &lines,
                &format!("[refuser] changed {:x}", SPARE - 1 + 1000),
                1,
            )?;
            until(&lines, "[refuser] plugin refused: it refused to load", 1)?;
            check(spared(1) == SPARE + 1, "its changes are taken back")?;
            until(
                &lines,
                "[refuser] publish: sea:env is published by the mod hooker already",
                1,
            )?;
        }
        if abi >= 1 {
            until(&lines, "[hooker] served Some(\"theirs\") None", 1)?;
            until(&lines, "[hooker] image: runtime error: x must be 0 to 1", 1)?;
            let images = host.images();
            check(
                images.len() == 1 && images[0].page.as_deref() == Some("hooker"),
                "an image for the plugin's page",
            )?;
        }
        if abi >= 2 {
            until(&lines, "[hooker] message hooker:said [1]", 1)?;
            until(&lines, "[hooker] call echo 2 from hooker", 1)?;
            until(&lines, "[hooker] reply Ok(\"2\")", 1)?;
            until(&lines, "[hooker] reply Err(\"no such mod or function\")", 1)?;
            until(&lines, "[hooker] store Some(\"7\")", 1)?;
            until(
                &lines,
                "[hooker] refused: runtime error: game.camera: distance",
                1,
            )?;
            let stored = fs::read_to_string(root.join("data/plugin/hooker.toml"))?;
            check(stored.trim() == "n = 7", "the store file of the plugin")?;
            let voice = voices.try_recv()?;
            check(voice.stopped(), "a sound started and stopped")?;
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
            let minutes = GAME_KEYS.iter().position(|&key| key == "minutes");
            let minutes = decided[minutes.ok_or("no minutes")?].as_ref();
            check(minutes.map(|d| d.0) == Some(20), "a game rule")?;
            check(host.camera() == Some([1.5, 1.0, 1.0]), "the camera")?;
            check(host.uniform().right == Some(99), "the uniform")?;
            let video = host.video(&Fixture {
                stage: Some(1),
                ..Fixture::default()
            });
            check(
                video.is_some_and(|(_, path)| &*path == "movie/a.usm"),
                "a video rule",
            )?;
        }
        // `1.0` and `1.1` say the DLLs are older; neither has shared blocks.
        if abi >= 2 {
            until(&lines, "[hooker] shared [1.5, 2.5]", 1)?;
            until(
                &lines,
                "[hooker] publish: this block is published already",
                1,
            )?;
        }
        until(&lines, "[hooker] tick", 1)?;
        host.emit_match(MatchInfo {
            home: Some(101),
            away: Some(102),
            leg: Some(1),
            home_kit: Some(2),
            away_gk_kit: Some(3),
            ..MatchInfo::default()
        });
        until(&lines, "[example] match: MatchInfo { home: Some(101)", 1)?;
        check(host.listens_score(), "the score is wanted")?;
        host.emit_score(Score {
            home: Some(2),
            away: Some(1),
            period: Some("first_half"),
            minute: Some(30),
            ..Score::default()
        });
        if abi >= 2 {
            until(
                &lines,
                "leg: Some(1), home_kit: Some(2), away_kit: None, home_gk_kit: None, away_gk_kit: Some(3)",
                1,
            )?;
            until(
                &lines,
                "[hooker] score Score { home: Some(2), away: Some(1), home_penalties: None, \
                 away_penalties: None, period: Some(\"first_half\"), minute: Some(30) }",
                1,
            )?;
        }
        let file = |path: &str| Event {
            path: path.into(),
            len: 3,
            replaced: false,
        };
        check(host.try_emit(file("a/one")), "file event queued")?;
        let page_open = if abi >= 1 { ", page open true" } else { "" };
        until(&lines, &format!("[hooker] file a/one{page_open}"), 1)?;
        host.press(0x75);
        until(&lines, "[example] F6 pressed 1 times", 1)?;
        let page = host.page(0).ok_or("no overlay page")?;
        check(
            &*page.0 == "example" && page.1.contains("team 101 v team 102"),
            "overlay text",
        )?;
        host.press(0x76);
        until(&lines, "[hooker] panic: asked to", 1)?;
        until(&lines, "[hooker] plugin gets no more events", 1)?;
        host.try_emit(file("a/two"));
        host.press(0x75);
        until(&lines, "[example] F6 pressed 2 times", 1)?;
        check(count(&lines, "file a/two") == 0, "no events after a panic")?;
        check(call(2) == BASE + 1002, "its hook stays, sea:env is empty")?;
        let failed = host.failed_plugins();
        for id in ["hooker", "garbage", "noentry"] {
            check(failed.iter().any(|f| &**f == id), "a plugin that is off")?;
        }
        check(!failed.iter().any(|f| &**f == "example"), "one that runs")?;
        check(
            abi < 2 || failed.len() == 4,
            "the one that refused to load is off too",
        )?;
        say("PASS");
        Ok(())
    }
}
