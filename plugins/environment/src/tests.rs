use super::*;

fn parse(text: &str) -> Config {
    config::parse(text, &mut |line| panic!("{line}"))
}

fn of(values: &Values, name: &str) -> f32 {
    values[NAMES.iter().position(|&n| n == name).unwrap()]
}

fn match_of(weather: &'static str, time: &'static str) -> MatchInfo {
    MatchInfo {
        weather: Some(weather),
        time: Some(time),
        season: Some("summer"),
        stadium: Some(7),
        ..MatchInfo::default()
    }
}

#[test]
fn shipped_config_sets_everything() {
    let config = parse(include_str!("../config.toml"));
    assert_eq!(config.wind, Set::Auto);
    assert_eq!(config.seed, Set::Auto);
    assert!(!config.overlay && config.altitude.is_empty());
    let v = values(&config, &match_of("rain", "night"), 5, 1.0);
    assert_eq!(
        (of(&v, "rain"), of(&v, "night"), of(&v, "wetness")),
        (1.0, 1.0, 1.0)
    );
    assert!((1.1..1.3).contains(&of(&v, "air_density")));
    assert!(of(&v, "altitude").is_nan() && of(&v, "grass_length").is_nan());
}

#[test]
fn what_is_not_set_is_not_published() {
    let v = values(&Config::default(), &match_of("snow", "day"), 5, 1.0);
    let set: Vec<&str> = NAMES.into_iter().filter(|n| !of(&v, n).is_nan()).collect();
    assert_eq!(set, ["rain", "snow", "night"]);
    assert_eq!(json(&v), r#"{"rain":0,"snow":1,"night":0}"#);
    // Before any match, not even those.
    let v = values(&Config::default(), &MatchInfo::default(), 5, 1.0);
    assert!(v.iter().all(|v| v.is_nan()));
}

#[test]
fn wind_stays_under_its_maximum() {
    let calm = parse("wind = 0");
    let strong = parse("wind = 8");
    for seed in 0..50 {
        for step in 0..600 {
            let v = values(&strong, &match_of("fine", "day"), seed, step as f32 / 10.0);
            assert!(of(&v, "wind_x").hypot(of(&v, "wind_z")) <= 8.001);
            assert!((1.6..=6.4).contains(&of(&v, "wind")));
        }
        let v = values(&calm, &match_of("fine", "day"), seed, 3.0);
        assert_eq!(of(&v, "wind_x").hypot(of(&v, "wind_z")), 0.0);
    }
}

#[test]
fn weather_and_altitude() {
    let config = parse(
        "temperature = \"auto\"\npressure = \"auto\"\nair_density = \"auto\"\n[altitude]\n7 = 2240",
    );
    let low = parse("temperature = 20\nair_density = \"auto\"");
    let high = values(&config, &match_of("fine", "day"), 5, 0.0);
    let sea = values(&low, &match_of("fine", "day"), 5, 0.0);
    assert_eq!(of(&high, "altitude"), 2240.0);
    assert!((760.0..790.0).contains(&of(&high, "pressure")));
    assert!(of(&high, "air_density") < 1.0);
    // Pressure is not published and still counts.
    assert!(of(&sea, "pressure").is_nan());
    assert!((of(&sea, "air_density") - 1.204).abs() < 0.01);
    let cold = values(&config, &match_of("snow", "night"), 5, 0.0);
    assert!(of(&cold, "temperature") < 1.0);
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
fn a_wet_pitch_is_wet_without_rain() {
    let config = parse("wetness = \"auto\"");
    let mut info = match_of("fine", "day");
    info.pitch = Some(2);
    assert_eq!(of(&values(&config, &info, 5, 0.0), "wetness"), 0.5);
}
