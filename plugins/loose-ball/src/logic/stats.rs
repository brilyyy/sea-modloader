//! The worker owns the experiment and all diagnostic samples. No I/O in the choice hook.
use super::*;
use crate::runtime::wlog;
use std::{
    fs,
    hash::{BuildHasher, RandomState},
    io,
    path::Path,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

/// The running match as the overlay page shows it.
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub now: String,
    pub sent: u32,
    pub keeper: u32,
    pub home: u32,
    pub up: u32,
    pub out: u32,
    /// [cutting off or on][team][chances, runs, wins]
    pub cuts: [[[u32; 3]; 2]; 2],
    pub test: Option<String>,
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Passes {
    settings: String,
    // Index zero is the unmodified game, one is the module.
    totals: [u32; 2],
    turnovers: [u32; 2],
}

impl Passes {
    fn signature(c: &LooseConfig) -> String {
        format!(
            "{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}",
            c.hold,
            c.stay,
            c.mine,
            c.send,
            c.reach,
            c.speed,
            c.keep,
            c.take,
            c.last_defender_stays,
            c.striker_stays_up,
            c.let_it_run_out,
            c.sweeper_keeper,
            c.keeper_out,
            c.cut_passes,
            c.cut_run
        )
    }
    fn parse(text: &str) -> Option<Self> {
        let t = text.parse::<toml::Table>().ok()?;
        let n = |key: &str| u32::try_from(t.get(key)?.as_integer()?).ok();
        let totals = [n("game_n")?, n("module_n")?];
        let turnovers = [n("game_cut")?, n("module_cut")?];
        if turnovers[0] > totals[0] || turnovers[1] > totals[1] {
            return None;
        }
        Some(Self {
            settings: t.get("settings")?.as_str()?.to_owned(),
            totals,
            turnovers,
        })
    }
    fn text(&self) -> String {
        format!(
            "settings = {:?}\ngame_n = {}\ngame_cut = {}\nmodule_n = {}\nmodule_cut = {}\n",
            self.settings, self.totals[0], self.turnovers[0], self.totals[1], self.turnovers[1]
        )
    }
    fn summary(&self) -> String {
        let [a, b] = self.totals.map(f64::from);
        let [x, y] = self.turnovers.map(f64::from);
        let verdict = if a.min(b) < 100.0 {
            "need 100 each"
        } else {
            let rate = (x + y) / (a + b);
            let se = (rate * (1.0 - rate) * (1.0 / a + 1.0 / b)).sqrt();
            let delta = y / b - x / a;
            if se > 0.0 && delta.abs() >= 2.5 * se {
                if delta > 0.0 {
                    "more turnovers"
                } else {
                    "fewer turnovers"
                }
            } else if a.min(b) >= 600.0 && delta.abs() < 0.03 {
                "similar rates"
            } else {
                "inconclusive"
            }
        };
        format!(
            "Turnovers: game {x}/{a} ({:.0}%) mod {y}/{b} ({:.0}%) | {verdict}",
            100.0 * x / a.max(1.0),
            100.0 * y / b.max(1.0)
        )
    }
}

struct Flight {
    player: usize,
    x: f32,
    z: f32,
    age: f64,
    free: f64,
    calls: u32,
    apply: bool,
}
struct Watch {
    player: usize,
    x: f32,
    z: f32,
    ux: f32,
    uz: f32,
    start: f64,
    kind: usize,
}

#[derive(Default)]
pub(super) struct Stats {
    /// The page's `now:` line and the man sent to cut a pass this frame.
    pub now: String,
    pub cutting: Option<usize>,
    flight: Option<Flight>,
    pub(super) passes: Passes,
    dirty: bool,
    pub(super) home: u32,
    pub(super) up: u32,
    pub(super) out: u32,
    // [enabled][team][chances, runs, wins]
    cuts: [[[u32; 3]; 2]; 2],
    cut_logs: u32,
    seen: [[u32; 2]; 3],
    follow: [Option<Watch>; 2],
    movement: [(u32, f64); 4],
    went: u32,
    pub(super) idle: [(f64, f64); 2],
    sample_at: f64,
    samples: u32,
    pub(super) state: &'static str,
    pub(super) holder: Option<i32>,
}

pub(super) fn pair(counters: &[AtomicU32; 2]) -> [u32; 2] {
    std::array::from_fn(|i| counters[i].load(Relaxed))
}

impl Stats {
    pub(super) fn reset(&mut self) {
        self.flight = None;
        self.follow = [None, None];
        self.holder = None;
    }
    pub(super) fn finish_cut(&mut self, cut: &mut Cut, won: Option<bool>) {
        if let Some(active) = cut.active {
            if let Some(win) = won {
                let counts = &mut self.cuts[usize::from(active)][cut.team];
                counts[0] += 1;
                counts[1] += u32::from(cut.ran);
                counts[2] += u32::from(win);
            }
            if self.cut_logs < 300 {
                self.cut_logs += 1;
                wlog(format!(
                    "cut team {} active {active} first {} distance {:.1} held {:.2}s gain {:.1}m won {won:?}",
                    cut.team, cut.first, cut.initial, cut.held, cut.gain
                ));
            }
        }
        cut.finish();
        cut.active = None;
    }
}

impl Loose {
    pub fn load_passes(&mut self, folder: &Path) {
        match fs::read_to_string(folder.join("loose_ball_test.toml")) {
            Ok(text) => match Passes::parse(&text) {
                Some(p) if p.settings == Passes::signature(&self.cfg) => self.stats.passes = p,
                Some(_) => {}
                None => wlog("invalid loose_ball_test.toml; restarting pass counts"),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => wlog(format!("cannot read pass counts: {e}")),
        }
    }
    pub fn save_passes(&mut self, folder: &Path) {
        if !self.stats.dirty {
            return;
        }
        let temp = folder.join("loose_ball_test.toml.tmp");
        match fs::write(&temp, self.stats.passes.text())
            .and_then(|_| fs::rename(temp, folder.join("loose_ball_test.toml")))
        {
            Ok(()) => self.stats.dirty = false,
            Err(e) => wlog(format!("cannot save pass counts: {e}")),
        }
    }
    pub fn change_config(&mut self, cfg: LooseConfig) {
        if self.cfg == cfg {
            return;
        }
        if self.cfg.mode != cfg.mode || Passes::signature(&cfg) != Passes::signature(&self.cfg) {
            self.stats.flight = None;
            self.ep = Episode::default();
            self.hold = [None, None];
            self.cut = Cut::default();
            self.stats.follow = [None, None];
            if self.stats.passes.settings != Passes::signature(&cfg) {
                self.stats.passes = Passes::default();
                self.stats.dirty = false;
            }
        }
        self.cfg = cfg;
    }
    pub(super) fn flight(
        &mut self,
        bx: Option<f32>,
        z: f32,
        speed: f32,
        free: bool,
        dt: f64,
        paused: bool,
    ) -> bool {
        let Some(x) = bx else {
            self.stats.flight = None;
            return false;
        };
        let inside = x.abs() < 52.5 && z.abs() < 34.0;
        let touch = self.last_toucher_last;
        let calls = self.shared.asked();
        if let Some(mut f) = self.stats.flight.take() {
            if !paused {
                f.age += dt;
            }
            if (x - f.x).abs() <= 5.0 && (z - f.z).abs() <= 5.0 {
                if let Some(to) = touch.filter(|&p| p != f.player) {
                    if self.cfg.mode == 2 && f.free >= 0.1 && calls.wrapping_sub(f.calls) >= 3 {
                        let i = usize::from(f.apply);
                        let p = &mut self.stats.passes;
                        p.settings = Passes::signature(&self.cfg);
                        p.totals[i] = p.totals[i].saturating_add(1);
                        if Self::team_of(to) != Self::team_of(f.player) {
                            p.turnovers[i] = p.turnovers[i].saturating_add(1);
                        }
                        self.stats.dirty = true;
                        if self.cfg.detail {
                            wlog(format!(
                                "pass {} -> {to}, mod {}: {}",
                                f.player,
                                f.apply,
                                p.summary()
                            ));
                        }
                    }
                } else if inside && f.age <= 8.0 && self.d2[f.player].is_none_or(|d| d > ON_BALL) {
                    if free && !paused {
                        f.free += dt;
                    }
                    f.x = x;
                    f.z = z;
                    self.stats.flight = Some(f);
                }
            }
        }
        if self.stats.flight.is_none()
            && inside
            && !paused
            && speed >= MIN_SPEED
            && let Some(player) = touch.filter(|&p| self.d2[p].is_some_and(|d| d > 4.0))
        {
            let apply = self.cfg.mode == 1
                || (self.cfg.mode == 2 && RandomState::new().hash_one(calls) & 1 != 0);
            self.stats.flight = Some(Flight {
                player,
                x,
                z,
                age: 0.0,
                free: 0.0,
                calls,
                apply,
            });
            self.forget(0);
            self.forget(1);
            self.bad.fill(false);
        }
        self.test_active()
    }
    pub(super) fn test_active(&self) -> bool {
        self.cfg.mode == 1 || self.stats.flight.as_ref().is_some_and(|f| f.apply)
    }
    pub fn status(&self) -> Vec<String> {
        let s = &self.stats;
        let [[a, b], [c, d]] = s.cuts;
        let mut rows = vec![
            format!(
                "{} | sent {} (GK {}) | defender held {} striker {} out {}",
                s.state, self.sent, self.gk_sent, s.home, s.up, s.out
            ),
            format!("Cuts [chances,runs,wins] home/away ON {c:?}/{d:?} OFF {a:?}/{b:?}"),
        ];
        if self.cfg.mode == 2 {
            rows.push(s.passes.summary());
        }
        if self.cfg.detail || self.cfg.mode == 2 {
            let mut line = format!(
                "Detail {} | holder {:?} | 1s gain game/mod/called/muted",
                self.cfg.detail, s.holder
            );
            for (n, sum) in s.movement {
                line.push_str(&format!(" {:.1}m({n})", sum / f64::from(n.max(1))));
            }
            rows.push(line);
        }
        rows
    }
    /// What the page shows of the running match.
    pub fn live(&self) -> Live {
        let s = &self.stats;
        Live {
            now: s.now.clone(),
            sent: self.sent,
            keeper: self.gk_sent,
            home: s.home,
            up: s.up,
            out: s.out,
            cuts: s.cuts,
            test: (self.cfg.mode == 2).then(|| s.passes.summary()),
        }
    }
    pub fn log_stats(&self) {
        let s = &self.stats;
        wlog(format!(
            "{} | followed {}, advanced {} | idle/total seconds game/mod {:.1?}",
            self.status().join(" | "),
            s.movement[1].0,
            s.went,
            s.idle
        ));
    }
    fn game_pick(&mut self, r: &impl ReadMem, t: usize) -> Option<usize> {
        let rec = self.held(r, self.keep_mm + 0x1928 + t * 40);
        read_u32(r, rec + 0x78)
            .filter(|&v| v < 22)
            .map(|v| v as usize)
    }

    pub(super) fn observe(
        &mut self,
        r: &impl ReadMem,
        now: f64,
        bx: Option<f32>,
        by: f32,
        bz: f32,
        vx: f32,
        vz: f32,
        loose: bool,
        held: bool,
        arm: bool,
        going: [bool; 2],
    ) {
        let Some(x) = bx else {
            self.stats.reset();
            return;
        };
        if self.same >= 10 {
            self.stats.follow = [None, None];
            return;
        }
        let counts = [
            pair(&self.shared.dcount),
            pair(&self.shared.count),
            pair(&self.shared.mcount),
        ];
        let previous = std::mem::replace(&mut self.stats.seen, counts);
        for t in 0..2 {
            if self.ep.active && !self.ep.watched[t] && self.stats.follow[t].is_none() {
                let (who, kind) = if self.my_team() == Some(t) {
                    if !loose || held {
                        (None, 2)
                    } else if self.cfg.stay == 0 {
                        (self.game_pick(r, t), 2)
                    } else if counts[2][t] != previous[2][t] {
                        (Some(self.shared.mlast[t].load(Relaxed) as usize), 3)
                    } else {
                        (None, 3)
                    }
                } else {
                    let k = usize::from(arm);
                    let last = if arm {
                        &self.shared.last
                    } else {
                        &self.shared.dlast
                    };
                    (
                        (counts[k][t] != previous[k][t]).then(|| last[t].load(Relaxed) as usize),
                        k,
                    )
                };
                if let Some(i) = who.filter(|&i| i < 22)
                    && let (Some(px), Some(pz), Some(d)) = (self.px[i], self.pz[i], self.d2[i])
                    && d > ON_BALL
                {
                    self.stats.follow[t] = Some(Watch {
                        player: i,
                        x: px,
                        z: pz,
                        ux: (x - px) / d.sqrt(),
                        uz: (bz - pz) / d.sqrt(),
                        start: now,
                        kind,
                    });
                    self.ep.watched[t] = true;
                }
            }
            if self.stats.follow[t]
                .as_ref()
                .is_some_and(|w| now - w.start >= 1.0)
                && let Some(w) = self.stats.follow[t].take()
                && now - w.start < 2.0
                && let (Some(px), Some(pz)) = (self.px[w.player], self.pz[w.player])
            {
                let gain = (px - w.x) * w.ux + (pz - w.z) * w.uz;
                if gain.abs() < 15.0 {
                    let (n, sum) = &mut self.stats.movement[w.kind];
                    *n += 1;
                    *sum += f64::from(gain);
                    if w.kind == 1 && gain >= 1.0 {
                        self.stats.went += 1;
                    }
                    if self.cfg.detail {
                        wlog(format!(
                            "follow player {} group {} gain {gain:.2}m",
                            w.player, w.kind
                        ));
                    }
                }
            }
        }
        if !self.cfg.detail || now < self.stats.sample_at || self.stats.samples >= 15000 {
            return;
        }
        self.stats.sample_at = now + 0.2;
        self.stats.samples += 1;
        let nearest: [Option<(usize, f32)>; 2] = std::array::from_fn(|t| {
            (11 * t..11 * t + 11)
                .filter_map(|i| self.d2[i].map(|d| (i, d.sqrt())))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        });
        let go = [self.game_pick(r, 0), self.game_pick(r, 1)];
        let flags: String = self
            .mark
            .iter()
            .map(|&m| if m { '1' } else { '0' })
            .collect();
        let s = self.shared;
        wlog(format!(
            "sample {now:.2} ball {x:.1} {by:.1} {bz:.1} v {vx:.1} {vz:.1} holder {:?} touch {:?} near {nearest:.1?} game {go:?} picks {:?} sent {:?} last {:?} held {held} loose {loose} asked {:?} had {:?} dry {} marked {flags} live {} seen {} take {:.1} going {going:?}",
            self.stats.holder,
            self.last_toucher_last,
            self.picks,
            counts[1],
            pair(&s.last),
            pair(&s.calls),
            pair(&s.had),
            !arm,
            self.live,
            self.seen,
            f32::from_bits(s.take.load(Relaxed))
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_assignment_per_live_pass_and_persisted_totals() {
        static LOCAL: Shared = Shared::new();
        let mut l = Loose::new(
            LooseConfig {
                mode: 2,
                ..Default::default()
            },
            &LOCAL,
        );
        l.last_toucher_last = Some(7);
        l.d2[7] = Some(9.0);
        let arm = l.flight(Some(1.0), 1.0, 6.0, true, 0.1, false);
        assert_eq!(l.flight(Some(1.6), 1.0, 6.0, true, 0.1, false), arm);
        LOCAL.calls[0].store(3, Relaxed);
        l.last_toucher_last = Some(15);
        assert!(!l.flight(Some(2.2), 1.0, 6.0, false, 0.1, false));
        let p = &l.stats.passes;
        assert_eq!(p.totals[usize::from(arm)], 1);
        assert_eq!(p.turnovers, p.totals);
        assert_eq!(Passes::parse(&p.text()).as_ref(), Some(p));
        let folder = std::env::temp_dir().join(format!("loose-pass-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        l.save_passes(&folder);
        let mut loaded = Loose::new(l.cfg.clone(), &LOCAL);
        loaded.load_passes(&folder);
        assert_eq!(l.stats.passes, loaded.stats.passes);
        fs::remove_file(folder.join("loose_ball_test.toml")).unwrap();
        fs::remove_dir(folder).unwrap();
        loaded.change_config(LooseConfig {
            reach: 18.0,
            ..l.cfg.clone()
        });
        assert_eq!(loaded.stats.passes, Passes::default());
    }

    #[test]
    fn pauses_replays_and_inactive_play_do_not_count() {
        static LOCAL: Shared = Shared::new();
        for (pause, x, calls) in [(true, 1.0, 4), (false, 20.0, 4), (false, 1.0, 2)] {
            let mut l = Loose::new(
                LooseConfig {
                    mode: 2,
                    ..Default::default()
                },
                &LOCAL,
            );
            l.last_toucher_last = Some(1);
            l.d2[1] = Some(10.0);
            l.flight(Some(0.0), 0.0, 5.0, true, 0.1, false);
            l.flight(Some(0.5), 0.0, 5.0, true, 0.1, pause);
            LOCAL.calls[0].fetch_add(calls, Relaxed);
            l.last_toucher_last = Some(12);
            l.flight(Some(x), 0.0, 5.0, false, 0.1, false);
            assert_eq!(l.stats.passes.totals, [0; 2]);
        }
    }

    #[test]
    fn cut_results_are_split_by_side_and_switch() {
        let mut s = Stats::default();
        let mut c = Cut {
            team: 1,
            active: Some(true),
            ran: true,
            ..Default::default()
        };
        s.finish_cut(&mut c, Some(true));
        assert_eq!(s.cuts[1][1], [1, 1, 1]);
        c.active = Some(false);
        s.finish_cut(&mut c, None);
        assert_eq!(s.cuts[0][1], [0; 3]);
        c.active = Some(false);
        s.finish_cut(&mut c, Some(false));
        assert_eq!(s.cuts[0][1], [1, 1, 0]);
    }
}
