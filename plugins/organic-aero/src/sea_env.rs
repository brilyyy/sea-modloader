//! The weather `sea:env` of a weather engine, all of it that is an addition of this port: reading it,
//! turning its numbers into this plugin's, and what it does to the ball beside the original's calculation.
//! Without an engine, and with `environment = false`, nothing here changes anything.

use crate::{
    config::{AeroConfig, Config},
    organic::Vec3,
};
use sea_sdk::{
    Host, Shared,
    env::{self, NAMES, TOPIC, puddle_depth},
};
use std::sync::{
    OnceLock,
    atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
};

/// How many places of the block are read.
const PLACES: usize = NAMES.len();

/// The air the drag was measured in, kg/m3.
const AIR: f32 = 1.21;

/// The factors on the pitch and the spin, 1 on a dry pitch in mild weather.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
    grip: f32,
    skid: f32,
    roll: f32,
    bounce: f32,
    bite: f32,
    spin_decay: f32,
}

impl Pitch {
    /// From the six values in this order; `None` unless all are there.
    fn new(values: [f32; 6]) -> Option<Self> {
        let [grip, skid, roll, bounce, bite, spin_decay] = values;
        values
            .iter()
            .all(|v| v.is_finite() && *v >= 0.0)
            .then_some(Self {
                grip,
                skid,
                roll,
                bounce,
                bite,
                spin_decay,
            })
    }

    fn values(self) -> [f32; 6] {
        [
            self.grip,
            self.skid,
            self.roll,
            self.bounce,
            self.bite,
            self.spin_decay,
        ]
    }
}

/// What the engine publishes, as this plugin uses it. What is `None` is not published: then the
/// settings of this plugin count.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Env {
    /// m/s along and across the pitch.
    pub wind: Option<[f32; 2]>,
    /// The density of the air against the measured one.
    pub air: Option<f32>,
    pub wet: Option<bool>,
    pub seed: Option<u32>,
    pitch: Option<Pitch>,
    /// The seed and the amount for [`puddle_depth`], when water stands.
    puddles: Option<[f32; 2]>,
}

impl Env {
    /// `snow_match`: the match began with snow.
    fn new(values: [f32; PLACES], snow_match: bool) -> Self {
        let set = |at: usize| Some(values[at]).filter(|v| v.is_finite());
        let snow = snow_match || set(env::SNOW).is_some_and(|s| s > 0.0);
        let pitch = [
            env::GRIP,
            env::SKID,
            env::ROLL,
            env::BOUNCE,
            env::BITE,
            env::SPIN_DECAY,
        ];
        Self {
            wind: set(env::WIND_X).zip(set(env::WIND_Z)).map(|(x, z)| {
                // As much as this plugin's own wind can blow.
                let k = (10.0 / x.hypot(z).max(0.001)).min(1.0);
                [x * k, z * k]
            }),
            air: set(env::AIR_DENSITY).map(|density| (density / AIR).clamp(0.5, 1.5)),
            // Snow counts as half wet there, and does not make the ball skid here.
            wet: set(env::WETNESS).map(|w| !snow && w >= 0.5),
            seed: set(env::SEED).filter(|s| *s >= 0.0).map(|s| s as u32),
            pitch: Pitch::new(pitch.map(|at| values[at])),
            puddles: set(env::SEED)
                .zip(set(env::PUDDLES).filter(|&p| p > 0.0))
                .map(|(seed, puddles)| [seed, puddles]),
        }
    }
}

static BLOCK: OnceLock<Shared> = OnceLock::new();
/// What the detours need, stored by the worker: the factors, then the seed and the amount of the
/// puddles; `NaN` without them.
static PITCH: [AtomicU32; 6] = [const { AtomicU32::new(0x7fc0_0000) }; 6];
static PUDDLES: [AtomicU32; 2] = [const { AtomicU32::new(0x7fc0_0000) }; 2];
/// The puddle last noted in the log.
static LAST_PUDDLE: AtomicU64 = AtomicU64::new(u64::MAX);

pub fn connect(host: &Host) {
    match host.shared(TOPIC) {
        Ok(shared) => drop(BLOCK.set(shared)),
        Err(e) => host.log(&format!("the weather engine is not read: {e}")),
    }
}

pub fn read(cfg: &Config, snow_match: bool) -> Env {
    BLOCK
        .get()
        .filter(|_| cfg.aero.environment)
        .and_then(Shared::get::<PLACES>)
        .map_or_else(Env::default, |values| Env::new(values, snow_match))
}

fn load(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Relaxed))
}

fn pitch() -> Option<Pitch> {
    Pitch::new(std::array::from_fn(|i| load(&PITCH[i])))
}

/// The pitch and the spin follow the engine.
pub fn leads() -> bool {
    pitch().is_some()
}

fn water(x: f32, z: f32) -> f32 {
    puddle_depth(load(&PUDDLES[0]), load(&PUDDLES[1]), x, z)
}

/// After the original's landing: `incoming` before it, `v` after. `own_wet`: the original has its own wet
/// pitch on. `at`: x and z of the ball.
pub fn landing(incoming: Vec3, spin: Vec3, v: &mut Vec3, own_wet: bool, [x, z]: [f32; 2]) {
    landed(incoming, spin, v, pitch(), own_wet, water(x, z));
}

/// After the original's flight step: the spin before and after it.
pub fn faded(before: Vec3, after: Vec3) -> Vec3 {
    pitch().map_or(after, |p| fade(before, after, p.spin_decay))
}

/// On the acceleration of a ball at `position`; with `log`, notes the puddles it rolls into.
pub fn roll(out: &mut Vec3, position: [f32; 3], vel: Vec3, dt: f32, own_wet: bool, log: bool) {
    let [x, y, z] = position;
    let water = water(x, z);
    let heavy = pitch().filter(|_| !own_wet).map_or(1.0, |p| p.roll);
    rolling(out, vel, y, heavy, water, dt);
    let speed = vel.x.hypot(vel.z);
    if log && water > 0.0 && y < 0.16 && speed > 1.0 {
        // One line for a puddle, not one for each step. A forecast cannot be told apart.
        let patch = u64::from((x / 5.0).floor() as i32 as u32) << 32
            | u64::from((z / 5.0).floor() as i32 as u32);
        if LAST_PUDDLE.swap(patch, Relaxed) != patch {
            crate::calibration::puddle(water, speed, [x, z]);
        }
    }
}

/// The log lines of the pitch, for the worker.
#[derive(Default)]
pub struct Log {
    last: Option<[f32; 7]>,
    lines: u32,
}

impl Log {
    pub fn new_match(&mut self) {
        self.lines = 0;
    }

    /// Stores what the detours need, once per step of the worker. The line for the log when the engine
    /// begins or stops to lead, or one of the values has moved by 0.1.
    pub fn publish(&mut self, env: &Env, cfg: &AeroConfig) -> Option<String> {
        // `wet` 1 and 2 are the player's own pitch.
        let auto = cfg.wet == 0;
        let pitch = env.pitch.filter(|_| auto);
        let puddles = env.puddles.filter(|_| auto);
        let factors = pitch.map_or([f32::NAN; 6], Pitch::values);
        for (slot, v) in PITCH.iter().zip(factors) {
            slot.store(v.to_bits(), Relaxed);
        }
        for (slot, v) in PUDDLES.iter().zip(puddles.unwrap_or([f32::NAN; 2])) {
            slot.store(v.to_bits(), Relaxed);
        }
        if !cfg.log || self.lines >= 20 {
            return None;
        }
        let line = self.line(pitch.map(|p| {
            let [a, b, c, d, e, f] = p.values();
            [a, b, c, d, e, f, puddles.map_or(0.0, |p| p[1])]
        }))?;
        self.lines += 1;
        Some(line)
    }

    fn line(&mut self, now: Option<[f32; 7]>) -> Option<String> {
        let moved = match (self.last, now) {
            (Some(a), Some(b)) => a.iter().zip(b).any(|(a, b)| (a - b).abs() >= 0.1),
            (a, b) => a.is_some() != b.is_some(),
        };
        if !moved {
            return None;
        }
        self.last = now;
        Some(match now {
            Some([grip, skid, roll, bounce, bite, spin_decay, puddles]) => format!(
                "the pitch follows the weather engine: grip {grip:.2} skid {skid:.2} roll {roll:.2} bounce {bounce:.2} bite {bite:.2} spin_decay {spin_decay:.2} puddles {puddles:.2}"
            ),
            None => "the pitch does not follow the weather engine".into(),
        })
    }
}

fn landed(
    incoming: Vec3,
    spin: Vec3,
    v: &mut Vec3,
    pitch: Option<Pitch>,
    own_wet: bool,
    water: f32,
) {
    let impact = -incoming.y;
    if !(1.0..=60.0).contains(&impact) || v.y <= 0.0 || !v.norm().is_finite() {
        return;
    }
    if let Some(p) = pitch {
        v.y = (v.y * p.bounce).min(impact.max(v.y));
        // Spin that drags the underside forwards.
        let backspin = spin.z * incoming.x - spin.x * incoming.z > 0.0;
        let bite = if backspin { p.bite } else { 1.0 };
        let k = (p.grip / p.skid.max(0.01) * bite).clamp(0.0, 2.0);
        let speed = v.x.hypot(v.z);
        if !own_wet && k != 1.0 && speed > 0.0 {
            // More or less of the loss along the ground, along the way the ball leaves: never a turn.
            let x = incoming.x - (incoming.x - v.x) * k;
            let z = incoming.z - (incoming.z - v.z) * k;
            let scale = ((x * v.x + z * v.z) / speed).max(0.0) / speed;
            v.x *= scale;
            v.z *= scale;
        }
    }
    if water > 0.0 {
        v.y *= 1.0 - 0.7 * water;
        v.x *= 1.0 - 0.35 * water;
        v.z *= 1.0 - 0.35 * water;
    }
}

/// The fading of the spin in this step made faster or slower; nothing where nothing was taken.
fn fade(before: Vec3, after: Vec3, decay: f32) -> Vec3 {
    let (was, is) = (before.norm(), after.norm());
    if decay == 1.0 || was <= 0.0 || is >= was {
        return after;
    }
    let mut out = before;
    out.scale((is / was).powf(decay));
    out
}

/// What a heavy pitch (`heavy` above 1) and standing water take off the acceleration of a ball on the
/// ground. It never turns the ball round.
fn rolling(out: &mut Vec3, vel: Vec3, y: f32, heavy: f32, water: f32, dt: f32) {
    let speed = vel.x.hypot(vel.z);
    if !(y < 0.16 && dt > 0.0 && speed > 0.0) {
        return;
    }
    let mut slow = if heavy > 1.0 {
        (heavy - 1.0) * 0.8
    } else {
        0.0
    };
    if water > 0.0 {
        slow += water * (1.5 + 2.2 * speed);
    }
    if slow <= 0.0 {
        return;
    }
    let slow = slow.min(0.9 * speed / dt);
    out.x -= slow * vel.x / speed;
    out.z -= slow * vel.z / speed;
}

#[cfg(test)]
mod tests {
    use super::*;

    const INCOMING: Vec3 = Vec3 {
        x: 12.0,
        y: -7.0,
        z: 3.0,
    };
    const BACKSPIN: Vec3 = Vec3 {
        x: 0.0,
        y: 5.0,
        z: 40.0,
    };
    const AFTER: Vec3 = Vec3 {
        x: 8.0,
        y: 4.5,
        z: 2.5,
    };

    fn factor(at: usize, to: f32) -> Option<Pitch> {
        let mut values = [1.0; 6];
        values[at] = to;
        Pitch::new(values)
    }

    fn land(pitch: Option<Pitch>, spin: Vec3, own_wet: bool, water: f32) -> Vec3 {
        let mut v = AFTER;
        landed(INCOMING, spin, &mut v, pitch, own_wet, water);
        v
    }

    fn bits(v: Vec3) -> [u32; 3] {
        [v.x, v.y, v.z].map(f32::to_bits)
    }

    fn acceleration(heavy: f32, water: f32) -> Vec3 {
        let mut out = Vec3 {
            x: -1.3,
            y: -9.8,
            z: 0.7,
        };
        rolling(&mut out, INCOMING, 0.11, heavy, water, 1.0 / 60.0);
        out
    }

    #[test]
    fn values_are_read_and_missing_ones_stay_missing() {
        let none = [f32::NAN; PLACES];
        assert_eq!(Env::new(none, false), Env::default());
        let mut v = none;
        (v[env::WIND_X], v[env::WIND_Z]) = (30.0, 40.0);
        (v[env::AIR_DENSITY], v[env::WETNESS], v[env::SEED]) = (1.21, 0.5, 7.0);
        let got = Env::new(v, false);
        let [x, z] = got.wind.unwrap();
        assert!((x - 6.0).abs() < 1e-4 && (z - 8.0).abs() < 1e-4);
        assert_eq!(
            (got.air, got.wet, got.seed),
            (Some(1.0), Some(true), Some(7))
        );
        // Rain and snow come and go between 0 and 1.
        for (snow, wetness, snow_match, wet) in [
            (0.02, 0.5, false, false),
            (0.0, 0.8, true, false),
            (0.0, 0.8, false, true),
            (0.0, 0.3, false, false),
        ] {
            (v[env::SNOW], v[env::WETNESS]) = (snow, wetness);
            assert_eq!(Env::new(v, snow_match).wet, Some(wet));
        }
        // Part of the pitch is no pitch.
        let places = [
            env::GRIP,
            env::SKID,
            env::ROLL,
            env::BOUNCE,
            env::BITE,
            env::SPIN_DECAY,
        ];
        for (at, value) in places.into_iter().zip(1..) {
            v[at] = value as f32;
        }
        assert_eq!(
            Env::new(v, false).pitch.map(Pitch::values),
            Some([1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
        );
        v[env::BITE] = f32::NAN;
        assert_eq!(Env::new(v, false).pitch, None);
        v[env::PUDDLES] = 0.0;
        assert_eq!(Env::new(v, false).puddles, None);
        v[env::PUDDLES] = 0.4;
        assert_eq!(Env::new(v, false).puddles, Some([7.0, 0.4]));
        v[env::SEED] = f32::NAN;
        assert_eq!(Env::new(v, false).puddles, None);
    }

    #[test]
    fn nothing_changes_without_the_engine_or_with_all_factors_one() {
        let spin = Vec3 {
            x: 3.0,
            y: 20.0,
            z: -5.0,
        };
        let mut after = spin;
        after.scale(0.93);
        // The calls of the detours, with nothing published.
        let mut v = AFTER;
        landing(INCOMING, BACKSPIN, &mut v, false, [1.0, 2.0]);
        assert_eq!(bits(v), bits(AFTER));
        assert_eq!(bits(faded(spin, after)), bits(after));
        let mut out = AFTER;
        roll(&mut out, [1.0, 0.11, 2.0], INCOMING, 0.01, false, true);
        assert_eq!(bits(out), bits(AFTER));

        let one = Pitch::new([1.0; 6]);
        assert_eq!(bits(land(one, BACKSPIN, false, 0.0)), bits(AFTER));
        assert_eq!(bits(fade(spin, after, 1.0)), bits(after));
        assert_eq!(acceleration(1.0, 0.0).x, -1.3);
    }

    #[test]
    fn each_factor_goes_the_right_way() {
        let along = |at, to, spin| land(factor(at, to), spin, false, 0.0).x;
        assert!(along(0, 0.75, BACKSPIN) > AFTER.x);
        assert!(along(1, 1.3, BACKSPIN) > AFTER.x);
        assert!(along(0, 1.2, BACKSPIN) < AFTER.x);
        assert!(along(4, 1.5, BACKSPIN) < AFTER.x);
        // Bite is of backspin alone.
        assert_eq!(along(4, 1.5, Vec3::default()), AFTER.x);
        assert!(land(factor(3, 0.8), BACKSPIN, false, 0.0).y < AFTER.y);
        assert_eq!(land(factor(3, 3.0), BACKSPIN, false, 0.0).y, -INCOMING.y);
        let wet = land(None, BACKSPIN, false, 1.0);
        assert!(wet.x < AFTER.x && wet.y < AFTER.y);
        // Never back, and never aside.
        let held = land(factor(0, 9.0), BACKSPIN, false, 0.0);
        assert!(held.x >= 0.0 && (held.x * AFTER.z - held.z * AFTER.x).abs() < 1e-4);

        let before = Vec3 {
            x: 0.0,
            y: 30.0,
            z: 0.0,
        };
        let after = Vec3 { y: 27.0, ..before };
        assert!(fade(before, after, 2.0).y < 27.0 && fade(before, after, 0.5).y > 27.0);
        assert_eq!(fade(before, before, 2.0), before);
        assert!(acceleration(1.5, 0.0).x < -1.3);
    }

    #[test]
    fn the_originals_wet_keeps_its_own() {
        for at in [0, 1, 4] {
            assert_eq!(
                bits(land(factor(at, 0.5), BACKSPIN, true, 0.0)),
                bits(AFTER)
            );
        }
    }

    #[test]
    fn a_puddle_slows_and_stops_but_never_turns_back() {
        // Across the middle of a full puddle of 3 m.
        let through = |speed: f32, dt: f32| {
            let (mut x, mut v) = (-1.5_f32, speed);
            for _ in 0..20_000 {
                if x >= 1.5 || v < 0.05 {
                    break;
                }
                let mut out = Vec3::default();
                let vel = Vec3 {
                    x: v,
                    y: 0.0,
                    z: 0.0,
                };
                rolling(&mut out, vel, 0.11, 1.0, 1.0 - (x / 1.5).powi(2), dt);
                v += out.x * dt;
                assert!(v >= 0.0 && out.z == 0.0);
                x += v * dt;
            }
            v
        };
        for dt in [1.0 / 60.0, 1.0 / 300.0] {
            let fast = through(10.0, dt);
            assert!((4.0..6.0).contains(&fast), "{fast}");
            assert!(through(3.0, dt) < 0.1);
        }
        let mut out = Vec3::default();
        // In the air, and no time.
        for (y, dt) in [(0.3, 0.01), (0.11, 0.0)] {
            rolling(&mut out, INCOMING, y, 2.0, 1.0, dt);
        }
        assert_eq!(out, Vec3::default());
        rolling(&mut out, INCOMING, 0.11, 2.0, 1.0, 1.0);
        assert!(INCOMING.x + out.x >= 0.0 && INCOMING.z + out.z >= 0.0);
    }

    #[test]
    fn the_log_of_the_pitch() {
        let mut log = Log::default();
        let dry = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0];
        assert_eq!(log.line(None), None);
        assert!(log.line(Some(dry)).unwrap().contains("grip 1.00"));
        let mut wetter = dry;
        wetter[0] = 0.95;
        assert_eq!(log.line(Some(wetter)), None);
        wetter[0] = 0.89;
        assert!(log.line(Some(wetter)).is_some());
        assert!(log.line(None).unwrap().contains("does not follow"));
    }
}
