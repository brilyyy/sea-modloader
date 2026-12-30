//! FL_2027 contact prediction and pitch response. All speeds here are metres per second.
use super::*;
use crate::config::{AeroConfig, HitConfig};
use std::sync::{OnceLock, atomic::AtomicPtr};

static PREDICT: AtomicPtr<()> = null();
static HIT_ACTIVE: AtomicBool = AtomicBool::new(false);
static BOUNCE: AtomicBool = AtomicBool::new(false);
static BLOCKS: AtomicU32 = AtomicU32::new(0);
static PARRIES: AtomicU32 = AtomicU32::new(0);
static SOFT: AtomicU32 = AtomicU32::new(0);
static FELT: AtomicU32 = AtomicU32::new(0);
static TURNED: AtomicU32 = AtomicU32::new(0);
static REAL: AtomicU32 = AtomicU32::new(0);
static PITCH: AtomicU32 = AtomicU32::new(u32::MAX);
static ALIVE: AtomicBool = AtomicBool::new(false);
static HIT_WHY: OnceLock<String> = OnceLock::new();
static DEFLECT_WAIT: AtomicU32 = AtomicU32::new(0);
static SOFT_WAIT: AtomicU32 = AtomicU32::new(0);
static LAST_KICK: AtomicU32 = AtomicU32::new(u32::MAX);
static HIT_SEED: AtomicU32 = AtomicU32::new(417);

const HIT_SITE: usize = 0x425d83;
const PREDICT_FN: usize = 0x872570;
const STORE: usize = 0x87732c;
const VELOCITY: &str = "f3 44 0f 11 3e f3 0f 11 6e 04 f3 44 0f 11 5e 08";

pub(super) fn reset(seed: u32) {
    SOFT_WAIT.store(0, Relaxed);
    DEFLECT_WAIT.store(0, Relaxed);
    LAST_KICK.store(u32::MAX, Relaxed);
    HIT_SEED.store(seed | 1, Relaxed);
}

pub(super) fn fill(live: &mut Live<'static>) {
    live.hit_why = HIT_WHY.get().map(String::as_str);
    live.hit_watching = ALIVE.load(Relaxed);
    live.keepers = PARRIES.load(Relaxed);
    live.deflected = BLOCKS.load(Relaxed) + live.keepers;
    live.softened = SOFT.load(Relaxed);
    live.rbhook = BOUNCE.load(Relaxed);
    live.felt = FELT.load(Relaxed);
    live.turned = TURNED.load(Relaxed);
    live.real = REAL.load(Relaxed);
    live.pitch = Some(PITCH.load(Relaxed)).filter(|&p| p != u32::MAX);
}

pub(super) fn hit_refused(why: &str) {
    let _ = HIT_WHY.set(why.into());
}

pub(super) fn install_hit(host: &Host, base: usize) -> Result<(), String> {
    let mut bytes = [0u8; 16];
    // SAFETY: verified image, check the game's surrounding calls and the original target.
    unsafe { host.read(base + HIT_SITE, &mut bytes) }.map_err(|e| e.0)?;
    if code::call_target(base + HIT_SITE, &bytes) != Some(base + PREDICT_FN)
        || !memory::matches("48 8b 4f 20 8b d3 e8 6d c4 44 00", &bytes[5..])
    {
        return Err("prediction call already changed".into());
    }
    // SAFETY: the match object is in RDI at this call and holds the player records.
    unsafe { host.read(base + PREDICT_FN, &mut bytes) }.map_err(|e| e.0)?;
    if !memory::matches("4c 8b dc 55 56 49 8d ab 48 ff ff ff 48 81 ec a8", &bytes) {
        return Err("unexpected prediction routine".into());
    }
    let mut stub = vec![0x48, 0x89, 0xfa]; // mov rdx,rdi
    stub.extend(code::abs_jump(predict as *const () as usize));
    // SAFETY: the call and the routine behind it were checked, and the stub calls a detour of its ABI.
    unsafe { host.patch_call(base + HIT_SITE, &stub, &PREDICT) }?;
    HIT_ACTIVE.store(true, Relaxed);
    Ok(())
}

pub(super) fn install_bounce(host: &Host, base: usize) -> Result<(), String> {
    let site = base + STORE;
    let mut stores = [0u8; 16];
    // SAFETY: the verified function stores all three components before a common epilogue.
    unsafe { host.read(site, &mut stores) }.map_err(|e| e.0)?;
    if !memory::matches(VELOCITY, &stores) {
        return Err("bounce store already changed".into());
    }
    // Replay the non-relative stores first. The caller already reserves Win64 shadow space.
    // RSI = velocity, [old RSP+58] = incoming velocity, RBX = current ball state.
    let mut stub = stores.to_vec();
    stub.extend([
        0x48, 0x89, 0xf1, 0x48, 0x8d, 0x54, 0x24, 0x60, 0x49, 0x89, 0xd8,
    ]);
    stub.extend(code::abs_jump(landing as *const () as usize));
    let page = host.near(site, &stub).map_err(|e| e.0)?;
    let mut replacement = [0x90; 16];
    replacement[0] = 0xe8;
    replacement[1..5].copy_from_slice(&code::rel32(site + 5, page)?);
    // SAFETY: the verified build, and the new code is ready.
    unsafe { host.patch(site, VELOCITY, &replacement) }?;
    BOUNCE.store(true, Relaxed);
    Ok(())
}

fn turn(v: &mut Vec3, angle: f32) {
    let (sin, cos) = angle.sin_cos();
    (v.x, v.z) = (v.x * cos - v.z * sin, v.z * cos + v.x * sin);
}

#[derive(Clone, Copy)]
struct Hit {
    position: Vec3,
    incoming: Vec3,
    outgoing: Vec3,
    kick: Option<u32>,
    last_kick: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Effect {
    Soft,
    Block,
    Parry,
}

fn on_target(p: Vec3, v: Vec3) -> bool {
    if p.x * v.x <= 0.0 {
        return false;
    }
    let time = (52.5 - p.x.abs()) / v.x.abs();
    (p.z + v.z * time).abs() < 4.2
}

impl Hit {
    fn adjust(
        self,
        cfg: &HitConfig,
        rng: &mut Rng,
        allow_soft: bool,
        allow_block: bool,
    ) -> Option<(Vec3, Effect)> {
        let p = self.position;
        let u = self.incoming;
        let mut v = self.outgoing;
        let keeper = self.kick == Some(10);
        let control = self.kick == Some(7);
        let speed = u.norm();
        let exit = v.norm();
        if !p.norm().is_finite()
            || !(-0.1..=20.0).contains(&p.y)
            || !(5.0..=48.0).contains(&speed)
            || !(0.0..=48.0).contains(&exit)
            || p.x.abs() > 52.7
            || (!keeper && (p.z.abs() > 34.5 || (p.x.abs() > 51.8 && p.z.abs() < 4.2)))
        {
            return None;
        }
        let dot = u.x * v.x + u.z * v.z;
        let uv = (u.x * u.x + u.z * u.z) * (v.x * v.x + v.z * v.z);
        if cfg.soft_touch && allow_soft && u.y.abs() <= 4.0 && p.y <= 0.6 {
            if control && speed <= 25.0 && v.y >= 1.5 && exit <= 13.0 {
                v.y *= 0.35 + 0.05 * rng.next_f32();
                return Some((v, Effect::Soft));
            }
            if self.kick.is_none()
                && !matches!(self.last_kick, 5 | 10)
                && speed <= 20.0
                && (dot <= 0.0 || dot * dot < 0.75 * uv)
                && (v.y >= 1.5 || v.x * v.x + v.z * v.z >= 16.0)
            {
                let k = 0.45 + 0.10 * rng.next_f32();
                v.x *= k;
                v.z *= k;
                if v.y > 0.0 {
                    v.y *= 0.275 + 0.075 * rng.next_f32();
                }
                return Some((v, Effect::Soft));
            }
        }
        if !cfg.deflect
            || !allow_block
            || speed < 12.0
            || exit < 5.0
            || (v.x - u.x).powi(2) + (v.y - u.y).powi(2) + (v.z - u.z).powi(2) < 9.0
        {
            return None;
        }
        if keeper {
            if !cfg.keeper_parry
                || p.x.abs() < 36.0
                || p.z.abs() > 20.16
                || p.x * u.x <= 0.0
                || exit < 7.0
                || (v.y > 4.0 && v.x * p.x > 0.0)
            {
                return None;
            }
        } else if self.kick.is_some() || (p.y < 0.25 && dot > 0.0 && dot * dot > 0.96 * uv) {
            return None;
        }
        if v.x * v.x + v.z * v.z < 0.25 {
            v.x = -0.3 * u.x;
            v.z = -0.3 * u.z;
        }
        let cross = u.x * v.z - u.z * v.x;
        let sign = if cross.abs() > 1.0 {
            cross.signum()
        } else {
            rng.next_f32().signum()
        };
        let wild = rng.next_u32().is_multiple_of(6);
        let angle = if wild {
            47.5 + 12.5 * rng.next_f32()
        } else {
            16.5 + 8.5 * rng.next_f32()
        };
        turn(&mut v, sign * angle.to_radians());
        v.y += if wild {
            3.75 + 1.25 * rng.next_f32()
        } else {
            1.05 + 0.75 * rng.next_f32()
        };
        v.scale(exit.min(22.0) / v.norm().max(0.5));
        if keeper && !on_target(p, self.outgoing) && on_target(p, v) {
            return None;
        }
        Some((v, if keeper { Effect::Parry } else { Effect::Block }))
    }
}

fn clock(wait: &AtomicU32) -> bool {
    wait.try_update(Relaxed, Relaxed, |n| n.checked_sub(1))
        .is_err()
}

unsafe extern "system" fn predict(ball: usize, game: usize) {
    type Next = unsafe extern "system" fn(usize);
    // SAFETY: the verified game call only takes the ball pointer.
    let Some(next) = (unsafe { original::<Next>(&PREDICT) }) else {
        return;
    };
    ALIVE.store(true, Relaxed);
    let can_soft = clock(&SOFT_WAIT);
    let can_block = clock(&DEFLECT_WAIT);
    if let Some(cfg) = live_config()
        && cfg.aero.enabled
        && plausible(ball)
        && plausible(game)
    {
        // SAFETY: the two objects remain live for this call. Verify the player slot before following its pointer.
        unsafe {
            let flags = (ball.wrapping_add(0x294) as *mut u8).read();
            if flags & 0x1d != 0 && (ball.wrapping_add(0x298) as *const u32).read_unaligned() != 3 {
                let kick = if flags & 0x10 != 0 {
                    let slot = ((ball + 0x288) as *const u32).read_unaligned() as usize;
                    let player = ((ball + 0x4c8) as *const usize).read_unaligned();
                    if slot < 22
                        && plausible(player)
                        && ((game + 0x20) as *const usize).read_unaligned() == ball
                        && ((game + 0x160 + 40 * slot) as *const usize).read_unaligned() == player
                    {
                        Some((player as *const u32).read_unaligned())
                    } else {
                        Some(u32::MAX)
                    }
                } else {
                    None
                };
                if let Some(k) = kick {
                    LAST_KICK.store(k, Relaxed);
                }
                let prev = ((ball + 4) as *const Vec3).read_unaligned();
                let position = ((ball + 0x64) as *const Vec3).read_unaligned();
                let out = (ball + 0x70) as *mut Vec3;
                let hit = Hit {
                    position,
                    incoming: ((ball + 0x10) as *const Vec3).read_unaligned(),
                    outgoing: out.read_unaligned(),
                    kick,
                    last_kick: LAST_KICK.load(Relaxed),
                };
                let mut rng = Rng(HIT_SEED.load(Relaxed));
                if (prev.x - position.x).powi(2) + (prev.z - position.z).powi(2) <= 4.0
                    && let Some((v, effect)) = hit.adjust(&cfg.hit, &mut rng, can_soft, can_block)
                {
                    out.write_unaligned(v);
                    ((ball + 0x294) as *mut u8).write(flags | 1);
                    match effect {
                        Effect::Soft => {
                            SOFT_WAIT.store(29, Relaxed);
                            SOFT.fetch_add(1, Relaxed);
                        }
                        Effect::Block | Effect::Parry => {
                            DEFLECT_WAIT.store(59, Relaxed);
                            if effect == Effect::Parry {
                                PARRIES.fetch_add(1, Relaxed);
                            } else {
                                BLOCKS.fetch_add(1, Relaxed);
                            }
                        }
                    }
                }
                HIT_SEED.store(rng.0, Relaxed);
            }
        }
    }
    // SAFETY: the original routine predicts the trajectory from the pending ball data.
    unsafe { next(ball) }
}

struct Landing {
    incoming: Vec3,
    spin: Vec3,
    pitch: usize,
    wet: bool,
    variation: [f32; 13],
}

impl Landing {
    fn adjust(&self, cfg: &AeroConfig, v: &mut Vec3, rng: &mut Rng) {
        let u = self.incoming;
        let impact = -u.y;
        if !(1.0..=60.0).contains(&impact)
            || u.norm() > 75.0
            || v.y <= 0.0
            || !v.norm().is_finite()
            || !self.spin.norm().is_finite()
        {
            return;
        }
        if !cfg.rbounce
            && cfg.bspin_hi == 0.0
            && cfg.bdamp == 0.0
            && cfg.bdev == 0.0
            && cfg.bside == 0.0
        {
            return;
        }
        FELT.fetch_add(1, Relaxed);
        PITCH.store(self.pitch as u32, Relaxed);
        let lo = cfg.bspin_lo;
        let hi = cfg.bspin_hi.max(lo);
        let wet_grip = 1.0 - 0.006 * cfg.bwet;
        let radius = 0.108686;
        let mut slip = Vec3 {
            x: u.x + radius * self.spin.z,
            y: 0.0,
            z: u.z - radius * self.spin.x,
        };
        if cfg.rbounce {
            REAL.fetch_add(1, Relaxed);
            let grip = if cfg.phys {
                cfg.p_rtsmax / 1.30
                    * if cfg.p_rtsmax == 1.0 {
                        1.0
                    } else {
                        self.variation[10]
                    }
            } else {
                1.0
            };
            let skid = if cfg.phys {
                cfg.p_rtsrol / 1.25
                    * if cfg.p_rtsrol == 1.0 {
                        1.0
                    } else {
                        self.variation[11]
                    }
            } else {
                1.0
            };
            let mean = (lo + hi) * 0.5;
            let slide = (mean / 1.5).min(1.0);
            let grab = 1.0 + (mean - 1.5).max(0.0) / 7.0;
            let wet = self.wet
                || (self.pitch == 3
                    && cfg.rain == 1
                    && cfg.wet != 1
                    && !ENV_PITCH.load(Relaxed)
                    && !WEATHER_SNOW.load(Relaxed));
            let mu = if wet {
                0.35
            } else {
                [0.75, 0.85, 0.95, 0.90, 0.85, 0.85][self.pitch.min(5)]
            };
            let floor = if wet { 0.25 } else { 0.36 };
            let traction = grab * if wet { wet_grip / 0.94 } else { 1.0 };
            let friction = (mu + (floor - mu) * ((skid - 1.0) / 0.4).clamp(0.0, 1.0))
                * slide
                * traction
                * (1.0 + 0.05 * (hi - lo) * rng.next_f32());
            // A thin hollow sphere loses 2/5 of its slip before rolling. Limit by the normal impulse.
            let take = (traction * (0.2 + 0.8 * grip).clamp(0.8, 1.4)).clamp(0.05, 1.6);
            if slip.x * u.x + slip.z * u.z > u.x * u.x + u.z * u.z {
                slip.x = u.x + (slip.x - u.x) * cfg.bite * 0.01;
                slip.z = u.z + (slip.z - u.z) * cfg.bite * 0.01;
            }
            let loss = (0.4 * take).min(friction * (impact + v.y) / slip.norm().max(0.001));
            v.x = u.x - loss * slip.x;
            v.z = u.z - loss * slip.z;
        } else {
            let k = |p: f32| 0.6 * (p / 20.0).powf(0.75) * wet_grip;
            let grip = k(lo) + (k(hi) - k(lo)) * (0.5 + 0.5 * rng.next_f32());
            v.x -= grip * slip.x;
            v.z -= grip * slip.z;
        }
        v.y *= 1.0 - 0.5 * aero::eff(cfg.bdamp) * ((impact - 4.0) / 16.0).clamp(0.0, 1.0);
        let mut degrees = 2.0 * cfg.bside * (self.spin.y / 20.0).clamp(-1.0, 1.0);
        if cfg.bdev > 0.0 && 50.0 * (1.0 + rng.next_f32()) < cfg.bdc {
            TURNED.fetch_add(1, Relaxed);
            let scale = cfg.bdev * (0.35 + 0.65 * impact / 8.0).min(1.0);
            degrees += 4.0 * scale * rng.next_f32();
            v.y *= 1.0 + 0.016 * scale * rng.next_f32();
            let k = 1.0 + 0.008 * scale * rng.next_f32();
            v.x *= k;
            v.z *= k;
        }
        turn(v, degrees.to_radians());
        v.y = v.y.min(impact);
    }
}

unsafe extern "system" fn landing(out: *mut Vec3, incoming: *const Vec3, state: usize) {
    let Some(cfg) = live_config() else { return };
    if !cfg.aero.enabled {
        return;
    }
    // SAFETY: the bridge runs immediately after FL_2027 writes this velocity. Both vectors
    // and the pitch index belong to this step. The game scales spin by inverse inertia.
    unsafe {
        let mut v = out.read_unaligned();
        let mut spin = ((state + 0x18) as *const Vec3).read_unaligned();
        let inverse = ((IMAGE_BASE.load(Relaxed) + 0x349f780) as *const f32).read_unaligned();
        spin.scale(inverse);
        let event = Landing {
            incoming: incoming.read_unaligned(),
            spin,
            pitch: ((state + 0x78) as *const u32).read_unaligned() as usize,
            wet: WET.load(Relaxed),
            variation: load_vars(),
        };
        if event.incoming.y > -1.0 {
            return;
        }
        // Forecast and real steps must see the same patch of grass.
        let pos = (state as *const Vec3).read_unaligned();
        let seed =
            (pos.x.to_bits().rotate_left(9) ^ pos.z.to_bits() ^ event.variation[3].to_bits()) | 1;
        let mut rng = Rng(seed);
        rng.next_u32();
        event.adjust(&cfg.aero, &mut v, &mut rng);
        sea_env::landing(
            event.incoming,
            event.spin,
            &mut v,
            event.wet,
            [pos.x, pos.z],
        );
        if v.norm().is_finite() && v != out.read_unaligned() {
            out.write_unaligned(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit() -> Hit {
        Hit {
            incoming: Vec3 {
                x: 18.0,
                y: 0.0,
                z: 0.0,
            },
            outgoing: Vec3 {
                x: -7.0,
                y: 2.0,
                z: 0.0,
            },
            position: Vec3 {
                x: 42.0,
                y: 0.3,
                z: 0.0,
            },
            kick: None,
            last_kick: 0,
        }
    }

    #[test]
    fn contacts_respect_switches_control_and_cooldowns() {
        let mut cfg = HitConfig::default();
        let mut rng = Rng(1);
        let mut h = hit();
        let (soft, e) = h.adjust(&cfg, &mut rng, true, true).unwrap();
        assert_eq!(e, Effect::Soft);
        assert!(soft.x.abs() < 4.0 && soft.y < 0.8);
        h.kick = Some(7);
        let (control, e) = h.adjust(&cfg, &mut rng, true, true).unwrap();
        assert_eq!(e, Effect::Soft);
        assert_eq!(control.x, h.outgoing.x);
        assert!(control.y < 0.81);
        for k in 1..=6 {
            h.kick = Some(k);
            assert!(h.adjust(&cfg, &mut rng, true, true).is_none());
        }
        h.kick = None;
        cfg.soft_touch = false;
        assert!(h.adjust(&cfg, &mut rng, true, false).is_none());
        let (block, e) = h.adjust(&cfg, &mut rng, true, true).unwrap();
        assert_eq!(e, Effect::Block);
        assert!((block.norm() - h.outgoing.norm()).abs() < 0.001);
        cfg.deflect = false;
        assert!(h.adjust(&cfg, &mut rng, true, true).is_none());
    }

    #[test]
    fn keeper_keeps_catches_tips_and_safe_parries() {
        let cfg = HitConfig::default();
        let mut rng = Rng(3);
        let mut h = hit();
        h.kick = Some(10);
        assert_eq!(
            h.adjust(&cfg, &mut rng, true, true).unwrap().1,
            Effect::Parry
        );
        h.outgoing = Vec3::default();
        assert!(h.adjust(&cfg, &mut rng, true, true).is_none());
        h.outgoing = Vec3 {
            x: 8.0,
            y: 5.0,
            z: 0.0,
        };
        assert!(h.adjust(&cfg, &mut rng, true, true).is_none());
        h.outgoing = Vec3 {
            x: 8.0,
            y: 2.0,
            z: 6.0,
        };
        for _ in 0..100 {
            if let Some((v, _)) = h.adjust(&cfg, &mut rng, true, true) {
                assert!(!on_target(h.position, v));
            }
        }
    }

    #[test]
    fn pitch_retention_bite_and_small_hops() {
        let mut cfg = Config::default().aero;
        cfg.bdev = 0.0;
        let mut landing = Landing {
            incoming: Vec3 {
                x: 12.03,
                y: -6.94,
                z: 0.0,
            },
            spin: Vec3::default(),
            pitch: 1,
            wet: false,
            variation: [1.0; 13],
        };
        let apply = |l: &Landing, c: &AeroConfig| {
            let mut v = Vec3 {
                x: 10.0,
                y: 4.5,
                z: 0.0,
            };
            l.adjust(c, &mut v, &mut Rng(4));
            v.x
        };
        let dry = apply(&landing, &cfg);
        assert!((0.55..0.65).contains(&(dry / 12.03)));
        landing.wet = true;
        assert!(apply(&landing, &cfg) > dry);
        landing.wet = false;
        landing.spin.z = 10.0;
        let normal = apply(&landing, &cfg);
        cfg.bite = 200.0;
        assert!(apply(&landing, &cfg) < normal);
        landing.incoming.y = -0.9;
        assert_eq!(apply(&landing, &cfg), 10.0);
    }

    #[test]
    #[ignore = "requires a clean FL_2027.exe"]
    fn sites_match_original_build() {
        use std::io::{Read, Seek, SeekFrom};
        let mut exe = std::fs::File::open(std::env::var_os("SEA_ORIGINAL").unwrap()).unwrap();
        let mut read = |rva: usize| {
            let mut bytes = [0u8; 48];
            // FL_2027 .trace starts at RVA 0x1000, file offset 0x600.
            exe.seek(SeekFrom::Start((rva - 0xa00) as u64)).unwrap();
            exe.read_exact(&mut bytes).unwrap();
            bytes
        };
        assert_eq!(
            code::call_target(HIT_SITE, &read(HIT_SITE)),
            Some(PREDICT_FN)
        );
        assert!(memory::matches(VELOCITY, &read(STORE)));
        assert!(memory::matches(SIG_AERO, &read(0x8764eb)));
        assert!(memory::matches(SIG_TOUCH, &read(0x425343)));
        assert_eq!(code::call_target(0x425343, &read(0x425343)), Some(0x865d70));
        assert!(memory::matches("4c 8b 71 08", &read(0x865d88)));
    }
}
