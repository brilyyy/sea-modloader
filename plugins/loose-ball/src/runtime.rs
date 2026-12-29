//! Hook installation, 60 Hz worker and plugin events.
use crate::{
    config::{self, LooseConfig},
    logic::{Live, Loose, ProcReader},
    shared::{SHARED, choose},
};
use arc_swap::ArcSwap;
use sea_sdk::{Event, Host, Plugin};
use sea_sdk::{
    code,
    memory::{self, peek, plausible},
};
use std::sync::atomic::Ordering::Relaxed;
use std::{
    collections::VecDeque,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

static CONFIG: OnceLock<ArcSwap<LooseConfig>> = OnceLock::new();
static LOGS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static STATUS: Mutex<Option<Live>> = Mutex::new(None);

/// The only game build these addresses are for, and the one `find` that gives its base.
const BUILD: &str = "8d4c47cdba44723b286a9297911e2583ac0b6d0e18d1701fc6085e03428de3b9";
const BASE_PATTERN: &str = "40 53 48 83 ec 40 f3 0f 10 42 44 48 8b d9";
const BASE_RVA: usize = 0x8abb30;

const SIG_SITE: &str =
    "8b 9c 24 80 00 00 00 48 8b cf 8b d3 e8 ?? ?? ?? ?? 48 8b 8f 50 6d 00 00 89 41 78 eb 32";
const SIG_MATCH: &str = "48 8b 05 ?? ?? ?? ?? 48 8b 48 40 48 8b 80 a8 2a 00 00 48 89 45 50";
const SIG_BALL: &str = "48 89 35 ?? ?? ?? ?? 48 39 71 20 74 43 89 74 24 40 48 8d";
const JUMP_PATTERN: &str = "48 8b 8f 50 6d 00 00 89 41 78 eb 32";
const BACK_PATTERN: &str = "48 8b 87 50 6d 00";

pub(crate) fn wlog(line: impl Into<String>) {
    let line = line.into();
    if let Ok(mut q) = LOGS.try_lock() {
        if q.len() >= 100 {
            q.pop_front();
        }
        q.push_back(line);
    }
}

pub(crate) fn live_config() -> Option<std::sync::Arc<LooseConfig>> {
    CONFIG.get().map(|slot| slot.load_full())
}
pub(crate) fn current_config() -> Option<LooseConfig> {
    live_config().map(|c| (*c).clone())
}
pub(crate) fn update_config(cfg: LooseConfig) {
    if let Some(slot) = CONFIG.get() {
        slot.store(std::sync::Arc::new(cfg));
    }
}
pub fn live() -> Live {
    let shown = STATUS.lock().ok().and_then(|live| live.clone());
    shown.unwrap_or_default()
}

pub fn drain_logs(host: &Host) {
    let lines: Vec<String> = LOGS
        .try_lock()
        .map(|mut q| q.drain(..).collect())
        .unwrap_or_default();
    for line in lines {
        host.log(&line);
    }
}

unsafe extern "system" fn loose_choose(ai: usize, choice: i32) -> i32 {
    if !plausible(ai) {
        return choice;
    }
    // SAFETY: `ai` is the game's match/AI object passed to the choice function.
    let team = unsafe { peek::<u32>(ai + 8) }.map(|t| t as usize);
    choose(&SHARED, team, ai, choice)
}

fn read_i32_host(host: &Host, at: usize) -> Result<i32, String> {
    let mut b = [0u8; 4];
    // SAFETY: verified build.
    unsafe { host.read(at, &mut b) }.map_err(|e| e.0)?;
    Ok(i32::from_le_bytes(b))
}

fn install(host: &Host) -> Result<usize, String> {
    if host.build() != BUILD {
        return Err(format!("unknown game build {}", host.build()));
    }
    // SAFETY: verified build.
    let base = unsafe { host.find(BASE_PATTERN) }
        .map_err(|e| format!("base function: {}", e.0))?
        .checked_sub(BASE_RVA)
        .ok_or("base function below image")?;
    // SAFETY: verified build patterns.
    let mt = unsafe { host.find(SIG_MATCH) }.map_err(|e| format!("match code: {}", e.0))?;
    let g_match = mt
        .wrapping_add(7)
        .wrapping_add_signed(read_i32_host(host, mt + 3)? as isize);
    let g_ball = match unsafe { host.find(SIG_BALL) } {
        Ok(bl) => bl
            .wrapping_add(7)
            .wrapping_add_signed(read_i32_host(host, bl + 3)? as isize),
        Err(e) => {
            host.log(&format!("ball code: {}; fallback holder only", e.0));
            0
        }
    };
    SHARED.g_match.store(g_match, Relaxed);
    SHARED.g_ball.store(g_ball, Relaxed);

    // SAFETY: verified build choice site.
    let site = unsafe { host.find(SIG_SITE) }.map_err(|e| format!("choice code: {}", e.0))?;
    let jump_at = site + 0x11;
    let back = site + 0x4f;
    let mut back_bytes = [0u8; 6];
    // SAFETY: verified build.
    unsafe { host.read(back, &mut back_bytes) }.map_err(|e| e.0)?;
    if !memory::matches(BACK_PATTERN, &back_bytes) {
        return Err("choice code after the call is not the expected one".into());
    }
    let mut stub = Vec::with_capacity(64);
    // sub rsp,0x20; mov rcx,rdi; mov edx,eax; mov rax,loose_choose; call rax
    stub.extend_from_slice(&[
        0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xf9, 0x89, 0xc2, 0x48, 0xb8,
    ]);
    stub.extend_from_slice(&(loose_choose as *const () as usize as u64).to_le_bytes());
    stub.extend_from_slice(&[0xff, 0xd0]);
    // mov rcx,[rdi+0x6d50]; mov [rcx+0x78],eax; add rsp,0x20; mov rax,back; jmp rax
    stub.extend_from_slice(&[0x48, 0x8b, 0x8f, 0x50, 0x6d, 0x00, 0x00, 0x89, 0x41, 0x78]);
    stub.extend_from_slice(&[0x48, 0x83, 0xc4, 0x20, 0x48, 0xb8]);
    stub.extend_from_slice(&(back as u64).to_le_bytes());
    stub.extend_from_slice(&[0xff, 0xe0]);
    let near = host.near(jump_at, &stub).map_err(|e| e.0)?;
    let replacement = code::jump_patch(jump_at, near, 12)?;
    // SAFETY: the verified build, and the new code is ready.
    unsafe { host.patch(jump_at, JUMP_PATTERN, &replacement) }?;
    host.log(&format!("choice code hooked at {jump_at:x} -> {near:x}"));
    Ok(base)
}

fn worker_loop(folder: std::path::PathBuf, cfg: LooseConfig) {
    let mut loose = Loose::new(cfg, &SHARED);
    loose.load_passes(&folder);
    let mut next_status = 0.0;
    let mut next_report = 60.0;
    let started = Instant::now();
    let mut last_log = 0.0f64;
    loop {
        std::thread::sleep(Duration::from_millis(16));
        if let Some(cfg) = live_config() {
            loose.change_config((*cfg).clone());
        }
        let now = started.elapsed().as_secs_f64();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            loose.step(now, &ProcReader);
        }));
        if r.is_err() {
            if now - last_log > 5.0 {
                last_log = now;
                wlog("loose ball frame error caught; continuing");
            }
            continue;
        }
        if now >= next_status {
            next_status = now + 0.5;
            loose.save_passes(&folder);
            if let Ok(mut live) = STATUS.try_lock() {
                *live = Some(loose.live());
            }
        }
        if now >= next_report {
            next_report = now + 60.0;
            loose.log_stats();
        }
    }
}

#[derive(Default)]
pub struct LooseBall {
    pub selected: usize,
}

impl Plugin for LooseBall {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        match event {
            Event::Timer => {
                drain_logs(host);

                if host.page_open() {
                    crate::overlay::publish(host, self);
                }
            }
            Event::Key(key) => crate::overlay::key(host, self, key),
            _ => {}
        }
    }
}

pub fn start(host: &Host) -> Option<LooseBall> {
    let cfg = config::parse(host.config(), &mut |line| host.log(line));
    let _ = CONFIG.set(ArcSwap::from_pointee(cfg.clone()));
    match install(host) {
        Ok(_) => (),
        Err(e) => {
            host.log(&format!("loose-ball refused: {e}"));
            return None;
        }
    };
    if let Err(e) = host.timer(Some(Duration::from_millis(250))) {
        host.log(&e.0);
    }
    for key in sea_sdk::menu::KEYS.iter().chain(&["T", "D"]) {
        if let Err(e) = host.bind(key, true) {
            host.log(&format!("key {key}: {}", e.0));
        }
    }
    let folder = host.folder().to_owned();
    if let Err(e) = std::thread::Builder::new()
        .name("loose-ball".into())
        .spawn(move || worker_loop(folder, cfg))
    {
        // The hook already points into this DLL. Keep it loaded and leave the hook idle.
        host.log(&format!("loose ball inactive: worker failed to start: {e}"));
    } else {
        host.log("loose ball loaded");
    }
    let plugin = LooseBall::default();
    crate::overlay::publish(host, &plugin);
    Some(plugin)
}
