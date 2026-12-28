//! Organic Ball: the per-kick randomness and ground-pass speed applied after the game's touch
//! function. Pure logic, tested without the game.
use crate::config::OrganicConfig;

pub const SHARE_COUNT: usize = 5;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub fn norm(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
    pub fn scale(&mut self, k: f32) {
        self.x *= k;
        self.y *= k;
        self.z *= k;
    }
    fn rotate_small(&mut self, a: f32) {
        let (x, z) = (self.x, self.z);
        self.x = x - a * z;
        self.z = z + a * x;
    }
}

/// xorshift32 returning `[-1, 1)` as the original native helper does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rng(pub u32);

impl Rng {
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() as i32 as f32) * (1.0 / 2_147_483_648.0)
    }
}

fn aff(index: u8) -> [bool; 3] {
    match index.clamp(1, 8) {
        1 => [true, true, true],
        2 => [true, false, false],
        3 => [false, true, false],
        4 => [false, false, true],
        5 => [true, true, false],
        6 => [true, false, true],
        7 => [false, true, true],
        _ => [false, false, false],
    }
}

pub fn mask_value(cfg: &OrganicConfig) -> u32 {
    let mut mk: u32 = 0x3e; // contacts 1..5
    let a = aff(cfg.affects);
    let mut drop = |bit: u32| mk &= !(1u32 << bit);
    if !a[0] {
        for b in [1, 2, 4] {
            drop(b);
        }
    }
    if !a[1] {
        drop(3);
    }
    if cfg.c5 == 0 || !a[2] {
        drop(5);
    }
    mk
}

fn tgbits(target: u8, cfg: &OrganicConfig) -> u32 {
    let a = aff(target);
    let top = aff(cfg.affects);
    u32::from(a[0] && top[0])
        | (u32::from(a[1] && top[1]) << 1)
        | (u32::from(a[2] && top[2] && cfg.c5 != 0) << 2)
}

pub fn ph(name: &str, p: f32) -> f32 {
    if name == "spd" {
        return p.clamp(0.0, 50.0);
    }
    if p <= 0.0 {
        return 0.0;
    }
    let p = p.min(2.0);
    let max = match name {
        "yaw" => 5.08,
        "loft" => 0.0,
        "spin" => 0.0,
        "curl" => 14.0,
        "dip" => 300.0,
        "drv" => 0.0,
        "mis" => 40.0,
        "knk" => 0.0,
        "ugly" => 40.0,
        "long" => 60.0,
        _ => 0.0,
    };
    max * (p / 2.0).powf(1.15)
}

#[derive(Clone, Copy, Debug)]
pub struct TouchEnv {
    pub aero_linked: bool,
    pub topup: [f32; SHARE_COUNT],
    pub wet: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchResult {
    /// The five flight shares to publish for the next Aero step, if any.
    pub shares: Option<[f32; SHARE_COUNT]>,
    /// Whether the contact was counted (passed the second mask check).
    pub applied: bool,
    /// Rotation/scale happened for logging sanity.
    pub changed: bool,
}

fn type_bit(contact: u32) -> u32 {
    match contact {
        3 => 2,
        5 => 4,
        _ => 1,
    }
}

fn reset_shares(kind: u32) -> [f32; SHARE_COUNT] {
    [
        if kind & 6 != 0 { 1.0 } else { 0.0 },
        1.0,
        1.0,
        if kind & 4 != 0 { 1.0 } else { 0.0 },
        1.0,
    ]
}

fn pair(lo: f32, hi: f32, unit: f32, random: bool) -> (f32, f32) {
    let mut lo = lo * unit;
    let mut hi = hi * unit;
    hi = hi.max(lo);
    if !random {
        lo = (lo + hi) * 0.5;
        hi = lo;
    }
    (lo, hi - lo)
}

fn share_amount(cfg: &OrganicConfig, i: usize, kind: u32, rng: &mut Rng, env: &TouchEnv) -> f32 {
    let fallback = reset_shares(kind)[i];
    if !cfg.flight_variation {
        return fallback;
    }
    let rows = [
        (cfg.ac_lo, cfg.ac_hi, cfg.t_ac),
        (cfg.ah_lo, cfg.ah_hi, cfg.t_ah),
        (cfg.as_lo, cfg.as_hi, cfg.t_as),
        (cfg.ak_lo, cfg.ak_hi, cfg.t_ak),
        (cfg.aw_lo, cfg.aw_hi, cfg.t_aw),
    ];
    let (lo0, hi0, aff_key) = rows[i];
    let targeted = match i {
        0 | 3 => fallback != 0.0,
        _ => tgbits(aff_key, cfg) & kind != 0,
    };
    if !targeted {
        return fallback;
    }
    let (lo, spread) = pair(lo0, hi0, 0.25, cfg.random_range);
    let topup = if env.aero_linked { env.topup[i] } else { 1.0 };
    (lo + (rng.next_f32() * 0.5 + 0.5) * spread) * topup
}

/// Applies Organic Ball after the game's touch function filled `v1` (launch vector) and `v2`.
pub fn apply(
    cfg: &OrganicConfig,
    env: &TouchEnv,
    contact: u32,
    v1: &mut Vec3,
    v2: &mut Vec3,
    rng: &mut Rng,
) -> TouchResult {
    let mut res = TouchResult::default();
    if !cfg.enabled {
        res.shares = Some([1.0; SHARE_COUNT]);
        return res;
    }
    if contact > 31 {
        return res;
    }
    let kind = type_bit(contact);
    let mask = mask_value(cfg);
    let ugly_x = if cfg.extras { cfg.ugly } else { 0.0 };
    let ugly_en = ugly_x > 0.0;
    let bypass_mask = contact == 7 && ugly_en;
    if !bypass_mask && (mask & (1u32 << contact)) == 0 {
        if contact == 6 || contact == 7 {
            apply_pass(cfg, env, contact, v1, v2);
            return res;
        }
        // logall is on in the preset: still inspect/log and publish reset shares.
        res.shares = Some(reset_shares(kind));
        apply_pass(cfg, env, contact, v1, v2);
        return res;
    }

    let speed2 = v1.x * v1.x + v1.y * v1.y + v1.z * v1.z;
    if speed2 < cfg.thr * cfg.thr {
        res.shares = Some(reset_shares(kind));
        apply_pass(cfg, env, contact, v1, v2);
        return res;
    }
    let speed = speed2.sqrt();

    if contact == 7 && ugly_en {
        let p = 2.0 * ph("ugly", ugly_x) / 100.0 - 1.0;
        if rng.next_f32() < p {
            v1.scale(1.8);
            let a = rng.next_f32() * 0.45;
            v1.rotate_small(a);
            res.changed = true;
        }
    }

    if env.aero_linked {
        let mut shares = [0.0f32; SHARE_COUNT];
        for (i, share) in shares.iter_mut().enumerate() {
            *share = share_amount(cfg, i, kind, rng, env);
        }
        res.shares = Some(shares);
    }

    if (mask & (1u32 << contact)) == 0 {
        apply_pass(cfg, env, contact, v1, v2);
        return res;
    }
    res.applied = true;

    let w = (speed * 3.3).clamp(0.4, 1.8);
    let mid_r = rng.next_f32() * 0.5 + 0.5;
    // The reference draws the long-kick threshold even with the long-kick multiplier at 1.
    let _long_threshold = cfg.lthr * (1.0 + rng.next_f32() * cfg.thv * 0.01);

    // Mishit (add-on).
    let tg_mis = tgbits(cfg.t_mis, cfg);
    if tg_mis & kind != 0 && !(contact == 5 && cfg.c5 == 1) {
        let mis_x = if cfg.extras { cfg.mis } else { 0.0 };
        let mis_p2 = 2.0 * ph("mis", mis_x) / 100.0;
        let threshold = mis_p2 * w - 1.0;
        if rng.next_f32() < threshold {
            let r = rng.next_f32();
            if r >= -1.0 {
                let third = 1.0 / 3.0;
                if r > third {
                    v1.y *= 2.4;
                    v1.scale(0.85);
                } else if r < -third {
                    let a = rng.next_f32() * 0.45;
                    v1.rotate_small(a);
                } else {
                    v1.y *= 0.105;
                    v1.scale(0.85);
                }
                res.changed = true;
            }
        }
    }

    // Speed error.
    if tgbits(cfg.t_spd, cfg) & kind != 0 {
        let mut r = rng.next_f32();
        let bias = match kind {
            2 => 0, // passes/crosses in the preset: both ways
            4 => 2, // shots: only faster
            _ => 0,
        };
        if bias != 0 {
            if r < 0.0 {
                r = -r;
            }
            if bias == 1 {
                r = -r;
            }
        }
        let (spd, spd_s) = pair(
            ph("spd", cfg.spd_lo),
            ph("spd", cfg.spd_hi),
            0.01,
            cfg.random_range,
        );
        let mag = spd + mid_r * spd_s;
        let k = (1.0 + r * mag).max(0.97);
        v1.scale(k);
        res.changed = true;
    }

    // Direction error.
    if tgbits(cfg.t_yaw, cfg) & kind != 0 {
        let r1 = rng.next_f32();
        let r2 = rng.next_f32();
        let avg = (r1 + r2) * 0.5;
        let (yaw, yaw_s) = pair(
            ph("yaw", cfg.yaw_lo),
            ph("yaw", cfg.yaw_hi),
            core::f32::consts::PI / 180.0,
            cfg.random_range,
        );
        let mut mag = yaw + mid_r * yaw_s;
        if kind != 4 {
            mag *= (cfg.calm.clamp(0.0, 100.0)) / 100.0;
        }
        let a = avg * mag * w;
        v1.rotate_small(a);
        res.changed = true;
    }

    apply_pass(cfg, env, contact, v1, v2);
    res
}

fn apply_pass(cfg: &OrganicConfig, env: &TouchEnv, contact: u32, v1: &mut Vec3, v2: &mut Vec3) {
    if !cfg.enabled || contact > 4 || ((0x16u32 >> contact) & 1) == 0 {
        return;
    }
    if !aff(cfg.affects)[0] {
        return;
    }
    let pct = if env.wet {
        cfg.pass_speed_rain
    } else {
        cfg.pass_speed
    };
    let add = (pct - 100.0) / 100.0;
    if add == 0.0 {
        return;
    }
    let speed = v1.norm();
    if v1.y > speed * 0.18 {
        return;
    }
    let lo = if env.wet { 10.0 } else { 11.5 } / 60.0;
    let k = 1.0 + add * ((speed - lo) * 30.0).clamp(0.0, 1.0);
    v1.scale(k);
    v2.scale(k);
}

/// This match's ball value factors, written by the plugin on a new match.
pub fn ball_value(cfg: &OrganicConfig, i: usize, rng: &mut Rng) -> f32 {
    let v = if cfg.enabled && cfg.ball_values {
        let (lo, hi) = (cfg.bv_lo[i], cfg.bv_hi[i]);
        if cfg.random_range {
            lo + (hi.max(lo) - lo) * (rng.next_f32() * 0.5 + 0.5)
        } else {
            (lo + hi) * 0.5
        }
    } else {
        100.0
    };
    v / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn env() -> TouchEnv {
        TouchEnv {
            aero_linked: true,
            topup: [1.0; 5],
            wet: false,
        }
    }

    #[test]
    fn masks_and_effects() {
        let mut cfg = Config::default().organic;
        assert_eq!(mask_value(&cfg), 0x3e);
        cfg.affects = 2;
        assert_eq!(mask_value(&cfg), 0x16);
        cfg.affects = 8;
        assert_eq!(mask_value(&cfg), 0);
        assert_eq!(tgbits(1, &Config::default().organic), 7);
        assert_eq!(ph("spd", 99.0), 50.0);
        assert!((ph("yaw", 2.0) - 5.08).abs() < 1e-6);
        let mut rng = Rng(1234567);
        let a = rng.next_f32();
        assert!((-1.0..1.0).contains(&a));
    }

    #[test]
    fn touch_is_unchanged_when_speed_and_yaw_are_zero() {
        let cfg = Config::default().organic;
        let (mut a, mut b) = (
            Vec3 {
                x: 10.0,
                y: 2.0,
                z: 4.0,
            },
            Vec3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
        );
        let mut rng = Rng(7);
        let res = apply(&cfg, &env(), 1, &mut a, &mut b, &mut rng);
        assert!(res.applied);
        assert_eq!(
            a,
            Vec3 {
                x: 10.0,
                y: 2.0,
                z: 4.0
            }
        );
        assert!(res.shares.is_some());
        // Contact not in mask (8) leaves the vectors alone.
        let mut a2 = Vec3 {
            x: 10.0,
            y: 2.0,
            z: 4.0,
        };
        let mut rel = Vec3::default();
        let res = apply(&cfg, &env(), 8, &mut a2, &mut rel, &mut rng);
        assert!(!res.applied);
        assert_eq!(a2, a);
    }

    #[test]
    fn speed_and_direction_stay_in_range() {
        let mut cfg = Config::default().organic;
        cfg.spd_lo = 5.0;
        cfg.spd_hi = 5.0;
        cfg.yaw_lo = 2.0;
        cfg.yaw_hi = 2.0;
        for seed in 1..=50 {
            let mut a = Vec3 {
                x: 20.0,
                y: 1.0,
                z: 0.0,
            };
            let mut b = Vec3::default();
            let mut rng = Rng(seed);
            apply(&cfg, &env(), 1, &mut a, &mut b, &mut rng);
            let sp = (a.x * a.x + a.y * a.y + a.z * a.z).sqrt();
            assert!(
                (20.0 * 0.97 - 1e-4..=20.0 * 1.05 + 1e-4).contains(&sp),
                "speed {sp}"
            );
            assert!(a.x > 0.0);
        }
    }

    #[test]
    fn pass_speed_only_on_ground_passes_and_scales_both_vectors() {
        let mut cfg = Config::default().organic;
        cfg.pass_speed = 120.0;
        let env = env();
        let mut a = Vec3 {
            x: 13.0,
            y: 0.5,
            z: 0.0,
        };
        let mut b = Vec3 {
            x: 0.1,
            y: 0.0,
            z: 0.2,
        };
        let mut rng = Rng(1);
        apply(&cfg, &env, 1, &mut a, &mut b, &mut rng);
        assert!((a.x / 13.0 - b.x / 0.1).abs() < 1e-5);
        assert!(a.x > 13.0 && a.x / 13.0 <= 1.2 + 1e-5);
        // Lofted pass is not changed by pass code.
        let mut c = Vec3 {
            x: 13.0,
            y: 5.0,
            z: 0.0,
        };
        let mut d = Vec3 {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        };
        apply(&cfg, &env, 1, &mut c, &mut d, &mut rng);
        assert_eq!(c.x, 13.0);
    }

    #[test]
    fn lite_shots_skip_mishits() {
        let mut cfg = Config::default().organic;
        cfg.mis = 2.0;
        let v = Vec3 {
            x: 1.0,
            y: 0.1,
            z: 0.0,
        };
        let mut changed = false;
        for seed in 1..32 {
            for mode in [1, 2] {
                cfg.c5 = mode;
                let mut shot = v;
                apply(
                    &cfg,
                    &env(),
                    5,
                    &mut shot,
                    &mut Vec3::default(),
                    &mut Rng(seed),
                );
                if mode == 1 {
                    assert_eq!(shot, v);
                } else {
                    changed |= shot != v;
                }
            }
        }
        assert!(changed);
    }

    #[test]
    fn untargeted_flight_keeps_aero_defaults() {
        let mut cfg = Config::default().organic;
        cfg.t_ah = 8;
        cfg.t_as = 8;
        cfg.t_aw = 8;
        for variation in [false, true] {
            cfg.flight_variation = variation;
            let mut rng = Rng(5);
            let shares = std::array::from_fn(|i| share_amount(&cfg, i, 1, &mut rng, &env()));
            assert_eq!(shares, [0.0, 1.0, 1.0, 0.0, 1.0]);
            if !variation {
                let shot = std::array::from_fn(|i| share_amount(&cfg, i, 4, &mut rng, &env()));
                assert_eq!(shot, [1.0; 5]);
            }
        }
    }

    #[test]
    fn share_is_in_row_range_and_uses_topup() {
        let cfg = Config::default().organic;
        let mut env = env();
        env.topup[0] = 2.0;
        let mut rng = Rng(99);
        let share = share_amount(&cfg, 0, 2, &mut rng, &env);
        assert!((0.75..=1.0).contains(&share), "{share}");
        let mut rng = Rng(5);
        let v = ball_value(&cfg, 0, &mut rng);
        assert!((0.96..=1.04).contains(&v), "{v}");
    }
}
