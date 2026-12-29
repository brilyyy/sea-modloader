//! What the mod `environment` publishes, as this plugin uses it. What is `None` is not published:
//! then the settings of this plugin count.

/// The block, and how many of its places are read. They are in the README of `environment`.
pub const TOPIC: &str = "environment:env";
pub const PLACES: usize = 14;

/// The air the drag was measured in, kg/m3.
const AIR: f32 = 1.21;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Env {
    /// m/s along and across the pitch.
    pub wind: Option<[f32; 2]>,
    /// The density of the air against the measured one.
    pub air: Option<f32>,
    pub wet: Option<bool>,
    pub seed: Option<u32>,
}

impl Env {
    /// `raining` is what the game says now: `environment` only knows the weather the match began with.
    pub fn new(values: [f32; PLACES], raining: Option<bool>) -> Self {
        let set = |at: usize| Some(values[at]).filter(|v| v.is_finite());
        let (rain, snow) = (set(7) == Some(1.0), set(8) == Some(1.0));
        Self {
            wind: set(0).zip(set(1)).map(|(x, z)| {
                // As much as this plugin's own wind can blow.
                let k = (10.0 / x.hypot(z).max(0.001)).min(1.0);
                [x * k, z * k]
            }),
            air: set(6).map(|density| (density / AIR).clamp(0.5, 1.5)),
            // Snow counts as half wet there, and does not make the ball skid here.
            wet: set(9).map(|w| !snow && (w >= 0.5 || (!rain && raining == Some(true)))),
            seed: set(13).filter(|s| *s >= 0.0).map(|s| s as u32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_and_missing_ones_stay_missing() {
        let none = [f32::NAN; PLACES];
        assert_eq!(Env::new(none, Some(true)), Env::default());
        let mut v = none;
        (v[0], v[1], v[6], v[9], v[13]) = (30.0, 40.0, 1.21, 0.5, 7.0);
        let env = Env::new(v, None);
        let [x, z] = env.wind.unwrap();
        assert!((x - 6.0).abs() < 1e-4 && (z - 8.0).abs() < 1e-4);
        assert_eq!(
            (env.air, env.wet, env.seed),
            (Some(1.0), Some(true), Some(7))
        );
        // Snow, a dry pitch, rain that starts later, and a pitch kept dry in rain.
        for (rain, snow, wetness, raining, wet) in [
            (0.0, 1.0, 0.5, None, false),
            (0.0, 0.0, 0.0, Some(false), false),
            (0.0, 0.0, 0.0, Some(true), true),
            (1.0, 0.0, 0.0, Some(true), false),
        ] {
            (v[7], v[8], v[9]) = (rain, snow, wetness);
            assert_eq!(Env::new(v, raining).wet, Some(wet));
        }
    }
}
