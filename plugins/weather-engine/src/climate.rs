//! The weather of `"auto"` without a real one: a temperate European climate, made from the month and the
//! seed of the match. Plain functions; the same month and seed give the same weather.

use crate::{
    chance,
    real::{Hour, Real},
    strength,
};

/// By month, January first.
const DAY_TEMPERATURE: [f32; 12] = [
    5.0, 7.0, 11.0, 14.0, 18.0, 22.0, 24.0, 24.0, 20.0, 15.0, 9.0, 6.0,
];
const COLDER_AT_NIGHT: [f32; 12] = [3.0, 3.0, 4.0, 5.0, 6.0, 6.0, 7.0, 7.0, 6.0, 4.0, 3.0, 3.0];
const HUMIDITY: [f32; 12] = [
    83.0, 78.0, 72.0, 66.0, 66.0, 64.0, 63.0, 65.0, 72.0, 79.0, 83.0, 84.0,
];
/// The chance that something falls in a match.
const FALLS: [f32; 12] = [
    0.30, 0.28, 0.26, 0.26, 0.27, 0.24, 0.20, 0.21, 0.23, 0.28, 0.31, 0.31,
];
/// Of that, the part that is snow.
const SNOW: [f32; 12] = [
    0.25, 0.20, 0.07, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.05, 0.18,
];
/// Of the rain, the part that is a thunderstorm.
const STORMS: [f32; 12] = [
    0.0, 0.0, 0.0, 0.0, 0.15, 0.30, 0.30, 0.30, 0.15, 0.0, 0.0, 0.0,
];

/// The game's season of a month, 1 to 12.
pub fn season(month: u32) -> &'static str {
    match month {
        4..=10 => "summer",
        _ => "winter",
    }
}

/// The weather by day and by night, with the same sky. `sky` is a weather chosen by hand or by the map:
/// it then does not stop again.
pub fn make(month: u32, seed: u32, sky: Option<&str>) -> [Real; 2] {
    let m = (month.clamp(1, 12) - 1) as usize;
    // Apart from the other uses of the seed.
    let dice = |n: u32| chance(seed, 100 + n);
    let around = |n: u32, most: f32| most * (2.0 * dice(n) - 1.0);

    let weather = sky.and_then(crate::conditions::weather).unwrap_or_else(|| {
        let later = dice(2) < 0.35;
        if dice(0) < FALLS[m] {
            match (dice(1) < SNOW[m], later) {
                (true, false) => "snow",
                (true, true) => "snow_later",
                (false, false) => "rain",
                (false, true) => "rain_later",
            }
        } else if dice(3) < if season(month) == "winter" { 0.65 } else { 0.4 } {
            "cloudy"
        } else {
            "fine"
        }
    });
    let snow = weather.starts_with("snow");
    let falls = snow || weather.starts_with("rain");

    let strength = match dice(4) {
        _ if !falls => 0,
        // From flurries to a blizzard.
        d if snow && d < 0.2 => 1,
        d if snow && d < 0.55 => 2,
        d if snow && d < 0.8 => 3,
        d if snow && d < 0.95 => 4,
        _ if snow => 5,
        _ if dice(5) < STORMS[m] => strength::STORM,
        d if d < 0.25 => 1,
        d if d < 0.6 => 2,
        d if d < 0.85 => strength::MODERATE,
        _ => strength::HEAVY,
    };

    let mut changes = vec![(0, matches!(weather, "rain" | "snow"))];
    if weather.ends_with("_later") {
        let start = 5 + (65.0 * dice(6)) as u32;
        changes.push((start, true));
        if sky.is_none() && dice(7) < 0.3 {
            changes.push((start + 10 + (15.0 * dice(8)) as u32, false));
        }
    } else if falls && sky.is_none() && dice(7) < 0.3 {
        changes.push((15 + (70.0 * dice(8)) as u32, false));
    }

    let cloud = match weather {
        "fine" => 0.35 * dice(9),
        "cloudy" => 0.65 + 0.35 * dice(9),
        _ => 0.75 + 0.25 * dice(9),
    };
    let wind = 0.5 + 5.0 * dice(10) * dice(10) + if season(month) == "winter" { 1.0 } else { 0.0 };
    // A storm and a blizzard, the last of their lists.
    let wind = wind
        + if strength == strength::STORM {
            3.0
        } else {
            0.0
        };
    let temperature = DAY_TEMPERATURE[m] + around(11, 4.0) - if falls { 2.0 } else { 0.0 };
    let humidity = HUMIDITY[m] + around(12, 8.0) + if falls { 10.0 } else { 0.0 };
    let pressure = 1016.0 + around(13, 10.0) - if falls { 8.0 } else { 0.0 };
    // Mostly from the west.
    let bearing = 250.0 + around(14, 110.0);

    [false, true].map(|night| {
        let temperature = temperature - if night { COLDER_AT_NIGHT[m] } else { 0.0 };
        // Snow does not last above freezing.
        let temperature = if snow {
            temperature.min(1.0)
        } else {
            temperature
        };
        let hours = std::array::from_fn(|h| {
            let (t, n) = (h as f32, 20 + 10 * h as u32);
            let drift = |k: u32, most: f32| if h == 0 { 0.0 } else { around(n + k, most) };
            Hour {
                temperature: temperature - 0.8 * t + drift(0, 0.7),
                humidity: (humidity + if night { 10.0 } else { 0.0 } + drift(1, 4.0))
                    .clamp(0.0, 100.0),
                pressure: pressure + drift(2, 1.0),
                cloud: (cloud + drift(3, 0.1)).clamp(0.0, 1.0),
                wind: (wind + drift(4, 0.8)).max(0.0),
                bearing: Some((bearing + drift(5, 20.0)).rem_euclid(360.0)),
                gusts: Some((wind + drift(4, 0.8)).max(0.0) * (1.4 + 0.6 * dice(15))),
            }
        });
        Real {
            weather,
            hours,
            strength,
            changes: changes.clone(),
        }
    })
}
