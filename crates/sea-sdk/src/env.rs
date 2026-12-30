//! The weather around the pitch: the shared block and the message `sea:env`. Sea gives both their name and
//! meaning, a weather engine fills them. Without one the block is empty, and every mod uses its own
//! constants: read it with [`Shared::get_or`](crate::Shared::get_or).

/// The block and the message.
pub const TOPIC: &str = "sea:env";

/// The places in the block, and the names in the message, which has no `wind_x` and `wind_z`. New ones go
/// only at the end.
pub const NAMES: [&str; 23] = [
    "wind_x",
    "wind_z",
    "wind",
    "temperature",
    "humidity",
    "pressure",
    "air_density",
    "rain",
    "snow",
    "wetness",
    "cloud",
    "night",
    "altitude",
    "seed",
    "grass_length",
    "pitch_condition",
    "grip",
    "skid",
    "roll",
    "bounce",
    "bite",
    "spin_decay",
    "puddles",
];

/// m/s with gusts, the way it blows, from goal to goal.
pub const WIND_X: usize = 0;
/// m/s with gusts, the way it blows, across the pitch.
pub const WIND_Z: usize = 1;
/// m/s, without gusts.
pub const WIND: usize = 2;
/// Degrees C.
pub const TEMPERATURE: usize = 3;
/// Percent.
pub const HUMIDITY: usize = 4;
/// hPa.
pub const PRESSURE: usize = 5;
/// kg/m³.
pub const AIR_DENSITY: usize = 6;
/// 0 to 1: how much of the rain falls now. Between them while it comes or goes.
pub const RAIN: usize = 7;
/// 0 to 1: how much of the snow falls now. Between them while it comes or goes.
pub const SNOW: usize = 8;
/// Of the pitch, 0 to 1.
pub const WETNESS: usize = 9;
/// Cloud cover, 0 to 1.
pub const CLOUD: usize = 10;
/// 1 at night, else 0.
pub const NIGHT: usize = 11;
/// Metres.
pub const ALTITUDE: usize = 12;
/// A whole number that is new each match.
pub const SEED: usize = 13;
/// 0 long, 1 normal, 2 short.
pub const GRASS_LENGTH: usize = 14;
/// 0 dry, 1 normal, 2 wet.
pub const PITCH_CONDITION: usize = 15;

// The pitch, for mods that move the ball. The next six are factors, 1 on a dry pitch in mild weather: a
// mod multiplies its own number with `get_or(1.0)`. They say what the weather does and nothing else.
// Left out is what the game's own ball numbers change by themselves, in rain and with the length of the
// grass ([`GRASS_LENGTH`]). A mod with its own factor for a wet pitch, such as 0.92 on rolling friction,
// takes that one or these, not both.

/// Factor on the hold of the grass on a landing ball.
pub const GRIP: usize = 16;
/// Factor on how far the ball slides on after it lands.
pub const SKID: usize = 17;
/// Factor on the rolling friction.
pub const ROLL: usize = 18;
/// Factor on the height of a bounce.
pub const BOUNCE: usize = 19;
/// Factor on how much backspin holds the ball when it lands.
pub const BITE: usize = 20;
/// Factor on how fast spin fades in the air.
pub const SPIN_DECAY: usize = 21;
/// Standing water, 0 none to 1. Where it stands: [`puddle_depth`].
pub const PUDDLES: usize = 22;

/// The side of a square of the pitch with at most one puddle, in metres.
const CELL: f32 = 5.0;

/// The depth of the water, 0 to 1, at `x`, `z` metres from the centre spot, `x` from goal to goal.
/// `seed` and `puddles` are the values of [`SEED`] and [`PUDDLES`]; the same values give every mod the
/// same puddles. They are patches of 1 to 4 m, more of them in the goal mouths and the centre circle,
/// over about 12 % of the pitch at `puddles` 1. With more water each patch stays and grows.
pub fn puddle_depth(seed: f32, puddles: f32, x: f32, z: f32) -> f32 {
    if !(puddles > 0.0 && seed.is_finite() && x.is_finite() && z.is_finite()) {
        return 0.0;
    }
    let (column, row) = ((x / CELL).floor(), (z / CELL).floor());
    let dice = |n: u64| {
        // splitmix64
        let cell = u64::from(column as i32 as u32) << 32 | u64::from(row as i32 as u32);
        let mut v = (cell ^ u64::from(seed.to_bits()).wrapping_mul(0x9e37_79b9_7f4a_7c15))
            .wrapping_add(n.wrapping_mul(0xd1b5_4a32_d192_ed03));
        v = (v ^ v >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ v >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((v ^ v >> 31) >> 40) as f32 / (1u32 << 24) as f32
    };
    let (mid_x, mid_z) = ((column + 0.5) * CELL, (row + 0.5) * CELL);
    let worn = mid_x.hypot(mid_z) < 10.0 || (mid_x.abs() > 45.0 && mid_z.abs() < 8.0);
    if dice(0) >= if worn { 0.85 } else { 0.52 } {
        return 0.0;
    }
    // Each starts at its own amount of water.
    let first = 0.6 * dice(1);
    let grown = (puddles.min(1.0) - first) / (1.0 - first);
    if grown <= 0.0 {
        return 0.0;
    }
    let full = 0.5 + 1.5 * dice(2);
    // Inside its own square, so that no other one has to be looked at.
    let room = CELL - 2.0 * full;
    let centre_x = column * CELL + full + room * dice(3);
    let centre_z = row * CELL + full + room * dice(4);
    let radius = full * grown;
    let far = (x - centre_x).hypot(z - centre_z) / radius;
    (1.0 - far * far).max(0.0) * (0.5 + 0.5 * grown)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The depth every half metre of the pitch.
    fn pitch(seed: f32, puddles: f32) -> Vec<f32> {
        let at = |i: i32| i as f32 * 0.5 + 0.25;
        (-105..105)
            .flat_map(|x| (-68..68).map(move |z| puddle_depth(seed, puddles, at(x), at(z))))
            .collect()
    }

    fn share(depths: &[f32]) -> f32 {
        depths.iter().filter(|&&d| d > 0.0).count() as f32 / depths.len() as f32
    }

    #[test]
    fn share_limits_and_growth_of_the_puddles() {
        let mut all = 0.0;
        for seed in 0..20 {
            let seed = seed as f32;
            let [none, low, full] = [0.0, 0.4, 1.0].map(|p| pitch(seed, p));
            assert!(none.iter().all(|&d| d == 0.0));
            assert!(full.iter().all(|&d| (0.0..=1.0).contains(&d)));
            assert!(low.iter().zip(&full).all(|(l, f)| f >= l));
            assert!(share(&low) > 0.0 && share(&low) < share(&full));
            assert_eq!(full, pitch(seed, 1.0));
            all += share(&full) / 20.0;
        }
        assert!((0.10..0.14).contains(&all), "{all}");
        assert_ne!(pitch(1.0, 1.0), pitch(2.0, 1.0));
        assert_eq!(puddle_depth(f32::NAN, 1.0, 0.0, 0.0), 0.0);
        assert_eq!(puddle_depth(1.0, f32::NAN, 0.0, 0.0), 0.0);
    }
}
