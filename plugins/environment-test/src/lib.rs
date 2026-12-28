//! Shows what a plugin gets from `environment`: the shared block `environment:env`, read twice a
//! second, and the message of the same name. For trying both; it changes nothing in the game.
#![forbid(unsafe_code)]

use sea_sdk::{Event, Host, Plugin, Shared, export_plugin};
use std::{fmt::Write, time::Duration};

/// The places of the block, as in the README of `environment`.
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
const TOPIC: &str = "environment:env";

fn text(values: Option<[f32; NAMES.len()]>, version: u32, message: &str) -> String {
    let mut out = format!("environment test, block version {version}\n");
    match values {
        None => out.push_str("block: nothing published\n"),
        Some(values) => {
            for (name, value) in NAMES.iter().zip(values) {
                let _ = match value.is_nan() {
                    true => writeln!(out, "{name}: not set"),
                    false => writeln!(out, "{name}: {value:.2}"),
                };
            }
        }
    }
    // A line of the overlay is cut off, not wrapped.
    let short: String = message.chars().take(100).collect();
    let _ = write!(out, "message: {short}");
    out
}

struct Test {
    env: Shared,
    message: String,
    shown: String,
}

impl Test {
    fn show(&mut self, host: &Host) {
        let text = text(self.env.get(), self.env.version(), &self.message);
        if text != self.shown {
            if let Err(e) = host.overlay(Some(&text)) {
                host.log(&e.0);
            }
            self.shown = text;
        }
    }
}

impl Plugin for Test {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        match event {
            Event::Message { value, .. } => {
                host.log(&format!("got {TOPIC}: {value}"));
                self.message = value.into();
            }
            Event::Timer => {}
            _ => return,
        }
        self.show(host);
    }
}

export_plugin!(|host: &Host| {
    let env = host.shared(TOPIC).map_err(|e| host.log(&e.0)).ok()?;
    host.listen(TOPIC, true).map_err(|e| host.log(&e.0)).ok()?;
    host.timer(Some(Duration::from_millis(500)))
        .map_err(|e| host.log(&e.0))
        .ok()?;
    let mut plugin = Test {
        env,
        message: "none yet".into(),
        shown: String::new(),
    };
    plugin.show(host);
    Some(plugin)
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_and_missing_values_are_named() {
        assert!(text(None, 0, "none yet").contains("nothing published"));
        let mut values = [f32::NAN; NAMES.len()];
        values[3] = 26.0;
        let page = text(Some(values), 2, "{}");
        assert!(page.contains("temperature: 26.00") && page.contains("wind: not set"));
        assert!(page.lines().count() <= 40);
    }
}
