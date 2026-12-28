//! The `score` event and the probe's state line, from one poll of the clock and the goals.
//! `poll` takes the samples.
#![forbid(unsafe_code)]

use sea_script::Score;
use sea_sdk::abi::PERIODS;
use std::{fmt, time::Duration};

/// Plausible values of `State::clock`.
const CLOCK: std::ops::RangeInclusive<f32> = 0.0..=216_000.0;

/// One poll of the clock object (P in the log) and the match data (X). 0 means a null or unreadable
/// pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub clock_object: usize,
    pub phase: Option<u32>,
    /// Game time of this period, in 1/60 game second.
    pub clock: Option<f32>,
    pub match_data: usize,
    /// `[[O+bd20]+10]+8 == X`, when both are non-null.
    pub cross: Option<bool>,
    /// Per side, periods 0..=8. None: not read, or the hash was wrong.
    pub goals: [[Option<u32>; 9]; 2],
}

/// The match minute at which the clock of this phase starts, for phases 0..=7.
fn first_minute(phase: u32) -> u32 {
    match phase {
        2 | 3 => 45,
        4 | 5 => 90,
        6 | 7 => 105,
        _ => 0,
    }
}

/// The next `score` event, if this sample is complete and differs from `last`.
pub fn update(last: &mut Score, state: &State) -> Option<Score> {
    let next = state.score()?;
    (next != *last).then(|| {
        *last = next;
        next
    })
}

impl State {
    /// A line is due on a change of pointers, phase or goals, and once a minute inside a match.
    pub fn due(&self, last: Option<&State>, since: Duration) -> bool {
        let key = |s: &State| (s.clock_object, s.phase, s.match_data, s.cross, s.goals);
        last.is_none_or(|last| key(last) != key(self))
            || (self.clock_object != 0 && since >= Duration::from_secs(60))
    }

    /// No match is all `None`; an incomplete sample is no score at all.
    pub(super) fn score(&self) -> Option<Score> {
        if self.clock_object == 0 || self.match_data == 0 {
            return Some(Score::default());
        }
        let phase = self.phase.filter(|&phase| phase <= 10)?;
        let clock = self.clock.filter(|t| CLOCK.contains(t))?;
        let mut goals = [[0; 9]; 2];
        for (side, read) in goals.iter_mut().zip(&self.goals) {
            for (goals, read) in side.iter_mut().zip(read) {
                *goals = (*read)?;
            }
        }
        let [home, away] = goals.map(|side| side[..8].iter().sum());
        let shoot_out = phase == 9 || (phase == 10 && (goals[0][8] | goals[1][8]) != 0);
        Some(Score {
            home: Some(home),
            away: Some(away),
            home_penalties: shoot_out.then_some(goals[0][8]),
            away_penalties: shoot_out.then_some(goals[1][8]),
            period: Some(PERIODS[phase as usize]),
            minute: (1..=7)
                .contains(&phase)
                .then(|| clock as u32 / 3600 + first_minute(phase)),
        })
    }

    fn clock(&self) -> String {
        let Some(t) = self.clock else {
            return "-".into();
        };
        if !CLOCK.contains(&t) {
            return format!("?(t={t})");
        }
        // Phases 8..=10 are 90 or 120 by a flag the probe does not read: `~`.
        let (base, unsure) = match self.phase {
            Some(8..=10) => (90, "~"),
            phase => (phase.map_or(0, first_minute), ""),
        };
        let t = t as u32;
        format!("{}:{:02}{unsure}", t / 3600 + base, t / 60 % 60)
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.clock_object == 0 {
            f.write_str("P=null")?;
        } else {
            write!(f, "P={:#x} phase=", self.clock_object)?;
            match self.phase {
                Some(phase) if phase <= 10 => write!(f, "{phase}")?,
                Some(phase) => write!(f, "{phase}!")?,
                None => f.write_str("-")?,
            }
            write!(f, " clock={}", self.clock())?;
        }
        if self.match_data == 0 {
            return f.write_str(" X=null");
        }
        let cross = match self.cross {
            Some(true) => "ok",
            Some(false) => "differs",
            None => "-",
        };
        write!(f, " X={:#x} cross={cross}", self.match_data)?;
        for (side, goals) in self.goals.iter().enumerate() {
            write!(f, " goals{side}=")?;
            for (period, goals) in goals.iter().enumerate() {
                f.write_str(if period == 0 { "[" } else { "," })?;
                match goals {
                    Some(n) if *n <= 255 => write!(f, "{n}")?,
                    Some(n) => write!(f, "{n}!")?,
                    None => f.write_str("-")?,
                }
            }
            f.write_str("]")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
