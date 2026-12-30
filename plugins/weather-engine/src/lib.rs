//! The weather engine of Sea: it chooses the weather of every match, holds it while the match runs, and
//! publishes it for other mods as the shared block and the message `sea:env`.
#![deny(unsafe_code)] // allowed where memory services are used

use sea_sdk::{
    Event, Host, MatchInfo, Plugin, Publisher, env, export_plugin,
    menu::{self, Press},
};
use std::{
    f32::consts::{PI, TAU},
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod change;
mod climate;
mod conditions;
mod config;
mod fade;
mod lightning;
mod rain;
mod real;
mod snow;
mod strength;
mod texture;
mod thunder;
use change::Change;
use conditions::{KEYS, Weights};
use config::{Config, Set};
use real::{Places, Real};
use texture::Texture;

type Values = [f32; env::NAMES.len()];

/// The hours of Kick Off outside a career.
const DAY: usize = 15;
const NIGHT: usize = 20;
/// The least time between two messages of values that only drift.
const CALM: Duration = Duration::from_secs(5);

/// A number from 0 to 1 for one purpose of one match.
fn chance(seed: u32, purpose: u32) -> f32 {
    // splitmix64
    let mut x = (u64::from(seed) << 32 | u64::from(purpose)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ x >> 31) >> 40) as f32 / (1u32 << 24) as f32
}

/// `x`, `z` and the mean speed, `seconds` after the start. The gusts go from 0.7 of the mean up
/// to `peak`, and wander around the direction `way`, in radians from +x towards +z.
fn blow(seed: u32, mean: f32, peak: f32, way: f32, seconds: f32) -> [f32; 3] {
    let wave = |period: f32, purpose| (TAU * (seconds / period + chance(seed, purpose))).sin();
    // -1 to 1.
    let gust = (2.0 * wave(11.0, 2) + wave(4.3, 3)) / 3.0;
    let speed = if gust > 0.0 {
        mean + gust * (peak - mean)
    } else {
        mean * (1.0 + 0.3 * gust)
    };
    let way = way + 0.25 * wave(29.0, 5);
    [speed * way.cos(), speed * way.sin(), mean]
}

/// The wind of a number: `max` is the most it blows.
fn wind(seed: u32, max: f32, seconds: f32) -> [f32; 3] {
    let mean = max * (0.2 + 0.6 * chance(seed, 1));
    let way = TAU * chance(seed, 4);
    blow(seed, mean, (1.3 * mean).min(max), way, seconds)
}

/// The files of the rain or snow of `strength`. For rain: the numbers of the strength, then `rain_drops`
/// and `rain_alpha`, then `[rain]`. For snow only textures; its numbers are [`snow::of`]'s.
fn look(config: &Config, strength: usize, snow: bool) -> strength::Look {
    if snow {
        let (_, textures) = snow::of(&config.snow, config.snow_texture, strength);
        return strength::Look {
            textures,
            ..Default::default()
        };
    }
    let mut look = strength::preset(strength);
    if let Some(drops) = config.params.rain_drops {
        look.numbers.insert("num_unit", drops.into());
    }
    look.numbers.extend(&config.rain);
    look.alpha = config.params.rain_alpha.or(look.alpha);
    // The numbers of the textures are not those of the packs.
    let mut own = [false; 2];
    let mut streaks = strength::streaks_of(strength).unwrap_or_else(strength::light_streaks);
    for name in strength::TEXTURE_PARAMS {
        let Some(number) = look.numbers.remove(name) else {
            continue;
        };
        let layer = usize::from(name.starts_with("screen_"));
        own[layer] = true;
        let streaks = &mut streaks[layer];
        match name.rsplit('_').next() {
            Some("colour") => streaks.colour = number as u8,
            Some("share") => streaks.share = number,
            _ => streaks.length = number as u32,
        }
    }
    // The game's own textures unless asked.
    look.textures = if config.rain_texture.unwrap_or(own.contains(&true)) {
        vec![Texture::Drops(streaks[0]), Texture::Lens(streaks[1])]
    } else {
        Vec::new()
    };
    look
}

/// The weather of the match as the engine has it.
struct Sky {
    weather: Real,
    /// From the climate: its pressure is that of sea level.
    climate: bool,
    /// The game has the weather the engine wants, so the plan holds it.
    held: bool,
}

/// How the game reports a weather of the rules at Kick Off.
fn reported(weather: &str) -> &str {
    match weather {
        "rain_later" | "snow_later" => "cloudy",
        _ => weather,
    }
}

/// The weather the rules ask for in a match of `tournament`: chosen by hand, rolled from the map, or
/// `None`, the engine's own.
fn chosen(
    config: &Config,
    weights: &Weights,
    month: u32,
    seed: u32,
    tournament: Option<u16>,
) -> Option<&'static str> {
    let weather = KEYS[2].1[config.choices[2]];
    if weather != "map" {
        return conditions::weather(weather);
    }
    let season = season_of(config, month);
    conditions::rolls(weights, season, |n| chance(seed, n))
        .find(|&(id, _)| Some(id) == tournament)
        .map(|(_, weather)| weather)
}

fn season_of(config: &Config, month: u32) -> &'static str {
    match KEYS[1].1[config.choices[1]] {
        "summer" => "summer",
        "winter" => "winter",
        _ => climate::season(month),
    }
}

/// The weather of the match: the real one if there is one and the game has it, else the climate's if
/// the game has that, else one that fits what the game has.
fn sky(
    config: &Config,
    weights: &Weights,
    info: &MatchInfo,
    reals: Option<&[Real; 2]>,
    month: u32,
    seed: u32,
) -> Sky {
    let mut sky = engines(config, weights, info, reals, month, seed);
    by_hand(config, &mut sky);
    sky
}

/// Puts the strength picked by hand on the weather, and its wind where the engine made the weather.
fn by_hand(config: &Config, sky: &mut Sky) {
    let snow = sky.weather.weather.starts_with("snow");
    let choice = config.choices[if snow { 4 } else { 3 }];
    if choice == 0 || !(snow || sky.weather.weather.starts_with("rain")) {
        return;
    }
    sky.weather.strength = choice;
    if sky.climate {
        let change = WINDS[usize::from(snow)][choice - 1] - sky.weather.hours[0].wind;
        for hour in &mut sky.weather.hours {
            hour.wind = (hour.wind + change).max(0.0);
            hour.gusts = Some(1.6 * hour.wind);
        }
    }
}

/// [`sky`] before the strength picked by hand.
fn engines(
    config: &Config,
    weights: &Weights,
    info: &MatchInfo,
    reals: Option<&[Real; 2]>,
    month: u32,
    seed: u32,
) -> Sky {
    let night = usize::from(info.time == Some("night"));
    let fits = |r: &Real| info.weather.is_none_or(|w| w == reported(r.weather));
    let auto = KEYS[2].1[config.choices[2]] == "auto";
    if let Some(real) = reals.map(|r| &r[night]).filter(|real| auto && fits(real)) {
        return Sky {
            weather: real.clone(),
            climate: false,
            held: true,
        };
    }
    let wanted = chosen(config, weights, month, seed, info.tournament);
    let [day, late] = climate::make(month, seed, wanted);
    let weather = if night == 0 { day } else { late };
    if fits(&weather) {
        return Sky {
            weather,
            climate: true,
            held: true,
        };
    }
    // Another mod's rule won.
    let [day, late] = climate::make(month, seed, info.weather);
    Sky {
        weather: if night == 0 { day } else { late },
        climate: true,
        held: false,
    }
}

/// Grip, skid, roll, bounce and bite on a pitch that is soaked, under snow, and frozen but dry; a dry
/// one in mild weather is 1. Estimates.
const WET: [f32; 5] = [0.75, 1.30, 0.92, 0.95, 0.75];
const SNOWED: [f32; 5] = [0.85, 0.80, 1.50, 0.75, 1.10];
const FROZEN: [f32; 5] = [0.85, 1.10, 0.95, 1.10, 0.85];
/// The most a stadium's own grip, skid and roll differ from those.
const OWN_PITCH: f32 = 0.06;
/// The wind of each strength after `"game"`, m/s, of rain and of snow.
const WINDS: [[f32; 5]; 2] = [[3.0, 4.0, 6.0, 9.0, 15.0], [2.0, 3.0, 5.0, 8.0, 16.0]];

/// Grip, skid, roll, bounce and bite. `wetness` 0 to 1; under snow 0.5 is all of it.
fn pitch(wetness: f32, snow: bool, temperature: f32, stadium: Option<u32>) -> [f32; 5] {
    let dry = if temperature < 0.0 { FROZEN } else { [1.0; 5] };
    let (full, share) = if snow {
        (SNOWED, 2.0 * wetness)
    } else {
        (WET, wetness)
    };
    let share = share.clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        let own = match stadium {
            Some(id) if i < 3 => 1.0 + OWN_PITCH * (2.0 * chance(id, 20 + i as u32) - 1.0),
            _ => 1.0,
        };
        (dry[i] + (full[i] - dry[i]) * share) * own
    })
}

/// Standing water at `minute`, 0 to 1: while it pours on a soaked pitch it fills in 20 minutes, and
/// after that it is gone in 25.
fn puddles(changes: &[Change], minute: u32, pours: bool, floor: f32) -> f32 {
    let mut water: f32 = 0.0;
    for m in 1..=minute {
        let filling = pours
            && change::due(changes, m).is_some_and(|c| c.1)
            && wetness(changes, m, false, pours, floor) >= 1.0;
        water = if filling {
            (water + 1.0 / 20.0).min(1.0)
        } else {
            (water - 1.0 / 25.0).max(0.0)
        };
    }
    water
}

/// The wetness of the pitch at `minute`, 0 to 1: rain fills it in about 10 minutes, 5 when it pours,
/// snow brings it to a half, and it dries in an hour down to `floor`, that of the pitch setting.
fn wetness(changes: &[Change], minute: u32, snow: bool, pours: bool, floor: f32) -> f32 {
    let falls = |m| change::due(changes, m).is_some_and(|c| c.1);
    let full: f32 = if snow { 0.5 } else { 1.0 };
    let rate = if pours { 1.0 / 5.0 } else { 1.0 / 10.0 };
    let mut wet = if falls(0) { full.max(floor) } else { floor };
    for m in 1..=minute {
        wet = if !falls(m) {
            (wet - 1.0 / 60.0).max(floor)
        } else if wet < full {
            (wet + rate).min(full)
        } else {
            (wet - 1.0 / 60.0).max(full.max(floor))
        };
    }
    wet
}

/// Every value now; `NaN` is "not set". The weather is that of a match: without teams it is not set.
fn values(
    config: &Config,
    info: &MatchInfo,
    sky: &Sky,
    seed: u32,
    minute: u32,
    seconds: f32,
    amount: Option<f32>,
) -> Values {
    let known = info.home.is_some();
    let weather = &sky.weather;
    let now = weather.at(minute);
    let or_unset = |value: f32| if known { value } else { f32::NAN };
    let listed = info
        .stadium
        .and_then(|id| config.altitude.get(&id).copied());
    // The real pressure is already that of the town.
    let thinner = if sky.climate {
        (1.0 - 2.255_77e-5 * listed.unwrap_or(0.0)).powf(5.255_88)
    } else {
        1.0
    };
    let auto_pressure = now.pressure * thinner;
    let temperature = config.temperature.or(or_unset(now.temperature));
    let pressure = config.pressure.or(or_unset(auto_pressure));
    // Dry air. It needs a pressure and a temperature also when they are not published.
    let or_auto = |value: f32, auto: f32| if value.is_nan() { auto } else { value };
    let auto_density = or_auto(pressure, auto_pressure) * 100.0
        / (287.05 * (or_auto(temperature, now.temperature) + 273.15));

    let [x, z, mean] = match config.wind {
        Set::Auto if known => {
            let peak = now.gusts.map_or(1.3 * now.wind, |g| g.max(now.wind));
            // North is +x, east +z. It blows away from where it comes from.
            let way = now
                .bearing
                .map_or(TAU * chance(seed, 4), |b| b.to_radians() + PI);
            blow(seed, now.wind, peak, way, seconds)
        }
        Set::Fixed(max) => wind(seed, max.max(0.0), seconds),
        _ => [f32::NAN; 3],
    };

    let snow = weather.weather.starts_with("snow");
    let falls = change::due(&weather.changes, minute).is_some_and(|c| c.1);
    // While a change fades, what the game still draws.
    let amount = amount.unwrap_or(f32::from(u8::from(falls)));
    let of = |it: bool| or_unset(if it { amount } else { 0.0 });
    let floor = if info.pitch == Some(2) { 0.5 } else { 0.0 };
    let pours = !snow && weather.strength >= strength::HEAVY;
    let wet = wetness(&weather.changes, minute, snow, pours, floor);
    // Also without the values being published.
    let density = or_auto(config.air_density.or(auto_density), auto_density);
    let given = config.params;
    let felt = pitch(
        or_auto(config.wetness.or(wet), wet),
        snow,
        or_auto(temperature, now.temperature),
        info.stadium,
    );
    let felt: [f32; 5] = std::array::from_fn(|i| {
        let set = [given.grip, given.skid, given.roll, given.bounce, given.bite][i];
        or_unset(set.unwrap_or(felt[i]))
    });
    let drag = 1.0 + if snow { 0.05 } else { 0.10 } * amount;
    let spin_decay = given.spin_decay.unwrap_or(drag * density / 1.225);
    let water = given
        .puddles
        .unwrap_or_else(|| puddles(&weather.changes, minute, pours, floor));
    [
        x,
        z,
        mean,
        temperature,
        config.humidity.or(or_unset(now.humidity)),
        pressure,
        config.air_density.or(or_unset(auto_density)),
        of(!snow),
        of(snow),
        config.wetness.or(or_unset(wet)),
        config.cloud.or(or_unset(now.cloud)),
        info.time
            .map_or(f32::NAN, |t| f32::from(u8::from(t == "night"))),
        listed.unwrap_or(f32::NAN),
        config.seed.or(seed as f32),
        info.grass.map_or(f32::NAN, |v| v as f32),
        info.pitch.map_or(f32::NAN, |v| v as f32),
        felt[0],
        felt[1],
        felt[2],
        felt[3],
        felt[4],
        or_unset(spin_decay),
        or_unset(water),
    ]
}

/// The message for scripts: what is set, rounded, and not the wind that changes by the second.
fn json(values: &Values) -> String {
    let fields: Vec<String> = env::NAMES
        .iter()
        .zip(values)
        .enumerate()
        .filter(|&(at, (_, value))| value.is_finite() && at != env::WIND_X && at != env::WIND_Z)
        .map(|(at, (name, &value))| {
            let steps: f64 = match at {
                env::AIR_DENSITY => 1000.0,
                env::WETNESS | env::CLOUD | env::GRIP.. => 100.0,
                _ => 10.0,
            };
            let value = (f64::from(value) * steps).round() / steps;
            format!("\"{name}\":{value}")
        })
        .collect();
    format!("{{{}}}", fields.join(","))
}

/// Whether a changed message cannot wait: rain or snow started or stopped, or the seed changed.
fn urgent(old: &Values, new: &Values) -> bool {
    // Rain and snow: whether they start or stop, not every step of a fade.
    let falls = |v: f32| (v.is_nan(), v > 0.0);
    old[env::SEED].to_bits() != new[env::SEED].to_bits()
        || [env::RAIN, env::SNOW]
            .iter()
            .any(|&at| falls(old[at]) != falls(new[at]))
}

/// The rules of a match as `(when, set)`, the one that wins last: the weather of the climate or the one
/// chosen for every match, then that of each tournament of the map. None of them leaves the weather to
/// the game.
fn base_rules(config: &Config, weights: &Weights, month: u32, seed: u32) -> Vec<(String, String)> {
    let time = KEYS[0].1[config.choices[0]];
    let season = season_of(config, month);
    let set = |weather: &str| {
        // The game has snow only in winter.
        let season = if weather.starts_with("snow") {
            "winter"
        } else {
            season
        };
        format!("\"weather\":\"{weather}\",\"season\":\"{season}\"")
    };
    let wanted = chosen(config, weights, month, seed, None);
    let sky = climate::make(month, seed, wanted)[0].weather;
    let time = match time {
        "game" => String::new(),
        time => format!(",\"time\":\"{time}\""),
    };
    let mut rules = vec![("{}".to_string(), format!("{{{}{time}}}", set(sky)))];
    if KEYS[2].1[config.choices[2]] == "map" {
        let map = conditions::rolls(weights, season, |n| chance(seed, n));
        rules.extend(map.map(|(id, weather)| {
            (
                format!("{{\"tournament\":{id}}}"),
                format!("{{{}}}", set(weather)),
            )
        }));
    }
    rules
}

/// A seed an `f32` holds exactly.
fn new_seed() -> u32 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let nanos = now.map_or(0, |t| t.as_nanos() as u64);
    (chance(nanos as u32 ^ (nanos >> 32) as u32, 0) * (1u32 << 24) as f32) as u32
}

struct Engine {
    config: Config,
    out: Publisher,
    info: MatchInfo,
    /// Of this match; drawn anew after each one.
    seed: u32,
    /// What the rules were made with.
    month: u32,
    start: Instant,
    /// The match minute of the last playing period.
    minute: u32,
    sent: String,
    sent_values: Values,
    sent_at: Instant,
    /// The match changed, so the next message cannot wait.
    fresh: bool,
    shown: String,
    weights: Weights,
    /// The `when` of each rule that is set.
    rules: Vec<String>,
    /// The marked row of `[match]` on the page.
    selected: usize,
    /// The game's code for the changes by the minute was found.
    hooked: bool,
    /// The changes the game thread holds.
    planned: Vec<Change>,
    places: Places,
    /// From the career: the teams of the next fixture, its date and its hour.
    fixture: Option<Fixture>,
    /// The match the real weather was last asked for: teams, date and the hours by day and by night.
    asked: Option<(u32, u32, real::Date, [usize; 2])>,
    answer: Option<mpsc::Receiver<Result<[Real; 2], String>>>,
    /// By day and by night.
    reals: Option<[Real; 2]>,
    real_rules: Vec<(String, String)>,
    rain: strength::Rain,
    /// The clock of a period runs.
    playing: bool,
    thunder: thunder::Thunder,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fixture {
    home: u32,
    away: u32,
    date: real::Date,
    hour: usize,
}

/// `{"home":..,"away":..,"year":..,"month":..,"day":..,"hour":..}` of the message `matchday:next`.
fn fixture(json: &str) -> Option<Fixture> {
    let json: serde_json::Value = serde_json::from_str(json).ok()?;
    let number = |name: &str| u32::try_from(json[name].as_u64()?).ok();
    let (year, month, day) = (number("year")?, number("month")?, number("day")?);
    Some(Fixture {
        home: number("home")?,
        away: number("away")?,
        date: real::parse_date(&format!("{year}-{month}-{day}"))?,
        hour: number("hour")? as usize,
    })
}

/// The rules for a match with its real weather, `(when, set)`, the one that wins last. `roll`, 0 to 1,
/// chooses day or night where the menu leaves it to chance.
fn real_rules(
    (home, away): (u32, u32),
    hours: [usize; 2],
    reals: &[Real; 2],
    season: &str,
    roll: f32,
) -> Vec<(String, String)> {
    let rule = |of: usize, when: &str, set: &str| {
        let weather = reals[of].weather;
        // The game has snow only in winter.
        let season = if weather.starts_with("snow") {
            "winter"
        } else {
            season
        };
        (
            format!("{{\"home\":{home},\"away\":{away}{when}}}"),
            format!("{{\"weather\":\"{weather}\",\"season\":\"{season}\"{set}}}"),
        )
    };
    if hours[0] == hours[1] {
        return vec![rule(0, "", "")];
    }
    let times = [",\"time\":\"day\"", ",\"time\":\"night\""];
    let random = usize::from(roll >= 0.5);
    vec![
        rule(random, "", times[random]),
        // The time again: Sea decides each setting on its own, and the first rule matches here too.
        rule(0, times[0], times[0]),
        rule(1, times[1], times[1]),
    ]
}

/// The rows of `[match]` on the page.
fn rows(choices: conditions::Choices, selected: usize) -> Vec<String> {
    let mut out = vec!["WEATHER ENGINE".to_string()];
    for (i, ((key, names), choice)) in KEYS.iter().zip(choices).enumerate() {
        out.push(menu::line(i == selected, key, names[choice]));
    }
    out.push("{key:Up} / {key:Down} row   {key:Left} / {key:Right} change   0 save".into());
    out
}

impl Engine {
    fn sky(&self) -> Sky {
        let mut sky = sky(
            &self.config,
            &self.weights,
            &self.info,
            self.reals.as_ref(),
            self.month,
            self.seed,
        );
        // Without the hook the game rolls its own later rain, and only Kick Off is known.
        if !self.hooked {
            sky.weather.changes.truncate(1);
        }
        sky
    }

    fn now(&self, sky: &Sky, seconds: f32) -> Values {
        values(
            &self.config,
            &self.info,
            sky,
            self.seed,
            self.minute,
            seconds,
            change::amount(),
        )
    }

    /// Gives the game thread what it has to hold.
    fn plan(&mut self, host: &Host, sky: &Sky) {
        let changes = if sky.held && self.info.home.is_some() {
            &sky.weather.changes[..]
        } else {
            &[]
        };
        if changes == self.planned {
            return;
        }
        self.planned = changes.to_vec();
        change::plan(self.planned.clone());
        if !self.planned.is_empty() {
            let weather = &sky.weather;
            let kind = if sky.climate { "climate" } else { "real" };
            host.log(&format!(
                "{kind} weather: {}, {:.0} degrees C, changes {:?}",
                weather.weather, weather.hours[0].temperature, weather.changes
            ));
        }
    }

    fn publish(&mut self, host: &Host) {
        let sky = self.sky();
        self.plan(host, &sky);
        let now = self.now(&sky, self.start.elapsed().as_secs_f32());
        self.out.set(&now);
        self.send(host, &sky);
        let mut lines = rows(self.config.choices, self.selected);
        if self.config.overlay {
            let values = env::NAMES
                .iter()
                .zip(now)
                .filter(|(_, value)| value.is_finite());
            lines.extend(values.map(|(name, value)| format!("{name}: {value:.1}")));
        }
        let text = menu::page(&lines);
        if text != self.shown {
            if let Err(e) = host.overlay(Some(&text)) {
                host.log(&e.0);
            }
            self.shown = text;
        }
    }

    /// The message for scripts, when it changed.
    fn send(&mut self, host: &Host, sky: &Sky) {
        // At time 0, so that the gusts alone send nothing again.
        let now = self.now(sky, 0.0);
        let message = json(&now);
        if message == self.sent {
            return;
        }
        let at_once = self.fresh || urgent(&self.sent_values, &now);
        if !at_once && self.sent_at.elapsed() < CALM {
            return;
        }
        // The log has few lines.
        if at_once {
            host.log(&message);
        }
        if let Err(e) = host.emit(env::TOPIC, &message, true) {
            host.log(&e.0);
        }
        (self.sent, self.sent_values, self.sent_at, self.fresh) =
            (message, now, Instant::now(), false);
    }

    /// The date of the match: of `config.toml`, else of the career, else today.
    fn date(&self) -> real::Date {
        let teams = self.info.home.zip(self.info.away);
        let career = self
            .fixture
            .filter(|f| teams.is_none_or(|t| t == (f.home, f.away)));
        self.config
            .date
            .or(career.map(|f| f.date))
            .unwrap_or_else(real::today)
    }

    /// The month of the weather: south of the equator half a year later.
    fn month_now(&self) -> u32 {
        let (_, month, _) = self.date();
        let place = self.info.home.and_then(|home| self.places.get(&home));
        if place.is_some_and(|p| p.0 < 0.0) {
            (month + 5) % 12 + 1
        } else {
            month
        }
    }

    /// Puts the rules of this match in place of the old ones.
    fn set_rules(&mut self, host: &Host) {
        for when in self.rules.drain(..) {
            if let Err(e) = host.game_rule(&format!("{{\"when\":{when}}}")) {
                host.log(&e.0);
            }
        }
        self.month = self.month_now();
        let base = base_rules(&self.config, &self.weights, self.month, self.seed);
        for (when, set) in base.into_iter().chain(self.real_rules.clone()) {
            match host.game_rule(&format!("{{\"when\":{when},\"set\":{set}}}")) {
                Ok(()) => self.rules.push(when),
                Err(e) => {
                    host.log(&format!("rule for {when} and later ones: {}", e.0));
                    break;
                }
            }
        }
    }

    /// The strength that is wanted, a place in [`strength::NAMES`], or in [`snow::NAMES`] for snow.
    fn strength(&self, sky: &Sky) -> usize {
        let weather = KEYS[2].1[self.config.choices[2]];
        let snow = sky.weather.weather.starts_with("snow");
        match self.config.choices[if snow { 4 } else { 3 }] {
            0 if sky.held && matches!(weather, "auto" | "map") => sky.weather.strength,
            choice => choice,
        }
    }

    /// The rain, the lightning and the thunder, by the timer.
    fn storm(&mut self, host: &Host) {
        let sky = self.sky();
        let strength = self.strength(&sky);
        let params = self.config.params;
        let snow = sky.weather.weather.starts_with("snow");
        self.rain.update(host, look(&self.config, strength, snow));
        let flakes = if snow {
            snow::of(&self.config.snow, self.config.snow_texture, strength).0
        } else {
            [None; 4]
        };
        snow::set(flakes);
        // No lightning before the storm is more there than not.
        let on = !snow
            && strength == strength::STORM
            && self.playing
            && change::raining()
            && change::amount().is_none_or(|amount| amount > 0.5);
        let seed = new_seed();
        let what = (!self.config.no_thunder, !self.config.no_lightning);
        let between = (
            params.thunder_min.unwrap_or(25.0),
            params.thunder_max.unwrap_or(90.0),
        );
        let volume = params.thunder_volume.unwrap_or(1.0);
        self.thunder
            .tick(host, on, what, between, volume, |n| chance(seed, n));
    }

    /// Forgets the real weather and its answer on the way.
    fn forget(&mut self) {
        self.asked = None;
        self.answer = None;
        self.reals = None;
        self.real_rules.clear();
    }

    /// Asks for the real weather of the teams at hand, once.
    fn ask(&mut self, host: &Host) {
        let (Some(home), Some(away)) = (self.info.home, self.info.away) else {
            return;
        };
        if KEYS[2].1[self.config.choices[2]] != "auto" {
            return;
        }
        let career = self.fixture.filter(|f| (f.home, f.away) == (home, away));
        let date = real::archived(self.date(), real::today());
        // The game knows only day and night, and its own choice only at Kick Off.
        let hours = match (career, KEYS[0].1[self.config.choices[0]]) {
            (Some(f), _) => [f.hour.min(23); 2],
            (_, "day") => [DAY; 2],
            (_, "night") => [NIGHT; 2],
            _ => [DAY, NIGHT],
        };
        if self.asked == Some((home, away, date, hours)) {
            return;
        }
        self.forget();
        self.asked = Some((home, away, date, hours));
        // Without the rules of the match before.
        self.set_rules(host);
        let Some(place) = self.places.get(&home).copied() else {
            host.log(&format!("no place for team {home} in map_places.csv"));
            return;
        };
        let (y, m, d) = date;
        host.log(&format!(
            "weather of {y:04}-{m:02}-{d:02}, hours {hours:?}, at {}, {}",
            place.0, place.1
        ));
        let folder = host.folder().to_path_buf();
        let (send, answer) = mpsc::channel();
        let seed = new_seed();
        std::thread::spawn(move || {
            // Nobody listens when another match was chosen meanwhile.
            let _ = send.send(real::fetch(&folder, place, date, hours, |n| {
                chance(seed, n)
            }));
        });
        self.answer = Some(answer);
    }

    /// Sets the rules once the real weather is here.
    fn take_answer(&mut self, host: &Host) {
        let Some(answer) = self.answer.as_ref().and_then(|a| a.try_recv().ok()) else {
            return;
        };
        self.answer = None;
        let Some((home, away, _, hours)) = self.asked else {
            return;
        };
        let reals = match answer {
            Ok(reals) => reals,
            Err(e) => return host.log(&format!("no real weather: {e}")),
        };
        let season = season_of(&self.config, self.month);
        let roll = chance(self.seed, 40);
        self.real_rules = real_rules((home, away), hours, &reals, season, roll);
        self.reals = Some(reals);
        self.set_rules(host);
    }

    /// New rules when the month they were made with is not that of the match.
    fn follow(&mut self, host: &Host) {
        if self.month != self.month_now() {
            self.set_rules(host);
        }
        self.ask(host);
    }

    /// A key on the page. Changes work at once, 0 saves them.
    fn key(&mut self, host: &Host, key: &str) {
        let Some(press) = menu::press(key) else {
            return;
        };
        let mut choices = self.config.choices;
        let count = KEYS[self.selected].1.len() as i32;
        let value = &mut choices[self.selected];
        match press {
            Press::Up | Press::Down => {
                self.selected = menu::select(self.selected, press == Press::Up, KEYS.len());
            }
            Press::Step { dir, .. } => *value = (*value as i32 + dir).rem_euclid(count) as usize,
            Press::Set(false) => *value = 0,
            Press::Set(true) => {}
            Press::Save => {
                if let Err(e) = menu::save(host.folder(), &config::text(&self.config)) {
                    host.log(&format!("config.toml not saved: {e}"));
                }
            }
        }
        let old = std::mem::replace(&mut self.config.choices, choices);
        // The strength of the rain alone rolls no new weather.
        if old[..3] != choices[..3] {
            self.seed = new_seed();
            self.forget();
            self.set_rules(host);
            self.ask(host);
        }
        self.publish(host);
    }

    fn new_match(&mut self, host: &Host, info: MatchInfo) {
        let key = |m: &MatchInfo| (m.home, m.away, m.stadium, m.tournament, m.stage);
        self.fresh |= key(&info) != key(&self.info);
        // The record was reset: the match is over, or its teams were given up.
        let over = info.home.is_none() && self.info.home.is_some();
        self.info = info;
        if over {
            self.seed = new_seed();
            self.minute = 0;
            self.forget();
            self.set_rules(host);
        }
        self.follow(host);
        if let Some(stadium) = self.info.stadium {
            self.rain.stadium(host, stadium);
        }
        self.publish(host);
    }
}

impl Plugin for Engine {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        match event {
            Event::MatchInfo(info) => self.new_match(host, info),
            Event::Key(key) if host.page_open() => self.key(host, key),
            Event::Timer => {
                self.take_answer(host);
                change::log(host);
                self.storm(host);
                self.publish(host);
            }
            Event::Score(score) => {
                let minute = change::clock(score.period, score.minute);
                self.playing = minute.is_some();
                self.minute = minute.unwrap_or(self.minute);
                change::set_minute(minute);
            }
            Event::Message { from, name, value } if (from, name) == ("matchday", "next") => {
                self.fixture = fixture(value);
                self.follow(host);
            }
            _ => {}
        }
    }
}

export_plugin!(|host: &Host| {
    let config = config::parse(host.config(), &mut |line| host.log(line));
    let out = host
        .publish(env::TOPIC)
        .map_err(|e| {
            host.log(&format!(
                "{}: a weather engine needs Sea 0.25.0, and only one can run",
                e.0
            ));
        })
        .ok()?;
    host.timer(Some(Duration::from_millis(100)))
        .map_err(|e| host.log(&e.0))
        .ok()?;
    let read = |name: &str| {
        std::fs::read(host.folder().join(name))
            .map(|text| String::from_utf8_lossy(&text).into_owned())
            .map_err(|e| host.log(&format!("{name}: {e}")))
            .ok()
    };
    // Without "map" chosen, a file that is not there is no fault.
    let map = host.folder().join("map_competitions.csv");
    let weights = (map.exists() || KEYS[2].1[config.choices[2]] == "map")
        .then(|| read("map_competitions.csv"))
        .flatten()
        .map(|t| conditions::parse_map(&t));
    change::install(host);
    let hooked = change::plan(Vec::new());
    if hooked {
        rain::quiet(host);
    } else {
        host.log("the game rolls its own later rain, 30 in 100");
    }
    lightning::install(host);
    fade::install(host, config.params.fade.unwrap_or(20.0));
    snow::install(host);
    if let Some(add) = config.params.flash {
        lightning::set_light(add);
    }
    let mut plugin = Engine {
        out,
        info: MatchInfo::default(),
        seed: new_seed(),
        month: 1,
        start: Instant::now(),
        minute: 0,
        sent: String::new(),
        sent_values: [f32::NAN; env::NAMES.len()],
        sent_at: Instant::now(),
        fresh: true,
        shown: String::new(),
        weights: weights.unwrap_or_default(),
        rules: Vec::new(),
        selected: 0,
        hooked,
        planned: Vec::new(),
        places: read("map_places.csv").map_or_else(Places::new, |t| real::parse_places(&t)),
        fixture: None,
        asked: None,
        answer: None,
        reals: None,
        real_rules: Vec::new(),
        rain: Default::default(),
        playing: false,
        thunder: Default::default(),
        config,
    };
    if let Err(e) = host.listen("matchday:next", true) {
        host.log(&e.0);
    }
    for key in menu::KEYS {
        if let Err(e) = host.bind(key, true) {
            host.log(&e.0);
        }
    }
    plugin.set_rules(host);
    plugin.publish(host);
    Some(plugin)
});

#[cfg(test)]
mod tests;
