//! `ctx.overlay.image`, `ctx.sound` and the controller key names.

use sea_script::{Host, Stream, Voice, key_code};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

fn png(width: u32, height: u32, color: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(color);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
    out
}

/// Half a second of 440 Hz at 12000 of 32767, 48 kHz stereo, made here: a sine written with
/// Python's `wave`, then `lame --resample 48 -b 64`.
const TONE: &[u8] = include_bytes!("tone.mp3");
const TONE_FRAMES: usize = 24_000;

/// Everything a voice plays, filled a buffer at a time as the player does.
fn drain(stream: &mut Stream) -> Vec<i16> {
    let mut all = Vec::new();
    let mut buffer = [0; 882];
    loop {
        let count = stream.fill(&mut buffer);
        all.extend_from_slice(&buffer[..count]);
        if count < buffer.len() {
            assert_eq!(stream.fill(&mut buffer), 0);
            return all;
        }
    }
}

fn samples(voice: &Arc<Voice>) -> Vec<i16> {
    drain(&mut Stream::new(voice.clone()))
}

/// A mono 16 bit 8 kHz file of a constant.
fn level(frames: usize, value: i16) -> Vec<u8> {
    let mut out = wav();
    out.truncate(40);
    out[4..8].copy_from_slice(&(36 + 2 * frames as u32).to_le_bytes());
    out.extend((2 * frames as u32).to_le_bytes());
    out.extend(value.to_le_bytes().repeat(frames));
    out
}

fn wav() -> Vec<u8> {
    let mut out = b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    out.extend(8000u32.to_le_bytes());
    out.extend(16000u32.to_le_bytes());
    out.extend(*b"\x02\0\x10\0data\x02\0\0\0\0\x40");
    out
}

/// Starts one mod per `init` body, each with the same content files.
fn start(inits: &[&str]) -> (tempfile::TempDir, Host, Receiver<String>) {
    let dir = tempfile::tempdir().unwrap();
    let mut mods = Vec::new();
    for (i, init) in inits.iter().enumerate() {
        let id = format!("m{i}");
        let folder = dir.path().join(&id);
        fs::create_dir_all(folder.join("content")).unwrap();
        let file = |name: &str, bytes: &[u8]| fs::write(folder.join(name), bytes).unwrap();
        let red = [255, 0, 0, 128];
        file("content/a.png", &png(1, 1, png::ColorType::Rgba, &red));
        for n in 1..=9 {
            file(
                &format!("content/{n}.png"),
                &png(1, 1, png::ColorType::Rgba, &red),
            );
        }
        file(
            "content/g.png",
            &png(2, 1, png::ColorType::Grayscale, &[7, 9]),
        );
        file(
            "content/big.png",
            &png(2049, 1, png::ColorType::Grayscale, &[0; 2049]),
        );
        file("content/bad.png", b"not a png");
        file("content/a.wav", &wav());
        file("content/bad.wav", b"RIFF");
        // By content, not by name.
        file("content/a.mp3", &wav());
        file("content/tone.bin", TONE);
        file("content/text.mp3", b"this is not a sound, only some text");
        file("content/long.wav", &level(20_000, 10_000));
        file(
            "main.luau",
            format!("return {{init = function(ctx) {init} end}}").as_bytes(),
        );
        mods.push((id, folder));
    }
    let (tx, rx) = mpsc::channel();
    let log = move |line: &str| {
        let _ = tx.send(line.to_string());
    };
    let host = Host::start(mods, &[], &dir.path().join("data"), log);
    (dir, host.unwrap().unwrap(), rx)
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(30)).unwrap()
}

#[test]
fn images() {
    let (_dir, host, rx) = start(&[
        r#"
        local image = ctx.overlay.image
        image("content/a.png", {x = 0.5})
        image("content/g.png", {})
        -- The same file again moves it.
        image("Content\\A.png", {y = 0.25, width = 1})
        for _, bad in {
            {"content/big.png", {}}, {"content/bad.png", {}}, {"content/none.png", {}},
            {"../a.png", {}}, {"content/a.png", {x = 2}}, {"content/a.png", {width = 0}},
            {"content/a.png", {z = 1}}, {"content/a.png", {x = 0/0}},
        } do
            assert(not pcall(image, bad[1], bad[2]), bad[1])
        end
        image("content/none.png", nil)
        ctx.log("ok")
        "#,
        r#"ctx.overlay.image("content/a.png", {x = 0.75})"#,
    ]);
    assert_eq!(next(&rx), "[m0] ok");
    let images = host.images();
    assert!(host.has_images().load(std::sync::atomic::Ordering::Relaxed));
    // The first mod is drawn last, so it is on top.
    assert_eq!(images.len(), 3);
    assert_eq!(images[0].x, 0.75);
    assert_eq!(
        (images[1].x, images[1].y, images[1].width),
        (0.0, 0.25, Some(1.0))
    );
    assert_eq!(images[1].bitmap.rgba, [255, 0, 0, 128]);
    assert_eq!(images[2].bitmap.rgba, [7, 7, 7, 255, 9, 9, 9, 255]);
    assert_eq!(images[2].width, None);
}

#[test]
fn eight_images_and_removal() {
    let (_dir, host, rx) = start(&[r#"
        for i = 1, 8 do ctx.overlay.image(`content/{i}.png`, {}) end
        local ok, e = pcall(ctx.overlay.image, "content/9.png", {})
        ctx.log(tostring(e))
        -- Moving one of the eight and removing one still work.
        ctx.overlay.image("content/1.png", {x = 1})
        ctx.overlay.image("content/2.png", nil)
        ctx.overlay.image("content/9.png", {})
        ctx.log("ok")
        "#]);
    assert!(next(&rx).contains("image limit"));
    assert_eq!(next(&rx), "[m0] ok");
    assert_eq!(host.images().len(), 8);

    let (_dir, host, rx) = start(&[r#"
        ctx.overlay.image("content/a.png", {})
        ctx.overlay.image("content/a.png", nil)
        ctx.log("ok")
        "#]);
    assert_eq!(next(&rx), "[m0] ok");
    assert!(!host.has_images().load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
fn sounds() {
    let (dir, host, rx) = start(&[
        r#"
        local stop = ctx.sound("content/a.wav", {volume = 0.5})
        stop()
        stop()
        for i = 1, 8 do ctx.sound("content/a.wav") end
        ctx.sound("content/a.wav")()
        assert(not pcall(ctx.sound, "content/none.wav"))
        assert(not pcall(ctx.sound, "content/a.wav", {volume = 2}))
        "#,
        r#"ctx.sound("content/a.wav")"#,
    ]);
    // The ninth of one mod, and then another mod's.
    assert!(next(&rx).starts_with("[m0] sound"));
    assert!(next(&rx).starts_with("[m1] sound"));
    let voices = host.take_sounds().unwrap();
    assert!(host.take_sounds().is_none());
    let queued: Vec<_> = voices.try_iter().collect();
    assert_eq!(queued.len(), 9);
    assert!(queued[0].stopped());
    assert_eq!(samples(&queued[0]), [0x2000]);
    assert!(queued[1..].iter().all(|voice| !voice.stopped()));
    assert_eq!(samples(&queued[1]), [0x4000]);

    // A reload stops what the old script plays.
    fs::write(
        dir.path().join("m0/main.luau"),
        "return {init = function(ctx) ctx.log('new') end}",
    )
    .unwrap();
    while !next(&rx).contains("script reloaded") {}
    assert!(queued.iter().all(|voice| voice.stopped()));
}

#[test]
fn content_not_name() {
    let (_dir, host, rx) = start(&[r#"
        ctx.sound("content/a.mp3")
        ctx.sound("content/tone.bin")
        local ok, e = pcall(ctx.sound, "content/text.mp3")
        ctx.log(tostring(e))
        "#]);
    assert!(next(&rx).contains("not a WAV or MP3 file"));
    let voices: Vec<_> = host.take_sounds().unwrap().try_iter().collect();
    assert_eq!(voices.len(), 2);
    assert_eq!((voices[0].channels(), voices[0].rate()), (1, 8000));
    assert_eq!((voices[1].channels(), voices[1].rate()), (2, 48_000));
}

#[test]
fn mp3_samples_and_volume() {
    let full = samples(&Arc::new(Voice::new(TONE.to_vec(), 1.0).unwrap()));
    // The encoder's delay and padding are cut off.
    assert_eq!(full.len(), 2 * TONE_FRAMES);
    let peak = |s: &[i16]| s.iter().map(|s| s.unsigned_abs()).max().unwrap();
    assert!((11_500..12_500).contains(&peak(&full)), "{}", peak(&full));
    let half = samples(&Arc::new(Voice::new(TONE.to_vec(), 0.5).unwrap()));
    assert!(
        full.iter()
            .zip(&half)
            .all(|(&f, &h)| (f / 2 - h).abs() <= 1)
    );
    // ID3 tags and padding in front.
    let mut tagged = b"ID3\x04\0\0\0\0\x01\0".to_vec();
    tagged.extend([0xff; 128]);
    tagged.extend([0; 7]);
    tagged.extend(TONE);
    assert_eq!(samples(&Arc::new(Voice::new(tagged, 1.0).unwrap())), full);
    // A tag that claims more than the file.
    assert!(Voice::new(b"ID3\x04\0\0\x7f\x7f\x7f\x7f\xff\xfb".to_vec(), 1.0).is_err());
}

#[test]
fn damaged_mp3_ends_cleanly() {
    let play = |bytes: Vec<u8>| {
        if let Ok(voice) = Voice::new(bytes, 1.0) {
            let out = samples(&Arc::new(voice));
            assert!(out.len() <= 4 * TONE_FRAMES);
        }
    };
    for len in (0..TONE.len()).step_by(3) {
        play(TONE[..len].to_vec());
    }
    for at in (0..TONE.len()).step_by(7) {
        for flip in [0x01, 0x80, 0xff] {
            let mut bad = TONE.to_vec();
            bad[at] ^= flip;
            play(bad);
        }
    }
    // Another rate and channel count in the middle: those frames are skipped.
    let mut mixed = TONE.to_vec();
    // MPEG 1 layer 3, 32 kbit/s, 44.1 kHz mono: 104 bytes.
    let mut other = vec![0xff, 0xfb, 0x10, 0xc0];
    other.resize(104, 0);
    mixed.extend(other.repeat(5));
    mixed.extend(TONE);
    let voice = Arc::new(Voice::new(mixed, 1.0).unwrap());
    assert!(samples(&voice).len() >= 2 * TONE_FRAMES);
}

/// Starts `script` and returns the voices it queued.
fn queued(script: &str) -> (tempfile::TempDir, Host, Vec<Arc<Voice>>) {
    let (dir, host, rx) = start(&[&format!("{script}\nctx.log('ok')")]);
    assert_eq!(next(&rx), "[m0] ok");
    let voices = host.take_sounds().unwrap().try_iter().collect();
    (dir, host, voices)
}

#[test]
fn fade_ends_at_zero() {
    // The shorter of two fades counts, whichever is asked for first.
    let (_dir, _host, voices) = queued(
        r#"
        local stop = ctx.sound("content/long.wav", {volume = 0.5})
        stop(1)
        stop(2)
        for _, bad in {-1, 61, 0/0} do assert(not pcall(stop, bad)) end
        "#,
    );
    assert!(!voices[0].stopped());
    let out = samples(&voices[0]);
    // 1 s at 8 kHz.
    assert_eq!(out.len(), 8000);
    assert_eq!((out[0], out[3999], out[7999]), (4999, 2500, 0));
    // Linear for each frame, not for each buffer.
    assert!(out.windows(2).all(|w| w[0] >= w[1] && w[0] - w[1] <= 1));
}

#[test]
fn fade_shortened_never_lengthened() {
    let (dir, host, rx) = start(&[r#"
        local stop = ctx.sound("content/long.wav")
        stop(2)
        ctx.key("F5", function()
            stop(0.5)
            stop(3)
            ctx.log("shorter")
        end)
        ctx.log("ok")
        "#]);
    assert_eq!(next(&rx), "[m0] ok");
    let voice = host.take_sounds().unwrap().try_recv().unwrap();
    let mut stream = Stream::new(voice);
    let mut first = [0; 4000];
    assert_eq!(stream.fill(&mut first), 4000);
    assert_eq!(first[3999], 7500);
    host.press(key_code("F5").unwrap());
    assert_eq!(next(&rx), "[m0] shorter");
    // From the gain it has to 0 in 0.5 s, not the 1.5 s left of the first fade.
    let rest = drain(&mut stream);
    assert_eq!(rest.len(), 4000);
    assert!((7496..7500).contains(&rest[0]) && rest[3999] == 0);
    drop((dir, host));
    // Dropping the host stops the script's sounds at once.
    assert!(stream.voice().stopped());
}

#[test]
fn eight_voices_and_a_fading_one() {
    let (_dir, host, rx) = start(&[r#"
        local stops = {}
        for i = 1, 8 do stops[i] = ctx.sound("content/a.wav") end
        ctx.sound("content/a.wav")
        stops[5](3)
        stops[3](3)
        ctx.sound("content/a.wav")
        ctx.log("ok")
        "#]);
    assert!(next(&rx).contains("ignored: 8 are playing"));
    assert_eq!(next(&rx), "[m0] ok");
    let voices: Vec<_> = host.take_sounds().unwrap().try_iter().collect();
    // The first ninth is ignored; the second ends the oldest fading voice.
    assert_eq!(voices.len(), 9);
    let stopped: Vec<_> = (0..9).filter(|&i| voices[i].stopped()).collect();
    assert_eq!(stopped, [2]);
}

/// `SEA_AUDIO=<folder> cargo test --release -p sea-script --test media -- --ignored --nocapture`
/// decodes every MP3 below the folder and compares with `afinfo` (macOS).
#[test]
#[ignore]
fn every_mp3_of_a_folder() {
    let Some(folder) = std::env::var_os("SEA_AUDIO") else {
        return;
    };
    let mut files = Vec::new();
    let mut folders = vec![folder.into()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir::<std::path::PathBuf>(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
            {
                files.push(path);
            }
        }
    }
    let (mut slowest, mut furthest) = ((f64::MAX, None), (0.0, None));
    let (mut total, mut spent, mut failed) = (0.0, 0.0, Vec::new());
    for path in &files {
        let bytes = fs::read(path).unwrap();
        let start = Instant::now();
        let Ok(voice) = Voice::new(bytes, 1.0) else {
            failed.push(path);
            continue;
        };
        let voice = Arc::new(voice);
        let count = samples(&voice).len();
        let took = start.elapsed().as_secs_f64();
        let seconds = count as f64 / f64::from(voice.channels()) / f64::from(voice.rate());
        total += seconds;
        spent += took;
        if seconds / took < slowest.0 {
            slowest = (seconds / took, Some(path));
        }
        let off = (seconds - afinfo(path)).abs();
        if off >= furthest.0 {
            furthest = (off, Some(path));
        }
    }
    println!(
        "{} files, {total:.0} s of sound in {spent:.1} s; slowest {:.0} x real time {:?}; \
         furthest from afinfo {:.3} s {:?}",
        files.len(),
        slowest.0,
        slowest.1,
        furthest.0,
        furthest.1
    );
    assert!(failed.is_empty(), "{failed:?}");
    assert!(furthest.0 < 0.1);
}

fn afinfo(path: &Path) -> f64 {
    let out = std::process::Command::new("afinfo")
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("estimated duration: "))
        .and_then(|line| line.split(' ').next()?.parse().ok())
        .unwrap()
}

#[test]
fn broken_wav_is_an_error() {
    let (_dir, _host, rx) = start(&[r#"ctx.sound("content/bad.wav")"#]);
    assert!(next(&rx).contains("not a WAV file"));
}

#[test]
fn pad_names() {
    let names = [
        "A", "B", "X", "Y", "RB", "LB", "LT", "RT", "UP", "DOWN", "LEFT", "RIGHT", "START", "BACK",
        "LS", "RS",
    ];
    let codes: Vec<_> = names
        .iter()
        .map(|name| key_code(&format!("PAD_{name}")).unwrap())
        .collect();
    assert_eq!(codes, (0xc3..=0xd2).collect::<Vec<u8>>());
}
