//! What the game side tells scripts.

/// A file the game loaded.
#[derive(Debug)]
pub struct Event {
    pub path: String,
    pub len: u64,
    pub replaced: bool,
}

/// What is known about the chosen match. `None` is unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchInfo {
    pub home: Option<u32>,
    pub away: Option<u32>,
    pub tournament: Option<u16>,
    pub stadium: Option<u32>,
    pub leg: Option<u32>,
    pub stage: Option<u32>,
    /// The conditions of the match, named as the keys of `ctx.game.rule`.
    pub season: Option<&'static str>,
    pub time: Option<&'static str>,
    pub weather: Option<&'static str>,
    /// Grass length (0 long, 1 normal, 2 short) and pitch condition (0 dry, 1 normal, 2 wet).
    pub grass: Option<u32>,
    pub pitch: Option<u32>,
    /// Kit numbers from 1.
    pub home_kit: Option<u32>,
    pub away_kit: Option<u32>,
    pub home_gk_kit: Option<u32>,
    pub away_gk_kit: Option<u32>,
}

/// The score and the clock of the running match. All `None` is no match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub home: Option<u32>,
    pub away: Option<u32>,
    pub home_penalties: Option<u32>,
    pub away_penalties: Option<u32>,
    pub period: Option<&'static str>,
    pub minute: Option<u32>,
}
