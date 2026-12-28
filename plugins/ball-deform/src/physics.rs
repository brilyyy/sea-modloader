//! How deep an inflated ball is dented, and for how long.
//!
//! The part that touches is flat and the rest stays round, so the air pushes back with pressure
//! times contact area (Katz, arXiv 0808.3278). The air is compressed, and the skin that reaches
//! the contact stops there. Nothing in it is tuned; `tests.rs` compares it with measurements.

use std::f32::consts::{FRAC_PI_2, PI};

/// Metres and kilograms: a ball in the middle of what the Laws of the Game allow.
const RADIUS: f32 = 0.11;
const MASS: f32 = 0.43;
/// Pascals.
const ATMOSPHERE: f32 = 101_325.0;
const BAR: f32 = 100_000.0;
/// Of air that is compressed quickly.
const GAMMA: f32 = 1.4;
/// The table ends at this change of speed, in m/s.
const FASTEST: usize = 60;

#[derive(Clone, Copy, Debug)]
pub struct Impact {
    /// Metres.
    pub depth: f32,
    /// Seconds until the ball is round again.
    pub contact: f32,
}

/// A ball of `pressure` bar over the outside that meets a hard wall at `speed` m/s.
pub fn impact(pressure: f32, speed: f32) -> Impact {
    const STEP: f32 = 1e-5;
    let volume = 4.0 / 3.0 * PI * RADIUS.powi(3);
    let (mut x, mut v, mut time) = (0.0_f32, speed, 0.0);
    let mut depth = 0.0_f32;
    while time < 0.03 {
        let lost = PI * (RADIUS * x * x - x.powi(3) / 3.0);
        let inside = (pressure * BAR + ATMOSPHERE) * (volume / (volume - lost)).powf(GAMMA);
        let area = PI * (2.0 * RADIUS * x - x * x);
        let moving = MASS * (1.0 - x / (2.0 * RADIUS));
        let mut force = -(inside - ATMOSPHERE) * area;
        if v < 0.0 {
            // On the way back the skin has to be picked up again.
            force += MASS / (2.0 * RADIUS) * v * v;
        }
        v += force / moving * STEP;
        x += v * STEP;
        time += STEP;
        if x <= 0.0 {
            break;
        }
        depth = depth.max(x);
    }
    Impact {
        depth,
        contact: time,
    }
}

/// Speed at a wall that changes the ball's velocity by `change`. The part that comes back is
/// measured (Iga et al.), because the model loses too little.
fn wall_speed(change: f32) -> f32 {
    let mut speed = change / 1.8;
    for _ in 0..8 {
        speed = change / (1.0 + (0.847 - 0.0055 * speed).max(0.6));
    }
    speed
}

/// The dents of one ball by change of speed, made once so that the game's threads only look up.
pub struct Dents {
    table: [Impact; FASTEST + 1],
    slow: f32,
    strength: f32,
}

impl Dents {
    pub fn new(pressure: f32, slow: f32, strength: f32) -> Self {
        Self {
            table: std::array::from_fn(|change| impact(pressure, wall_speed(change as f32))),
            slow,
            strength,
        }
    }

    /// Metres that the ball is dented, `age` seconds after its velocity changed by `change` m/s.
    pub fn depth(&self, change: f32, age: f32) -> f32 {
        let place = change.clamp(0.0, FASTEST as f32);
        let low = (place as usize).min(FASTEST - 1);
        let (a, b, t) = (self.table[low], self.table[low + 1], place - low as f32);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let end = mix(a.contact, b.contact) * self.slow;
        if !(0.0..end).contains(&age) {
            return 0.0;
        }
        // Deepest at once: the way in takes 4 ms, less than a picture. It also must not start
        // from round, or a kick that the game spreads over two steps shows as two dents.
        mix(a.depth, b.depth) * (FRAC_PI_2 * age / end).cos() * self.strength
    }
}
