//! `config.toml`: each value is `"auto"`, a number or not there; `[match]` is in [`crate::conditions`].

use crate::{
    conditions::{Choices, KEYS},
    real, snow, strength,
};
use std::collections::{BTreeMap, HashMap};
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
    /// The date of the match, for its month and its real weather; without it, the career's or today.
    pub date: Option<real::Date>,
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
    /// `[match]`.
    pub choices: Choices,
    pub params: Params,
    /// `[rain]`, by a name of [`strength::PARAMS`].
    pub rain: BTreeMap<&'static str, f64>,
    /// `[rain] texture`: our textures always or never; `None`: only with a number for them.
    pub rain_texture: Option<bool>,
    /// `[snow]`, by a name of [`snow::PARAMS`].
    pub snow: BTreeMap<&'static str, f64>,
    /// `[snow] texture`, as `[rain]`'s.
    pub snow_texture: Option<bool>,
    /// `[storm] thunder = false`.
    pub no_thunder: bool,
    /// `[storm] lightning = false`.
    pub no_lightning: bool,
}

/// `[params]`: numbers in place of the presets; `None` is `"auto"`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Params {
    pub rain_drops: Option<u32>,
    /// Factor on the opacity of the rain.
    pub rain_alpha: Option<f32>,
    /// Light a flash adds at its brightest.
    pub flash: Option<f32>,
    /// Seconds between two flashes.
    pub thunder_min: Option<f32>,
    pub thunder_max: Option<f32>,
    pub thunder_volume: Option<f32>,
    /// Seconds of play over which rain and snow come and go.
    pub fade: Option<f32>,
    /// The pitch of `sea:env`.
    pub grip: Option<f32>,
    pub skid: Option<f32>,
    pub roll: Option<f32>,
    pub bounce: Option<f32>,
    pub bite: Option<f32>,
    pub spin_decay: Option<f32>,
    pub puddles: Option<f32>,
}

fn param(params: &mut Params, key: &str, value: &Value, log: &mut impl FnMut(&str)) {
    let slot = match key {
        "rain_alpha" => Some(&mut params.rain_alpha),
        "flash" => Some(&mut params.flash),
        "thunder_min" => Some(&mut params.thunder_min),
        "thunder_max" => Some(&mut params.thunder_max),
        "thunder_volume" => Some(&mut params.thunder_volume),
        "fade" => Some(&mut params.fade),
        "grip" => Some(&mut params.grip),
        "skid" => Some(&mut params.skid),
        "roll" => Some(&mut params.roll),
        "bounce" => Some(&mut params.bounce),
        "bite" => Some(&mut params.bite),
        "spin_decay" => Some(&mut params.spin_decay),
        "puddles" => Some(&mut params.puddles),
        "rain_drops" => None,
        _ => return log(&format!("config.toml: params {key} not understood")),
    };
    let auto = value.as_str() == Some("auto");
    let given = number(value).filter(|&n| n >= 0.0);
    if !auto && given.is_none() {
        return log(&format!(
            "config.toml: {key} is \"auto\" or a number, not negative and not infinite"
        ));
    }
    let Some(slot) = slot else {
        let drops = given.map(|n| n.round() as u32);
        if drops.is_some_and(|n| n == 0 || n > strength::MOST_DROPS) {
            return log(&drops_range("rain_drops"));
        }
        params.rain_drops = drops;
        return;
    };
    if key == "fade" && given.is_some_and(|s| s > 600.0) {
        return log("config.toml: fade is 0 to 600 seconds");
    }
    if key == "puddles" && given.is_some_and(|p| p > 1.0) {
        return log("config.toml: puddles is 0 to 1");
    }
    *slot = given;
}

fn drops_range(key: &str) -> String {
    format!(
        "config.toml: {key} is 1 to {}, the game's buffers break beyond that",
        strength::MOST_DROPS
    )
}

/// A line of `[snow]`.
fn flakes(
    numbers: &mut BTreeMap<&'static str, f64>,
    key: &str,
    value: &Value,
    log: &mut impl FnMut(&str),
) {
    let Some(&name) = snow::PARAMS.iter().find(|&&name| name == key) else {
        return log(&format!("config.toml: snow {key} not understood"));
    };
    let (least, most, whole) = snow::range(name);
    let given = match value {
        Value::Integer(n) => Some(*n as f64),
        Value::Float(n) => Some(*n),
        _ => None,
    };
    let good = |&n: &f64| (least..=most).contains(&n) && (!whole || n.fract() == 0.0);
    match given.filter(good) {
        Some(n) => {
            numbers.insert(name, n);
        }
        None => log(&format!("config.toml: snow {key} is {least} to {most:e}")),
    }
}

/// A line of `[rain]`, written into the game's file as it is.
fn rain(
    numbers: &mut BTreeMap<&'static str, f64>,
    key: &str,
    value: &Value,
    log: &mut impl FnMut(&str),
) {
    let names = strength::PARAMS.iter().chain(&strength::TEXTURE_PARAMS);
    let Some(&name) = names.into_iter().find(|&&name| name == key) else {
        return log(&format!("config.toml: rain {key} not understood"));
    };
    let given = match value {
        Value::Integer(n) => Some(*n as f64),
        Value::Float(n) => Some(*n),
        _ => None,
    };
    let Some(n) = given.filter(|n| n.abs() <= f64::from(f32::MAX)) else {
        return log(&format!("config.toml: {key} is a finite number"));
    };
    if name == "num_unit"
        && !(n.fract() == 0.0 && (1.0..=f64::from(strength::MOST_DROPS)).contains(&n))
    {
        return log(&drops_range(name));
    }
    if strength::WHOLE.contains(&name)
        && !(n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&n))
    {
        return log(&format!(
            "config.toml: {key} is a whole number, not negative"
        ));
    }
    if let Some(most) = strength::most(name) {
        let whole = !name.ends_with("share");
        if !(0.0..=most).contains(&n) || (whole && n.fract() != 0.0) {
            return log(&format!("config.toml: {key} is 0 to {most}"));
        }
    }
    numbers.insert(name, n);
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
    let mut config = parse_table(text, log);
    let params = &mut config.params;
    if params.thunder_volume.is_some_and(|v| v > 1.0) {
        log("config.toml: thunder_volume ends at 1");
        params.thunder_volume = Some(1.0);
    }
    for (key, slot) in [
        ("thunder_min", &mut params.thunder_min),
        ("thunder_max", &mut params.thunder_max),
    ] {
        if slot.is_some_and(|v| v < 1.0) {
            log(&format!(
                "config.toml: {key} is at least 1 second, more flashes can cause seizures"
            ));
            *slot = Some(1.0);
        }
    }
    if let (Some(min), Some(max)) = (params.thunder_min, params.thunder_max)
        && min > max
    {
        log("config.toml: thunder_min is above thunder_max, which is not used");
    }
    config
}

fn parse_table(text: &str, log: &mut impl FnMut(&str)) -> Config {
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
            "date" if value.as_str().and_then(real::parse_date).is_some() => {
                config.date = value.as_str().and_then(real::parse_date);
                continue;
            }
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
            "storm" if value.is_table() => {
                for (key, value) in value.as_table().into_iter().flatten() {
                    match (key.as_str(), value.as_bool()) {
                        ("thunder", Some(on)) => config.no_thunder = !on,
                        ("lightning", Some(on)) => config.no_lightning = !on,
                        _ => log(&format!("config.toml: storm {key} not understood")),
                    }
                }
                continue;
            }
            "match" if value.is_table() => {
                for (key, value) in value.as_table().into_iter().flatten() {
                    let place = KEYS.iter().position(|(known, _)| known == key);
                    let found = place.and_then(|at| {
                        // Names of older files.
                        let name = match (key.as_str(), value.as_str()?) {
                            ("season", "game") | ("weather", "game" | "real") => "auto",
                            (_, name) => name,
                        };
                        Some((at, KEYS[at].1.iter().position(|&v| v == name)?))
                    });
                    match found {
                        Some((at, choice)) => config.choices[at] = choice,
                        None => log(&format!("config.toml: match {key} not understood")),
                    }
                }
                continue;
            }
            "rain" if value.is_table() => {
                for (key, value) in value.as_table().into_iter().flatten() {
                    match value.as_bool() {
                        Some(on) if key == "texture" => config.rain_texture = Some(on),
                        _ => rain(&mut config.rain, key, value, log),
                    }
                }
                continue;
            }
            "snow" if value.is_table() => {
                for (key, value) in value.as_table().into_iter().flatten() {
                    match value.as_bool() {
                        Some(on) if key == "texture" => config.snow_texture = Some(on),
                        _ => flakes(&mut config.snow, key, value, log),
                    }
                }
                continue;
            }
            "params" if value.is_table() => {
                for (key, value) in value.as_table().into_iter().flatten() {
                    param(&mut config.params, key, value, log);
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

/// The file as the overlay page saves it: the values, without the comments.
pub fn text(config: &Config) -> String {
    let mut out = String::new();
    let values = [
        ("wind", config.wind),
        ("temperature", config.temperature),
        ("humidity", config.humidity),
        ("pressure", config.pressure),
        ("air_density", config.air_density),
        ("wetness", config.wetness),
        ("cloud", config.cloud),
        ("seed", config.seed),
    ];
    for (key, value) in values {
        match value {
            Set::Unset => {}
            Set::Auto => out += &format!("{key} = \"auto\"\n"),
            Set::Fixed(n) => out += &format!("{key} = {n}\n"),
        }
    }
    out += &format!("overlay = {}\n", config.overlay);
    if let Some((y, m, d)) = config.date {
        out += &format!("date = \"{y:04}-{m:02}-{d:02}\"\n");
    }
    out += "\n[match]\n";
    for ((key, names), choice) in KEYS.iter().zip(config.choices) {
        out += &format!("{key} = \"{}\"\n", names[choice]);
    }
    let Params {
        rain_drops,
        rain_alpha,
        flash,
        thunder_min,
        thunder_max,
        thunder_volume,
        fade,
        grip,
        skid,
        roll,
        bounce,
        bite,
        spin_decay,
        puddles,
    } = config.params;
    out += "\n[params]\n";
    for (key, value) in [
        ("rain_drops", rain_drops.map(|n| n.to_string())),
        ("rain_alpha", rain_alpha.map(|n| n.to_string())),
        ("flash", flash.map(|n| n.to_string())),
        ("thunder_min", thunder_min.map(|n| n.to_string())),
        ("thunder_max", thunder_max.map(|n| n.to_string())),
        ("thunder_volume", thunder_volume.map(|n| n.to_string())),
        ("fade", fade.map(|n| n.to_string())),
        ("grip", grip.map(|n| n.to_string())),
        ("skid", skid.map(|n| n.to_string())),
        ("roll", roll.map(|n| n.to_string())),
        ("bounce", bounce.map(|n| n.to_string())),
        ("bite", bite.map(|n| n.to_string())),
        ("spin_decay", spin_decay.map(|n| n.to_string())),
        ("puddles", puddles.map(|n| n.to_string())),
    ] {
        if let Some(value) = value {
            out += &format!("{key} = {value}\n");
        }
    }
    out += "\n[rain]\n";
    if let Some(on) = config.rain_texture {
        out += &format!("texture = {on}\n");
    }
    for (key, value) in &config.rain {
        // `Debug`: TOML has no whole numbers as large as a float's.
        out += &format!("{key} = {value:?}\n");
    }
    out += "\n[snow]\n";
    if let Some(on) = config.snow_texture {
        out += &format!("texture = {on}\n");
    }
    for (key, value) in &config.snow {
        out += &format!("{key} = {value:?}\n");
    }
    out += &format!(
        "\n[storm]\nthunder = {}\nlightning = {}\n",
        !config.no_thunder, !config.no_lightning
    );
    let mut altitude: Vec<_> = config.altitude.iter().collect();
    altitude.sort_by_key(|&(id, _)| id);
    out += "\n[altitude]\n";
    for (id, metres) in altitude {
        out += &format!("{id} = {metres}\n");
    }
    out
}
