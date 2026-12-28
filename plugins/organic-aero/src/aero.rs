//! Organic Aero pure parts: real ball table, drag, wind, net, shares and flight corrections.
use crate::{config::AeroConfig, organic::Vec3};

pub const TABLE_FLOATS: usize = 0x300 / 4;

/// Every strength row: 1 = small, 5 = clear, 10 = strong, 20 = cap.
pub fn eff(p: f32) -> f32 {
    if p <= 0.0 {
        0.0
    } else if p >= 20.0 {
        1.0
    } else {
        (p / 20.0).powf(1.15)
    }
}

pub fn real_cd(v: f32) -> f32 {
    let (a, vc, vs, bn, bx, vn, vm) = (0.4740, 12.92, 1.0, 0.1657, 0.2112, 14.61, 35.0);
    (a - bn) / (1.0 + ((v - vc) / vs).exp())
        + bn
        + ((v - vn) / (1.0 + (-(v - vn) / vs).exp())) * (bx - bn) / (vm - vn)
}

/// Drag acceleration coefficient: `out -= velocity * drag_k`.
pub fn drag_k(speed: f32, k: f32, air: f32) -> f32 {
    let v = (speed / k.max(0.05)).min(48.0);
    0.5 * 1.21 * core::f32::consts::PI * 0.11 * 0.11 / 0.430 * real_cd(v) * speed * air
}

pub fn replace_drag(out: &mut Vec3, baseline: Vec3, velocity: Vec3, drag: f32) {
    out.x -= baseline.x + drag * velocity.x;
    out.y -= baseline.y + 9.80665 + drag * velocity.y;
    out.z -= baseline.z + drag * velocity.z;
}

pub fn amount(key: &str, v: f32) -> f32 {
    match key {
        "curl" => {
            if v >= 0.0 {
                9.0 * eff(v)
            } else {
                -eff(-v)
            }
        }
        "hook" => 7.0 * eff(v),
        "sdecay" => 9.0 * eff(v),
        "knuckle" => 18.0 * (v.clamp(0.0, 50.0) / 20.0).powf(1.15),
        _ => 28.0 * eff(v),
    }
}

/// Top-up factors `[curl, hook, sdecay, knuckle, swerve]` published for Organic Ball.
pub fn share_topup(cfg: &AeroConfig) -> [f32; 5] {
    let keys = ["curl", "hook", "sdecay", "knuckle", "swerve"];
    let base = [0.0f32, 1.0, 1.0, 35.0, 5.0];
    let refs = [0.4375, 0.4375, 0.125, 0.4375, 0.1875];
    let now = [cfg.curl, cfg.hook, cfg.sdecay, cfg.knuckle, cfg.swerve];
    let mut out = [1.0f32; 5];
    for i in 0..5 {
        let mut k = 1.0;
        let u = amount(keys[i], now[i]);
        if cfg.enabled
            && u != 0.0
            && ((base[i] == 0.0 && now[i] != 0.0) || (base[i] > 0.0 && now[i] > base[i]))
        {
            let b = amount(keys[i], base[i]);
            k = (b + (u - b) / refs[i]) / u;
        }
        out[i] = k.clamp(0.5, 10.0);
    }
    out
}

/// Applies the Aero flight corrections (CAVE post) to `out` and decays `spin`.
#[allow(clippy::too_many_arguments)]
pub fn post_adjust(
    cfg: &AeroConfig,
    out: &mut Vec3,
    scr: Vec3,
    pos_y: f32,
    vel: Vec3,
    spin: &mut Vec3,
    dt: f32,
    cnt: u32,
    shares: [f32; 5],
    inertia: f32,
) {
    let h2 = vel.x * vel.x + vel.z * vel.z;
    if h2 <= 7.716 {
        return;
    }
    let speed = (h2 + vel.y * vel.y).sqrt();
    let hspeed = h2.sqrt();
    let delta = Vec3 {
        x: out.x - scr.x,
        y: out.y - scr.y,
        z: out.z - scr.z,
    };
    let dist = delta.norm();
    let mm = if cfg.curl >= 0.0 {
        1.0 + 9.0 * eff(cfg.curl)
    } else {
        1.0 - eff(-cfg.curl)
    };
    let late = 1.0
        + ((30.0 - speed) / 8.0).clamp(0.0, 1.0)
            * ((speed - 12.0) / 8.0).clamp(0.0, 1.0)
            * (7.0 * eff(cfg.hook))
            * shares[1];
    let extra_curl = 1.0 + (mm - 1.0) * shares[0];
    let curl_combined = (extra_curl * late).min(10.0);
    let cap = if dist > 1e-6 {
        (1.6 * speed / dist).max(1.0)
    } else {
        1.0
    };
    let k = curl_combined.min(cap) - 1.0;
    out.x += delta.x * k;
    out.z += delta.z * k;
    // lfc = 0 in the preset: an upward curl boost is never added.
    if delta.y <= 0.0 {
        out.y += delta.y * k;
    }

    let inertia = if (0.0..=0.5).contains(&inertia) {
        inertia
    } else {
        1.0
    };
    let kw = (1.0 / 12.0) / inertia;
    let wmag = spin.norm();
    let rampin = |lo: f32| ((speed - lo) * 0.125).clamp(0.0, 1.0);
    let rampout = |hi: f32| ((hi - speed) * 0.125).clamp(0.0, 1.0);
    let kn = 18.0 * (cfg.knuckle.clamp(0.0, 50.0) / 20.0).powf(1.15);
    let ksw = 28.0 * eff(cfg.swerve);
    let height = ((pos_y - 0.5) / 0.7).clamp(0.0, 1.0);
    let knuckle =
        kn * shares[3] * (1.0 - wmag * kw).clamp(0.0, 1.0) * rampin(12.0).min(rampout(38.0));
    let swerve = ksw * shares[4] * rampin(12.0) * rampout(30.0) * (wmag * kw).min(1.0);
    let strength = (knuckle + swerve) * height;
    if strength > 0.0 {
        let phase = (cnt as f32 * (1.6 / 60.0) + 0.31).fract();
        let mut x = (phase * 4.0 - 2.0).abs() - 1.0;
        x *= 1.5 - 0.5 * x * x;
        let k = strength / hspeed.max(1e-6);
        out.x -= vel.z * x * k;
        out.z += vel.x * x * k;
    }
    let decay = (1.0 - dt * (9.0 * eff(cfg.sdecay)) * shares[2]).max(0.0);
    spin.x *= decay;
    spin.y *= decay;
    spin.z *= decay;
}

const WIND_MULT: [f32; 5] = [0.0, 0.45, 1.0, 2.0, 3.5];

pub fn wind_noise(t: f32, k: f32, seed: f32) -> f32 {
    let i = t.floor();
    let f = t - i;
    let h = |n: f32| {
        let x = (n * 12.9898 + k * 78.233 + seed).sin() * 43_758.547;
        (x - x.floor()) * 2.0 - 1.0
    };
    let (a, b) = (h(i), h(i + 1.0));
    a + (b - a) * f * f * (3.0 - 2.0 * f)
}

/// Height-dependent wind acceleration, only while the ball is above the grass.
pub fn wind_accel(wind: [f32; 2], y: f32) -> Vec3 {
    if y <= 0.15 || (wind[0] == 0.0 && wind[1] == 0.0) {
        return Vec3::default();
    }
    let low = ((y - 0.15) * 2.857).clamp(0.0, 1.0) * 0.25;
    let mid = ((y - 0.5).max(0.0) * 2.0).clamp(0.0, 1.0) * 0.12;
    let high = ((y - 1.0).max(0.0) * 0.25).clamp(0.0, 1.0) * 0.2;
    let weight = low + mid + high;
    Vec3 {
        x: wind[0] * weight,
        y: 0.0,
        z: wind[1] * weight,
    }
}

/// Wind vector for this match and frame.
pub fn wind_vector(level: u8, base: f32, dir: f32, seed: f32, t: f32) -> [f32; 2] {
    let mult = WIND_MULT[usize::from(level.min(4))];
    if mult == 0.0 {
        return [0.0, 0.0];
    }
    let v = (base * mult * (1.0 + 0.3 * wind_noise(t / 7.0, 1.0, seed))).min(10.0);
    let a = dir + 0.35 * wind_noise(t / 13.0, 2.0, seed);
    [v * a.cos(), v * a.sin()]
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    key: &'static str,
    group: usize,
    offs: &'static [usize],
    mult: bool,
    hi: f32,
}

const PHYS: [Entry; 19] = [
    Entry {
        key: "p_air",
        group: 1,
        offs: &[0x00],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_drag",
        group: 2,
        offs: &[0x140, 0x144],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_magnus",
        group: 3,
        offs: &[0x200],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_bound",
        group: 4,
        offs: &[0x50, 0x54, 0x58, 0x5c, 0x60, 0x64],
        mult: false,
        hi: 1.17,
    },
    Entry {
        key: "p_bcadd",
        group: 8,
        offs: &[0x14, 0x18, 0x1c, 0x20, 0x24, 0x28],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_natb",
        group: 9,
        offs: &[0x204, 0x208, 0x20c, 0x210, 0x214, 0x218, 0x21c],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_base",
        group: 5,
        offs: &[
            0x148, 0x14c, 0x150, 0x154, 0x158, 0x15c, 0x160, 0x164, 0x168, 0x16c, 0x170, 0x174,
            0x184, 0x188, 0x18c,
        ],
        mult: true,
        hi: 3.0,
    },
    Entry {
        key: "p_gd",
        group: 5,
        offs: &[0x2b0, 0x2b4, 0x2b8, 0x2bc, 0x2c0, 0x2c4, 0x2c8, 0x2cc],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_rtsmax",
        group: 11,
        offs: &[0x294, 0x298, 0x29c, 0x2a0, 0x2a4, 0x2a8],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_rtsrol",
        group: 12,
        offs: &[0x2ac],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_natrol",
        group: 13,
        offs: &[0x238],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_btr",
        group: 10,
        offs: &[
            0x74, 0x78, 0x7c, 0x80, 0x84, 0x88, 0x8c, 0x90, 0x94, 0x98, 0x9c,
        ],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_g1",
        group: 6,
        offs: &[
            0xa0, 0xa4, 0xa8, 0xac, 0xb0, 0xb4, 0xb8, 0xbc, 0xc0, 0xc4, 0xc8, 0xcc, 0xd0,
        ],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_r48",
        group: 7,
        offs: &[0x48, 0x4c],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_r68",
        group: 7,
        offs: &[0x68, 0x6c, 0x70],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_r1f0",
        group: 7,
        offs: &[0x1f0, 0x1f4],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_r1fc",
        group: 7,
        offs: &[0x1fc],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_r23c",
        group: 7,
        offs: &[0x23c, 0x240, 0x244, 0x248, 0x24c, 0x250, 0x254, 0x258],
        mult: false,
        hi: 3.0,
    },
    Entry {
        key: "p_r284",
        group: 7,
        offs: &[0x284, 0x288, 0x28c, 0x290],
        mult: false,
        hi: 3.0,
    },
];

impl Entry {
    fn value(self, cfg: &AeroConfig) -> f32 {
        match self.key {
            "p_air" => cfg.p_air,
            "p_drag" => cfg.p_drag,
            "p_magnus" => cfg.p_magnus,
            "p_bound" => cfg.p_bound,
            "p_bcadd" => cfg.p_bcadd,
            "p_natb" => cfg.p_natb,
            "p_base" => cfg.p_base,
            "p_gd" => cfg.p_gd,
            "p_rtsmax" => cfg.p_rtsmax,
            "p_rtsrol" => cfg.p_rtsrol,
            "p_natrol" => cfg.p_natrol,
            "p_btr" => cfg.p_btr,
            "p_g1" => cfg.p_g1,
            _ => 1.03,
        }
    }
    fn trim(self, off: usize) -> Option<f32> {
        let bnc = [0.984, 1.041, 1.104, 1.121, 1.046, 1.046];
        let roll = [1.001, 0.944, 0.895, 0.892, 1.258, 1.409];
        for g in 0..6 {
            if off == 0x50 + 4 * g {
                return Some(bnc[g]);
            }
            if off == 0x148 + 4 * g || off == 0x160 + 4 * g || off == 0x178 + 4 * g {
                return Some(roll[g]);
            }
        }
        None
    }
}

pub fn table_ok(table: &[f32]) -> bool {
    table.len() >= TABLE_FLOATS
        && table[2].to_bits() == 0x4160_0000
        && table[3].to_bits() == 0x43c8_0000
        && table[4].to_bits() == 0x4396_0000
}

/// Keeps the game's original ball table and applies the configured multipliers.
#[derive(Clone)]
pub struct Physics {
    pub orig: Option<[f32; TABLE_FLOATS]>,
    pub written: [Option<f32>; TABLE_FLOATS],
    /// Times a value we had written was found changed by something else.
    pub other: u32,
}

impl Default for Physics {
    fn default() -> Self {
        Self {
            orig: None,
            written: [None; TABLE_FLOATS],
            other: 0,
        }
    }
}

fn group_var(vars: &[f32; 13], g: usize) -> f32 {
    let f = vars.get(g.saturating_sub(1)).copied().unwrap_or(1.0);
    if f > 0.5 && f < 2.0 { f } else { 1.0 }
}

impl Physics {
    pub fn reset(&mut self) {
        self.orig = None;
        self.written = [None; TABLE_FLOATS];
    }

    /// Applies the table in place; returns the `(byte offset, value)` pairs that changed.
    pub fn apply(
        &mut self,
        table: &mut [f32; TABLE_FLOATS],
        cfg: &AeroConfig,
        vars: &[f32; 13],
        wet: bool,
        snow: bool,
    ) -> Vec<(usize, f32)> {
        if self.orig.is_none() {
            self.orig = Some(*table);
        }
        let orig = self.orig.unwrap();
        let on = cfg.enabled && cfg.phys;
        let rain = on && cfg.rain == 1 && cfg.wet != 1 && !snow;
        let mut changed = Vec::new();
        for e in PHYS {
            if e.offs.is_empty() {
                continue;
            }
            let base = e.value(cfg);
            let factor = if !on || base == 1.0 {
                1.0
            } else {
                let mut k = base * group_var(vars, e.group);
                if wet && (e.key == "p_base" || e.key == "p_gd") {
                    k *= 0.92;
                }
                if k > 0.98 && k < 1.02 {
                    k = if k < 1.0 { 0.98 } else { 1.02 };
                }
                k
            };
            for &off in e.offs {
                let idx = off / 4;
                let v = orig[idx];
                let mut kk = factor;
                let rp = off == 0x154 || off == 0x16c || off == 0x184;
                let mut trim = e.trim(off);
                if !rain && (rp || off == 0x5c) {
                    trim = None;
                }
                if (off == 0x16c || off == 0x184) && !rain {
                    kk = 1.0;
                } else if rain && kk != 1.0 && (rp || off == 0x2c4) {
                    let dry = if wet { kk / 0.92 } else { kk };
                    kk = if off == 0x2c4 { dry } else { dry * 1.1 };
                }
                if let Some(t) = trim
                    && kk != 1.0
                {
                    kk *= t;
                }
                let mut w = if kk == 1.0 {
                    v
                } else if e.mult {
                    (1.0 - (1.0 - v) * kk).clamp(0.0, 1.0)
                } else {
                    v * kk
                };
                if off == 0x5c && rain {
                    let d = orig[0x58 / 4];
                    w = (if factor == 1.0 {
                        d
                    } else {
                        d * factor * trim.unwrap_or(1.0)
                    }) * 0.98;
                }
                if e.key == "p_bound" && w > 0.82 {
                    w = v.max(0.82);
                }
                if e.key == "p_bcadd" {
                    let g = (off - 0x14) / 4;
                    let top = (16.0 + (0.82 - table[(0x50 + 4 * g) / 4]) * 90.0).clamp(16.0, 35.0);
                    if w > top {
                        w = v.max(top);
                    }
                }
                let cur = table[idx];
                let tol = 1e-6 * w.abs().max(1.0);
                let differs = |a: f32| (cur - a).abs() > 2e-6 * a.abs().max(1.0);
                if self.written[idx].is_some_and(differs) && differs(v) {
                    self.other = self.other.saturating_add(1);
                }
                if (on || self.written[idx].is_some()) && (cur - w).abs() > tol {
                    table[idx] = w;
                    changed.push((off, w));
                }
                if on {
                    self.written[idx] = Some(table[idx]);
                } else {
                    self.written[idx] = None;
                }
            }
        }
        changed
    }
}

pub fn bytes_sum(bytes: &[u8]) -> u32 {
    let mut h: u64 = 0;
    for &b in bytes {
        h = (h * 131 + u64::from(b)) % 4_294_967_291;
    }
    h as u32
}

pub fn soft_net(orig: [f32; 6], damp: f32, push: f32) -> [f32; 6] {
    [
        orig[0] * push,
        orig[1] * push,
        orig[2] * push,
        1.0 - (1.0 - orig[3]) * damp,
        1.0 - (1.0 - orig[4]) * damp,
        1.0 - (1.0 - orig[5]) * damp,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn drag_and_wind_are_bounded() {
        assert!(real_cd(12.0) > 0.2);
        assert!(drag_k(30.0, 1.0, 1.0) > 0.0);
        assert_eq!(wind_accel([3.0, 0.0], 0.1), Vec3::default());
        assert!(wind_accel([3.0, 0.0], 2.0).x > 0.0);
        assert_eq!(wind_vector(0, 3.0, 0.0, 1.0, 0.0), [0.0, 0.0]);
    }

    #[test]
    fn physics_multiplies_and_restores() {
        let mut cfg = Config::default().aero;
        let mut table = [0.0f32; TABLE_FLOATS];
        table[2] = f32::from_bits(0x4160_0000);
        table[3] = f32::from_bits(0x43c8_0000);
        table[4] = f32::from_bits(0x4396_0000);
        table[0x50 / 4] = 0.5;
        table[0x148 / 4] = 0.3;
        let vars = [1.0; 13];
        let mut p = Physics::default();
        let changed = p.apply(&mut table, &cfg, &vars, false, false);
        assert!(!changed.is_empty());
        assert!((table[0x50 / 4] - 0.5 * 0.84 * 0.984).abs() < 1e-5);
        assert!((table[0x148 / 4] - (1.0 - 0.7 * 0.75 * 1.001)).abs() < 1e-5);
        cfg.enabled = false;
        p.apply(&mut table, &cfg, &vars, false, false);
        assert!((table[0x50 / 4] - 0.5).abs() < 1e-6);
        assert!((table[0x148 / 4] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn measured_drag_preserves_gravity_and_spin() {
        let mut out = Vec3 {
            x: -4.0,
            y: -8.80665,
            z: 2.0,
        };
        replace_drag(
            &mut out,
            Vec3 {
                x: -4.0,
                y: -9.80665,
                z: 0.0,
            },
            Vec3 {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            0.25,
        );
        assert_eq!(
            out,
            Vec3 {
                x: -2.5,
                y: -8.80665,
                z: 2.0
            }
        );
    }

    #[test]
    fn bounce_cap_preserves_higher_game_values() {
        let mut cfg = Config::default().aero;
        cfg.p_bound = 1.17;
        let mut table = [0.0; TABLE_FLOATS];
        table[0x50 / 4] = 0.8;
        table[0x54 / 4] = 0.85;
        Physics::default().apply(&mut table, &cfg, &[1.0; 13], false, false);
        assert_eq!(table[0x50 / 4], 0.82);
        assert_eq!(table[0x54 / 4], 0.85);
    }

    #[test]
    fn shares_net_and_flight() {
        let cfg = Config::default().aero;
        assert_eq!(share_topup(&cfg), [1.0; 5]);
        let mut c2 = cfg.clone();
        c2.curl = 5.0;
        assert!(share_topup(&c2)[0] > 1.0);
        assert_eq!(bytes_sum(&[1, 2, 3]), bytes_sum(&[1, 2, 3]));
        assert_ne!(bytes_sum(&[1, 2, 3]), bytes_sum(&[1, 2, 4]));
        let soft = soft_net([0.2, 0.2, 0.3, 0.5, 0.5, 0.5], 0.75, 0.65);
        assert!((soft[0] - 0.13).abs() < 1e-6);
        assert!((soft[3] - 0.625).abs() < 1e-6);
        let mut out = Vec3 {
            x: 1.5,
            y: -9.8,
            z: 0.0,
        };
        let scr = Vec3 {
            x: 0.0,
            y: -9.8,
            z: 0.0,
        };
        let mut spin = Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        post_adjust(
            &cfg,
            &mut out,
            scr,
            1.0,
            Vec3 {
                x: 20.0,
                y: 1.0,
                z: 0.0,
            },
            &mut spin,
            0.016,
            10,
            [0.5, 1.0, 1.0, 0.5, 0.5],
            1.0,
        );
        assert!(out.x > 1.5);
        assert!(spin.norm() <= 0.0 + 1e-6);
    }
}
