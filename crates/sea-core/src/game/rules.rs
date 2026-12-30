//! What `ctx.game.rule` writes into the match record M and its copy S = M+70.
#![forbid(unsafe_code)]

use super::record;
use sea_script::{Committed, Decided, GAME_KEYS, SETTINGS};

/// Bytes of M read for a commit: up to the away team.
pub const IMAGE: usize = 0x7cc;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    /// In M.
    offset: usize,
    width: usize,
}

const fn at(offset: usize, width: usize) -> Target {
    Target { offset, width }
}

struct Field {
    /// Where the value goes: the menu field first, then the copy that the match reads.
    targets: &'static [Target],
    /// The values that may be there before (random tokens included).
    min: u32,
    max: u32,
}

const fn field(targets: &'static [Target], min: u32, max: u32) -> Field {
    Field { targets, min, max }
}

/// In the order of `GAME_KEYS`.
#[rustfmt::skip]
const FIELDS: [Field; SETTINGS] = [
    field(&[at(0x70, 4), at(0x34, 2)], 1, 65_532),    // stadium: S+0, choice
    field(&[at(0x38, 4), at(0x74, 4)], 0, 3),         // time
    field(&[at(0x3c, 4), at(0x78, 4)], 0, 3),         // weather
    field(&[at(0x44, 4), at(0x7c, 4)], 0, 3),         // season
    field(&[at(0x48, 4), at(0xe4, 4)], 0, 3),         // grass
    field(&[at(0x4c, 4), at(0xe8, 4)], 0, 3),         // pitch
    field(&[at(0x1c, 1)], 1, 30),                     // minutes
    field(&[at(0x18, 4)], 0, 6),                      // level
    field(&[at(0x1d, 1)], 0, 1),                      // injuries
    field(&[at(0x2c, 1)], 0, 1),                      // extra_time
    field(&[at(0x2f, 1)], 0, 1),                      // penalties
    field(&[at(0x31, 1)], 0, 6),                      // substitutions
    field(&[at(0x130, 4)], 0, 4),                     // home_condition
    field(&[at(0x134, 4)], 0, 4),                     // away_condition
];

/// The stadium choice may hold a token (random, home ground): any value.
const CHOICE: Target = at(record::STADIUM_CHOICE, 2);
/// Indexes into [`FIELDS`].
const STADIUM: usize = 0;
const TIME: usize = 1;
const WEATHER: usize = 2;
const SEASON: usize = 3;
const FIXED: u32 = 2;
const SNOW: u32 = 2;
const WINTER: u32 = 1;
/// The game's weather and variant for each name `weather` accepts, in the same order: fine, rain,
/// snow, cloudy, rain_later, snow_later. The game's own weather roll (0154f670) produces all but the last,
/// which passes the same checks for later rain.
const WEATHERS: [(u32, u32); 6] = [(0, 0), (1, 2), (SNOW, 2), (1, 0), (1, 1), (SNOW, 1)];
/// The season as the menu has it. S still holds its reset value at the first commit.
const SEASON_CHOICE: Target = at(0x44, 4);
/// The rain or snow variant, which only M has.
const VARIANT: Target = at(record::WEATHER_VARIANT, 4);

fn get(m: &[u8; IMAGE], Target { offset, width }: Target) -> u32 {
    let mut bytes = [0; 4];
    bytes[..width].copy_from_slice(&m[offset..offset + width]);
    u32::from_le_bytes(bytes)
}

/// The match the game committed, `None` unless both teams are set. The game commits twice per Kick
/// Off and the first time S still holds an old stadium, so the stadium is the menu's choice.
pub fn committed(m: &[u8; IMAGE]) -> Option<Committed> {
    let team = |offset| record::team_id(get(m, at(offset, 4)));
    let [home, away] = record::TEAMS;
    // The places in `sea_script::CHOICES`. The meaning of the two tokens comes from static analysis.
    let choice = match get(m, CHOICE) {
        0xfffd => 0,
        0xfffe => 1,
        0xffff => 3,
        _ => FIXED,
    };
    Some(Committed {
        home: team(home)?,
        away: team(away)?,
        tournament: Some(get(m, at(record::TOURNAMENT, 2))).filter(|&id| id != 0xffff),
        stadium: match get(m, CHOICE) {
            // Random, home ground or unset: only S has an id.
            0xfffd..=0xffff => get(m, at(record::SETTINGS_COPY, 4)),
            choice => choice,
        },
        season: get(m, SEASON_CHOICE),
        stage: Some(get(m, at(record::STAGE, 4))).filter(|&stage| stage != record::NO_STAGE),
        choice,
        // The menu, as with the season.
        time: get(m, FIELDS[TIME].targets[0]),
    })
}

/// `[sea.probe] pretend`: a match without a stage is no competition match and gets these.
pub fn pretend(m: &mut Committed, pretend: Option<(u16, u32)>) {
    if let Some((tournament, stage)) = pretend
        && m.stage.is_none()
    {
        m.tournament = Some(tournament.into());
        m.stage = Some(stage);
    }
}

/// The stadium, its menu choice, the season and the time a rule replaced. Later commits of the same match see the rule's values,
/// but `when` means the game's.
pub struct Replaced {
    teams: [u32; 2],
    /// The game's value and the one the rule put there.
    stadium: Option<(u32, u32)>,
    /// The menu's choice: the stadium rule writes a fixed one over it.
    choice: u32,
    season: Option<(u32, u32)>,
    time: Option<(u32, u32)>,
}

impl Replaced {
    pub fn new(m: &Committed, decided: &Decided) -> Option<Self> {
        let pair = |index: usize, game| decided[index].as_ref().map(|(rule, _)| (game, *rule));
        let replaced = Self {
            teams: [m.home, m.away],
            stadium: pair(STADIUM, m.stadium),
            choice: m.choice,
            season: pair(SEASON, m.season),
            time: pair(TIME, m.time),
        };
        let any = [replaced.stadium, replaced.season, replaced.time];
        any.iter().any(Option::is_some).then_some(replaced)
    }

    pub fn restore(&self, m: &mut Committed) {
        if self.teams != [m.home, m.away] {
            return;
        }
        if m.choice == FIXED && self.stadium.is_some_and(|(_, rule)| m.stadium == rule) {
            m.choice = self.choice;
        }
        for (value, pair) in [
            (&mut m.stadium, self.stadium),
            (&mut m.season, self.season),
            (&mut m.time, self.time),
        ] {
            if let Some((game, rule)) = pair
                && *value == rule
            {
                *value = game;
            }
        }
    }
}

/// One field of M to overwrite: the first `width` bytes of `bytes`.
pub struct Write {
    pub offset: usize,
    pub width: usize,
    pub bytes: [u8; 4],
}

#[derive(Default)]
pub struct Plan {
    pub writes: Vec<Write>,
    /// `name old->new (mod)`, for the log.
    pub changes: Vec<String>,
}

/// The writes that bring `m` to `decided`. An error means that nothing may be written.
pub fn plan(m: &[u8; IMAGE], decided: &Decided) -> Result<Plan, String> {
    let mut decided = decided.clone();
    let mut plan = Plan::default();
    drop_snow_outside_winter(m, &mut decided, &mut plan.changes);
    // The kit keys are not in the record copies: `kits` handles them.
    for (index, setting) in decided.iter().take(SETTINGS).enumerate() {
        if let Some((value, id)) = setting {
            plan_setting(m, index, *value, id, &mut plan)?;
        }
    }
    Ok(plan)
}

/// Each setting is decided on its own, so two rules can ask for snow in summer: one is dropped.
fn drop_snow_outside_winter(m: &[u8; IMAGE], decided: &mut Decided, changes: &mut Vec<String>) {
    // S is what the match reads. A rule's weather is a place in `WEATHERS`.
    let weather = decided[WEATHER].as_ref().map_or_else(
        || get(m, FIELDS[WEATHER].targets[1]),
        |(value, _)| WEATHERS[*value as usize].0,
    );
    let season = decided[SEASON]
        .as_ref()
        .map_or_else(|| get(m, FIELDS[SEASON].targets[1]), |(value, _)| *value);
    if weather != SNOW || season == WINTER {
        return;
    }
    let index = if decided[WEATHER].is_some() {
        WEATHER
    } else {
        SEASON
    };
    if let Some((_, id)) = decided[index].take() {
        changes.push(format!(
            "{} of {id} ignored: snow needs winter",
            GAME_KEYS[index]
        ));
    }
}

/// Adds the writes and the log entry of one decided setting.
fn plan_setting(
    m: &[u8; IMAGE],
    index: usize,
    value: u32,
    id: &str,
    plan: &mut Plan,
) -> Result<(), String> {
    /// One place to write and what may be there before.
    struct Wanted {
        target: Target,
        value: u32,
        min: u32,
        max: u32,
    }
    let (value, variant) = match index {
        WEATHER => {
            let (weather, variant) = WEATHERS[value as usize];
            (weather, Some(variant))
        }
        _ => (value, None),
    };
    let Field { targets, min, max } = FIELDS[index];
    let targets = targets.iter().map(|&target| Wanted {
        target,
        value,
        min,
        max,
    });
    let variant = variant.map(|value| Wanted {
        target: VARIANT,
        value,
        min: 0,
        max: 2,
    });
    // The first value that changes, and the variant, for the log.
    let mut first_change = None;
    let mut variant_change = None;
    for Wanted {
        target,
        value,
        min,
        max,
    } in targets.chain(variant)
    {
        let current = get(m, target);
        if target != CHOICE && !(min..=max).contains(&current) {
            return Err(format!(
                "{} has an unexpected value {current} at M+{:x}",
                GAME_KEYS[index], target.offset
            ));
        }
        if current != value {
            if target == VARIANT {
                variant_change = Some(format!("weather variant {current}->{value}"));
            } else {
                first_change.get_or_insert(format!("{} {current}->{value}", GAME_KEYS[index]));
            }
            plan.writes.push(Write {
                offset: target.offset,
                width: target.width,
                bytes: value.to_le_bytes(),
            });
        }
    }
    let changed: Vec<_> = first_change.into_iter().chain(variant_change).collect();
    if !changed.is_empty() {
        plan.changes
            .push(format!("{} ({id})", changed.join(" and ")));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
