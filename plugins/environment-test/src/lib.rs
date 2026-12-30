//! Shows what a plugin gets of the weather `sea:env`: the shared block, read twice a second, and the message.
//! It also says whether a weather engine is active. For trying both; it changes nothing in the game.
#![forbid(unsafe_code)]

use sea_sdk::{
    Event, Host, Plugin, Shared,
    env::{NAMES, TOPIC},
    export_plugin,
};
use std::{fmt::Write, time::Duration};

fn text(values: Option<[f32; NAMES.len()]>, version: u32, message: &str) -> String {
    let engine = match values {
        Some(_) => "weather engine: active",
        None => "no weather engine: mods use their own constants",
    };
    let mut out = format!("environment test, block version {version}\n{engine}\n");
    match values {
        None => {}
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
        assert!(text(None, 0, "none yet").contains("no weather engine"));
        let mut values = [f32::NAN; NAMES.len()];
        values[3] = 26.0;
        let page = text(Some(values), 2, "{}");
        assert!(page.contains("weather engine: active"));
        assert!(page.contains("temperature: 26.00") && page.contains("wind: not set"));
        assert!(page.lines().count() <= 40);
    }
}
