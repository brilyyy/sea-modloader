//! `config.toml`, read once at load. Values out of range are clamped and logged.

use toml::{Table, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct LooseConfig {
    pub mode: u8,
    pub detail: bool,
    pub reach: f32,
    pub last_defender_stays: bool,
    pub striker_stays_up: bool,
    pub let_it_run_out: bool,
    pub sweeper_keeper: bool,
    pub keeper_out: f32,
    pub cut_passes: bool,
    pub cut_run: f32,
    /// Fixed settings from the original module, kept configurable for parity.
    pub mine: u8,
    pub stay: u8,
    pub send: bool,
    pub speed: f32,
    pub keep: f32,
    pub take: f32,
    pub hold: bool,
}

impl Default for LooseConfig {
    fn default() -> Self {
        Self {
            mode: 1,
            detail: false,
            reach: 20.0,
            last_defender_stays: true,
            striker_stays_up: true,
            let_it_run_out: true,
            sweeper_keeper: true,
            keeper_out: 23.0,
            cut_passes: true,
            cut_run: 10.0,
            mine: 0,
            stay: 0,
            send: true,
            speed: 30.0,
            keep: 3.0,
            take: 2.0,
            hold: true,
        }
    }
}

fn number(v: &Value, lo: f64, hi: f64, log: &mut impl FnMut(&str), key: &str) -> Option<f32> {
    let given = v
        .as_float()
        .or_else(|| v.as_integer().map(|n| n as f64))
        .filter(|n| n.is_finite())?;
    let used = given.clamp(lo, hi);
    if (used - given).abs() > 1e-9 {
        log(&format!(
            "config.toml: {key}: {given} is out of {lo}..{hi}, using {used}"
        ));
    }
    Some(used as f32)
}

pub fn parse(text: &str, log: &mut impl FnMut(&str)) -> LooseConfig {
    let mut c = LooseConfig::default();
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
    let Some(inner) = table.get("loose_ball").and_then(Value::as_table) else {
        for key in table.keys() {
            log(&format!("config.toml: not understood: {key}"));
        }
        return c;
    };
    for (key, v) in inner {
        let ok = match key.as_str() {
            "enabled" => v.as_bool().map(|b| c.mode = u8::from(b)).is_some(),
            "mode" => v
                .as_integer()
                .filter(|n| (0..=2).contains(n))
                .map(|n| c.mode = n as u8)
                .is_some(),
            "detail" => v.as_bool().map(|b| c.detail = b).is_some(),
            // The original's loader takes whole metres.
            "reach" => number(v, 1.0, 30.0, log, key)
                .map(|n| c.reach = n.floor())
                .is_some(),
            "last_defender_stays" => v.as_bool().map(|b| c.last_defender_stays = b).is_some(),
            "striker_stays_up" => v.as_bool().map(|b| c.striker_stays_up = b).is_some(),
            "let_it_run_out" => v.as_bool().map(|b| c.let_it_run_out = b).is_some(),
            "sweeper_keeper" => v.as_bool().map(|b| c.sweeper_keeper = b).is_some(),
            "keeper_out" => number(v, 12.0, 30.0, log, key)
                .map(|n| c.keeper_out = n.floor())
                .is_some(),
            "cut_passes" => v.as_bool().map(|b| c.cut_passes = b).is_some(),
            "cut_run" => number(v, 3.0, 15.0, log, key)
                .map(|n| c.cut_run = n.floor())
                .is_some(),
            // The original's loader never reads these: its values are fixed.
            "mine" | "stay" | "send" | "speed" | "keep" | "take" | "hold" => {
                let d = LooseConfig::default();
                let fixed = match key.as_str() {
                    "mine" => Value::from(i64::from(d.mine)),
                    "stay" => Value::from(i64::from(d.stay)),
                    "send" => Value::from(d.send),
                    "hold" => Value::from(d.hold),
                    "speed" => Value::from(f64::from(d.speed)),
                    "keep" => Value::from(f64::from(d.keep)),
                    _ => Value::from(f64::from(d.take)),
                };
                let number = |v: &Value| v.as_float().or(v.as_integer().map(|n| n as f64));
                if *v != fixed && (number(v).is_none() || number(v) != number(&fixed)) {
                    log(&format!(
                        "config.toml: {key} is fixed by the original, using its value"
                    ));
                }
                true
            }
            _ => false,
        };
        if !ok {
            log(&format!("config.toml: not understood: loose_ball.{key}"));
        }
    }
    c
}

/// `config.toml` as the overlay saves it; the shipped file is this text for the defaults.
pub fn config_text(c: &LooseConfig) -> String {
    let n = |v: f32| hookkit::menu::number(v, 2);
    let mut s = String::from(
        "# Loose Ball 3.9. Read when the game starts; the overlay rewrites this file.\n\
         # Values out of range are clamped and logged.\n[loose_ball]\n",
    );
    let mut put = |key: &str, value: String, comment: &str| {
        let setting = format!("{key} = {value}");
        s.push_str(&format!("{setting:<30}# {comment}\n"));
    };
    put(
        "mode",
        c.mode.to_string(),
        "0 off, 1 on, 2 randomized pass test",
    );
    put(
        "detail",
        c.detail.to_string(),
        "debug recordings in sea.log",
    );
    put("reach", n(c.reach), "longest run to the ball, 1..30 m");
    put(
        "last_defender_stays",
        c.last_defender_stays.to_string(),
        "he keeps his place for a ball in front of him",
    );
    put(
        "striker_stays_up",
        c.striker_stays_up.to_string(),
        "he does not run back for a ball behind him",
    );
    put(
        "let_it_run_out",
        c.let_it_run_out.to_string(),
        "nobody chases a ball that is rolling out to his team",
    );
    put(
        "sweeper_keeper",
        c.sweeper_keeper.to_string(),
        "the keeper goes when clearly first to it",
    );
    put(
        "keeper_out",
        n(c.keeper_out),
        "longest way of the keeper from his goal line, 12..30 m",
    );
    put(
        "cut_passes",
        c.cut_passes.to_string(),
        "one man goes to cut a ground pass",
    );
    put(
        "cut_run",
        n(c.cut_run),
        "how far he runs to cut it, 3..15 m",
    );
    for (key, value) in [
        ("mine", c.mine.to_string()),
        ("stay", c.stay.to_string()),
        ("send", c.send.to_string()),
        ("speed", n(c.speed)),
        ("keep", n(c.keep)),
        ("take", n(c.take)),
        ("hold", c.hold.to_string()),
    ] {
        put(key, value, "fixed by the original, ignored");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_file_is_the_default() {
        let mut lines = Vec::new();
        let c = parse(include_str!("../config.toml"), &mut |l| {
            lines.push(l.to_owned())
        });
        assert_eq!((c, lines), (LooseConfig::default(), Vec::new()));
        assert_eq!(
            include_str!("../config.toml"),
            config_text(&LooseConfig::default())
        );
    }

    #[test]
    fn written_config_roundtrips() {
        let c = LooseConfig {
            mode: 2,
            detail: true,
            reach: 17.0,
            keeper_out: 19.0,
            cut_run: 7.0,
            cut_passes: false,
            ..LooseConfig::default()
        };
        let back = parse(&config_text(&c), &mut |_| {});
        assert_eq!(back, c);
    }

    #[test]
    fn clamps() {
        let mut lines = 0;
        let c = parse(
            "[loose_ball]\nenabled=false\nreach=99\nkeeper_out=1\ncut_run=0\nmine=9\nnope=1",
            &mut |_| lines += 1,
        );
        assert_eq!(c.mode, 0);
        assert_eq!(
            (c.reach, c.keeper_out, c.cut_run, c.mine),
            (30.0, 12.0, 3.0, 0)
        );
        assert_eq!(lines, 5);
    }
}
