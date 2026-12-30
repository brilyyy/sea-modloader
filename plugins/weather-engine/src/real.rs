//! The real weather of a place on a date, from <https://open-meteo.com> (CC BY 4.0).
//! Only the place and the date are sent.

use crate::{change::Change, snow::from_cm, strength};
use serde_json::Value;
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The forecasts of the past know thunderstorms; they start in 2022. Before that, the archive.
const FORECASTS: (&str, &str) = ("historical-forecast-api.open-meteo.com", "/v1/forecast");
const ARCHIVE: (&str, &str) = ("archive-api.open-meteo.com", "/v1/archive");
/// The archive is this many days behind, at most.
const LAG: i64 = 6;
const TIMEOUT: Duration = Duration::from_secs(5);
/// Two days of values are a few kB.
const LARGEST: u64 = 256 * 1024;
/// Rain in an hour, mm.
const RAIN: f64 = 0.1;
/// Cloud cover from which it is overcast, percent.
const OVERCAST: f64 = 60.0;

/// Year, month, day.
pub type Date = (i64, u32, u32);

/// Where each team plays: latitude and longitude.
pub type Places = HashMap<u32, (f32, f32)>;

/// `team;latitude;longitude;name`. The first row of a team wins.
pub fn parse_places(text: &str) -> Places {
    let mut places = Places::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.split('#').next().unwrap_or_default();
        let mut columns = line.split(';').map(str::trim);
        let id = columns.next().and_then(|c| c.parse::<u32>().ok());
        let mut number = || columns.next().and_then(|c| c.parse::<f32>().ok());
        let (Some(id), Some(lat), Some(lon)) = (id, number(), number()) else {
            continue;
        };
        if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
            places.entry(id).or_insert((lat, lon));
        }
    }
    places
}

/// Days since 1970-01-01.
fn days((y, m, d): Date) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * i64::from((m + 9) % 12) + 2) / 5 + i64::from(d) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil(days: i64) -> Date {
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn today() -> Date {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    civil(now.map_or(0, |t| (t.as_secs() / 86_400) as i64))
}

/// `YYYY-MM-DD`.
pub fn parse_date(text: &str) -> Option<Date> {
    let mut parts = text.split('-').map(|p| p.parse::<u32>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    let date = (i64::from(y), m, d);
    let real = (1940..=9999).contains(&y) && (1..=12).contains(&m) && civil(days(date)) == date;
    (parts.next().is_none() && real).then_some(date)
}

/// The date itself, or the same day of the latest year the archive has.
pub fn archived((y, m, d): Date, today: Date) -> Date {
    let limit = days(today) - LAG;
    let mut year = y;
    loop {
        // 29 February of a year without one.
        let date = (year, m, d);
        let date = if civil(days(date)) == date {
            date
        } else {
            (year, m, d - 1)
        };
        if days(date) <= limit {
            return date;
        }
        year -= 1;
    }
}

/// The values of one hour.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hour {
    pub temperature: f32,
    pub humidity: f32,
    pub pressure: f32,
    /// m/s.
    pub wind: f32,
    /// 0 to 1.
    pub cloud: f32,
    /// Degrees clockwise from north, where the wind comes from.
    pub bearing: Option<f32>,
    /// m/s.
    pub gusts: Option<f32>,
}

/// The weather of a match, real or of the [`crate::climate`].
#[derive(Clone, Debug, PartialEq)]
pub struct Real {
    /// A value of the `weather` rule.
    pub weather: &'static str,
    /// At Kick Off, and one and two hours later.
    pub hours: [Hour; 3],
    /// A place in [`strength::NAMES`], or for snow in [`crate::snow::NAMES`].
    pub strength: usize,
    /// Whether it falls, from minute 0 on.
    pub changes: Vec<Change>,
}

impl Real {
    /// The values at a minute of the match; half time takes 15.
    pub fn at(&self, minute: u32) -> Hour {
        let time = (minute + if minute >= 45 { 15 } else { 0 }) as f32 / 60.0;
        let from = (time as usize).min(1);
        let part = (time - from as f32).min(1.0);
        let (a, b) = (self.hours[from], self.hours[from + 1]);
        let mix = |a: f32, b: f32| a + (b - a) * part;
        let either = |a: Option<f32>, b: Option<f32>| a.or(b).zip(b.or(a));
        Hour {
            temperature: mix(a.temperature, b.temperature),
            humidity: mix(a.humidity, b.humidity),
            pressure: mix(a.pressure, b.pressure),
            wind: mix(a.wind, b.wind),
            cloud: mix(a.cloud, b.cloud),
            // The shortest way round.
            bearing: either(a.bearing, b.bearing).map(|(a, b)| {
                (a + ((b - a + 540.0).rem_euclid(360.0) - 180.0) * part).rem_euclid(360.0)
            }),
            gusts: either(a.gusts, b.gusts).map(|(a, b)| mix(a, b)),
        }
    }
}

/// The quarters of an hour that are read: from one hour before Kick Off, to the end of extra time.
const QUARTERS: usize = 4 + 12;
/// The first quarter of the match, and the end of its normal time.
const MATCH: std::ops::Range<usize> = 4..11;

/// Whether it falls at Kick Off, and the minutes of the match when that changes. `exact`: the quarters
/// of that hour differ, so the data knows the quarter; else only the hour is known, and `chance` picks
/// the moment inside it.
fn changes(
    wet: [bool; QUARTERS],
    exact: [bool; QUARTERS],
    chance: impl Fn(u32) -> f32,
) -> (bool, Vec<Change>) {
    let (mut falls, mut out) = (wet[0], Vec::new());
    for i in 1..QUARTERS {
        if wet[i] == wet[i - 1] {
            continue;
        }
        // It starts early in a wet stretch and stops late in one.
        let (of, sign) = if wet[i] { (i, 1.0) } else { (i - 1, -1.0) };
        let most = if exact[of] { 7.0 } else { 30.0 };
        // Minutes since Kick Off, then of the match: half time takes 15.
        let at = 15.0 * (i as f32 - 4.0) + sign * most * chance(i as u32);
        match at {
            at if at <= 0.0 => falls = wet[i],
            at if at < 45.0 => out.push((at as u32, wet[i])),
            at => out.push(((at as u32 - 15).max(45), wet[i])),
        }
    }
    (falls, out)
}

/// The answer, for a Kick Off at `hour` local time.
pub fn read(json: &str, hour: usize, chance: impl Fn(u32) -> f32) -> Option<Real> {
    let json: Value = serde_json::from_str(json).ok()?;
    let at = |name: &str, hour: usize| json["hourly"][name].get(hour)?.as_f64();
    // An amount counts for the time before its hour. The archive has whole hours only.
    let quarter = |name: &str, i: usize| {
        let end = (4 * hour + i).checked_sub(3).filter(|&end| end > 0)?;
        let own = json["minutely_15"][name].get(end).and_then(Value::as_f64);
        own.or_else(|| Some(at(name, end.div_ceil(4))? / 4.0))
    };
    let mm: [f64; QUARTERS] = std::array::from_fn(|i| quarter("precipitation", i).unwrap_or(0.0));
    let cm: [f64; QUARTERS] = std::array::from_fn(|i| quarter("snowfall", i).unwrap_or(0.0));
    let snow: [bool; QUARTERS] = cm.map(|cm| cm > 0.0);
    let wet = std::array::from_fn(|i| snow[i] || mm[i] >= RAIN / 4.0);
    let exact = std::array::from_fn(|i| {
        let hour = &mm[i / 4 * 4..][..4];
        hour.iter().any(|v| v != &hour[0])
    });
    let (falls, later) = changes(wet, exact, chance);
    let changes = std::iter::once((0, falls)).chain(later).collect();
    let first = MATCH.into_iter().find(|&i| wet[i]);
    let cloud = at("cloud_cover", hour)?;
    let weather = match first {
        Some(i) if falls => ["rain", "snow"][usize::from(snow[i])],
        Some(i) => ["rain_later", "snow_later"][usize::from(snow[i])],
        None if cloud >= OVERCAST => "cloudy",
        None => "fine",
    };
    let strength = if weather.starts_with("rain") {
        let code = |h| at("weather_code", h).unwrap_or(0.0);
        let thunder = (hour + 1..=hour + 2).any(|h| (95.0..=99.0).contains(&code(h)));
        strength::from_mm(4.0 * mm[MATCH].iter().copied().fold(0.0, f64::max), thunder)
    } else if weather.starts_with("snow") {
        from_cm(4.0 * cm[MATCH].iter().copied().fold(0.0, f64::max))
    } else {
        0
    };
    let values = |hour: usize| {
        Some(Hour {
            temperature: at("temperature_2m", hour)? as f32,
            humidity: at("relative_humidity_2m", hour)? as f32,
            pressure: at("surface_pressure", hour)? as f32,
            wind: at("wind_speed_10m", hour)? as f32,
            cloud: (at("cloud_cover", hour)? / 100.0) as f32,
            bearing: at("wind_direction_10m", hour).map(|v| v as f32),
            gusts: at("wind_gusts_10m", hour).map(|v| v as f32),
        })
    };
    let mut hours = [values(hour)?; 3];
    for i in 1..3 {
        // A missing hour repeats the one before.
        hours[i] = values(hour + i).unwrap_or(hours[i - 1]);
    }
    Some(Real {
        weather,
        hours,
        strength,
        changes,
    })
}

fn download((lat, lon): (f32, f32), (y, m, d): Date) -> Result<String, String> {
    let (host, service) = if y >= 2022 { FORECASTS } else { ARCHIVE };
    let date = format!("{y:04}-{m:02}-{d:02}");
    // Late matches end on the next day.
    let (y, m, d) = civil(days((y, m, d)) + 1);
    let end = format!("{y:04}-{m:02}-{d:02}");
    let request = format!(
        "GET {service}?latitude={lat}&longitude={lon}&start_date={date}&end_date={end}\
         &hourly=precipitation,snowfall,cloud_cover,temperature_2m,relative_humidity_2m,\
         surface_pressure,wind_speed_10m,weather_code,wind_direction_10m,wind_gusts_10m\
         &minutely_15=precipitation,snowfall&wind_speed_unit=ms&timezone=auto HTTP/1.0\r\n\
         Host: {host}\r\nConnection: close\r\n\r\n"
    );
    let failed = |e: std::io::Error| e.to_string();
    let address = (host, 80).to_socket_addrs().map_err(failed)?.next();
    let address = address.ok_or("no address")?;
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT).map_err(failed)?;
    stream.set_read_timeout(Some(TIMEOUT)).map_err(failed)?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(failed)?;
    stream.write_all(request.as_bytes()).map_err(failed)?;
    let mut answer = String::new();
    let mut stream = stream.take(LARGEST);
    stream.read_to_string(&mut answer).map_err(failed)?;
    let (head, body) = answer.split_once("\r\n\r\n").ok_or("no answer")?;
    let status = head.lines().next().unwrap_or_default();
    if status.split(' ').nth(1) != Some("200") {
        return Err(status.to_string());
    }
    Ok(body.to_string())
}

/// The weather for each Kick Off of `hours`, from `cache` in the mod folder, or downloaded and kept
/// there. Blocks for seconds.
pub fn fetch(
    folder: &Path,
    place: (f32, f32),
    date: Date,
    hours: [usize; 2],
    chance: impl Fn(u32) -> f32,
) -> Result<[Real; 2], String> {
    let read = |text: &str| {
        let [day, night] = hours.map(|hour| read(text, hour, &chance));
        Some([day?, night?])
    };
    let (y, m, d) = date;
    let cache = folder.join("cache");
    // `_3`: the answers kept before lack the newer fields.
    let name = format!("{}_{}_{y:04}-{m:02}-{d:02}_3.json", place.0, place.1);
    let file = cache.join(name);
    if let Some(real) = std::fs::read_to_string(&file).ok().and_then(|t| read(&t)) {
        return Ok(real);
    }
    // Once more: a single answer is sometimes late.
    let text = download(place, date).or_else(|_| download(place, date))?;
    let real = read(&text).ok_or("the answer has no weather for that hour")?;
    // Only for the next time.
    let _ = std::fs::create_dir_all(&cache).and_then(|()| std::fs::write(&file, text));
    Ok(real)
}
