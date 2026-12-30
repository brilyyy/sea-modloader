//! `ctx.game.rule`: the rules of each mod and which value wins. Plain data: the game hook reads
//! the published snapshot and never waits for Luau.

use crate::{shared::Shared, vm::Vm};
use mlua::{Table, Value};
use std::sync::Arc;

const RULE_LIMIT: usize = 1_000;

/// What a `set` key accepts. All end up as a number in the match record.
enum Kind {
    Number(u32, u32),
    /// The value is the index of the name.
    Names(&'static [&'static str]),
    Bool,
}

/// The keys of the match record. The kit keys follow them.
pub const SETTINGS: usize = 14;
const KEYS: usize = SETTINGS + 4;
const STADIUM_LAST: u32 = 65_532;

/// The `set` keys. [`Decided`] has one place for each, in this order.
pub const GAME_KEYS: [&str; KEYS] = [
    "stadium",
    "time",
    "weather",
    "season",
    "grass",
    "pitch",
    "minutes",
    "level",
    "injuries",
    "extra_time",
    "penalties",
    "substitutions",
    "home_condition",
    "away_condition",
    "home_kit",
    "away_kit",
    "home_gk_kit",
    "away_gk_kit",
];

const SEASONS: &[&str] = &["summer", "winter"];
const TIMES: &[&str] = &["day", "night"];

const KINDS: [Kind; KEYS] = [
    Kind::Number(1, STADIUM_LAST),
    Kind::Names(TIMES),
    // `sea-core` turns the name into the game's weather and variant.
    Kind::Names(&["fine", "rain", "snow", "cloudy", "rain_later", "snow_later"]),
    Kind::Names(SEASONS),
    Kind::Number(0, 2),
    Kind::Number(0, 2),
    Kind::Number(1, 30),
    Kind::Number(0, 6),
    Kind::Bool,
    Kind::Bool,
    Kind::Bool,
    Kind::Number(0, 6),
    Kind::Number(0, 4),
    Kind::Number(0, 4),
    Kind::Number(1, 9),
    Kind::Number(1, 9),
    Kind::Number(1, 9),
    Kind::Number(1, 9),
];

/// Places in [`GAME_KEYS`] and values in [`KINDS`] of the snow rule.
const WEATHER: usize = 2;
const SEASON: usize = 3;
const SNOW: u32 = 2;
const SNOW_LATER: u32 = 5;
const WINTER: u32 = 1;

/// `when` keys and what they accept: team ids are 18 bits, `ffff` is no tournament.
const WHEN: [(&str, Kind); 9] = [
    ("home", Kind::Number(0, 0x3fffe)),
    ("away", Kind::Number(0, 0x3fffe)),
    ("tournament", Kind::Number(0, 0xfffe)),
    ("stadium", Kind::Number(0, STADIUM_LAST)),
    ("season", Kind::Names(SEASONS)),
    ("stage", Kind::Number(0, 0xfff)),
    ("competition", Kind::Bool),
    ("choice", Kind::Names(&CHOICES)),
    ("time", Kind::Names(TIMES)),
];

/// What the stadium menu says, as in [`Committed::choice`].
pub const CHOICES: [&str; 3] = ["home", "random", "fixed"];

/// In the order of [`WHEN`].
type When = [Option<u32>; 9];

/// One `ctx.game.rule` call: the matches it is for and what it sets.
#[derive(Clone)]
pub(crate) struct Rule {
    when: When,
    set: [Option<u32>; KEYS],
}

pub(crate) type Rules = Vec<Rule>;

/// The match as the game committed it.
#[derive(Clone, Copy, Debug)]
pub struct Committed {
    pub home: u32,
    pub away: u32,
    pub tournament: Option<u32>,
    pub stadium: u32,
    /// 0 summer, 1 winter, anything else is random or unknown.
    pub season: u32,
    /// The round code of a competition match, as in `match_info`.
    pub stage: Option<u32>,
    /// The stadium menu, a place in [`CHOICES`]; anything else is unset.
    pub choice: u32,
    /// 0 day, 1 night, anything else is random or unknown.
    pub time: u32,
}

/// Per setting, the value to use and the mod that asked for it.
pub type Decided = [Option<(u32, Arc<str>)>; KEYS];

impl Rule {
    fn matches(&self, m: &Committed) -> bool {
        let values = [
            Some(m.home),
            Some(m.away),
            m.tournament,
            Some(m.stadium),
            Some(m.season),
            m.stage,
            // Not the tournament: an exhibition of two clubs of one league has that league's id.
            Some(u32::from(m.stage.is_some())),
            Some(m.choice),
            Some(m.time),
        ];
        self.when
            .iter()
            .zip(values)
            .all(|(want, value)| want.is_none() || *want == value)
    }
}

/// `mods` in mod order: the first mod wins, and inside a mod the last call.
pub(crate) fn decide(mods: &[(Arc<str>, Arc<Rules>)], m: &Committed) -> Decided {
    let mut decided = Decided::default();
    for (id, rules) in mods {
        for rule in rules.iter().rev().filter(|rule| rule.matches(m)) {
            for (to, value) in decided.iter_mut().zip(rule.set) {
                if to.is_none() {
                    *to = value.map(|value| (value, id.clone()));
                }
            }
        }
    }
    decided
}

impl Shared {
    pub(crate) fn decide(&self, m: &Committed) -> Decided {
        decide(&self.published.load().game, m)
    }
}

fn error(message: String) -> mlua::Error {
    mlua::Error::runtime(format!("game.rule: {message}"))
}

fn integer(value: &Value) -> Option<i64> {
    match *value {
        Value::Integer(n) => Some(n),
        Value::Number(n) if n.fract() == 0.0 => Some(n as i64),
        _ => None,
    }
}

fn number(key: &str, value: &Value, min: u32, max: u32) -> mlua::Result<u32> {
    integer(value)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| error(format!("{key} must be an integer from {min} to {max}")))
}

/// Every pair of `table`, its key being one of `keys`: the key's place and the value.
fn pairs(table: &Table, name: &str, keys: &[&str]) -> mlua::Result<Vec<(usize, Value)>> {
    table
        .pairs::<Value, Value>()
        .map(|pair| {
            let (key, value) = pair?;
            let key = match &key {
                Value::String(key) => key.to_string_lossy(),
                other => other.type_name().into(),
            };
            let at = keys.iter().position(|&known| known == key);
            let at = at.ok_or_else(|| error(format!("unknown key {key:?} in {name}")))?;
            Ok((at, value))
        })
        .collect()
}

/// The number that stands for `value` in the match record or in [`decide`].
fn accept(key: &str, value: Value, kind: &Kind) -> mlua::Result<u32> {
    match *kind {
        Kind::Number(min, max) => number(key, &value, min, max),
        Kind::Bool => match value {
            Value::Boolean(on) => Ok(u32::from(on)),
            _ => Err(error(format!("{key} must be true or false"))),
        },
        Kind::Names(names) => {
            let name = match &value {
                Value::String(name) => Some(name.to_string_lossy()),
                _ => None,
            };
            name.and_then(|name| names.iter().position(|&known| known == name))
                .map(|at| at as u32)
                .ok_or_else(|| error(format!("{key} must be one of {}", names.join(", "))))
        }
    }
}

fn when(table: &Table) -> mlua::Result<When> {
    let mut when = When::default();
    let keys = WHEN.each_ref().map(|(key, _)| *key);
    for (at, value) in pairs(table, "when", &keys)? {
        let (key, kind) = &WHEN[at];
        when[at] = Some(accept(key, value, kind)?);
    }
    Ok(when)
}

fn set(table: &Table) -> mlua::Result<[Option<u32>; KEYS]> {
    let mut set = [None; KEYS];
    for (at, value) in pairs(table, "set", &GAME_KEYS)? {
        let key = GAME_KEYS[at];
        set[at] = Some(accept(key, value, &KINDS[at])?);
    }
    // The game has snow only in winter.
    if matches!(set[WEATHER], Some(SNOW | SNOW_LATER)) {
        if set[SEASON].is_some_and(|season| season != WINTER) {
            return Err(error("season must be winter with weather snow".into()));
        }
        set[SEASON] = Some(WINTER);
    }
    Ok(set)
}

/// Puts the rule for `when` in place of an earlier one; without `set`, only removes that one.
/// Returns whether the rules changed.
fn replace(
    rules: &mut Arc<Rules>,
    when: When,
    set: Option<[Option<u32>; KEYS]>,
) -> mlua::Result<bool> {
    let at = rules.iter().position(|rule| rule.when == when);
    if set.is_some() && at.is_none() && rules.len() >= RULE_LIMIT {
        return Err(error("rule limit reached (1000)".into()));
    }
    if set.is_none() && at.is_none() {
        return Ok(false);
    }
    let rules = Arc::make_mut(rules);
    if let Some(at) = at {
        rules.remove(at);
    }
    // At the end: the last call wins.
    if let Some(set) = set {
        rules.push(Rule { when, set });
    }
    Ok(true)
}

/// `ctx.game.rule`: whether the rules changed.
pub(crate) fn apply(
    rules: &mut Arc<Rules>,
    when_table: &Table,
    set_table: Option<&Table>,
) -> mlua::Result<bool> {
    // Both checked before anything changes.
    let when = when(when_table)?;
    let set = set_table.map(set).transpose()?;
    replace(rules, when, set)
}

impl Vm {
    /// Adds `ctx.game`.
    pub(crate) fn game(&self, api: &Table) -> mlua::Result<()> {
        let rules = self.game.clone();
        let dirty = self.dirty.clone();
        let game = self.lua.create_table()?;
        game.set(
            "rule",
            self.lua.create_function(
                move |_, (when_table, set_table): (Table, Option<Table>)| {
                    if apply(&mut rules.borrow_mut(), &when_table, set_table.as_ref())? {
                        dirty.set(true);
                    }
                    Ok(())
                },
            )?,
        )?;
        self.camera_call(&game)?;
        self.uniform_call(&game)?;
        self.video_call(&game)?;
        api.set("game", game)
    }
}
