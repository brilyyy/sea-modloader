//! Logs the match, counts presses of F6 and shows both in the overlay. No `unsafe` needed.
#![forbid(unsafe_code)]

use sea_sdk::{Event, Host, MatchInfo, Plugin, export_plugin};

#[derive(Default)]
struct MatchLog {
    info: MatchInfo,
    presses: u32,
}

impl MatchLog {
    fn show(&self, host: &Host) {
        let id = |id: Option<u32>| id.map_or("?".into(), |id| id.to_string());
        let text = format!(
            "team {} v team {}\nF6 pressed {} times",
            id(self.info.home),
            id(self.info.away),
            self.presses
        );
        if let Err(e) = host.overlay(Some(&text)) {
            host.log(&e.0);
        }
    }
}

impl Plugin for MatchLog {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        match event {
            Event::MatchInfo(info) => {
                self.info = info;
                host.log(&format!("match: {info:?}"));
            }
            Event::Key("F6") => {
                self.presses += 1;
                host.log(&format!("F6 pressed {} times", self.presses));
            }
            _ => return,
        }
        self.show(host);
    }
}

export_plugin!(|host: &Host| {
    if let Err(e) = host.bind("F6", true) {
        host.log(&e.0);
        return None;
    }
    let plugin = MatchLog::default();
    plugin.show(host);
    host.log("match_log ready");
    Some(plugin)
});
