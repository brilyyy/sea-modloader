//! `[match]`: the time, season and weather of a match: of the engine, by hand or rolled from the weights
//! of each competition in `map_competitions.csv`. Moved from Sea's Luau mod `weather`.

use std::collections::BTreeMap;

/// The keys of `[match]` and what each accepts. The first one of each is the default.
pub const KEYS: [(&str, &[&str]); 5] = [
    ("time", &["game", "day", "night"]),
    ("season", &["auto", "summer", "winter"]),
    (
        "weather",
        &[
            "auto",
            "map",
            "fine",
            "cloudy",
            "rain",
            "snow",
            "rain_later",
            "snow_later",
        ],
    ),
    ("rain", &crate::strength::NAMES),
    ("snow", &crate::snow::NAMES),
];

/// A place in the values of each of [`KEYS`].
pub type Choices = [usize; 5];

// The weights of the map follow the first four.
const WEATHERS: [&str; 6] = ["fine", "cloudy", "rain", "snow", "rain_later", "snow_later"];

/// The weight columns by tournament.
pub type Weights = BTreeMap<u16, [f32; 7]>;

/// `tournament;` then the weights. The first row of a tournament wins.
pub fn parse_map(text: &str) -> Weights {
    let mut map = Weights::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.split('#').next().unwrap_or_default();
        let mut columns = line.split(';').map(|c| c.trim().trim_matches('"'));
        let id = columns.next().and_then(|c| c.parse::<u16>().ok());
        let columns: Vec<&str> = columns.collect();
        // 65535 is between leagues: the game keeps its weather.
        let Some(id) = id.filter(|&id| id != 0xffff) else {
            continue;
        };
        if columns.first().is_none_or(|c| c.is_empty()) {
            continue;
        }
        map.entry(id).or_insert_with(|| {
            std::array::from_fn(|i| {
                let weight = columns.get(i).and_then(|c| c.parse::<f32>().ok());
                weight.filter(|w| w.is_finite()).unwrap_or(0.0).max(0.0)
            })
        });
    }
    map
}

/// The name at `chance` (0 to 1) of the weights; `None` when all are 0.
fn roll(weights: &[f32], chance: f32) -> Option<&'static str> {
    let mut left = chance * weights.iter().sum::<f32>();
    weights.iter().zip(WEATHERS).find_map(|(&weight, name)| {
        left -= weight;
        (left < 0.0).then_some(name)
    })
}

/// `name` as a weather of the rules.
pub fn weather(name: &str) -> Option<&'static str> {
    WEATHERS.into_iter().find(|&w| w == name)
}

/// The weather of each tournament in `season`. `chance(n)` is the dice for the purpose `n`, 0 to 1.
pub fn rolls(
    map: &Weights,
    season: &str,
    chance: impl Fn(u32) -> f32,
) -> impl Iterator<Item = (u16, &'static str)> {
    // The first column and how many; no snow in summer.
    let (at, first, count) = match season {
        "summer" => (0, 0, 3),
        _ => (1, 3, 4),
    };
    map.iter().filter_map(move |(&id, weights)| {
        let dice = chance(u32::from(id) * 2 + at + 1000);
        Some((id, roll(&weights[first..first + count], dice)?))
    })
}
