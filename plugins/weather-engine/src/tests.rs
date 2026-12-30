use super::*;
use real::Hour;

fn parse(text: &str) -> Config {
    config::parse(text, &mut |line| panic!("{line}"))
}

fn of(values: &Values, at: usize) -> f32 {
    values[at]
}

fn match_of(weather: &'static str, time: &'static str) -> MatchInfo {
    MatchInfo {
        home: Some(1),
        away: Some(2),
        weather: Some(weather),
        time: Some(time),
        stadium: Some(7),
        ..MatchInfo::default()
    }
}

/// The values of a match of `month` without a real weather.
fn now(
    config: &Config,
    info: &MatchInfo,
    month: u32,
    seed: u32,
    minute: u32,
    seconds: f32,
) -> Values {
    let sky = sky(config, &Weights::new(), info, None, month, seed);
    values(config, info, &sky, seed, minute, seconds, None)
}

#[test]
fn shipped_config_sets_everything() {
    let config = parse(include_str!("../config.toml"));
    assert_eq!(config.wind, Set::Auto);
    assert_eq!(config.seed, Set::Auto);
    assert!(!config.overlay && config.altitude.is_empty());
    assert_eq!(
        (config.choices, config.params),
        ([0; 5], Default::default())
    );
    let v = now(&config, &match_of("rain", "night"), 7, 5, 0, 1.0);
    assert_eq!(
        (of(&v, env::RAIN), of(&v, env::NIGHT), of(&v, env::WETNESS)),
        (1.0, 1.0, 1.0)
    );
    assert!((1.1..1.3).contains(&of(&v, env::AIR_DENSITY)));
    assert!(of(&v, env::ALTITUDE).is_nan() && of(&v, env::GRASS_LENGTH).is_nan());
}

#[test]
fn what_is_not_set_is_not_published() {
    let v = now(&Config::default(), &match_of("snow", "day"), 1, 5, 0, 1.0);
    let message = json(&v);
    assert!(
        message.starts_with(r#"{"rain":0,"snow":1,"night":0,"grip":"#),
        "{message}"
    );
    // Before any match, not even those.
    let v = now(&Config::default(), &MatchInfo::default(), 1, 5, 0, 1.0);
    assert!(v.iter().all(|v| v.is_nan()));
}

#[test]
fn wind_stays_under_its_maximum() {
    let calm = parse("wind = 0");
    let strong = parse("wind = 40");
    let info = match_of("fine", "day");
    for seed in 0..50 {
        for step in 0..600 {
            let v = now(&strong, &info, 6, seed, 0, step as f32 / 10.0);
            assert!(of(&v, env::WIND_X).hypot(of(&v, env::WIND_Z)) <= 40.001);
            assert!((8.0..=32.0).contains(&of(&v, env::WIND)));
        }
        let v = now(&calm, &info, 6, seed, 0, 3.0);
        assert_eq!(of(&v, env::WIND_X).hypot(of(&v, env::WIND_Z)), 0.0);
    }
}

#[test]
fn weather_and_altitude() {
    let config = parse(
        "temperature = \"auto\"\npressure = \"auto\"\nair_density = \"auto\"\n[altitude]\n7 = 2240",
    );
    let low = parse("temperature = 20\nair_density = \"auto\"");
    let info = match_of("fine", "day");
    let high = now(&config, &info, 6, 5, 0, 0.0);
    let sea = now(&low, &info, 6, 5, 0, 0.0);
    assert_eq!(of(&high, env::ALTITUDE), 2240.0);
    assert!((755.0..795.0).contains(&of(&high, env::PRESSURE)));
    assert!(of(&high, env::AIR_DENSITY) < 1.0);
    // Pressure is not published and still counts.
    assert!(of(&sea, env::PRESSURE).is_nan());
    assert!((of(&sea, env::AIR_DENSITY) - 1.204).abs() < 0.02);
    let cold = now(&config, &match_of("snow", "night"), 1, 5, 0, 0.0);
    assert!(of(&cold, env::TEMPERATURE) <= 1.0);
}

#[test]
fn bad_config_is_logged_and_left_unset() {
    let mut lines = Vec::new();
    let config = config::parse(
        "wind = \"storm\"\nfog = 1\nhumidity = nan\n[altitude]\nx = 1",
        &mut |line| lines.push(line.to_string()),
    );
    assert_eq!(config, Config::default());
    assert_eq!(lines.len(), 4);
}

#[test]
fn files_of_environment_load_without_a_line() {
    let old = parse(
        "wind = \"auto\"\n[match]\ntime = \"game\"\nseason = \"game\"\nweather = \"real\"\nrain = \"game\"",
    );
    assert_eq!(old.choices, [0; 5]);
    assert_eq!(parse("[match]\nweather = \"game\"").choices, [0; 5]);
    assert_eq!(parse("[match]\nweather = \"map\"").choices, [0, 0, 1, 0, 0]);
}

#[test]
fn numbers_above_the_presets() {
    let config = parse(
        "wind = 100\n[params]\nrain_drops = 16383\nrain_alpha = 9.5\nflash = 40\nthunder_min = 2\nthunder_max = 3\nthunder_volume = \"auto\"",
    );
    let params = config.params;
    assert_eq!(
        (params.rain_drops, params.rain_alpha),
        (Some(16383), Some(9.5))
    );
    assert_eq!((params.flash, params.thunder_volume), (Some(40.0), None));
    assert_eq!(parse(&config::text(&config)), config);
    let mut lines = Vec::new();
    let bad = config::parse(
        "[params]\nrain_drops = -1\nrain_alpha = inf\nflash = nan\nfog = 1\nthunder_volume = 3\nthunder_min = 0\nthunder_max = 1e39",
        &mut |line| lines.push(line.to_string()),
    );
    assert_eq!(lines.len(), 7, "{lines:?}");
    assert_eq!(bad.params.thunder_volume, Some(1.0));
    assert_eq!(bad.params.thunder_min, Some(1.0));
    assert_eq!((bad.params.rain_drops, bad.params.flash), (None, None));
    assert_eq!(thunder::wait((2.0, 4.0), 0.5), Duration::from_secs(3));
    assert_eq!(thunder::wait((0.0, 0.0), 0.5), Duration::from_secs(1));
    assert_eq!(thunder::wait((9.0, 2.0), 0.5), Duration::from_secs(9));
}

#[test]
fn match_table_round_trip() {
    let config = parse(
        "wind = 3\nseed = \"auto\"\noverlay = true\n[match]\ntime = \"night\"\nweather = \"map\"\n[altitude]\n7 = 2240",
    );
    assert_eq!(config.choices, [2, 0, 1, 0, 0]);
    assert_eq!(parse(&config::text(&config)), config);
    let plain = Config::default();
    assert_eq!(parse(&config::text(&plain)), plain);
    let mut lines = 0;
    let bad = config::parse("[match]\ntime = \"dusk\"\nfog = 1", &mut |_| lines += 1);
    assert_eq!((bad.choices, lines), ([0; 5], 2));
}

const CSV: &str = "\u{feff}# weather\n17; 0; 0; 1; 0; 0; 0; 1 # league\n17;1;0;0;1;0;0;0\n2;0;0;0;0;1;0;0\n65535;1;1;1;1;1;1;1\n3;\n";

fn rules(choices: [usize; 3], month: u32) -> Vec<String> {
    let [a, b, c] = choices;
    let config = Config {
        choices: [a, b, c, 0, 0],
        ..Config::default()
    };
    base_rules(&config, &conditions::parse_map(CSV), month, 5)
        .into_iter()
        .map(|(when, set)| format!("{when} {set}"))
        .collect()
}

#[test]
fn weather_of_the_map() {
    // All weights 0: no rule for that season. The first rule is for every other match.
    let summer = rules([0, 0, 1], 7);
    assert_eq!(summer.len(), 2);
    assert!(summer[0].starts_with(r#"{} {"weather":""#));
    assert_eq!(
        summer[1],
        r#"{"tournament":17} {"weather":"rain","season":"summer"}"#
    );
    // A season by hand takes its column for every match.
    let winter = rules([2, 2, 1], 7);
    assert!(winter[0].ends_with(r#""season":"winter","time":"night"}"#));
    assert_eq!(
        winter[1..],
        [
            r#"{"tournament":2} {"weather":"cloudy","season":"winter"}"#,
            r#"{"tournament":17} {"weather":"snow","season":"winter"}"#,
        ]
    );
    // Weather by hand replaces the map; snow takes winter with it.
    assert_eq!(
        rules([0, 1, 5], 7),
        [r#"{} {"weather":"snow","season":"winter"}"#]
    );
    assert_eq!(
        rules([1, 0, 2], 1),
        [r#"{} {"weather":"fine","season":"winter","time":"day"}"#]
    );
}

#[test]
fn a_team_without_a_town_has_the_climate() {
    for seed in 0..200 {
        let base = base_rules(&Config::default(), &Weights::new(), 7, seed);
        let weather = climate::make(7, seed, None)[0].weather;
        let set = format!(r#"{{"weather":"{weather}","season":"summer"}}"#);
        assert_eq!(base, [("{}".to_string(), set)]);
    }
}

#[test]
fn places_of_teams() {
    let text = "\u{feff}# c\n100; 53.46; -2.29; A # x\n100;0;0;B\n5;91;0;bad\nx;1;1\n";
    let places = real::parse_places(text);
    assert_eq!(places.get(&100), Some(&(53.46, -2.29)));
    assert_eq!(places.len(), 1);
}

#[test]
fn dates_of_the_archive() {
    let today = (2026, 12, 30);
    assert_eq!(real::archived((2025, 3, 1), today), (2025, 3, 1));
    assert_eq!(real::archived((2027, 3, 1), today), (2026, 3, 1));
    assert_eq!(real::archived((2026, 12, 28), today), (2025, 12, 28));
    assert_eq!(real::archived((2028, 2, 29), today), (2026, 2, 28));
    assert_eq!(real::parse_date("2026-02-28"), Some((2026, 2, 28)));
    for bad in ["2026-02-29", "2026-13-01", "26-1-1", "2026-1", "x"] {
        assert_eq!(real::parse_date(bad), None, "{bad}");
    }
}

/// An answer with the rain and snow of the hours that end at 0:00, 1:00 and so on; `extra` are more fields.
fn day(rain: &[f32], snow: &[f32], cloud: f32, extra: &str) -> String {
    format!(
        r#"{{"hourly":{{"precipitation":{rain:?},"snowfall":{snow:?},"cloud_cover":[{cloud}],"temperature_2m":[31],"relative_humidity_2m":[40],"surface_pressure":[1010],"wind_speed_10m":[4]{extra}}}}}"#
    )
}

/// The match at 0:00, with every chance at one half.
fn real(json: &str) -> Real {
    real::read(json, 0, |_| 0.5).unwrap()
}

#[test]
fn weather_of_the_archive() {
    let weather =
        |rain: [f32; 4], snow: [f32; 4], cloud| real(&day(&rain, &snow, cloud, "")).weather;
    let dry = [0.0; 4];
    assert_eq!(weather(dry, dry, 10.0), "fine");
    assert_eq!(weather(dry, dry, 90.0), "cloudy");
    assert_eq!(weather([0.0, 0.0, 2.0, 0.0], dry, 10.0), "rain_later");
    let snow = [0.0, 0.0, 1.4, 0.0];
    assert_eq!(weather([0.0, 0.0, 2.0, 0.0], snow, 90.0), "snow_later");
    // Only after the match.
    assert_eq!(weather([0.0, 0.0, 0.0, 2.0], dry, 10.0), "fine");
    assert_eq!(real(&day(&dry, &dry, 0.0, "")).hours[2].temperature, 31.0);
    assert_eq!(real::read("{}", 0, |_| 0.5), None);
}

#[test]
fn minutes_of_the_rain() {
    let at = |hours: &str| {
        let text = format!(
            r#"{{"hourly":{{"precipitation":{hours},"cloud_cover":[0,50,50],"temperature_2m":[9,9,9],"relative_humidity_2m":[9,9,9],"surface_pressure":[9,9,9],"wind_speed_10m":[9,9,9]}}}}"#
        );
        let real = real::read(&text, 1, |_| 0.5).unwrap();
        assert_eq!(
            real.changes[0],
            (0, real.weather == "rain" || real.weather == "snow")
        );
        (real.weather, real.changes[1..].to_vec())
    };
    // The match is at 1:00: the second amount is of the hour before it.
    assert_eq!(at("[0,1,1,1,1,1]"), ("rain", vec![]));
    assert_eq!(at("[0,0,1,1,1,1]"), ("rain_later", vec![(15, true)]));
    // Minute 75 since Kick Off, without half time.
    assert_eq!(at("[0,0,0,1,1,1]"), ("rain_later", vec![(60, true)]));
    // It stopped before Kick Off.
    assert_eq!(at("[0,1,0,0,0,0]"), ("fine", vec![]));
    // It stops in half time.
    assert_eq!(at("[0,1,1,0,0,0]"), ("rain", vec![(45, false)]));
    assert_eq!(
        at("[0,0,1,0,0,0]"),
        ("rain_later", vec![(15, true), (45, false)])
    );
}

#[test]
fn quarters_of_an_hour() {
    let mut quarters = [0.0; 16];
    // From 0:15 to 0:45, and 1:15 to 1:30.
    (quarters[2], quarters[3], quarters[6]) = (0.4, 0.8, 0.1);
    let text = day(&[0.0; 4], &[0.0; 4], 50.0, "");
    let text = text.strip_suffix('}').unwrap();
    let real = real(&format!(
        r#"{text},"minutely_15":{{"precipitation":{quarters:?}}}}}"#
    ));
    assert_eq!(real.weather, "rain_later");
    let minutes = vec![(0, false), (18, true), (41, false), (63, true), (71, false)];
    assert_eq!(real.changes, minutes);
    // 0.8 mm in a quarter is 3.2 in an hour.
    assert_eq!(real.strength, strength::MODERATE);
}

#[test]
fn fixture_of_the_career() {
    let text = r#"{"home":100,"away":101,"year":2027,"month":3,"day":6,"hour":17}"#;
    assert_eq!(fixture(text).unwrap().date, (2027, 3, 6));
    assert_eq!(fixture("{}"), None);
}

#[test]
fn what_shows_the_rain() {
    const OFF: u32 = u32::MAX;
    let of = |near, other| [(0, near), (15, near), (1, other)];
    let at = change::masks;
    assert_eq!(at(true, 0, 0), of(0, OFF));
    assert_eq!(at(true, 1, 59), of(OFF, 0));
    assert_eq!(at(true, 1, 60), of(0, OFF));
    assert_eq!(at(true, 3, 60), of(OFF, 0));
    assert_eq!(at(true, 2, 0), of(OFF, OFF));
    for mode in 0..4 {
        assert_eq!(at(false, mode, 0), of(OFF, OFF));
    }
}

#[test]
fn changes_by_the_minute() {
    let changes = [(20, true), (65, false)];
    let at = |minute| change::due(&changes, minute).map(|c| c.1);
    assert_eq!(
        [at(19), at(20), at(64), at(90)],
        [None, Some(true), Some(true), Some(false)]
    );
    // Stoppage time is not the next period.
    assert_eq!(change::clock(Some("first_half"), Some(47)), Some(44));
    assert_eq!(change::clock(Some("second_half"), Some(50)), Some(50));
    for (period, minute) in [
        (Some("half_time"), Some(45)),
        (Some("first_half"), None),
        (None, None),
    ] {
        assert_eq!(change::clock(period, minute), None);
    }
}

#[test]
fn rain_and_storm_in_the_config() {
    let config = parse("[match]\nrain = \"storm\"\n[storm]\nthunder = false\nlightning = false");
    assert_eq!(config.choices, [0, 0, 0, strength::STORM, 0]);
    assert!(config.no_thunder && config.no_lightning);
    assert_eq!(parse(&config::text(&config)), config);
}

fn answer(rain: f32, extra: &str) -> Real {
    real(&day(&[0.0, rain, 0.0], &[0.0; 3], 90.0, extra))
}

#[test]
fn the_newer_fields_of_an_answer() {
    let old = answer(3.0, "");
    assert_eq!(
        (
            old.weather,
            old.strength,
            old.hours[0].bearing,
            old.hours[0].gusts
        ),
        ("rain_later", strength::MODERATE, None, None)
    );
    let null =
        r#","weather_code":[null,null,null],"wind_direction_10m":[null],"wind_gusts_10m":[null]"#;
    assert_eq!(answer(3.0, null), old);
    let new = r#","weather_code":[3,95,3],"wind_direction_10m":[270,0,0],"wind_gusts_10m":[9,0,0]"#;
    let new = answer(3.0, new);
    assert_eq!(
        (new.strength, new.hours[0].bearing, new.hours[0].gusts),
        (strength::STORM, Some(270.0), Some(9.0))
    );
    // Hours the answer lacks repeat the one before.
    assert_eq!(new.hours[2], new.hours[0]);
    assert_eq!(answer(8.0, "").strength, strength::HEAVY);
    // Dry: the game's own.
    assert_eq!(answer(0.0, "").strength, 0);
}

/// A real weather that the game has, by day.
fn values_of(config: &Config, real: &Real, minute: u32, seconds: f32) -> Values {
    let info = match_of("fine", "day");
    let reals = [real.clone(), real.clone()];
    let sky = sky(config, &Weights::new(), &info, Some(&reals), 6, 7);
    assert!(!sky.climate);
    values(config, &info, &sky, 7, minute, seconds, None)
}

fn still(hour: Hour) -> Real {
    Real {
        weather: "fine",
        hours: [hour; 3],
        strength: 0,
        changes: vec![(0, false)],
    }
}

#[test]
fn wind_from_the_bearing() {
    let config = parse("wind = \"auto\"");
    // From north, east, south, west: x is north, z east.
    let towards = [
        (0.0, -1.0, 0.0),
        (90.0, 0.0, -1.0),
        (180.0, 1.0, 0.0),
        (270.0, 0.0, 1.0),
    ];
    for (bearing, x, z) in towards {
        let real = still(Hour {
            wind: 4.0,
            bearing: Some(bearing),
            ..Hour::default()
        });
        for step in 0..100 {
            let v = values_of(&config, &real, 0, step as f32);
            let speed = of(&v, env::WIND_X).hypot(of(&v, env::WIND_Z));
            let along = (of(&v, env::WIND_X) * x + of(&v, env::WIND_Z) * z) / speed;
            // Within the wander.
            assert!(along > 0.96, "{bearing} {along}");
            assert_eq!(of(&v, env::WIND), 4.0);
        }
    }
}

#[test]
fn gusts_reach_their_limit() {
    let config = parse("wind = \"auto\"");
    for (gusts, limit) in [(11.0, 11.0), (40.0, 40.0), (1.0, 4.0)] {
        let real = still(Hour {
            wind: 4.0,
            gusts: Some(gusts),
            ..Hour::default()
        });
        let (mut low, mut high) = (f32::MAX, 0.0f32);
        for step in 0..20_000 {
            let v = values_of(&config, &real, 0, step as f32 / 10.0);
            let speed = of(&v, env::WIND_X).hypot(of(&v, env::WIND_Z));
            (low, high) = (low.min(speed), high.max(speed));
        }
        assert!(low >= 0.0 && high <= limit + 0.001, "{low} {high}");
        assert!(high > limit - 0.2, "{high} {limit}");
    }
}

#[test]
fn values_by_the_minute() {
    let hour = |temperature, bearing| Hour {
        temperature,
        bearing: Some(bearing),
        ..Hour::default()
    };
    let mut real = still(hour(10.0, 350.0));
    (real.hours[1], real.hours[2]) = (hour(20.0, 10.0), hour(40.0, 10.0));
    assert_eq!(real.at(0), real.hours[0]);
    // Minute 45 is an hour after Kick Off, minute 90 an hour and three quarters.
    assert_eq!(real.at(45).temperature, 20.0);
    assert_eq!(real.at(90).temperature, 35.0);
    assert_eq!(real.at(200).temperature, 40.0);
    // The shortest way round, over north.
    assert_eq!(real.at(30).bearing, Some(0.0));
    let config = parse("temperature = \"auto\"");
    let at = |minute| of(&values_of(&config, &real, minute, 0.0), env::TEMPERATURE);
    assert_eq!((at(0), at(45), at(90)), (10.0, 20.0, 35.0));
}

#[test]
fn the_pitch_gets_wet_and_dries() {
    let rain = [(0, false), (10, true), (30, false)];
    let at = |minute| wetness(&rain, minute, false, false, 0.0);
    assert_eq!(at(9), 0.0);
    assert!((at(14) - 0.5).abs() < 0.001 && at(20) == 1.0);
    // Dry again in an hour.
    assert!((at(59) - 0.5).abs() < 0.001 && at(90) < 0.001);
    assert!(wetness(&rain, 14, false, true, 0.0) > at(14));
    // From the start, snow, and a pitch set to wet.
    assert_eq!(wetness(&[(0, true)], 0, false, false, 0.0), 1.0);
    assert_eq!(wetness(&[(0, true)], 90, true, false, 0.0), 0.5);
    assert_eq!(wetness(&[(0, false)], 90, false, false, 0.5), 0.5);
    assert_eq!(wetness(&rain, 119, false, false, 0.5), 0.5);
}

#[test]
fn the_climate_of_january_and_july() {
    let mut seen = std::collections::BTreeSet::new();
    let mut warm = [0.0; 2];
    for (at, month) in [1, 7].into_iter().enumerate() {
        for seed in 0..500 {
            let [day, night] = climate::make(month, seed, None);
            assert_eq!((day.weather, &day.changes), (night.weather, &night.changes));
            assert_eq!(day.changes[0].0, 0);
            assert_eq!(day.changes[0].1, matches!(day.weather, "rain" | "snow"));
            assert!(
                day.changes
                    .windows(2)
                    .all(|w| w[0].0 < w[1].0 && w[0].1 != w[1].1)
            );
            assert_eq!(
                day.weather.ends_with("_later"),
                !day.changes[0].1 && day.changes.len() > 1
            );
            for (d, n) in day.hours.iter().zip(night.hours) {
                assert!(n.temperature <= d.temperature);
                assert!((-10.0..35.0).contains(&d.temperature), "{}", d.temperature);
                assert!((0.0..=100.0).contains(&n.humidity) && (0.0..=1.0).contains(&d.cloud));
                assert!((980.0..1040.0).contains(&d.pressure));
                assert!(d.wind >= 0.0 && d.gusts >= Some(d.wind));
            }
            warm[at] += day.hours[0].temperature / 500.0;
            seen.insert((month, day.weather));
            if day.weather.starts_with("snow") {
                assert!((1..snow::NAMES.len()).contains(&day.strength));
            } else {
                seen.insert((month, strength::NAMES[day.strength]));
            }
            assert_eq!(climate::make(month, seed, None)[0], day);
            // The engine's own rain never has the game's dark look.
            assert!(!day.weather.starts_with("rain") || day.strength != 0);
        }
    }
    assert!(warm[1] > warm[0] + 14.0, "{warm:?}");
    for weather in ["fine", "cloudy", "rain", "rain_later", "snow", "snow_later"] {
        assert!(seen.contains(&(1, weather)), "{weather}");
    }
    assert!(!seen.contains(&(7, "snow")) && !seen.contains(&(7, "snow_later")));
    assert!(seen.contains(&(7, "storm")) && !seen.contains(&(1, "storm")));
}

#[test]
fn numbers_of_the_rain_table() {
    let config = parse(
        "[params]\nrain_drops = 3000\nrain_alpha = 2\n[rain]\nnear_zone_speed = 200\nwidth = 3.5\nscreen_speed_v_0 = -4",
    );
    assert_eq!(parse(&config::text(&config)), config);
    let storm = look(&config, strength::STORM, false);
    let of = |name| storm.numbers[name];
    assert_eq!(
        (of("num_unit"), of("near_zone_speed"), of("far_zone_speed")),
        (3000.0, 200.0, 54.6)
    );
    assert_eq!(
        (of("width"), of("screen_speed_v_0"), storm.alpha),
        (3.5, -4.0, Some(2.0))
    );
    // The snow has nothing from [rain].
    assert!(look(&config, 3, true).numbers.is_empty());
    assert_eq!(look(&Config::default(), 0, false), Default::default());
    // [rain] wins over rain_drops.
    let both = parse("[params]\nrain_drops = 5\n[rain]\nnum_unit = 6");
    assert_eq!(look(&both, 0, false).numbers["num_unit"], 6.0);
    let mut lines = Vec::new();
    let bad = config::parse(
        "[rain]\nnum_unit = 0\nfog = 1\nwidth = inf\nfade_speed = 1.5\nheight = \"2\"\n[params]\nrain_drops = 16384",
        &mut |line| lines.push(line.to_string()),
    );
    assert_eq!(lines.len(), 6, "{lines:?}");
    assert_eq!(bad, Config::default());
}

#[test]
fn textures_of_the_rain() {
    let of = |text: &str, strength| look(&parse(text), strength, false).textures;
    let streaks = |text: &str, strength| match of(text, strength)[..] {
        [Texture::Drops(drops), Texture::Lens(lens)] => Some([drops, lens]),
        _ => None,
    };
    // The game's textures unless asked, at every strength.
    for strength in 0..strength::NAMES.len() {
        assert!(of("", strength).is_empty());
        assert!(of("[rain]\nwidth = 2", strength).is_empty());
    }
    assert_eq!(
        of("[rain]\ntexture = true", 0),
        strength::preset(2).textures
    );
    assert_eq!(
        of("[rain]\ntexture = true", strength::STORM),
        strength::preset(strength::STORM).textures
    );
    let storm = streaks("[rain]\ntexture_share = 0.5", strength::STORM);
    assert_eq!(storm.map(|t| t[0].colour), Some(205));
    assert!(
        of(
            "[rain]\ntexture = false\ntexture_colour = 9",
            strength::STORM
        )
        .is_empty()
    );
    let own = "[rain]\nscreen_texture_share = 0.5\ntexture_colour = 90";
    let [drops, lens] = streaks(own, 0).unwrap();
    assert_eq!((drops.colour, lens.share, lens.colour), (90, 0.5, 190));
    assert!(look(&parse(own), 0, false).numbers.is_empty());
    assert_eq!(parse(&config::text(&parse(own))), parse(own));
    let off = parse("[rain]\ntexture = false");
    assert_eq!(parse(&config::text(&off)), off);
    let mut lines = 0;
    let bad = config::parse(
        "[rain]\ntexture = 1\ntexture_colour = 256\ntexture_share = 2\ntexture_length = 1.5",
        &mut |_| lines += 1,
    );
    assert_eq!((bad, lines), (Config::default(), 4));
}

/// `RAIN_TEXTURES=<folder> cargo test -p weather-engine preset_textures -- --ignored`: to look at them.
#[test]
#[ignore]
fn preset_textures() {
    let folder = std::path::PathBuf::from(std::env::var("RAIN_TEXTURES").expect("RAIN_TEXTURES"));
    let write = |name: &str, textures: Vec<Texture>| {
        let folder = folder.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        for texture in textures {
            let file = texture.key().rsplit('/').next().unwrap();
            std::fs::write(folder.join(file), texture.bytes()).unwrap();
        }
    };
    for strength in 1..strength::NAMES.len() {
        write(
            strength::NAMES[strength],
            strength::preset(strength).textures,
        );
    }
    for strength in 1..snow::NAMES.len() {
        let textures = snow::of(&Default::default(), Some(true), strength).1;
        write(snow::NAMES[strength], textures);
    }
}

#[test]
fn the_snow_by_strength_and_by_hand() {
    let of = |text: &str, strength| {
        let config = parse(text);
        snow::of(&config.snow, config.snow_texture, strength)
    };
    // "game" keeps everything.
    assert_eq!(of("", 0), ([None; 4], Vec::new()));
    let (numbers, textures) = of("", 5);
    assert_eq!(numbers, [6000.0, 0.050, 1.6, 5.0].map(Some));
    assert!(textures.is_empty());
    for strength in 1..snow::NAMES.len() {
        assert!(of("", strength).1.is_empty());
        assert_eq!(of("[snow]\ntexture = true", strength).1.len(), 2);
    }
    assert_eq!(of("[snow]\ntexture_grains = 3", 5).1.len(), 2);
    let own = "[snow]\ncount = 16383\ntexture_grains = 3\nscreen_texture_strokes = 1";
    let (numbers, textures) = of(own, 0);
    assert_eq!(numbers, [Some(16383.0), None, None, None]);
    assert!(
        matches!(textures[..], [Texture::Flakes(f), Texture::Flecks(s)]
        if f.grains == 3 && s.strokes == 1.0)
    );
    assert!(of("[snow]\ntexture = false", 5).1.is_empty());
    assert_eq!(parse(&config::text(&parse(own))), parse(own));
    let mut lines = 0;
    let bad = config::parse(
        "[snow]\ncount = 16384\nfog = 1\ntexture_grains = 1.5\nsize = -1\n[params]\nfade = 601\n[match]\nsnow = \"hail\"",
        &mut |_| lines += 1,
    );
    assert_eq!((bad, lines), (Config::default(), 6));
    let faded = parse("[params]\nfade = 0\n[match]\nsnow = \"blizzard\"");
    assert_eq!((faded.params.fade, faded.choices[4]), (Some(0.0), 5));
    assert_eq!(parse(&config::text(&faded)), faded);
    let steps = [0.0, 0.3, 1.0, 2.0, 5.0].map(snow::from_cm);
    assert_eq!(steps, [1, 2, 3, 4, 5]);
}

#[test]
fn how_often_thunder_is_near() {
    let count = |kind| {
        (0..1000)
            .filter(|&n| thunder::distance(n as f32 / 1000.0).2 == kind)
            .count()
    };
    assert_eq!((count("near"), count("mid"), count("far")), (350, 400, 250));
}

#[test]
fn the_plan_begins_at_minute_0() {
    for (weather, falls) in [
        ("fine", false),
        ("rain", true),
        ("rain_later", false),
        ("snow", true),
    ] {
        let [day, _] = climate::make(1, 3, Some(weather));
        assert_eq!((day.weather, day.changes[0]), (weather, (0, falls)));
        // Chosen by hand it does not stop.
        assert_eq!(
            day.changes.len(),
            if weather == "rain_later" { 2 } else { 1 }
        );
    }
}

#[test]
fn what_the_game_has_wins() {
    let later = KEYS[2].1.iter().position(|&w| w == "rain_later").unwrap();
    let config = Config {
        choices: [0, 0, later, 0, 0],
        ..Config::default()
    };
    let of = |weather| {
        let sky = sky(
            &config,
            &Weights::new(),
            &match_of(weather, "day"),
            None,
            6,
            3,
        );
        (sky.weather.weather, sky.held)
    };
    assert_eq!(of("cloudy"), ("rain_later", true));
    assert_eq!(of("fine"), ("fine", false));
    assert_eq!(of("snow"), ("snow", false));
}

#[test]
fn what_is_sent_at_once() {
    let base = now(
        &parse("temperature = \"auto\""),
        &match_of("fine", "day"),
        6,
        5,
        0,
        0.0,
    );
    let mut changed = base;
    changed[env::TEMPERATURE] += 1.0;
    assert!(!urgent(&base, &changed));
    for at in [env::RAIN, env::SNOW, env::SEED] {
        let mut changed = base;
        changed[at] = 2.0;
        assert!(urgent(&base, &changed));
    }
    let mut rounded = [f32::NAN; env::NAMES.len()];
    (rounded[env::TEMPERATURE], rounded[env::SEED]) = (12.3456, 16_777_215.0);
    (rounded[env::AIR_DENSITY], rounded[env::WIND_X]) = (1.20449, 3.0);
    assert_eq!(
        json(&rounded),
        r#"{"temperature":12.3,"air_density":1.204,"seed":16777215}"#
    );
}

#[test]
fn rules_by_day_and_by_night() {
    let day = answer(0.0, "");
    let night = Real {
        weather: "snow",
        ..day.clone()
    };
    let reals = [day, night];
    let rules = |hours| real_rules((1, 2), hours, &reals, "summer", 0.7);
    let of = |when: &str, set: &str| (when.to_string(), set.to_string());
    let both = r#"{"home":1,"away":2}"#;
    let cloudy = r#"{"weather":"cloudy","season":"summer"}"#;
    assert_eq!(rules([15; 2]), [of(both, cloudy)]);
    // Left to chance: a time and its weather together.
    let snow = r#"{"weather":"snow","season":"winter","time":"night"}"#;
    assert_eq!(
        rules([15, 20]),
        [
            of(both, snow),
            of(
                r#"{"home":1,"away":2,"time":"day"}"#,
                r#"{"weather":"cloudy","season":"summer","time":"day"}"#
            ),
            of(r#"{"home":1,"away":2,"time":"night"}"#, snow),
        ]
    );
}

#[test]
fn a_flash_is_short_and_has_two_strokes() {
    let at: Vec<f32> = (0..1200)
        .map(|ms| lightning::light(ms as f32 / 1000.0))
        .collect();
    assert_eq!((at[0], at[1000], at[1199]), (1.0, 0.0, 0.0));
    assert!(at.iter().all(|v| (0.0..=1.0).contains(v)));
    // It gets brighter once after the start.
    assert_eq!(at.windows(2).filter(|w| w[1] > w[0]).count(), 1);
    assert_eq!(lightning::light(-1.0), 0.0);
    // Far away: later and less bright.
    assert_eq!(thunder::distance(0.0), (0.4, 1.0, "near"));
    let (seconds, bright, kind) = thunder::distance(1.0);
    assert!(seconds > 6.0 && (0.59..0.61).contains(&bright) && kind == "far");
    for kind in ["near", "mid", "far"] {
        for number in [1, 2] {
            let file = format!("content/thunder_{kind}_{number}.wav");
            assert!(std::path::Path::new(&file).is_file(), "{file}");
        }
    }
}

#[test]
fn the_pitch_by_the_weather() {
    let near = |a: [f32; 5], b: [f32; 5]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.001);
    assert_eq!(pitch(0.0, false, 15.0, None), [1.0; 5]);
    assert!(near(pitch(1.0, false, 15.0, None), WET));
    assert!(near(
        pitch(0.5, false, 15.0, None),
        [0.875, 1.15, 0.96, 0.975, 0.875]
    ));
    assert!(near(pitch(0.5, true, 1.0, None), SNOWED));
    assert!(near(pitch(0.0, false, -3.0, None), FROZEN));
    // Its own, the same each time, and only grip, skid and roll.
    let own = pitch(0.0, false, 15.0, Some(7));
    assert_eq!(own, pitch(0.0, false, 15.0, Some(7)));
    assert_ne!(own, pitch(0.0, false, 15.0, Some(8)));
    assert!(
        own[..3]
            .iter()
            .all(|f| (f - 1.0).abs() <= OWN_PITCH && *f != 1.0)
    );
    assert_eq!(own[3..], [1.0, 1.0]);

    let rain = [(0, true), (60, false)];
    assert_eq!(puddles(&rain, 30, false, 0.0), 0.0);
    assert!((puddles(&rain, 10, true, 0.0) - 0.5).abs() < 0.001);
    assert_eq!(puddles(&rain, 40, true, 0.0), 1.0);
    assert!((puddles(&rain, 69, true, 0.0) - 0.6).abs() < 0.05);
    assert_eq!(puddles(&rain, 90, true, 0.0), 0.0);
    // Not before the pitch is soaked.
    assert_eq!(puddles(&[(0, false), (10, true)], 13, true, 0.0), 0.0);
}

#[test]
fn the_pitch_in_the_values() {
    let info = match_of("rain", "day");
    let config = parse("air_density = 1.225\n[match]\nweather = \"rain\"\nrain = \"storm\"");
    let v = now(&config, &info, 6, 5, 30, 0.0);
    assert!((of(&v, env::SPIN_DECAY) - 1.1).abs() < 0.001);
    assert_eq!(of(&v, env::PUDDLES), 1.0);
    let sky = sky(&config, &Weights::new(), &info, None, 6, 5);
    // Half faded.
    let v = values(&config, &info, &sky, 5, 30, 0.0, Some(0.5));
    assert!((of(&v, env::SPIN_DECAY) - 1.05).abs() < 0.001);
    let set = parse("[params]\ngrip = 2\nskid = 0\nspin_decay = 3\npuddles = 0.25");
    let v = now(&set, &info, 6, 5, 30, 0.0);
    assert_eq!(
        [env::GRIP, env::SKID, env::SPIN_DECAY, env::PUDDLES].map(|at| of(&v, at)),
        [2.0, 0.0, 3.0, 0.25]
    );
    assert_eq!(parse(&config::text(&set)), set);
    let mut lines = 0;
    let bad = config::parse("[params]\npuddles = 2\nbite = -1", &mut |_| lines += 1);
    assert_eq!((bad, lines), (Config::default(), 2));
}

#[test]
fn a_strength_picked_by_hand_has_its_wind() {
    let wind = |text: &str, weather| {
        let config = parse(text);
        let info = match_of(weather, "day");
        let sky = sky(&config, &Weights::new(), &info, None, 1, 5);
        (sky.weather.strength, sky.weather.hours[0].wind)
    };
    for (strength, speed) in (1..).zip(WINDS[0]) {
        let name = strength::NAMES[strength];
        let text = format!("[match]\nweather = \"rain\"\nrain = \"{name}\"");
        assert_eq!(wind(&text, "rain"), (strength, speed));
    }
    let text = "[match]\nweather = \"snow\"\nsnow = \"blizzard\"";
    assert_eq!(wind(text, "snow"), (5, 16.0));
    // Nothing falls: nothing changes.
    assert_eq!(
        wind("[match]\nweather = \"fine\"\nrain = \"storm\"", "fine"),
        wind("[match]\nweather = \"fine\"", "fine")
    );
}

#[test]
fn a_picture_waits_for_its_thread() {
    let mut waiting = Some(0);
    assert_eq!(change::waited(&mut waiting, false, || false), None);
    assert_eq!(waiting, Some(1));
    let line = change::waited(&mut waiting, false, || true);
    assert_eq!(line.as_deref(), Some("shown 2 updates later"));
    // Once only.
    assert_eq!(
        change::waited(&mut waiting, false, || panic!("not waiting")),
        None
    );
    let mut waiting = Some(4);
    let line = change::waited(&mut waiting, true, || panic!("the game did it"));
    assert_eq!(
        line.as_deref(),
        Some("the game showed it itself, 5 updates later")
    );
    assert_eq!(waiting, None);
}
