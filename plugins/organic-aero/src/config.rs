//! `config.toml` sections `[organic_ball]`, `[organic_aero]` and `[hit]`.
//! A value that is not understood keeps its default, one out of range is clamped; each is logged.

use toml::{Table, Value};

pub const VAR_COUNT: usize = 13;
pub const VAR_DEFAULTS: [(f32, f32); VAR_COUNT] = [
    (96.0, 104.0),  // air
    (96.0, 104.0),  // drag drop speed
    (85.0, 115.0),  // curl
    (94.0, 105.0),  // bounce height
    (80.0, 115.0),  // rolling friction
    (80.0, 130.0),  // rolling spin
    (99.0, 101.0),  // raw
    (90.0, 115.0),  // bounce lift
    (100.0, 112.0), // small lift
    (70.0, 140.0),  // spin from bounce
    (70.0, 150.0),  // landing grip
    (70.0, 140.0),  // landing skid
    (75.0, 125.0),  // natural roll
];

#[derive(Clone, Debug, PartialEq)]
pub struct OrganicConfig {
    pub log: bool,
    pub enabled: bool,
    /// 1 = all, 2 = passes, 3 = crosses, 4 = shots, 5 = passes+crosses,
    /// 6 = passes+shots, 7 = crosses+shots, 8 = none.
    pub affects: u8,
    pub random_range: bool,
    pub flight_variation: bool,
    pub ball_values: bool,
    pub calm: f32,
    pub pass_speed: f32,
    pub pass_speed_rain: f32,
    pub lthr: f32,
    pub thr: f32,
    pub thv: f32,
    pub mis: f32,
    pub ugly: f32,
    pub extras: bool,
    pub c5: u8,
    pub spd_lo: f32,
    pub spd_hi: f32,
    pub yaw_lo: f32,
    pub yaw_hi: f32,
    pub t_spd: u8,
    pub t_yaw: u8,
    pub t_mis: u8,
    pub ac_lo: f32,
    pub ac_hi: f32,
    pub ah_lo: f32,
    pub ah_hi: f32,
    pub as_lo: f32,
    pub as_hi: f32,
    pub ak_lo: f32,
    pub ak_hi: f32,
    pub aw_lo: f32,
    pub aw_hi: f32,
    pub t_ac: u8,
    pub t_ah: u8,
    pub t_as: u8,
    pub t_ak: u8,
    pub t_aw: u8,
    pub bv_lo: [f32; VAR_COUNT],
    pub bv_hi: [f32; VAR_COUNT],
}

impl Default for OrganicConfig {
    fn default() -> Self {
        let [mut bv_lo, mut bv_hi] = [[0.0; VAR_COUNT]; 2];
        for i in 0..VAR_COUNT {
            bv_lo[i] = VAR_DEFAULTS[i].0;
            bv_hi[i] = VAR_DEFAULTS[i].1;
        }
        Self {
            enabled: true,
            affects: 1,
            log: true,
            random_range: true,
            flight_variation: true,
            ball_values: true,
            calm: 30.0,
            pass_speed: 100.0,
            pass_speed_rain: 100.0,
            lthr: 0.45,
            thr: 0.20,
            thv: 8.0,
            mis: 0.0,
            ugly: 0.0,
            extras: true,
            c5: 2,
            spd_lo: 0.0,
            spd_hi: 0.0,
            yaw_lo: 0.0,
            yaw_hi: 0.0,
            t_spd: 1,
            t_yaw: 1,
            t_mis: 1,
            ac_lo: 1.5,
            ac_hi: 2.0,
            ah_lo: 1.5,
            ah_hi: 2.0,
            as_lo: 0.5,
            as_hi: 0.5,
            ak_lo: 1.5,
            ak_hi: 2.0,
            aw_lo: 0.5,
            aw_hi: 1.0,
            t_ac: 1,
            t_ah: 1,
            t_as: 1,
            t_ak: 1,
            t_aw: 1,
            bv_lo,
            bv_hi,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AeroConfig {
    pub enabled: bool,
    pub curl: f32,
    pub sdecay: f32,
    pub log: bool,
    pub bspin_lo: f32,
    pub bspin_hi: f32,
    pub bdamp: f32,
    pub bwet: f32,
    pub bdev: f32,
    pub bdc: f32,
    pub bside: f32,
    pub knuckle: f32,
    pub swerve: f32,
    pub hook: f32,
    pub phys: bool,
    pub rdrag: bool,
    /// Follow the weather engine, when one is active.
    pub environment: bool,
    pub fool_t: f32,
    pub fool_d: f32,
    pub fool_q: f32,
    pub rbounce: bool,
    /// 0 = auto (wet when it rains), 1 = dry, 2 = wet.
    pub wet: u8,
    /// 1 = real wet pitch, 2 = soaked (the game's own rain pitch).
    pub rain: u8,
    /// 0..4: off, calm, real matchday, windy, storm.
    pub wind: u8,
    pub bite: f32,
    pub net: bool,
    pub p_air: f32,
    pub p_drag: f32,
    pub p_magnus: f32,
    pub p_bound: f32,
    pub p_bcadd: f32,
    pub p_natb: f32,
    pub p_base: f32,
    pub p_gd: f32,
    pub p_rtsmax: f32,
    pub p_rtsrol: f32,
    pub p_natrol: f32,
    pub p_btr: f32,
    pub p_g1: f32,
}

impl Default for AeroConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            curl: 0.0,
            sdecay: 1.0,
            log: true,
            bspin_lo: 0.0,
            bspin_hi: 3.0,
            bdamp: 0.0,
            bwet: 10.0,
            bdev: 3.0,
            bdc: 60.0,
            bside: 5.0,
            knuckle: 35.0,
            swerve: 5.0,
            hook: 1.0,
            phys: true,
            rdrag: true,
            environment: true,
            fool_t: 0.9,
            fool_d: 2.0,
            fool_q: 120.0,
            rbounce: true,
            wet: 0,
            rain: 1,
            wind: 2,
            bite: 100.0,
            net: true,
            p_air: 1.10,
            p_drag: 0.60,
            p_magnus: 0.70,
            p_bound: 0.84,
            p_bcadd: 1.25,
            p_natb: 1.25,
            p_base: 0.75,
            p_gd: 0.75,
            p_rtsmax: 1.30,
            p_rtsrol: 1.25,
            p_natrol: 0.85,
            p_btr: 1.30,
            p_g1: 2.50,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HitConfig {
    pub deflect: bool,
    pub soft_touch: bool,
    pub keeper_parry: bool,
}

impl Default for HitConfig {
    fn default() -> Self {
        Self {
            deflect: true,
            soft_touch: true,
            keeper_parry: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Config {
    pub organic: OrganicConfig,
    pub aero: AeroConfig,
    pub hit: HitConfig,
}

fn bool_value(v: &Value, out: &mut bool) -> bool {
    match v.as_bool() {
        Some(b) => {
            *out = b;
            true
        }
        None => false,
    }
}

fn f32_value(
    v: &Value,
    lo: f32,
    hi: f32,
    out: &mut f32,
    log: &mut impl FnMut(&str),
    key: &str,
) -> bool {
    let Some(given) = v
        .as_float()
        .or_else(|| v.as_integer().map(|n| n as f64))
        .filter(|n| n.is_finite())
    else {
        return false;
    };
    let limited = given.clamp(lo as f64, hi as f64);
    if (limited - given).abs() > 1e-9 {
        log(&format!(
            "config.toml: {key}: {given} is out of {lo}..{hi}, using {limited}"
        ));
    }
    *out = limited as f32;
    true
}

fn int_value(
    v: &Value,
    lo: i64,
    hi: i64,
    out: &mut u8,
    log: &mut impl FnMut(&str),
    key: &str,
) -> bool {
    let Some(given) = v.as_integer() else {
        return false;
    };
    let used = given.clamp(lo, hi);
    if used != given {
        log(&format!(
            "config.toml: {key}: {given} is out of {lo}..{hi}, using {used}"
        ));
    }
    *out = used as u8;
    true
}

fn parse_organic(table: &Table, o: &mut OrganicConfig, log: &mut impl FnMut(&str)) {
    for (key, v) in table {
        let ok = match key.as_str() {
            "enabled" => bool_value(v, &mut o.enabled),
            "log" => bool_value(v, &mut o.log),
            "affects" => int_value(v, 1, 8, &mut o.affects, log, key),
            "random_range" => bool_value(v, &mut o.random_range),
            "flight_variation" => bool_value(v, &mut o.flight_variation),
            "ball_values" => bool_value(v, &mut o.ball_values),
            "calm" => f32_value(v, 0.0, 100.0, &mut o.calm, log, key),
            "pass_speed" => f32_value(v, 80.0, 130.0, &mut o.pass_speed, log, key),
            "pass_speed_rain" => f32_value(v, 80.0, 110.0, &mut o.pass_speed_rain, log, key),
            "lthr" => f32_value(v, 0.0, 2.0, &mut o.lthr, log, key),
            "thr" => f32_value(v, 0.0, 5.0, &mut o.thr, log, key),
            "thv" => f32_value(v, 0.0, 100.0, &mut o.thv, log, key),
            "mis" => f32_value(v, 0.0, 2.0, &mut o.mis, log, key),
            "ugly" => f32_value(v, 0.0, 2.0, &mut o.ugly, log, key),
            "extras" => bool_value(v, &mut o.extras),
            "c5" => int_value(v, 0, 2, &mut o.c5, log, key),
            "spd_lo" => f32_value(v, 0.0, 10.0, &mut o.spd_lo, log, key),
            "spd_hi" => f32_value(v, 0.0, 10.0, &mut o.spd_hi, log, key),
            "yaw_lo" => f32_value(v, 0.0, 2.0, &mut o.yaw_lo, log, key),
            "yaw_hi" => f32_value(v, 0.0, 2.0, &mut o.yaw_hi, log, key),
            "t_spd" => int_value(v, 1, 8, &mut o.t_spd, log, key),
            "t_yaw" => int_value(v, 1, 8, &mut o.t_yaw, log, key),
            "t_mis" => int_value(v, 1, 8, &mut o.t_mis, log, key),
            "ac_lo" => f32_value(v, 0.0, 2.0, &mut o.ac_lo, log, key),
            "ac_hi" => f32_value(v, 0.0, 2.0, &mut o.ac_hi, log, key),
            "ah_lo" => f32_value(v, 0.0, 2.0, &mut o.ah_lo, log, key),
            "ah_hi" => f32_value(v, 0.0, 2.0, &mut o.ah_hi, log, key),
            "as_lo" => f32_value(v, 0.0, 2.0, &mut o.as_lo, log, key),
            "as_hi" => f32_value(v, 0.0, 2.0, &mut o.as_hi, log, key),
            "ak_lo" => f32_value(v, 0.0, 2.0, &mut o.ak_lo, log, key),
            "ak_hi" => f32_value(v, 0.0, 2.0, &mut o.ak_hi, log, key),
            "aw_lo" => f32_value(v, 0.0, 2.0, &mut o.aw_lo, log, key),
            "aw_hi" => f32_value(v, 0.0, 2.0, &mut o.aw_hi, log, key),
            "t_ac" => int_value(v, 1, 8, &mut o.t_ac, log, key),
            "t_ah" => int_value(v, 1, 8, &mut o.t_ah, log, key),
            "t_as" => int_value(v, 1, 8, &mut o.t_as, log, key),
            "t_ak" => int_value(v, 1, 8, &mut o.t_ak, log, key),
            "t_aw" => int_value(v, 1, 8, &mut o.t_aw, log, key),
            _ => parse_bv(key, v, o, log),
        };
        if !ok {
            log(&format!("config.toml: not understood: organic_ball.{key}"));
        }
    }
    for i in 0..VAR_COUNT {
        let lo = o.bv_lo[i].clamp(50.0, 160.0);
        let hi = o.bv_hi[i].clamp(lo.min(160.0), 160.0);
        o.bv_lo[i] = lo;
        o.bv_hi[i] = hi.max(lo);
    }
    o.spd_lo = o.spd_lo.max(0.0);
    o.spd_hi = o.spd_hi.max(o.spd_lo);
    o.yaw_lo = o.yaw_lo.max(0.0);
    o.yaw_hi = o.yaw_hi.max(o.yaw_lo);
    for (lo, hi) in [
        (&mut o.ac_lo, &mut o.ac_hi),
        (&mut o.ah_lo, &mut o.ah_hi),
        (&mut o.as_lo, &mut o.as_hi),
        (&mut o.ak_lo, &mut o.ak_hi),
        (&mut o.aw_lo, &mut o.aw_hi),
    ] {
        *hi = hi.max(*lo);
    }
}

fn parse_bv(key: &str, v: &Value, o: &mut OrganicConfig, log: &mut impl FnMut(&str)) -> bool {
    for (i, (name, _)) in BV.iter().enumerate() {
        if let Some(suffix) = key.strip_prefix(name) {
            let out = if suffix == "_lo" {
                Some(&mut o.bv_lo[i])
            } else if suffix == "_hi" {
                Some(&mut o.bv_hi[i])
            } else {
                None
            };
            if let Some(out) = out {
                return f32_value(v, 50.0, 160.0, out, log, key);
            }
        }
    }
    false
}

fn parse_aero(table: &Table, a: &mut AeroConfig, log: &mut impl FnMut(&str)) {
    for (key, v) in table {
        let ok = match key.as_str() {
            "enabled" => bool_value(v, &mut a.enabled),
            "curl" => f32_value(v, -5.0, 5.0, &mut a.curl, log, key),
            "sdecay" => f32_value(v, 0.0, 5.0, &mut a.sdecay, log, key),
            "log" => bool_value(v, &mut a.log),
            "bspin_lo" => f32_value(v, 0.0, 5.0, &mut a.bspin_lo, log, key),
            "bspin_hi" => f32_value(v, 0.0, 5.0, &mut a.bspin_hi, log, key),
            "bdamp" => f32_value(v, 0.0, 5.0, &mut a.bdamp, log, key),
            "bwet" => f32_value(v, 0.0, 100.0, &mut a.bwet, log, key),
            "bdev" => f32_value(v, 0.0, 5.0, &mut a.bdev, log, key),
            "bdc" => f32_value(v, 0.0, 100.0, &mut a.bdc, log, key),
            "bside" => f32_value(v, 0.0, 5.0, &mut a.bside, log, key),
            "knuckle" => f32_value(v, 0.0, 50.0, &mut a.knuckle, log, key),
            "swerve" => f32_value(v, 0.0, 10.0, &mut a.swerve, log, key),
            "hook" => f32_value(v, 0.0, 5.0, &mut a.hook, log, key),
            "phys" => bool_value(v, &mut a.phys),
            "rdrag" => bool_value(v, &mut a.rdrag),
            "environment" => bool_value(v, &mut a.environment),
            "fool_t" => f32_value(v, 0.0, 5.0, &mut a.fool_t, log, key),
            "fool_d" => f32_value(v, 0.0, 10.0, &mut a.fool_d, log, key),
            "fool_q" => f32_value(v, 0.0, 600.0, &mut a.fool_q, log, key),
            "rbounce" => bool_value(v, &mut a.rbounce),
            "wet" => int_value(v, 0, 2, &mut a.wet, log, key),
            // As the original: anything but 2 is the real wet pitch.
            "rain" => v
                .as_integer()
                .map(|n| {
                    if !(1..=2).contains(&n) {
                        log(&format!("config.toml: rain: {n} is not 1 or 2, using 1"));
                    }
                    a.rain = if n == 2 { 2 } else { 1 };
                })
                .is_some(),
            "wind" => int_value(v, 0, 4, &mut a.wind, log, key),
            "bite" => f32_value(v, 100.0, 200.0, &mut a.bite, log, key),
            "net" => bool_value(v, &mut a.net),
            "p_air" => f32_value(v, 0.10, 3.0, &mut a.p_air, log, key),
            "p_drag" => f32_value(v, 0.10, 3.0, &mut a.p_drag, log, key),
            "p_magnus" => f32_value(v, 0.10, 3.0, &mut a.p_magnus, log, key),
            "p_bound" => f32_value(v, 0.10, 1.17, &mut a.p_bound, log, key),
            "p_bcadd" => f32_value(v, 0.10, 3.0, &mut a.p_bcadd, log, key),
            "p_natb" => f32_value(v, 0.10, 3.0, &mut a.p_natb, log, key),
            "p_base" => f32_value(v, 0.10, 3.0, &mut a.p_base, log, key),
            "p_gd" => f32_value(v, 0.10, 3.0, &mut a.p_gd, log, key),
            "p_rtsmax" => f32_value(v, 0.10, 3.0, &mut a.p_rtsmax, log, key),
            "p_rtsrol" => f32_value(v, 0.10, 3.0, &mut a.p_rtsrol, log, key),
            "p_natrol" => f32_value(v, 0.10, 3.0, &mut a.p_natrol, log, key),
            "p_btr" => f32_value(v, 0.10, 3.0, &mut a.p_btr, log, key),
            "p_g1" => f32_value(v, 0.10, 3.0, &mut a.p_g1, log, key),
            _ => false,
        };
        if !ok {
            log(&format!("config.toml: not understood: organic_aero.{key}"));
        }
    }
    a.bspin_hi = a.bspin_hi.max(a.bspin_lo);
}

fn parse_hit(table: &Table, h: &mut HitConfig, log: &mut impl FnMut(&str)) {
    for (key, v) in table {
        let ok = match key.as_str() {
            "deflect" => bool_value(v, &mut h.deflect),
            "soft_touch" => bool_value(v, &mut h.soft_touch),
            "keeper_parry" => bool_value(v, &mut h.keeper_parry),
            _ => false,
        };
        if !ok {
            log(&format!("config.toml: not understood: hit.{key}"));
        }
    }
}

/// The original's settings file cannot change these: its menu hides them and its loader pins them.
fn pin(c: &mut Config, log: &mut impl FnMut(&str)) {
    let d = Config::default();
    let mut fixed = |key: &str, changed: bool| {
        if changed {
            log(&format!(
                "config.toml: {key} is fixed by the original, using its value"
            ));
        }
    };
    let (o, a) = (&mut c.organic, &mut c.aero);
    macro_rules! d_o {
        ($field:ident) => {
            fixed(stringify!($field), o.$field != d.organic.$field);
            o.$field = d.organic.$field;
        };
    }
    macro_rules! d_a {
        ($field:ident) => {
            fixed(stringify!($field), a.$field != d.aero.$field);
            a.$field = d.aero.$field;
        };
    }
    d_o!(mis);
    d_o!(ugly);
    d_o!(extras);
    d_o!(c5);
    for (i, name) in [(6, "bv_raw"), (12, "bv_nat")] {
        let changed = o.bv_lo[i] != d.organic.bv_lo[i] || o.bv_hi[i] != d.organic.bv_hi[i];
        fixed(name, changed);
        (o.bv_lo[i], o.bv_hi[i]) = (d.organic.bv_lo[i], d.organic.bv_hi[i]);
    }
    d_a!(fool_t);
    d_a!(fool_d);
    d_a!(fool_q);
    d_a!(p_natrol);
}

pub fn parse(text: &str, log: &mut impl FnMut(&str)) -> Config {
    let mut c = Config::default();
    let table = match text.trim_start_matches('\u{feff}').parse::<Table>() {
        Ok(table) => table,
        Err(e) => {
            log(&format!(
                "config.toml not read, using defaults: {}",
                e.message()
            ));
            return c;
        }
    };
    for (key, value) in &table {
        match (key.as_str(), value.as_table()) {
            ("organic_ball", Some(inner)) => parse_organic(inner, &mut c.organic, log),
            ("organic_aero", Some(inner)) => parse_aero(inner, &mut c.aero, log),
            ("hit", Some(inner)) => parse_hit(inner, &mut c.hit, log),
            _ => log(&format!("config.toml: not understood: {key}")),
        }
    }
    pin(&mut c, log);
    c
}

const AFFECTS: &str = "1 all, 2 passes, 3 crosses, 4 shots, 5 passes+crosses, 6 passes+shots, 7 crosses+shots, 8 none";
const FIXED: &str = "fixed by the original, ignored";

fn put(s: &mut String, key: &str, value: impl std::fmt::Display, comment: &str) {
    let setting = format!("{key} = {value}");
    s.push_str(&format!("{setting:<30}# {comment}\n"));
}

/// `config.toml` as the overlay saves it; the shipped file is this text for the defaults.
pub fn config_text(cfg: &Config) -> String {
    let (o, a, h) = (&cfg.organic, &cfg.aero, &cfg.hit);
    let n = |v: f32| sea_sdk::menu::number(v, 4);
    let mut s = String::from(
        "# Organic Ball 0.36 + Organic Aero 0.42, with their defaults.\n\
         # Read when the game starts; the overlay rewrites this file. Values out of range are clamped and logged.\n\
         \n[organic_ball]\n",
    );
    put(
        &mut s,
        "log",
        o.log,
        "calibration log: the first 400 kicks in sea.log",
    );
    put(&mut s, "enabled", o.enabled, "master switch");
    put(
        &mut s,
        "affects",
        o.affects,
        &format!("which kicks: {AFFECTS}"),
    );
    put(
        &mut s,
        "random_range",
        o.random_range,
        "each kick picks between from and to; false: the middle",
    );
    put(
        &mut s,
        "flight_variation",
        o.flight_variation,
        "vary the flight from kick to kick",
    );
    put(
        &mut s,
        "ball_values",
        o.ball_values,
        "each match picks its own ball numbers",
    );
    put(
        &mut s,
        "calm",
        n(o.calm),
        "aim error of passes and crosses against shots, 0..100 %",
    );
    put(
        &mut s,
        "pass_speed",
        n(o.pass_speed),
        "speed of passes along the ground, 100 = as in the game, 80..130",
    );
    put(
        &mut s,
        "pass_speed_rain",
        n(o.pass_speed_rain),
        "the same in rain, 80..110",
    );
    put(
        &mut s,
        "lthr",
        n(o.lthr),
        "slower kicks are not logged, 0..2",
    );
    put(&mut s, "thr", n(o.thr), "slower kicks are left alone, 0..5");
    put(
        &mut s,
        "thv",
        n(o.thv),
        "variation of the long-kick threshold, 0..100 %",
    );
    put(&mut s, "mis", n(o.mis), FIXED);
    put(&mut s, "ugly", n(o.ugly), FIXED);
    put(&mut s, "extras", o.extras, FIXED);
    put(&mut s, "c5", o.c5, FIXED);
    put(&mut s, "spd_lo", n(o.spd_lo), "random speed from, 0..10 %");
    put(&mut s, "spd_hi", n(o.spd_hi), "random speed to, 0..10 %");
    put(
        &mut s,
        "yaw_lo",
        n(o.yaw_lo),
        "aim error from, 0..2 (2 = 5.08 degrees)",
    );
    put(&mut s, "yaw_hi", n(o.yaw_hi), "aim error to, 0..2");
    for (key, value, what) in [
        ("t_spd", o.t_spd, "speed"),
        ("t_yaw", o.t_yaw, "aim error"),
        ("t_mis", o.t_mis, "mishit"),
    ] {
        put(
            &mut s,
            key,
            value,
            &format!("kicks with the {what}, 1..8 as affects"),
        );
    }
    for (key, lo, hi, what) in [
        ("ac", o.ac_lo, o.ac_hi, "curl boost"),
        ("ah", o.ah_lo, o.ah_hi, "late hook"),
        ("as", o.as_lo, o.as_hi, "spin loss"),
        ("ak", o.ak_lo, o.ak_hi, "knuckle"),
        ("aw", o.aw_lo, o.aw_hi, "late swerve"),
    ] {
        put(
            &mut s,
            &format!("{key}_lo"),
            n(lo),
            &format!("{what} share from, 0..2 (1 = 25 % of Aero's)"),
        );
        put(
            &mut s,
            &format!("{key}_hi"),
            n(hi),
            &format!("{what} share to, 0..2"),
        );
    }
    for (key, value, what) in [
        ("t_ac", o.t_ac, "curl boost"),
        ("t_ah", o.t_ah, "late hook"),
        ("t_as", o.t_as, "spin loss"),
        ("t_ak", o.t_ak, "knuckle"),
        ("t_aw", o.t_aw, "late swerve"),
    ] {
        put(
            &mut s,
            key,
            value,
            &format!("kicks with the varied {what}, 1..8 as affects"),
        );
    }
    for (i, (key, what)) in BV.iter().enumerate() {
        for (end, value, side) in [("lo", o.bv_lo[i], "from"), ("hi", o.bv_hi[i], "to")] {
            let comment = if matches!(i, 6 | 12) {
                FIXED.to_string()
            } else {
                format!("{what} {side}, 50..160 % of Aero's")
            };
            put(&mut s, &format!("{key}_{end}"), n(value), &comment);
        }
    }
    s.push_str("\n[organic_aero]\n");
    put(&mut s, "enabled", a.enabled, "master switch");
    put(&mut s, "curl", n(a.curl), "extra curl, -5..5 (0 = none)");
    put(&mut s, "sdecay", n(a.sdecay), "spin loss in flight, 0..5");
    put(
        &mut s,
        "log",
        a.log,
        "ball speed and spin in sea.log now and then",
    );
    put(&mut s, "bspin_lo", n(a.bspin_lo), "grass grip from, 0..5");
    put(&mut s, "bspin_hi", n(a.bspin_hi), "grass grip to, 0..5");
    put(
        &mut s,
        "bdamp",
        n(a.bdamp),
        "hard landings bounce lower, 0..5",
    );
    put(
        &mut s,
        "bwet",
        n(a.bwet),
        "grass grips less when wet, 0..100 %",
    );
    put(&mut s, "bdev", n(a.bdev), "bounce deviation strength, 0..5");
    put(&mut s, "bdc", n(a.bdc), "bounce deviation chance, 0..100 %");
    put(
        &mut s,
        "bside",
        n(a.bside),
        "bounce kick from sidespin, 0..5",
    );
    put(&mut s, "knuckle", n(a.knuckle), "knuckle effect, 0..50");
    put(&mut s, "swerve", n(a.swerve), "late swerve, 0..10");
    put(&mut s, "hook", n(a.hook), "late hook, 0..5");
    put(
        &mut s,
        "phys",
        a.phys,
        "write the real ball values into the game",
    );
    put(&mut s, "rdrag", a.rdrag, "measured match ball air drag");
    put(&mut s, "fool_t", n(a.fool_t), FIXED);
    put(&mut s, "fool_d", n(a.fool_d), FIXED);
    put(&mut s, "fool_q", n(a.fool_q), FIXED);
    put(&mut s, "rbounce", a.rbounce, "real pitch bounce");
    put(&mut s, "wet", a.wet, "wet pitch: 0 auto, 1 dry, 2 wet");
    put(
        &mut s,
        "rain",
        a.rain,
        "in rain: 1 real wet pitch, 2 soaked (the game's own)",
    );
    put(
        &mut s,
        "wind",
        a.wind,
        "0 off, 1 calm, 2 real matchday, 3 windy, 4 storm",
    );
    put(
        &mut s,
        "environment",
        a.environment,
        "use the wind, air, pitch, puddles and seed of the weather engine",
    );
    put(&mut s, "bite", n(a.bite), "backspin bite, 100..200 %");
    put(&mut s, "net", a.net, "soft goal net");
    for (key, value, what) in [
        ("p_air", a.p_air, "air resistance"),
        ("p_drag", a.p_drag, "drag drop speed"),
        ("p_magnus", a.p_magnus, "curl (game value)"),
        ("p_bound", a.p_bound, "bounce height"),
        ("p_bcadd", a.p_bcadd, "bounce lift"),
        ("p_natb", a.p_natb, "bounce lift (small)"),
        ("p_base", a.p_base, "rolling friction (slow ball)"),
        ("p_gd", a.p_gd, "grass drag"),
        ("p_rtsmax", a.p_rtsmax, "landing grip"),
        ("p_rtsrol", a.p_rtsrol, "landing skid"),
        ("p_natrol", a.p_natrol, ""),
        ("p_btr", a.p_btr, "spin from bounce"),
        ("p_g1", a.p_g1, "rolling spin"),
    ] {
        let comment = match key {
            "p_natrol" => FIXED.to_string(),
            "p_bound" => format!("{what}, x the game's, 0.10..1.17"),
            _ => format!("{what}, x the game's, 0.10..3.00 (1 = the game's own)"),
        };
        put(&mut s, key, n(value), &comment);
    }
    s.push_str("\n[hit]\n");
    put(&mut s, "deflect", h.deflect, "deflections off bodies");
    put(
        &mut s,
        "soft_touch",
        h.soft_touch,
        "keep control pop-ups low",
    );
    put(
        &mut s,
        "keeper_parry",
        h.keeper_parry,
        "vary keeper parries (needs deflect)",
    );
    s
}

const BV: [(&str, &str); VAR_COUNT] = [
    ("bv_air", "air resistance"),
    ("bv_drag", "drag drop speed"),
    ("bv_curl", "curl"),
    ("bv_bnc", "bounce height"),
    ("bv_roll", "rolling friction"),
    ("bv_spin", "rolling spin"),
    ("bv_raw", ""),
    ("bv_lift", "bounce lift"),
    ("bv_lift2", "small lift"),
    ("bv_btr", "spin from bounce"),
    ("bv_grip", "landing grip"),
    ("bv_skid", "landing skid"),
    ("bv_nat", ""),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_file_is_the_default() {
        let mut lines = Vec::new();
        let c = parse(include_str!("../config.toml"), &mut |l| {
            lines.push(l.to_owned())
        });
        assert_eq!(
            (c, lines.clone()),
            (Config::default(), Vec::new()),
            "{lines:?}"
        );
        assert_eq!(
            include_str!("../config.toml"),
            config_text(&Config::default())
        );
    }

    #[test]
    fn saved_text_reads_back_and_pins_hold() {
        let mut cfg = Config::default();
        cfg.organic.pass_speed = 112.0;
        cfg.organic.enabled = false;
        cfg.aero.wind = 4;
        cfg.aero.p_bound = 1.05;
        cfg.aero.bite = 130.0;
        assert_eq!(parse(&config_text(&cfg), &mut |e| panic!("{e}")), cfg);
        let mut lines = 0;
        let c = parse(
            "[organic_ball]\nmis=1.0\nugly=1\nextras=false\nc5=0\nbv_raw_lo=60\n\
             [organic_aero]\nfool_t=1\np_natrol=2\n",
            &mut |_| lines += 1,
        );
        assert_eq!((c, lines), (Config::default(), 7));
    }

    #[test]
    fn clamps_and_unknowns() {
        let mut lines = 0;
        let c = parse(
            "[organic_ball]\nenabled=false\naffects=99\npass_speed=999\nspd_lo=3\nspd_hi=4\n\
             [organic_aero]\ncurl=99\nwet=9\np_bound=2\n[hit]\ndeflect=false\n",
            &mut |_| lines += 1,
        );
        assert!(!c.organic.enabled);
        assert_eq!(c.organic.affects, 8);
        assert_eq!(c.organic.pass_speed, 130.0);
        assert_eq!(c.organic.spd_hi, 4.0);
        assert_eq!(c.aero.curl, 5.0);
        assert_eq!(c.aero.wet, 2);
        assert_eq!(c.aero.p_bound, 1.17);
        assert!(!c.hit.deflect);
        assert!(lines >= 5, "{lines}");
    }
}
