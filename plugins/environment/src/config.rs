//! `config.toml`: each value is `"auto"`, a number or not there.

use std::collections::HashMap;
use toml::{Table, Value};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Set {
    /// Not published: the other mods use their own settings.
    #[default]
    Unset,
    Auto,
    Fixed(f32),
}

impl Set {
    pub fn or(self, auto: f32) -> f32 {
        match self {
            Self::Unset => f32::NAN,
            Self::Auto => auto,
            Self::Fixed(value) => value,
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Config {
    pub wind: Set,
    pub temperature: Set,
    pub humidity: Set,
    pub pressure: Set,
    pub air_density: Set,
    pub wetness: Set,
    pub cloud: Set,
    pub seed: Set,
    pub overlay: bool,
    /// Metres by stadium id.
    pub altitude: HashMap<u32, f32>,
}

fn number(value: &Value) -> Option<f32> {
    let n = match value {
        Value::Integer(n) => *n as f32,
        Value::Float(n) => *n as f32,
        _ => return None,
    };
    n.is_finite().then_some(n)
}

pub fn parse(text: &str, log: &mut impl FnMut(&str)) -> Config {
    let mut config = Config::default();
    let table = match text.trim_start_matches('\u{feff}').parse::<Table>() {
        Ok(table) => table,
        Err(e) => {
            log(&format!("config.toml not read: {}", e.message()));
            return config;
        }
    };
    for (key, value) in &table {
        let slot = match key.as_str() {
            "wind" => &mut config.wind,
            "temperature" => &mut config.temperature,
            "humidity" => &mut config.humidity,
            "pressure" => &mut config.pressure,
            "air_density" => &mut config.air_density,
            "wetness" => &mut config.wetness,
            "cloud" => &mut config.cloud,
            "seed" => &mut config.seed,
            "overlay" if value.is_bool() => {
                config.overlay = value.as_bool() == Some(true);
                continue;
            }
            "altitude" if value.is_table() => {
                for (id, metres) in value.as_table().into_iter().flatten() {
                    match (id.parse(), number(metres)) {
                        (Ok(id), Some(m)) if (-500.0..=6000.0).contains(&m) => {
                            config.altitude.insert(id, m);
                        }
                        _ => log(&format!("config.toml: altitude {id} not understood")),
                    }
                }
                continue;
            }
            _ => {
                log(&format!("config.toml: {key} not understood"));
                continue;
            }
        };
        match (value.as_str(), number(value)) {
            (Some("auto"), _) => *slot = Set::Auto,
            (_, Some(n)) => *slot = Set::Fixed(n),
            _ => log(&format!("config.toml: {key} is \"auto\" or a number")),
        }
    }
    config
}
