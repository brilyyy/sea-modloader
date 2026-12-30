//! Turns copies of the match record into `match_info` states. `match_hooks` takes the copies.

use super::record;
use sea_script::MatchInfo;
use std::fmt;

/// A team word of the record, as the probe shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Team(pub u32);

#[derive(Debug, PartialEq, Eq)]
struct TeamParts {
    index: u32,
    key: u32,
    id: u32,
}

impl Team {
    fn decode(self) -> TeamParts {
        TeamParts {
            index: self.0 & 0x3fff,
            key: self.0 >> 14,
            id: (self.0 >> 14) & 0x1ffff,
        }
    }
}

impl fmt::Display for Team {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let TeamParts { index, key, id } = self.decode();
        write!(f, "raw={:#010x} index={index} key={key} id={id}", self.0)
    }
}

/// The game mode, which only the probe reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mode {
    pub index: u32,
    /// What the game's table makes of `index`.
    pub mapped: u32,
}

/// The fields of the match record that Sea reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub teams: [u32; 2],
    pub match_id: u16,
    pub tournament: u16,
    pub leg: u32,
    pub stage: u32,
    pub choice: u16,
    pub stadium: u32,
    /// Time, weather and season of S, then the weather variant.
    pub conditions: [u32; 4],
    /// Grass length and pitch condition of S.
    pub ground: [u32; 2],
    /// The uniform keys: home, away, then the two goalkeepers.
    pub kits: [u32; 4],
    pub mode: Option<Mode>,
}

impl fmt::Display for Snapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mode = self.mode.unwrap_or_default();
        write!(
            f,
            "team0=[{}] team1=[{}] match_id={} tournament={} leg={} +10={:#x} choice={} stadium={} mode_index={} mode={}",
            Team(self.teams[0]),
            Team(self.teams[1]),
            self.match_id,
            self.tournament,
            self.leg,
            self.stage,
            self.choice,
            self.stadium,
            mode.index,
            mode.mapped
        )
    }
}

/// Which hooked function the record was copied after.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Site {
    Team,
    Settings,
    Reset,
}

/// Turns record snapshots into `match_info` states.
#[derive(Default)]
pub struct Tracker {
    /// `[sea.probe] pretend`: what a match without a stage is reported as.
    pub pretend: Option<(u16, u32)>,
    teams: [Option<u32>; 2],
    /// The stadium settings were copied for these teams.
    settled: bool,
    last: MatchInfo,
}

impl Tracker {
    pub fn update(&mut self, site: Site, s: &Snapshot) -> Option<MatchInfo> {
        let teams = team_ids(s);
        if site == Site::Reset || teams != self.teams {
            self.settled = false;
        }
        self.teams = teams;
        self.settled |= site == Site::Settings;
        let mut next = match teams {
            [Some(home), Some(away)] => {
                // 0xfffd and up are not a stadium id: home ground, random, none.
                let known = if s.choice < 0xfffd {
                    s.stadium == u32::from(s.choice)
                } else {
                    self.settled
                };
                let [time, weather, season, variant] = s.conditions;
                MatchInfo {
                    home: Some(home),
                    away: Some(away),
                    tournament: Some(s.tournament).filter(|&id| id != u16::MAX),
                    stadium: Some(s.stadium).filter(|&id| known && id != 0xffff && id != u32::MAX),
                    season: named(&["summer", "winter"], season).filter(|_| known),
                    time: named(&["day", "night"], time).filter(|_| known),
                    weather: match weather {
                        // Variant 1 is dry at Kick Off; it may start to rain or snow at a later period.
                        1 if variant < 2 => Some("cloudy"),
                        2 if variant == 1 => Some("cloudy"),
                        _ => named(&["fine", "rain", "snow"], weather),
                    }
                    .filter(|_| known),
                    // 3 is "random" and up is unset.
                    grass: Some(s.ground[0]).filter(|&v| known && v < 3),
                    pitch: Some(s.ground[1]).filter(|&v| known && v < 3),
                    // The reset values of the schedule fields.
                    leg: Some(s.leg).filter(|&leg| leg != 3),
                    stage: Some(s.stage).filter(|&stage| stage != record::NO_STAGE),
                    ..with_kits(MatchInfo::default(), s.kits)
                }
            }
            [None, None] => MatchInfo::default(),
            _ => return None,
        };
        if let Some((tournament, stage)) = self.pretend
            && next.home.is_some()
            && next.stage.is_none()
        {
            next.tournament = Some(tournament);
            next.stage = Some(stage);
        }
        self.changed(next)
    }

    /// The kit keys follow the menu, where no hook runs: polled. Everything else stays as the
    /// hooks saw it, and nothing happens unless the record still has their teams.
    pub fn kits(&mut self, s: &Snapshot) -> Option<MatchInfo> {
        if self.last.home.is_none() || team_ids(s) != self.teams {
            return None;
        }
        self.changed(with_kits(self.last, s.kits))
    }

    fn changed(&mut self, next: MatchInfo) -> Option<MatchInfo> {
        (next != self.last).then(|| {
            self.last = next;
            next
        })
    }
}

/// The name of a setting, `None` for random and unknown values.
fn named(names: &[&'static str], value: u32) -> Option<&'static str> {
    names.get(usize::try_from(value).ok()?).copied()
}

fn team_ids(s: &Snapshot) -> [Option<u32>; 2] {
    s.teams.map(record::team_id)
}

fn with_kits(info: MatchInfo, keys: [u32; 4]) -> MatchInfo {
    // Outfield and goalkeeper reset keys; ordinals are 0..=8.
    let number = |key: u32| {
        let ordinal = key & 0x7f;
        (key != 0xffff_c000 && key != 0xffff_c080 && ordinal < 9).then_some(ordinal + 1)
    };
    let [home_kit, away_kit, home_gk_kit, away_gk_kit] = keys.map(number);
    MatchInfo {
        home_kit,
        away_kit,
        home_gk_kit,
        away_gk_kit,
        ..info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_word() {
        let parts = |index, key, id| TeamParts { index, key, id };
        assert_eq!(Team(0xffff_ffff).decode(), parts(0x3fff, 0x3ffff, 0x1ffff));
        assert_eq!(Team(0x8000_4002).decode(), parts(2, 0x20001, 1));
        assert_eq!(Team(0).decode(), parts(0, 0, 0));
    }

    const NONE: u32 = u32::MAX;
    const NO_ID: u16 = u16::MAX;

    const RESET_KITS: [u32; 4] = [0xffff_c000, 0xffff_c000, 0xffff_c080, 0xffff_c080];

    fn snap(home: u32, away: u32, tournament: u16, choice: u16, stadium: u32) -> Snapshot {
        let raw = |id: u32| if id == NONE { NONE } else { id << 14 | 0x3ffd };
        Snapshot {
            teams: [raw(home), raw(away)],
            tournament,
            choice,
            stadium,
            leg: 3,
            stage: record::NO_STAGE,
            conditions: [u32::MAX; 4],
            ground: [u32::MAX; 2],
            kits: RESET_KITS,
            ..Snapshot::default()
        }
    }

    fn info(tournament: Option<u16>, stadium: Option<u32>) -> Option<MatchInfo> {
        Some(MatchInfo {
            home: Some(101),
            away: Some(107),
            tournament,
            stadium,
            ..MatchInfo::default()
        })
    }

    #[test]
    fn conditions() {
        let read = |conditions| {
            let s = Snapshot {
                conditions,
                ..snap(101, 107, 17, 54, 54)
            };
            let m = Tracker::default().update(Site::Settings, &s).unwrap();
            (m.time, m.weather, m.season)
        };
        let all = |t, w, s| (Some(t), Some(w), Some(s));
        assert_eq!(read([0, 0, 0, 2]), all("day", "fine", "summer"));
        assert_eq!(read([1, 1, 1, 0]), all("night", "cloudy", "winter"));
        assert_eq!(read([1, 1, 1, 1]), all("night", "cloudy", "winter"));
        assert_eq!(read([1, 1, 1, 2]), all("night", "rain", "winter"));
        assert_eq!(read([0, 2, 1, 2]), all("day", "snow", "winter"));
        assert_eq!(read([2, 3, 2, 0]), (None, None, None));
        // A change of the weather alone is an event.
        let mut t = Tracker::default();
        let mut s = snap(101, 107, 17, 54, 54);
        t.update(Site::Settings, &s);
        s.conditions[1] = 0;
        assert_eq!(t.update(Site::Settings, &s).unwrap().weather, Some("fine"));
        // Not before the settings are the match's.
        let s = Snapshot {
            conditions: [0; 4],
            ..snap(101, 107, 17, 54, 29)
        };
        let m = Tracker::default().update(Site::Team, &s).unwrap();
        assert_eq!((m.time, m.weather, m.season), (None, None, None));
    }

    #[test]
    fn schedule_and_kits() {
        use Site::{Reset, Settings};
        let mut t = Tracker::default();
        let mut s = snap(101, 107, 17, 54, 54);
        assert_eq!(t.kits(&s), None);
        let first = t.update(Settings, &s).unwrap();
        assert_eq!((first.leg, first.stage, first.home_kit), (None, None, None));
        // The menu picks the kits: seen by the poll alone.
        s.kits = [101 << 14, 107 << 14 | 1, 101 << 14 | 0x80 | 2, 0xffff_c080];
        let kits = t.kits(&s).unwrap();
        assert_eq!(
            kits,
            MatchInfo {
                home_kit: Some(1),
                away_kit: Some(2),
                home_gk_kit: Some(3),
                ..first
            }
        );
        assert_eq!(t.kits(&s), None);
        // Teams the hooks have not seen yet, or a special ordinal.
        assert_eq!(t.kits(&Snapshot { teams: [0, 0], ..s }), None);
        s.kits[0] = 101 << 14 | 9;
        assert_eq!(t.kits(&s).unwrap().home_kit, None);
        // A league match day 0 of leg 0 is not "unknown".
        (s.leg, s.stage) = (0, 0);
        let next = t.update(Settings, &s).unwrap();
        assert_eq!((next.leg, next.stage), (Some(0), Some(0)));
        assert_eq!(
            t.update(Reset, &snap(NONE, NONE, NO_ID, NO_ID, 29)),
            Some(MatchInfo::default())
        );
        assert_eq!(t.kits(&s), None);
    }

    #[test]
    fn pretend() {
        use Site::{Reset, Settings, Team};
        let mut t = Tracker {
            pretend: Some((4, 53)),
            ..Tracker::default()
        };
        let empty = snap(NONE, NONE, NO_ID, NO_ID, 29);
        assert_eq!(t.update(Reset, &empty), None);
        let of = |m: MatchInfo| (m.tournament, m.stage);
        // With or without a tournament of its own.
        for (site, tournament) in [(Team, NO_ID), (Settings, 17)] {
            let s = snap(101, 107, tournament, 54, 54);
            if let Some(info) = t.update(site, &s) {
                assert_eq!(of(info), (Some(4), Some(53)));
            }
        }
        assert_eq!(of(t.last), (Some(4), Some(53)));
        // A competition match keeps its own.
        let real = Snapshot {
            stage: 0,
            ..snap(101, 107, 17, 54, 54)
        };
        assert_eq!(of(t.update(Settings, &real).unwrap()), (Some(17), Some(0)));
        assert_eq!(t.update(Reset, &empty), Some(MatchInfo::default()));
    }

    #[test]
    fn game_sequences() {
        use Site::{Reset, Settings, Team};
        let empty = snap(NONE, NONE, NO_ID, NO_ID, 29);
        for tournament in [17, NO_ID] {
            let known = (tournament != NO_ID).then_some(tournament);
            let mut t = Tracker::default();
            assert_eq!(t.update(Reset, &empty), None);
            let one = snap(101, NONE, NO_ID, NO_ID, 29);
            assert_eq!(t.update(Team, &one), None);
            let both = snap(101, 107, NO_ID, NO_ID, 29);
            assert_eq!(t.update(Team, &both), info(None, None));
            let stale = snap(101, 107, tournament, 54, 29);
            let first = t.update(Settings, &stale);
            assert_eq!(first, known.and_then(|id| info(Some(id), None)));
            let done = snap(101, 107, tournament, 54, 54);
            assert_eq!(t.update(Settings, &done), info(known, Some(54)));
            // Rematch.
            assert_eq!(t.update(Settings, &done), None);
            assert_eq!(t.update(Reset, &empty), Some(MatchInfo::default()));
            assert_eq!(t.update(Reset, &empty), None);
            assert_eq!(t.update(Team, &both), info(None, None));
        }
    }

    #[test]
    fn stale_stadium_and_team_changes() {
        use Site::{Settings, Team};
        for choice in [54, 0xfffd, 0xfffe] {
            let mut t = Tracker::default();
            let s = snap(101, 107, NO_ID, choice, 29);
            assert_eq!(t.update(Team, &s), info(None, None), "{choice:#x}");
        }
        for choice in [0xfffd, 0xfffe, NO_ID] {
            let mut t = Tracker::default();
            let s = snap(101, 107, 17, choice, 55);
            assert_eq!(t.update(Settings, &s), info(Some(17), Some(55)));
            // A team change without a reset forgets that the settings ran.
            let swapped = snap(107, 101, 17, choice, 55);
            assert_eq!(t.update(Team, &swapped).unwrap().stadium, None);
            // One team alone is ignored, but is a change too.
            assert_eq!(t.update(Settings, &swapped).unwrap().stadium, Some(55));
            assert_eq!(t.update(Team, &snap(107, NONE, 17, choice, 55)), None);
            assert_eq!(t.update(Team, &swapped).unwrap().stadium, None);
        }
        // The id is 18 bits.
        let mut t = Tracker::default();
        let big = snap(0x20001, 107, NO_ID, NO_ID, 29);
        assert_eq!(t.update(Team, &big).unwrap().home, Some(0x20001));
    }
}
