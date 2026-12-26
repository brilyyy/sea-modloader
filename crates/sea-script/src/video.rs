//! `ctx.game.video`: which competition video each mod wants before which match. Plain data, like
//! the rules of `ctx.game.rule`: the game hook reads the published snapshot and never waits.

use crate::{shared::Shared, vm::Vm};
use mlua::{Table, Value};
use std::sync::Arc;

const RULE_LIMIT: usize = 1_000;
/// Sea puts `cpk_dat/` before the path, and the whole stays under 512 bytes.
const PATH_LIMIT: usize = 512 - "cpk_dat/".len();

/// The `when` keys, each with its highest value. As in `match_info`, the reset values (stage 55,
/// leg 3, tournament 65535) are "unknown" and cannot be asked for.
const WHEN: [(&str, u32); 5] = [
    ("tournament", 0xfffe),
    ("stage", 0xfff),
    ("leg", 2),
    ("home", 0x3fffe),
    ("away", 0x3fffe),
];

/// The match a video would be shown before; `None` is unknown and matches no condition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fixture {
    pub tournament: Option<u32>,
    pub stage: Option<u32>,
    pub leg: Option<u32>,
    pub home: Option<u32>,
    pub away: Option<u32>,
}

#[derive(Clone)]
pub(crate) struct Video {
    /// In the order of [`WHEN`].
    when: [Option<u32>; 5],
    path: Arc<str>,
}

pub(crate) type Videos = Vec<Video>;

/// `mods` in mod order: the first mod wins, and inside a mod the last call. Returns the mod and
/// the path.
pub(crate) fn pick(mods: &[(Arc<str>, Arc<Videos>)], m: &Fixture) -> Option<(Arc<str>, Arc<str>)> {
    let values = [m.tournament, m.stage, m.leg, m.home, m.away];
    let matches = |video: &&Video| {
        let mut pairs = video.when.iter().zip(values);
        pairs.all(|(want, value)| want.is_none() || *want == value)
    };
    mods.iter().find_map(|(id, videos)| {
        let video = videos.iter().rev().find(matches)?;
        Some((id.clone(), video.path.clone()))
    })
}

impl Shared {
    pub(crate) fn video(&self, m: &Fixture) -> Option<(Arc<str>, Arc<str>)> {
        pick(&self.published.load().video, m)
    }
}

fn error(message: String) -> mlua::Error {
    mlua::Error::runtime(format!("game.video: {message}"))
}

fn when(table: &Table) -> mlua::Result<[Option<u32>; 5]> {
    let mut when = [None; 5];
    for pair in table.pairs::<Value, Value>() {
        let (key, value) = pair?;
        let key = match &key {
            Value::String(key) => key.to_string_lossy(),
            other => other.type_name().into(),
        };
        let at = WHEN.iter().position(|&(known, _)| known == key);
        let at = at.ok_or_else(|| error(format!("unknown key {key:?} in when")))?;
        let max = WHEN[at].1;
        let number = match value {
            Value::Integer(n) => Some(n as f64),
            Value::Number(n) => Some(n),
            _ => None,
        };
        // Also refuses NaN.
        let number = number.filter(|n| n.fract() == 0.0 && (0.0..=f64::from(max)).contains(n));
        when[at] = Some(
            number.ok_or_else(|| error(format!("{key} must be an integer from 0 to {max}")))?
                as u32,
        );
    }
    Ok(when)
}

/// The path as the game writes it, with `/`.
fn path(value: Value) -> mlua::Result<Option<Arc<str>>> {
    let text = match value {
        Value::Nil => return Ok(None),
        Value::String(text) => text.to_str()?.replace('\\', "/"),
        _ => return Err(error("path must be a string or nil".into())),
    };
    let plain = text.bytes().all(|b| b == b' ' || b.is_ascii_graphic()) && !text.contains(':');
    let parts = text.split('/').all(|part| !matches!(part, "" | "." | ".."));
    let usm = text.len() > 4 && text.to_ascii_lowercase().ends_with(".usm");
    if !(plain && parts && usm && text.len() < PATH_LIMIT) {
        return Err(error(format!(
            "path must be a relative ASCII game path to a .usm file, under {PATH_LIMIT} bytes"
        )));
    }
    Ok(Some(text.into()))
}

/// `ctx.game.video`: whether the rules changed.
pub(crate) fn apply(
    videos: &mut Arc<Videos>,
    when_table: &Table,
    value: Value,
) -> mlua::Result<bool> {
    // Both checked before anything changes.
    let when = when(when_table)?;
    let path = path(value)?;
    let at = videos.iter().position(|video| video.when == when);
    if path.is_none() && at.is_none() {
        return Ok(false);
    }
    if at.is_none() && videos.len() >= RULE_LIMIT {
        return Err(error("rule limit reached (1000)".into()));
    }
    let videos = Arc::make_mut(videos);
    if let Some(at) = at {
        videos.remove(at);
    }
    // At the end: the last call wins.
    if let Some(path) = path {
        videos.push(Video { when, path });
    }
    Ok(true)
}

impl Vm {
    /// Adds `ctx.game.video`.
    pub(crate) fn video_call(&self, game: &Table) -> mlua::Result<()> {
        let videos = self.video.clone();
        let dirty = self.dirty.clone();
        game.set(
            "video",
            self.lua
                .create_function(move |_, (when_table, value): (Table, Value)| {
                    if apply(&mut videos.borrow_mut(), &when_table, value)? {
                        dirty.set(true);
                    }
                    Ok(())
                })?,
        )
    }
}
