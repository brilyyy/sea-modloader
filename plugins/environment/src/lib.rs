//! Publishes the weather around the pitch for other mods: the shared block `environment:env` and the
//! message `environment:env`. It changes nothing in the game by itself.
#![forbid(unsafe_code)]

use sea_sdk::{Event, Host, MatchInfo, Plugin, Publisher, export_plugin};
use std::{
    f32::consts::TAU,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod config;
use config::{Config, Set};

/// The places in the block. New ones go only at the end.
const NAMES: [&str; 16] = [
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
];
type Values = [f32; NAMES.len()];

/// The strongest wind of `"auto"`, m/s.
const AUTO_WIND: f32 = 4.0;

/// A number from 0 to 1 for one purpose of one match.
fn chance(seed: u32, purpose: u32) -> f32 {
    // splitmix64
    let mut x = (u64::from(seed) << 32 | u64::from(purpose)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ x >> 31) >> 40) as f32 / (1u32 << 24) as f32
}

/// `x`, `z` and the speed without gusts, `seconds` after the start.
fn wind(seed: u32, max: f32, seconds: f32) -> [f32; 3] {
    let mean = max * (0.2 + 0.6 * chance(seed, 1));
    let wave = |period: f32, purpose| (TAU * (seconds / period + chance(seed, purpose))).sin();
    let speed = (mean * (1.0 + 0.2 * wave(11.0, 2) + 0.1 * wave(4.3, 3))).min(max);
    let way = TAU * chance(seed, 4) + 0.25 * wave(29.0, 5);
    [speed * way.cos(), speed * way.sin(), mean]
}

/// Every value now; `NaN` is "not set".
fn values(config: &Config, info: &MatchInfo, seed: u32, seconds: f32) -> Values {
    let weather = info.weather;
    let night = info.time.map(|t| t == "night");
    let flag = |on: Option<bool>| on.map_or(f32::NAN, |on| f32::from(u8::from(on)));
    // By weather: fine, cloudy, rain, snow.
    let by_weather = |of: [f32; 4]| match weather {
        Some("fine") => of[0],
        Some("cloudy") => of[1],
        Some("rain") => of[2],
        Some("snow") => of[3],
        _ => f32::NAN,
    };

    let listed = info
        .stadium
        .and_then(|id| config.altitude.get(&id).copied());
    let day = if info.season == Some("winter") {
        8.0
    } else {
        26.0
    };
    let colder_at_night = if night == Some(true) { 5.5 } else { 0.0 };
    let noise = 4.0 * chance(seed, 6) - 2.0;
    let auto_temperature = match weather {
        Some("snow") => -1.0 + noise / 2.0,
        _ => day - colder_at_night + by_weather([0.0, -2.0, -4.0, 0.0]) + noise,
    };
    let temperature = config.temperature.or(auto_temperature);
    let auto_pressure = 1013.25 * (1.0 - 2.255_77e-5 * listed.unwrap_or(0.0)).powf(5.255_88);
    let pressure = config.pressure.or(auto_pressure);
    // Dry air. It needs a pressure and a temperature also when they are not published.
    let known = |value: f32, auto: f32| if value.is_nan() { auto } else { value };
    let auto_density = known(pressure, auto_pressure) * 100.0
        / (287.05 * (known(temperature, auto_temperature) + 273.15));

    let [x, z, mean] = match config.wind {
        Set::Unset => [f32::NAN; 3],
        set => wind(seed, set.or(AUTO_WIND).clamp(0.0, 15.0), seconds),
    };
    let humid_night = if night == Some(true) { 10.0 } else { 0.0 };
    [
        x,
        z,
        mean,
        temperature,
        config
            .humidity
            .or((by_weather([50.0, 65.0, 90.0, 80.0]) + humid_night).min(100.0)),
        pressure,
        config.air_density.or(auto_density),
        flag(weather.map(|w| w == "rain")),
        flag(weather.map(|w| w == "snow")),
        config.wetness.or({
            match info.pitch {
                Some(2) => by_weather([0.5, 0.5, 1.0, 0.5]),
                _ => by_weather([0.0, 0.0, 1.0, 0.5]),
            }
        }),
        config.cloud.or(by_weather([0.1, 0.7, 0.9, 0.9])),
        flag(night),
        listed.unwrap_or(f32::NAN),
        config.seed.or(seed as f32),
        info.grass.map_or(f32::NAN, |v| v as f32),
        info.pitch.map_or(f32::NAN, |v| v as f32),
    ]
}

/// The message for scripts: what is set and does not change by the second.
fn json(values: &Values) -> String {
    let fields: Vec<String> = NAMES
        .iter()
        .zip(values)
        .filter(|(name, value)| value.is_finite() && !name.starts_with("wind_"))
        .map(|(name, value)| format!("\"{name}\":{value}"))
        .collect();
    format!("{{{}}}", fields.join(","))
}

/// A seed an `f32` holds exactly.
fn new_seed() -> u32 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let nanos = now.map_or(0, |t| t.as_nanos() as u64);
    (chance(nanos as u32 ^ (nanos >> 32) as u32, 0) * (1u32 << 24) as f32) as u32
}

struct Environment {
    config: Config,
    out: Publisher,
    info: MatchInfo,
    seed: u32,
    start: Instant,
    sent: String,
    shown: String,
}

impl Environment {
    fn publish(&mut self, host: &Host) {
        let now = values(
            &self.config,
            &self.info,
            self.seed,
            self.start.elapsed().as_secs_f32(),
        );
        self.out.set(&now);
        if !self.config.overlay {
            return;
        }
        let lines: Vec<String> = NAMES
            .iter()
            .zip(now)
            .filter(|(_, value)| value.is_finite())
            .map(|(name, value)| format!("{name}: {value:.1}"))
            .collect();
        let text = lines.join("\n");
        if text != self.shown {
            if let Err(e) = host.overlay(Some(&text)) {
                host.log(&e.0);
            }
            self.shown = text;
        }
    }

    fn new_match(&mut self, host: &Host, info: MatchInfo) {
        let key = |m: &MatchInfo| (m.home, m.away, m.stadium, m.tournament, m.stage);
        if key(&info) != key(&self.info) {
            self.seed = new_seed();
        }
        self.info = info;
        self.publish(host);
        // At time 0, so that the gusts alone send nothing again.
        let message = json(&values(&self.config, &self.info, self.seed, 0.0));
        if message != self.sent {
            host.log(&message);
            if let Err(e) = host.emit("env", &message, true) {
                host.log(&e.0);
            }
            self.sent = message;
        }
    }
}

impl Plugin for Environment {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        match event {
            Event::MatchInfo(info) => self.new_match(host, info),
            Event::Timer => self.publish(host),
            _ => {}
        }
    }
}

export_plugin!(|host: &Host| {
    let config = config::parse(host.config(), &mut |line| host.log(line));
    let out = host.publish("env").map_err(|e| host.log(&e.0)).ok()?;
    host.timer(Some(Duration::from_millis(100)))
        .map_err(|e| host.log(&e.0))
        .ok()?;
    let mut plugin = Environment {
        config,
        out,
        info: MatchInfo::default(),
        seed: new_seed(),
        start: Instant::now(),
        sent: String::new(),
        shown: String::new(),
    };
    plugin.publish(host);
    Some(plugin)
});

#[cfg(test)]
mod tests;
