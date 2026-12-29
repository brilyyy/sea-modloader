//! The overlay page: the rows, steps and limits are those of the original menu, the texts are our own.
use crate::{
    config::{LooseConfig, config_text},
    logic::Live,
    runtime::{self, LooseBall},
};
use sea_sdk::Host;
use sea_sdk::menu::{self, Act, Get, Item, Press, number, onoff};

const HEADER: &str = "LOOSE BALL 3.9    6 / 7 = row   8 / 9 = -1 / +1   {key:PageDown} / {key:PageUp} = -5 / +5   0 = save";

fn rows() -> Vec<Item<LooseConfig>> {
    let item = |label: &str, help: &str, text, act| Item {
        section: "",
        label: label.into(),
        help: help.into(),
        text,
        act,
    };
    let switch = |label: &str, help: &str, get: Get<LooseConfig, bool>| {
        item(
            label,
            help,
            Box::new(move |c: &mut LooseConfig| if *get(c) { "ON" } else { "OFF" }.into()),
            Act::Switch(get),
        )
    };
    let metres = |label: &str, help: &str, get: Get<LooseConfig, f32>, lo, hi| {
        item(
            label,
            help,
            Box::new(move |c: &mut LooseConfig| format!("{} m", number(*get(c), 2))),
            Act::Num {
                get,
                step: 1.0,
                big: 5.0,
                lo,
                hi,
                off: None,
                pair: None,
            },
        )
    };
    vec![
        item(
            "Fight for loose balls",
            "Sends a player to a ball nobody has when his team would only look at it. OFF leaves all of it to the game.",
            Box::new(|c: &mut LooseConfig| {
                match c.mode {
                    0 => "OFF",
                    1 => "ON",
                    _ => "TEST",
                }
                .into()
            }),
            Act::Other {
                step: Box::new(|c, dir, _| c.mode = u8::from(dir > 0)),
                set: Some(Box::new(|c, on| c.mode = u8::from(on))),
            },
        ),
        metres(
            "Longest run to the ball",
            "Players further away than this are not sent. A high value means more duels, but also more holes in the formation.",
            |c| &mut c.reach,
            1.0,
            30.0,
        ),
        switch(
            "Keep the last defender back",
            "The defender closest to his own goal does not leave his place for a ball in front of him, unless it is very near.",
            |c| &mut c.last_defender_stays,
        ),
        switch(
            "Keep the striker forward",
            "The player furthest forward does not run back for a ball behind him, unless it is very near.",
            |c| &mut c.striker_stays_up,
        ),
        switch(
            "Leave a ball that goes out",
            "A team that will get the throw-in or the kick does not chase the ball, as long as no opponent can reach it in time.",
            |c| &mut c.let_it_run_out,
        ),
        switch(
            "Let the keeper come out",
            "The keeper leaves his goal for a ball near his box when nobody else can be there before him.",
            |c| &mut c.sweeper_keeper,
        ),
        metres(
            "How far the keeper goes",
            "The longest distance between the ball and his goal line. His box is 16.5 m deep.",
            |c| &mut c.keeper_out,
            12.0,
            30.0,
        ),
        switch(
            "Go for ground passes",
            "One opponent, after a moment to react, runs into the path of a ground pass if he can be there before the receiver.",
            |c| &mut c.cut_passes,
        ),
        metres(
            "Longest run to a pass",
            "More metres mean that more passes are lost to an opponent.",
            |c| &mut c.cut_run,
            3.0,
            15.0,
        ),
    ]
}

pub fn render(selected: usize, cfg: &LooseConfig, live: &Live) -> String {
    let mut cfg = cfg.clone();
    let rows = rows();
    let mut out = vec![HEADER.to_string()];
    for (i, row) in rows.iter().enumerate() {
        out.push(menu::line(i == selected, &row.label, &(row.text)(&mut cfg)));
    }
    out.push(String::new());
    out.push(rows[selected].help.clone());
    out.push(String::new());
    let now = if live.now.is_empty() {
        "no match"
    } else {
        &live.now
    };
    out.push(format!("state: {now}"));
    out.push(format!(
        "runs to the ball: {}, by keepers: {}",
        live.sent, live.keeper
    ));
    out.push(format!(
        "stayed in place: {} defenders, {} strikers. Balls left to go out: {}",
        live.home, live.up, live.out
    ));
    out.push("ground passes: possible / tried / won".into());
    let [off, on] = live.cuts;
    for (name, [home, away]) in [("with this on ", on), ("with this off", off)] {
        let n = |[a, b, c]: [u32; 3]| format!("{a}/{b}/{c}");
        out.push(format!("{name}   home {}   away {}", n(home), n(away)));
    }
    // Sea's own, apart from the original's page.
    let test = live.test.as_deref().map(|t| format!(" | {t}"));
    out.push(format!(
        "Sea extras: T = test ({}) | D = detail log ({}){}",
        onoff(cfg.mode == 2),
        onoff(cfg.detail),
        test.unwrap_or_default()
    ));
    menu::page(&out)
}

/// One key on the page. `true`: save, which the original only does on 0.
fn press(selected: &mut usize, cfg: &mut LooseConfig, press: Press) -> bool {
    let rows = rows();
    match press {
        Press::Up | Press::Down => {
            *selected = menu::select(*selected, press == Press::Up, rows.len());
        }
        Press::Save => return true,
        _ => rows[*selected].apply(cfg, &mut LooseConfig::default(), press, &mut None),
    }
    false
}

pub fn publish(host: &Host, plugin: &LooseBall) {
    let Some(cfg) = runtime::current_config() else {
        return;
    };
    let _ = host.overlay(Some(&render(plugin.selected, &cfg, &runtime::live())));
}

pub fn key(host: &Host, plugin: &mut LooseBall, key: &str) {
    if !host.page_open() {
        return;
    }
    let Some(mut cfg) = runtime::current_config() else {
        return;
    };
    let before = cfg.clone();
    match (key, menu::press(key)) {
        ("T", _) => cfg.mode = if cfg.mode == 2 { 1 } else { 2 },
        ("D", _) => cfg.detail = !cfg.detail,
        (_, Some(action)) => {
            if self::press(&mut plugin.selected, &mut cfg, action)
                && let Err(e) = menu::save(host.folder(), &config_text(&cfg))
            {
                host.log(&format!("config.toml not saved: {e}"));
            }
        }
        _ => return,
    }
    if cfg != before {
        runtime::update_config(cfg);
    }
    publish(host, plugin);
}

#[cfg(test)]
mod tests;
