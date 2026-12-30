//! Game-thread detours and the 60 Hz housekeeping worker.
mod collision;
use crate::{
    aero::{self, Physics},
    config::{Config, VAR_COUNT},
    organic::{self, Rng, Vec3},
    overlay::{Live, Menus},
    sea_env,
};
use arc_swap::ArcSwap;
use sea_sdk::{Event, Host, MatchInfo, Plugin};
use sea_sdk::{
    code,
    memory::{self, original, peek, plausible},
};
use std::{
    collections::VecDeque,
    sync::{
        Mutex, OnceLock,
        atomic::{
            AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize,
            Ordering::{Acquire, Relaxed, Release},
        },
    },
    time::Duration,
};

/// The only game build these addresses are for, and the one `find` that gives its base.
const BUILD: &str = "8d4c47cdba44723b286a9297911e2583ac0b6d0e18d1701fc6085e03428de3b9";
const BASE_PATTERN: &str = "40 53 48 83 ec 40 f3 0f 10 42 44 48 8b d9";
const BASE_RVA: usize = 0x8abb30;

static CONFIG: OnceLock<ArcSwap<Config>> = OnceLock::new();

pub(crate) fn live_config() -> Option<std::sync::Arc<Config>> {
    CONFIG.get().map(|slot| slot.load_full())
}

pub(crate) fn update_config(config: Config) {
    if let Some(slot) = CONFIG.get() {
        set_topup(aero::share_topup(&config.aero));
        if !config.organic.enabled || !config.organic.ball_values {
            set_vars([1.0; VAR_COUNT]);
        }
        slot.store(std::sync::Arc::new(config));
    }
}

pub(crate) fn current_config() -> Option<Config> {
    live_config().map(|c| (*c).clone())
}

const fn null() -> std::sync::atomic::AtomicPtr<()> {
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut())
}
static TOUCH_ORIGINAL: std::sync::atomic::AtomicPtr<()> = null();
static AERO_ORIGINAL: std::sync::atomic::AtomicPtr<()> = null();

/// Touch call site and Aero acceleration call in the verified build.
const SIG_TOUCH: &str = "e8 ?? ?? ?? ?? 48 8b 44 24 58 f3 0f 10 64 24 68";
const SIG_AERO: &str = "48 8d 4c 24 30 e8 ?? ?? ?? ?? f3 0f 10 44 24 30 f3 0f 10 4c 24 34 f3 0f 10 54 24 38 f3 41 0f 59 c2";
const SIG_GRAV: &str =
    "e8 ?? ?? ?? ?? f3 0f 10 0d ?? ?? ?? ?? f3 0f 5e c8 f3 0f 10 57 10 f3 0f 5c d1";
const SIG_RAIN: &str = "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 8b 05 ?? ?? ?? ?? 48 8b f1 48 8b 98 c0 02 00 00 48 8b cb e8 ?? ?? ?? ?? 84 c0 74";

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static TOUCH_RNG: AtomicU32 = AtomicU32::new(0x1357_9bdf);
static AERO_RNG: AtomicU32 = AtomicU32::new(0x2468_ace1);
static TOUCH_CNT: AtomicU32 = AtomicU32::new(0);
static AERO_CNT: AtomicU32 = AtomicU32::new(0);
static AERO_STEPS: AtomicU64 = AtomicU64::new(0);
static AERO_LINKED: AtomicBool = AtomicBool::new(false);
static SHARES: [AtomicU32; 5] = [const { AtomicU32::new(0x3f80_0000) }; 5];
static TOPUP: [AtomicU32; 5] = [const { AtomicU32::new(0x3f80_0000) }; 5];
static VARS: [AtomicU32; VAR_COUNT] = [const { AtomicU32::new(0x3f80_0000) }; VAR_COUNT];
static WET: AtomicBool = AtomicBool::new(false);
static WEATHER_RAIN: AtomicBool = AtomicBool::new(false);
static WEATHER_SNOW: AtomicBool = AtomicBool::new(false);
static MATCH_SEQ: AtomicU64 = AtomicU64::new(0);
static RAIN_PTR: AtomicUsize = AtomicUsize::new(0);
static WIND_X: AtomicU32 = AtomicU32::new(0);
static WIND_Z: AtomicU32 = AtomicU32::new(0);
/// The parts of the weather engine's values the detours need: the density of the air (`NaN`: not
/// published) and whether it decides about the wet pitch.
static ENV_AIR: AtomicU32 = AtomicU32::new(f32::NAN.to_bits());
static ENV_WIND: AtomicBool = AtomicBool::new(false);
static ENV_PITCH: AtomicBool = AtomicBool::new(false);
static BALL_TABLE: AtomicUsize = AtomicUsize::new(0);

static LOGS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
/// Indexes the overlay's goal net states.
static NET_STATE: AtomicU8 = AtomicU8::new(NET_WAITING);
const NET_WAITING: u8 = 0;
const NET_UNKNOWN: u8 = 1;
const NET_FOREIGN: u8 = 2;
const NET_OFF: u8 = 3;
const NET_SOFT: u8 = 4;
const NET_SOFT_WAITING: u8 = 5;
pub(crate) const NET_NAMES: [&str; 6] = [
    "no match",
    "as in the game, because this build is unknown",
    "left to another mod",
    "as in the game",
    "softer",
    "softer from the next match on",
];
static PHYS_STATE: AtomicU8 = AtomicU8::new(0);
static PHYS_OTHER: AtomicU32 = AtomicU32::new(0);
static KICKS_SEEN: AtomicU32 = AtomicU32::new(0);
static LAST_CONTACT: AtomicU32 = AtomicU32::new(0);
static LAST_LAUNCH: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static TOUCH_WHY: OnceLock<String> = OnceLock::new();
static AERO_WHY: OnceLock<String> = OnceLock::new();

fn f32_bits(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Relaxed))
}
fn store_f32(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Relaxed);
}
fn wlog(line: impl Into<String>) {
    let line = line.into();
    if let Ok(mut q) = LOGS.try_lock() {
        if q.len() >= 100 {
            q.pop_front();
        }
        q.push_back(line);
    }
}
/// What the overlay's status lines show.
pub fn live() -> Live<'static> {
    let mut live = Live {
        touch_why: TOUCH_WHY.get().map(String::as_str),
        aero_why: AERO_WHY.get().map(String::as_str),
        linked: AERO_LINKED.load(Relaxed),
        last_kick: (KICKS_SEEN.load(Relaxed) > 0).then(|| {
            let [x, y, z] = std::array::from_fn(|i| f32_bits(&LAST_LAUNCH[i]));
            (LAST_CONTACT.load(Relaxed), Vec3 { x, y, z })
        }),
        shares: load_shares(),
        vars: load_vars(),
        touched: TOUCH_CNT.load(Relaxed),
        seen: KICKS_SEEN.load(Relaxed),
        wet: WET.load(Relaxed),
        snow: WEATHER_SNOW.load(Relaxed),
        env_pitch: sea_env::leads(),
        wind: [f32_bits(&WIND_X), f32_bits(&WIND_Z)],
        env_wind: ENV_WIND.load(Relaxed),
        env_air: Some(f32_bits(&ENV_AIR)).filter(|air| !air.is_nan()),
        phys_state: PHYS_STATE.load(Relaxed),
        phys_other: PHYS_OTHER.load(Relaxed),
        net: NET_STATE.load(Relaxed),
        ..Live::default()
    };
    collision::fill(&mut live);
    live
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

/// The five shares written by the last touch; 1.0 means Aero's own setting.
pub fn set_shares(v: [f32; 5]) {
    for i in 0..5 {
        store_f32(&SHARES[i], v[i]);
    }
}
pub fn load_shares() -> [f32; 5] {
    std::array::from_fn(|i| f32_bits(&SHARES[i]))
}
pub fn load_topup() -> [f32; 5] {
    std::array::from_fn(|i| f32_bits(&TOPUP[i]))
}
fn set_topup(v: [f32; 5]) {
    for i in 0..5 {
        store_f32(&TOPUP[i], v[i]);
    }
}
pub fn load_vars() -> [f32; 13] {
    std::array::from_fn(|i| f32_bits(&VARS[i]))
}
fn set_vars(v: [f32; 13]) {
    for i in 0..13 {
        store_f32(&VARS[i], v[i]);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vec3C {
    x: f32,
    y: f32,
    z: f32,
}
impl From<Vec3> for Vec3C {
    fn from(v: Vec3) -> Self {
        Self {
            x: v.x,
            y: v.y,
            z: v.z,
        }
    }
}
impl From<Vec3C> for Vec3 {
    fn from(v: Vec3C) -> Self {
        Self {
            x: v.x,
            y: v.y,
            z: v.z,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct StateC {
    x: f32,
    y: f32,
    z: f32,
    vx: f32,
    vy: f32,
    vz: f32,
    sx: f32,
    sy: f32,
    sz: f32,
}

type TouchFn = unsafe extern "system" fn(usize, *mut Vec3C, *mut Vec3C);
type AeroFn = unsafe extern "system" fn(
    *mut Vec3C,
    f32,
    u8,
    *mut StateC,
    *const Vec3C,
    *const f32,
) -> *mut Vec3C;

unsafe extern "system" fn touch_detour(ctx: usize, out1: *mut Vec3C, out2: *mut Vec3C) {
    // SAFETY: TOUCH_ORIGINAL is the game's touch function or a previous hook.
    let Some(next) = (unsafe { original::<TouchFn>(&TOUCH_ORIGINAL) }) else {
        return;
    };
    // SAFETY: forward the three arguments used by FL_2027 at 0x865d70.
    unsafe { next(ctx, out1, out2) };
    let Some(cfg) = live_config() else { return };
    if out1.is_null() || out2.is_null() || !plausible(ctx) {
        return;
    }
    // SAFETY: the game reads the contact record at ctx+8 before filling the two output vectors.
    let (contact, mut a, mut b) = unsafe {
        let touch = ((ctx + 8) as *const usize).read_unaligned();
        if !plausible(touch) {
            return;
        }
        (
            (touch as *const u32).read_unaligned(),
            Vec3::from(out1.read_unaligned()),
            Vec3::from(out2.read_unaligned()),
        )
    };
    let before = (a, b);
    let env = organic::TouchEnv {
        aero_linked: AERO_LINKED.load(Relaxed),
        topup: load_topup(),
        wet: WET.load(Relaxed),
    };
    let mut rng = Rng(TOUCH_RNG.load(Relaxed) | 1);
    let res = organic::apply(&cfg.organic, &env, contact, &mut a, &mut b, &mut rng);
    if cfg.organic.log && before.0.norm() >= cfg.organic.lthr {
        crate::calibration::kick(contact, a, b);
    }
    TOUCH_RNG.store(rng.0, Relaxed);
    note_kick(&cfg.organic, contact, before.0);
    if let Some(shares) = res.shares
        && AERO_LINKED.load(Relaxed)
    {
        set_shares(shares);
    }
    if res.applied {
        TOUCH_CNT.fetch_add(1, Relaxed);
    }
    if (a, b) != before {
        // SAFETY: the same output vectors of the hooked call.
        unsafe {
            out1.write_unaligned(a.into());
            out2.write_unaligned(b.into());
        }
    }
}

/// The kicks the original's hook records: the kinds it looks at, fast enough, before any change.
fn note_kick(cfg: &crate::config::OrganicConfig, contact: u32, launch: Vec3) {
    let speed = launch.norm();
    if !cfg.enabled || contact > 31 || speed * speed < cfg.thr * cfg.thr {
        return;
    }
    if organic::mask_value(cfg) & (1 << contact) == 0 && (!cfg.log || matches!(contact, 6 | 7)) {
        return;
    }
    LAST_CONTACT.store(contact, Relaxed);
    for (slot, v) in LAST_LAUNCH.iter().zip([launch.x, launch.y, launch.z]) {
        store_f32(slot, v);
    }
    KICKS_SEEN.fetch_add(1, Relaxed);
}

unsafe extern "system" fn aero_detour(
    out: *mut Vec3C,
    dt: f32,
    flag: u8,
    state: *mut StateC,
    spin: *const Vec3C,
    table: *const f32,
) -> *mut Vec3C {
    // SAFETY: AERO_ORIGINAL is the game's ball acceleration function or a previous hook.
    let Some(next) = (unsafe { original::<AeroFn>(&AERO_ORIGINAL) }) else {
        return out;
    };
    // SAFETY: identical arguments.
    let res = unsafe { next(out, dt, flag, state, spin, table) };
    let Some(cfg) = live_config() else { return res };
    if out.is_null() || !plausible(state as usize) {
        return res;
    }
    if !table.is_null() && plausible(table as usize) {
        BALL_TABLE.store(table as usize, Relaxed);
    }
    if !cfg.aero.enabled {
        return res;
    }
    AERO_STEPS.fetch_add(1, Relaxed);
    // SAFETY: state and out belong to this acceleration call.
    let mut st = unsafe { *state };
    let mut o = Vec3::from(unsafe { *out });
    let spin_in = if plausible(spin as usize) {
        unsafe { (*spin).into() }
    } else {
        Vec3::default()
    };

    let vel = Vec3 {
        x: st.vx,
        y: st.vy,
        z: st.vz,
    };
    if cfg.aero.log {
        crate::calibration::flight(vel, spin_in, [st.x, st.y, st.z]);
    }
    let h2 = vel.x * vel.x + vel.z * vel.z;
    let mut baseline = Vec3::default();
    if h2 > 7.716 {
        let mut scr = Vec3C::default();
        let zero = Vec3C::default();
        // SAFETY: another call of the same verified function with a scratch output and zero spin.
        let _ = unsafe { next(&mut scr, 0.0, flag, state, &zero, table) };
        let scr = Vec3::from(scr);
        baseline = scr;
        // Thinner air bends the ball less.
        let air = f32_bits(&ENV_AIR);
        if !air.is_nan() {
            o.x += (o.x - scr.x) * (air - 1.0);
            o.y += (o.y - scr.y) * (air - 1.0);
            o.z += (o.z - scr.z) * (air - 1.0);
        }
        let inertia = IMAGE_BASE
            .load(Relaxed)
            .checked_add(0x349f740)
            .and_then(|at| unsafe { peek::<f32>(at) })
            .filter(|v| *v > 0.0 && *v <= 0.5)
            .unwrap_or(1.0);
        let cnt = AERO_CNT.load(Relaxed);
        let mut sp = Vec3 {
            x: st.sx,
            y: st.sy,
            z: st.sz,
        };
        aero::post_adjust(
            &cfg.aero,
            &mut o,
            scr,
            st.y,
            vel,
            &mut sp,
            dt,
            cnt,
            load_shares(),
            inertia,
        );
        sp = sea_env::faded(
            Vec3 {
                x: st.sx,
                y: st.sy,
                z: st.sz,
            },
            sp,
        );
        st.sx = sp.x;
        st.sy = sp.y;
        st.sz = sp.z;
        AERO_CNT.store(cnt.wrapping_add(1), Relaxed);
    }

    // Wind, only above the grass.
    let wind = [f32_bits(&WIND_X), f32_bits(&WIND_Z)];
    let wa = aero::wind_accel(wind, st.y);
    o.x += wa.x;
    o.z += wa.z;

    // Real match-ball drag from the measured drag coefficient.
    if cfg.aero.phys && cfg.aero.rdrag && h2 > 7.716 {
        let vars = load_vars();
        let mut gv = vars[1];
        if !(gv > 0.5 && gv < 2.0) {
            gv = 1.0;
        }
        gv = if gv > 1.04 {
            gv - 0.04
        } else if gv < 0.96 {
            gv + 0.04
        } else {
            1.0
        };
        let k = (cfg.aero.p_drag / 0.60) * gv;
        let air = (cfg.aero.p_air / 1.10)
            * match f32_bits(&ENV_AIR) {
                air if !air.is_nan() => air,
                _ if WEATHER_SNOW.load(Relaxed) => 1.05,
                _ => 1.0,
            };
        let speed = (h2 + vel.y * vel.y).sqrt();
        let dk = aero::drag_k(speed, k, air);
        // The zero-spin acceleration already contains the game's drag and gravity.
        aero::replace_drag(&mut o, baseline, vel, dk);
    }

    let position = [st.x, st.y, st.z];
    sea_env::roll(&mut o, position, vel, dt, WET.load(Relaxed), cfg.aero.log);

    // SAFETY: write the ball's spin back and the adjusted acceleration to the same locals.
    unsafe {
        (*state).sx = st.sx;
        (*state).sy = st.sy;
        (*state).sz = st.sz;
        *out = o.into();
    }
    res
}

fn find_base(host: &Host) -> Result<usize, String> {
    // SAFETY: verified build.
    let found = unsafe { host.find(BASE_PATTERN) }.map_err(|e| e.0)?;
    found
        .checked_sub(BASE_RVA)
        .ok_or_else(|| "base below image".into())
}

fn read_i32(host: &Host, at: usize) -> Result<i32, String> {
    let mut b = [0u8; 4];
    // SAFETY: verified build address.
    unsafe { host.read(at, &mut b) }.map_err(|e| e.0)?;
    Ok(i32::from_le_bytes(b))
}

fn install(host: &Host, log: &mut impl FnMut(&str)) -> Result<(), String> {
    if host.build() != BUILD {
        return Err(format!("unknown game build {}", host.build()));
    }
    let base = find_base(host)?;
    IMAGE_BASE.store(base, Relaxed);

    let mut any = false;
    let mut errors = Vec::new();
    // Organic Ball: redirect the touch call to our detour, keeping the old target for chaining.
    match unsafe { host.find(SIG_TOUCH) }
        .map_err(|e| format!("touch call: {}", e.0))
        .and_then(|touch| {
            // SAFETY: the signature of the verified build is this call, and the detour has its ABI.
            unsafe {
                host.patch_call(
                    touch,
                    &code::abs_jump(touch_detour as *const () as usize),
                    &TOUCH_ORIGINAL,
                )
            }
            .map(|target| (touch, target))
            .map_err(String::from)
        }) {
        Ok(patch) => {
            log(&format!(
                "touch call at {:x} -> game {:x}",
                patch.0, patch.1
            ));
            any = true;
        }
        Err(e) => {
            log(&format!("touch call not hooked: {e}"));
            let _ = TOUCH_WHY.set(e.clone());
            errors.push(e);
        }
    }
    // Aero: the call is the 6th byte of SIG_AERO (after `lea rcx,[rsp+30]`).
    match unsafe { host.find(SIG_AERO) }
        .map_err(|e| format!("ball code: {}", e.0))
        .and_then(|found| {
            let site = found + 5;
            // SAFETY: the signature of the verified build is this call, and the detour has its ABI.
            unsafe {
                host.patch_call(
                    site,
                    &code::abs_jump(aero_detour as *const () as usize),
                    &AERO_ORIGINAL,
                )
            }
            .map(|target| (site, target))
            .map_err(String::from)
        }) {
        Ok(patch) => {
            AERO_LINKED.store(true, Relaxed);
            log(&format!(
                "ball acceleration at {:x} -> game {:x}",
                patch.0, patch.1
            ));
            any = true;
        }
        Err(e) => {
            log(&format!("ball acceleration not hooked: {e}"));
            let _ = AERO_WHY.set(e.clone());
            errors.push(e);
        }
    }
    match collision::install_hit(host, base) {
        Ok(()) => {
            log("player contacts hooked");
            any = true;
        }
        Err(e) => {
            log(&format!("player contacts unavailable: {e}"));
            collision::hit_refused(&e);
            errors.push(e);
        }
    }
    let bounce = collision::install_bounce(host, base);
    any |= bounce.is_ok();
    match bounce {
        Ok(()) => log("pitch bounce hooked"),
        Err(e) => {
            log(&format!("pitch bounce unavailable: {e}"));
            errors.push(e);
        }
    }
    if !any {
        return Err(errors.join("; "));
    }

    // Gravity global, if its signature is intact (logged for calibration).
    if let Ok(g) = unsafe { host.find(SIG_GRAV) }
        && let Ok(rel) = read_i32(host, g + 9)
    {
        let ga = g.wrapping_add(13).wrapping_add_signed(rel as isize);
        let mut b = [0u8; 4];
        if unsafe { host.read(ga, &mut b) }.is_ok() {
            let v = f32::from_le_bytes(b);
            if (1.0..30.0).contains(&v) {
                log(&format!("ball gravity at {ga:x}: {v:.4}"));
            }
        }
    }
    // Rain switch pointer.
    if let Ok(rv) = unsafe { host.find(SIG_RAIN) }
        && let Ok(rel) = read_i32(host, rv + 18)
    {
        RAIN_PTR.store(
            rv.wrapping_add(22).wrapping_add_signed(rel as isize),
            Relaxed,
        );
    } else {
        log("rain switch signature not found: weather fallback only");
    }

    Ok(())
}

// ---------- 60 Hz housekeeping worker ----------

#[derive(Default)]
struct RainState {
    last: Option<bool>,
    state: Option<bool>,
    same: u8,
    reads: u32,
    misses: u32,
    frames: u32,
    turns: u32,
    told: bool,
}

impl RainState {
    fn reset(&mut self) {
        *self = RainState::default();
    }
    fn step(&mut self, reading: Option<bool>) {
        self.frames = self.frames.saturating_add(1);
        match reading {
            None => self.misses = self.misses.saturating_add(1),
            Some(r) => {
                self.reads = self.reads.saturating_add(1);
                if self.last == Some(r) {
                    self.same = self.same.saturating_add(1);
                } else {
                    if self.last.is_some() {
                        self.turns = self.turns.saturating_add(1);
                    }
                    self.last = Some(r);
                    self.same = 1;
                }
                if self.same >= 30 {
                    self.state = Some(r);
                }
            }
        }
        if !self.told
            && self.frames >= 1800
            && self.reads > 0
            && (self.misses > 60 || self.turns > 10)
        {
            self.told = true;
            wlog(format!(
                "rain switch unsteady ({} reads, {} missed, {} turns): kept {}",
                self.reads,
                self.misses,
                self.turns,
                if self.state == Some(true) {
                    "wet"
                } else {
                    "dry"
                }
            ));
        }
    }
    fn wet_now(&self, weather_rain: bool) -> bool {
        if WEATHER_SNOW.load(Relaxed) {
            return false;
        }
        if let Some(state) = self.state {
            return state;
        }
        if RAIN_PTR.load(Relaxed) == 0 || (self.reads == 0 && self.frames >= 300) {
            return weather_rain;
        }
        false
    }
}

fn read_raining() -> Option<bool> {
    let g = RAIN_PTR.load(Relaxed);
    if g == 0 {
        return None;
    }
    let mut b = [0u8; 8];
    if !memory::read(g, &mut b) {
        return None;
    }
    let a = u64::from_le_bytes(b) as usize;
    if !plausible(a) || !memory::read(a + 0x2c0, &mut b) {
        return None;
    }
    let c = u64::from_le_bytes(b) as usize;
    if !plausible(c) {
        return None;
    }
    let mut one = [0u8; 1];
    if !memory::read(c + 0x85, &mut one) {
        return None;
    }
    Some(one[0] != 0)
}

// ---------- goal net (steps aside when another net mod changes it) ----------
const NET_LIST: usize = 0x34465f0;
const NET_LIVE: usize = 0x36f1b60;
const NET_FN: usize = 0x4bece0;
const NET_VT: usize = 0x25aad90;
const NET_STRENGTH: usize = 0x3446460;
const NET_CODE: usize = 0x4aa790;
const NET_CODE_LEN: usize = 0x76e;
const NET_CODE_SUM: u32 = 838_809_882;
const NET_LIST_SUM: u32 = 3_783_669_675;
const NET_N: usize = 48;

#[derive(Default)]
struct Net {
    orig: Option<Vec<[f32; 6]>>,
    soft: Vec<[f32; 6]>,
    kind: Vec<u32>,
    out: Option<String>,
    strikes: u8,
}

fn read_u32_proc(at: usize) -> Option<u32> {
    let mut b = [0u8; 4];
    memory::read(at, &mut b).then(|| u32::from_le_bytes(b))
}
fn read_u64_proc(at: usize) -> Option<u64> {
    let mut b = [0u8; 8];
    memory::read(at, &mut b).then(|| u64::from_le_bytes(b))
}
fn write_f32_proc(at: usize, v: f32) -> bool {
    unsafe { memory::write(at, &v.to_le_bytes()) }
}

impl Net {
    fn changed(&mut self, base: usize) -> Option<&'static str> {
        let t = base + NET_LIST;
        let mut head = [0u8; 16];
        if !memory::read(t, &mut head) {
            return Some("unknown");
        }
        if u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize != NET_N
            || u64::from_le_bytes(head[8..16].try_into().unwrap()) as usize != base + NET_FN
        {
            return Some("unknown");
        }
        let mut list = vec![0u8; NET_N * 0x44];
        if !memory::read(t + 0x10, &mut list) {
            return Some("unknown");
        }
        if aero::bytes_sum(&list) != NET_LIST_SUM {
            return Some("net list");
        }
        let mut code = vec![0u8; NET_CODE_LEN];
        if !memory::read(base + NET_CODE, &mut code) || aero::bytes_sum(&code) != NET_CODE_SUM {
            return Some("net code");
        }
        if self.orig.is_none() {
            self.learn(&list);
        }
        match read_u32_proc(base + NET_STRENGTH) {
            Some(bits) if (f32::from_bits(bits) - 1.0).abs() <= 1e-6 => None,
            _ => Some("net strength"),
        }
    }
    fn learn(&mut self, list: &[u8]) {
        let mut orig = Vec::with_capacity(NET_N);
        let mut soft = Vec::with_capacity(NET_N);
        let mut kind = Vec::with_capacity(NET_N);
        for entry in list.as_chunks::<0x44>().0 {
            let word = |off: usize| u32::from_le_bytes(entry[off..off + 4].try_into().unwrap());
            let vals = std::array::from_fn(|j| f32::from_bits(word(0x28 + 4 * j)));
            let k = word(0x40);
            orig.push(vals);
            soft.push(if matches!(k, 1 | 2 | 4 | 8) {
                aero::soft_net(vals, 0.75, 0.65)
            } else {
                vals
            });
            kind.push(k);
        }
        self.orig = Some(orig);
        self.soft = soft;
        self.kind = kind;
    }
    fn built(&self, base: usize) -> Option<usize> {
        let s = base + NET_LIVE;
        let mut b = [0u8; 9];
        if !memory::read(s, &mut b) || b[8] == 0 {
            return None;
        }
        let d = u64::from_le_bytes(b[0..8].try_into().unwrap()) as usize;
        if !plausible(d) {
            return None;
        }
        let arr = read_u64_proc(d + 0x18)? as usize;
        let end = read_u64_proc(d + 8)? as usize;
        let start = read_u64_proc(d)? as usize;
        if arr != d + 0x38
            || end.wrapping_sub(start) != NET_N * 8
            || read_u32_proc(d + 0x30)? as usize != NET_N
        {
            return None;
        }
        Some(arr)
    }
    // Only touch fields that still hold the value seen in this scan.
    fn commit(changes: &[(usize, f32, f32)]) {
        for &(at, seen, value) in changes {
            if read_u32_proc(at) == Some(seen.to_bits()) {
                let _ = write_f32_proc(at, value);
            }
        }
    }
    /// Applies or restores the softened net; called from the worker every 30 frames.
    fn step(&mut self, base: usize, cfg: &Config, live: bool) {
        if self.out.is_some() {
            return;
        }
        let why = self.changed(base).map(str::to_owned);
        if cfg.aero.enabled && cfg.aero.net && !live && why.is_none() {
            return;
        }
        let arr = self.orig.as_ref().and_then(|_| self.built(base));
        let mut foreign = false;
        let mut restore = Vec::new();
        let mut soften = Vec::new();
        if let (Some(arr), Some(orig)) = (arr, &self.orig) {
            for i in 0..NET_N {
                let a = arr + i * 0x60;
                let vt = read_u64_proc(a).unwrap_or(0) as usize;
                let k = read_u32_proc(a + 0x58);
                if vt != base + NET_VT || k != Some(self.kind[i]) {
                    foreign = true;
                    continue;
                }
                let o = orig[i];
                let v = self.soft[i];
                for j in 0..6 {
                    let at = a + 0x40 + 4 * j;
                    match read_u32_proc(at).map(f32::from_bits) {
                        Some(cur) if (cur - o[j]).abs() <= 1e-5 => {
                            if (cur - v[j]).abs() > 1e-5 {
                                soften.push((at, cur, v[j]));
                            }
                        }
                        Some(cur) if (cur - v[j]).abs() <= 1e-5 => restore.push((at, cur, o[j])),
                        _ => foreign = true,
                    }
                }
            }
        }
        if why.is_some() || foreign {
            self.strikes = self.strikes.saturating_add(1);
            if why.is_none() && self.strikes < 2 {
                return;
            }
            Self::commit(&restore);
            let why_s = why.unwrap_or_else(|| "changed by another mod".into());
            let state = if why_s == "unknown" {
                NET_UNKNOWN
            } else {
                NET_FOREIGN
            };
            NET_STATE.store(state, Relaxed);
            wlog(format!(
                "goal net: {} ({why_s})",
                NET_NAMES[usize::from(state)]
            ));
            self.out = Some(why_s);
            return;
        }
        self.strikes = 0;
        let soft = cfg.aero.enabled && cfg.aero.net;
        Self::commit(if soft { &soften } else { &restore });
        let state = if !soft {
            NET_OFF
        } else if arr.is_some() {
            NET_SOFT
        } else {
            NET_SOFT_WAITING
        };
        if NET_STATE.swap(state, Relaxed) != state {
            wlog(format!("goal net: {}", NET_NAMES[usize::from(state)]));
        }
    }
}

fn worker_loop() {
    let base = IMAGE_BASE.load(Relaxed);
    let mut rain = RainState::default();
    let mut phys = Physics::default();
    let mut net = Net::default();
    let mut table_ptr = 0usize;
    let mut seen_match = MATCH_SEQ.load(Acquire);
    let mut wind_base = 0.0f32;
    let mut wind_dir = 0.0f32;
    let mut wind_seed = 1.0f32;
    let mut frame = 0u32;
    let mut ticks = 0u32;
    let mut steps = 0;
    let mut idle = u32::MAX;
    let mut nrng = Rng(AERO_RNG.load(Relaxed) | 1);
    let mut env_log = sea_env::Log::default();
    loop {
        std::thread::sleep(Duration::from_millis(16));
        let Some(cfg) = live_config() else { continue };
        frame = frame.wrapping_add(1);
        let seq = MATCH_SEQ.load(Acquire);
        if seq != seen_match {
            seen_match = seq;
            rain.reset();
            wind_base = 0.0;
            env_log.new_match();
            nrng = Rng(AERO_RNG.load(Relaxed) | 1);
        }
        rain.step(read_raining());
        let env = sea_env::read(&cfg, WEATHER_SNOW.load(Relaxed));
        let auto_wet = env
            .wet
            .unwrap_or_else(|| rain.wet_now(WEATHER_RAIN.load(Relaxed)));
        let wet = cfg.aero.wet == 2 || (cfg.aero.wet == 0 && auto_wet);
        ENV_PITCH.store(env.wet.is_some(), Relaxed);
        ENV_WIND.store(env.wind.is_some(), Relaxed);
        store_f32(&ENV_AIR, env.air.unwrap_or(f32::NAN));
        WET.store(wet, Relaxed);
        if let Some(line) = env_log.publish(&env, &cfg.aero) {
            wlog(line);
        }
        set_topup(aero::share_topup(&cfg.aero));
        if let Some(wind) = env.wind {
            store_f32(&WIND_X, wind[0]);
            store_f32(&WIND_Z, wind[1]);
        } else if cfg.aero.enabled && cfg.aero.wind > 0 {
            if wind_base == 0.0 {
                let u = nrng.next_f32() * 0.5 + 0.5;
                let open = (2.553 * (-2.0 * (1.0 - u * 0.999).ln()).sqrt()).min(9.0);
                let u2 = nrng.next_f32() * 0.5 + 0.5;
                wind_base = open * (0.3 + 0.4 * u2);
                wind_dir = (nrng.next_f32() * 0.5 + 0.5) * std::f32::consts::TAU;
                wind_seed = (nrng.next_f32() * 0.5 + 0.5) * 1000.0;
            }
            let w = aero::wind_vector(
                cfg.aero.wind,
                wind_base,
                wind_dir,
                wind_seed,
                frame as f32 / 60.0,
            );
            store_f32(&WIND_X, w[0]);
            store_f32(&WIND_Z, w[1]);
        } else {
            store_f32(&WIND_X, 0.0);
            store_f32(&WIND_Z, 0.0);
        }

        let current = AERO_STEPS.load(Relaxed);
        idle = if current != steps {
            0
        } else {
            idle.saturating_add(1)
        };
        steps = current;
        let p = BALL_TABLE.load(Relaxed);
        if p != table_ptr {
            table_ptr = p;
            phys.reset();
        }
        let restoring =
            !(cfg.aero.enabled && cfg.aero.phys) && phys.written.iter().any(Option::is_some);
        if (idle <= 30 || restoring) && plausible(table_ptr) {
            let mut bytes = [0u8; 0x300];
            if memory::read(table_ptr, &mut bytes) {
                let mut table = [0.0f32; 192];
                for (i, slot) in table.iter_mut().enumerate() {
                    *slot = f32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap());
                }
                if aero::table_ok(&table) {
                    let changed = phys.apply(
                        &mut table,
                        &cfg.aero,
                        &load_vars(),
                        wet,
                        WEATHER_SNOW.load(Relaxed),
                    );
                    for (off, v) in changed {
                        let _ = unsafe { memory::write(table_ptr + off, &v.to_le_bytes()) };
                    }
                    let on = cfg.aero.enabled && cfg.aero.phys;
                    PHYS_STATE.store(if on { 1 } else { 2 }, Relaxed);
                    PHYS_OTHER.store(phys.other, Relaxed);
                }
            }
        }
        ticks = ticks.wrapping_add(1);
        if ticks.is_multiple_of(30) {
            net.step(base, &cfg, idle <= 90);
        }
    }
}

#[derive(Default)]
pub struct OrganicAero {
    counts: (u32, u64),
    lines: u32,
    /// The seed of the weather engine the ball of this match came from.
    seed: Option<u32>,
    pub menus: Menus,
}

impl OrganicAero {
    fn report(&mut self, host: &Host) {
        let now = (TOUCH_CNT.load(Relaxed), AERO_STEPS.load(Relaxed));
        if now != self.counts && self.lines < 20 {
            self.counts = now;
            self.lines += 1;
            host.log(&format!(
                "organic ball touches {}, aero ball steps {}, wind ({:.1}, {:.1}) m/s",
                now.0,
                now.1,
                f32_bits(&WIND_X),
                f32_bits(&WIND_Z)
            ));
        }
    }
}

impl Plugin for OrganicAero {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        match event {
            Event::MatchInfo(info) => {
                set_weather(&info);
                new_match_values();
            }
            Event::Timer => {
                // The engine can publish the seed of a match after this plugin heard of the match.
                let seed = live_config().and_then(|c| sea_env::read(&c, false).seed);
                if seed != self.seed {
                    self.seed = seed;
                    new_match_values();
                }
                drain_logs(host);
                crate::calibration::drain(host);
                if live_config().is_some_and(|c| c.aero.log) {
                    self.report(host);
                }
                if host.page_open() {
                    crate::overlay::publish(host, self);
                }
            }
            Event::Key(key) => crate::overlay::key(host, self, key),
            _ => {}
        }
    }
}

fn set_weather(info: &MatchInfo) {
    WEATHER_RAIN.store(info.weather == Some("rain"), Relaxed);
    WEATHER_SNOW.store(info.weather == Some("snow"), Relaxed);
}

fn new_match_values() {
    let Some(cfg) = live_config() else { return };
    // The same seed gives the same ball.
    let mut rng = Rng(match sea_env::read(&cfg, false).seed {
        Some(seed) => (seed + 1).wrapping_mul(0x9e37_79b9),
        None => TOUCH_RNG.load(Relaxed).wrapping_add(0x9e37_79b9),
    } | 1);
    let vars: [f32; 13] = std::array::from_fn(|i| organic::ball_value(&cfg.organic, i, &mut rng));
    set_vars(vars);
    TOUCH_RNG.store(rng.0, Relaxed);
    AERO_RNG.store(
        rng.0.wrapping_mul(1664525).wrapping_add(1013904223) | 1,
        Relaxed,
    );
    set_shares([1.0; 5]);
    collision::reset(rng.0);
    MATCH_SEQ.fetch_add(1, Release);
}

pub fn start(host: &Host) -> Option<OrganicAero> {
    let cfg = crate::config::parse(host.config(), &mut |line| host.log(line));
    set_topup(aero::share_topup(&cfg.aero));
    let _ = CONFIG.set(ArcSwap::from_pointee(cfg));
    if let Ok(time) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        TOUCH_RNG.store(time.subsec_nanos() | 1, Relaxed);
    }
    if let Err(e) = install(host, &mut |line| host.log(line)) {
        host.log(&format!("organic-aero refused: {e}"));
        return None;
    }
    sea_env::connect(host);
    // Randomize this match's ball values immediately as well.
    new_match_values();
    if let Err(e) = std::thread::Builder::new()
        .name("organic-aero".into())
        .spawn(worker_loop)
    {
        host.log(&format!("organic-aero worker failed to start: {e}"));
    }
    if let Err(e) = host.timer(Some(Duration::from_millis(250))) {
        host.log(&e.0);
    }
    for key in sea_sdk::menu::KEYS.iter().chain(&["B"]) {
        if let Err(e) = host.bind(key, true) {
            host.log(&format!("key {key}: {}", e.0));
        }
    }
    let plugin = OrganicAero::default();
    crate::overlay::publish(host, &plugin);
    Some(plugin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_uses_checked_snapshot_and_only_softens_supported_kinds() {
        let mut bytes = [0u8; NET_N * 0x44];
        bytes[0x28..0x2c].copy_from_slice(&1.0f32.to_le_bytes());
        bytes[0x40] = 2;
        bytes[0x44 + 0x40] = 16;
        let mut net = Net::default();
        net.learn(&bytes);
        let orig = net.orig.unwrap();
        assert_eq!(orig[0][0], 1.0);
        assert_eq!(net.soft[0][0], 0.65);
        assert_eq!(net.soft[1], orig[1]);
    }

    #[test]
    fn stable_dry_switch_overrides_rain_forecast() {
        let mut rain = RainState::default();
        for _ in 0..30 {
            rain.step(Some(false));
        }
        assert!(!rain.wet_now(true));
        for _ in 0..29 {
            rain.step(Some(true));
        }
        assert!(!rain.wet_now(true));
        rain.step(Some(true));
        assert!(rain.wet_now(false));
    }
}
