//! The per-frame decision logic of Loose Ball, ported from the Lua module.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments)]
use crate::{
    config::LooseConfig,
    shared::{MIN_SPEED, NOBODY, Shared},
};
use std::collections::HashMap;
mod stats;
pub use stats::Live;
use stats::Stats;

const ON_BALL: f32 = 2.25;
const GRACE: f64 = 0.3;
const GIVE_UP: f64 = 0.8;
const RUN: f32 = 2.0;
const MAN_V: f32 = 6.0;
const MAN_LAG: f32 = 0.2;
const ABOUT: f32 = 0.5;
const ROLL: f32 = 1.5;
const STEP: f32 = 0.15;
const STEPS: usize = 20;
const WAIT: f64 = 0.05;
const GAP: f64 = 0.3;
const GK_OPP: f32 = 0.5;
const GK_OWN: f32 = 0.3;
const GK_WIDE: f32 = 22.0;
const GK_SURE: f64 = 0.2;
const CUT_WAIT: f64 = 0.15;
const CUT_LEAD: f32 = 0.1;
const CUT_MAXT: f32 = 2.5;
const CUT_V: f32 = 6.0;
const CUT_HIGH: f32 = 0.8;
const CUT_LAG: f32 = 0.1;
const CUT_LEG: f32 = 1.5;
const HOLD_MAX: f64 = 5.0;
const OUT_BY: f32 = 1.0;
const LAST_NEAR: f32 = 8.0;
const LAST_STEP: f32 = 3.0;
const MOST_FORWARD_MIN: usize = 4;

pub trait ReadMem {
    fn read(&self, address: usize, out: &mut [u8]) -> bool;
}

pub struct ProcReader;
impl ReadMem for ProcReader {
    fn read(&self, address: usize, out: &mut [u8]) -> bool {
        sea_sdk::memory::read(address, out)
    }
}

fn plausible(a: usize) -> bool {
    (0x1_0000..0x7fff_ffff_0000).contains(&a)
}

fn read_u32(r: &impl ReadMem, a: usize) -> Option<u32> {
    if !plausible(a) {
        return None;
    }
    let mut b = [0u8; 4];
    r.read(a, &mut b).then(|| u32::from_le_bytes(b))
}
fn read_i32(r: &impl ReadMem, a: usize) -> Option<i32> {
    read_u32(r, a).map(|v| v as i32)
}
fn read_u64(r: &impl ReadMem, a: usize) -> Option<u64> {
    if !plausible(a) {
        return None;
    }
    let mut b = [0u8; 8];
    r.read(a, &mut b).then(|| u64::from_le_bytes(b))
}
fn read_ptr(r: &impl ReadMem, a: usize) -> Option<usize> {
    read_u64(r, a).map(|v| v as usize).filter(|&v| plausible(v))
}

#[derive(Clone, Default)]
struct Tm {
    man: Option<usize>,
    since: f64,
    moved: bool,
    count: u32,
    quiet: Option<f64>,
    homed: bool,
    upped: bool,
    outed: bool,
    ksafe: Option<f64>,
}

#[derive(Clone, Default)]
struct Hold {
    i: usize,
    from: Option<f64>,
}

#[derive(Clone, Default)]
struct Cut {
    active: Option<bool>,
    first: usize,
    initial: f32,
    p: Option<usize>,
    seen: Option<usize>,
    bx: Option<f32>,
    bz: Option<f32>,
    team: usize,
    from: f64,
    man: Option<usize>,
    ran: bool,
    x: f32,
    z: f32,
    d: f32,
    t0: f64,
    held: f64,
    gain: f32,
}

impl Cut {
    fn finish(&mut self) {
        // Keep the last passer and position so a rejected shot cannot restart as a pass.
        self.p = None;
        self.man = None;
    }
}

#[derive(Clone, Default)]
struct Episode {
    watched: [bool; 2],
    start: f64,
    idle: [f64; 2],
    calls: [u32; 2],
    had: [u32; 2],
    active: bool,
    n: u32,
    since: Option<f64>,
    lost: Option<f64>,
}

#[derive(Clone, Copy, Default)]
struct HoldShared {
    mm: usize,
    bx: Option<f32>,
    bz: Option<f32>,
    asked: u32,
    asked_at: f64,
}

pub struct Loose {
    pub cfg: LooseConfig,
    shared: &'static Shared,
    keep: HashMap<usize, usize>,
    keep_mm: usize,
    seen: usize,
    live: usize,
    stats: Stats,
    d2: [Option<f32>; 22],
    px: [Option<f32>; 22],
    pz: [Option<f32>; 22],
    mark: [bool; 22],
    state: [Option<i32>; 22],
    hx: [f32; 22],
    hz: [f32; 22],
    ht: [Option<f64>; 22],
    vx: [f32; 22],
    vz: [f32; 22],
    bad: [bool; 22],
    pathx: [f32; STEPS + 1],
    pathz: [f32; STEPS + 1],
    side: [Option<f32>; 2],
    last_def: [Option<usize>; 2],
    first: [Option<usize>; 2],
    out: [bool; 2],
    tm: [Tm; 2],
    hold: [Option<Hold>; 2],
    cut: Cut,
    picks: [u32; 2],
    ep: Episode,
    free_since: Option<f64>,
    last_t: Option<f64>,
    last_key: Option<(i32, i32, i32)>,
    same: u32,
    hs: HoldShared,
    pub sent: u32,
    pub gk_sent: u32,

    last_toucher_last: Option<usize>,
}

impl Loose {
    pub fn new(cfg: LooseConfig, shared: &'static Shared) -> Self {
        Self {
            cfg,
            shared,
            keep: HashMap::new(),
            keep_mm: 0,
            seen: 0,
            live: 0,
            stats: Stats::default(),
            d2: [None; 22],
            px: [None; 22],
            pz: [None; 22],
            mark: [false; 22],
            state: [None; 22],
            hx: [0.0; 22],
            hz: [0.0; 22],
            ht: [None; 22],
            vx: [0.0; 22],
            vz: [0.0; 22],
            bad: [false; 22],
            pathx: [0.0; STEPS + 1],
            pathz: [0.0; STEPS + 1],
            side: [None; 2],
            last_def: [None; 2],
            first: [None; 2],
            out: [false; 2],
            tm: [Tm::default(), Tm::default()],
            hold: [None, None],
            cut: Cut::default(),
            picks: [NOBODY; 2],
            ep: Episode::default(),
            free_since: None,
            last_t: None,
            last_key: None,
            same: 0,
            hs: HoldShared::default(),
            sent: 0,
            gk_sent: 0,

            last_toucher_last: None,
        }
    }

    fn my_team(&self) -> Option<usize> {
        Some(match self.cfg.mine {
            1 => 0,
            2 => 1,
            _ => return None,
        })
    }

    fn team_of(i: usize) -> usize {
        if i < 11 { 0 } else { 1 }
    }

    fn held(&mut self, r: &impl ReadMem, at: usize) -> usize {
        if let Some(v) = read_ptr(r, at) {
            self.keep.insert(at, v);
            return v;
        }
        self.keep.get(&at).copied().unwrap_or(0)
    }

    fn reset_match(&mut self) {
        self.keep.clear();
        self.stats.reset();
        self.free_since = None;
        for t in 0..2 {
            self.shared.ai[t].store(0, std::sync::atomic::Ordering::Relaxed);
            self.shared.last[t].store(NOBODY, std::sync::atomic::Ordering::Relaxed);
        }
        self.ht = [None; 22];
        self.bad = [false; 22];
        self.side = [None; 2];
        self.cut = Cut::default();
        self.hold = [None, None];
        self.tm = [Tm::default(), Tm::default()];
        self.ep = Episode::default();
        self.last_key = None;
        self.last_t = None;
        self.same = 0;
    }

    fn ball(&mut self, r: &impl ReadMem, mm: usize) -> Option<(f32, f32, f32, f32, f32, f32)> {
        let g_ball = self
            .shared
            .g_ball
            .load(std::sync::atomic::Ordering::Relaxed);
        let mgr = read_ptr(r, g_ball).unwrap_or(0);
        let sys = if mgr != 0 {
            read_ptr(r, mgr + 0x20).unwrap_or(0)
        } else {
            0
        };
        if sys != 0 {
            let mut b = [0u8; 0x18];
            if r.read(sys + 0x64, &mut b) {
                let f = |i: usize| f32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap());
                let (x, y, z, vx, vy, vz) = (f(0), f(1), f(2), f(3), f(4), f(5));
                if sane(x, y, z) {
                    return Some((x, y, z, (vx * vx + vy * vy + vz * vz).sqrt(), vx, vz));
                }
            }
        }
        let fc = self.held(r, mm + 0x40);
        if fc != 0 {
            let mut b = [0u8; 0x28];
            if r.read(fc + 0x88, &mut b) {
                let f = |i: usize| f32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap());
                let (x, y, z, vx, vy, vz) = (f(0), f(1), f(2), f(7), f(8), f(9));
                if sane(x, y, z) {
                    return Some((x, y, z, (vx * vx + vy * vy + vz * vz).sqrt(), vx, vz));
                }
            }
        }
        None
    }

    fn last_toucher(&self, r: &impl ReadMem) -> Option<usize> {
        let g_ball = self
            .shared
            .g_ball
            .load(std::sync::atomic::Ordering::Relaxed);
        let mgr = read_ptr(r, g_ball)?;
        let sys = read_ptr(r, mgr + 0x20)?;
        let p = read_i32(r, sys + 0x288)?;
        (0..=21).contains(&p).then_some(p as usize)
    }

    fn game_holder(&mut self, r: &impl ReadMem) -> Option<i32> {
        for t in 0..2 {
            let ai = self.shared.ai[t].load(std::sync::atomic::Ordering::Relaxed) as usize;
            if !plausible(ai) {
                continue;
            }
            let a = read_ptr(r, ai + 0x6d48).unwrap_or(0);
            let x = if a != 0 { self.held(r, a + 0x18) } else { 0 };
            let h = if x != 0 {
                read_i32(r, x + 0x2601c)
            } else {
                None
            };
            if let Some(h) = h.filter(|&h| h == 255 || (0..=21).contains(&h)) {
                return Some(h);
            }
        }
        None
    }

    fn track(&mut self, i: usize, x: f32, z: f32, now: f64) {
        match self.ht[i] {
            None => {
                self.hx[i] = x;
                self.hz[i] = z;
                self.ht[i] = Some(now);
                self.vx[i] = 0.0;
                self.vz[i] = 0.0;
            }
            Some(t) if now - t > 0.6 || now < t => {
                self.hx[i] = x;
                self.hz[i] = z;
                self.ht[i] = Some(now);
                self.vx[i] = 0.0;
                self.vz[i] = 0.0;
            }
            Some(t) if now - t >= 0.15 => {
                let dt = (now - t) as f32;
                let (mut vx, mut vz) = ((x - self.hx[i]) / dt, (z - self.hz[i]) / dt);
                if vx * vx + vz * vz > 144.0 {
                    vx = 0.0;
                    vz = 0.0;
                }
                self.vx[i] = vx;
                self.vz[i] = vz;
                self.hx[i] = x;
                self.hz[i] = z;
                self.ht[i] = Some(now);
            }
            _ => {}
        }
    }

    fn ball_path(&mut self, bx: f32, bz: f32, vx: f32, vz: f32) {
        let s = (vx * vx + vz * vz).sqrt();
        let (ux, uz) = if s > 0.01 {
            (vx / s, vz / s)
        } else {
            (0.0, 0.0)
        };
        for k in 0..=STEPS {
            let t = (k as f32 * STEP).min(s / ROLL);
            let d = s * t - 0.5 * ROLL * t * t;
            self.pathx[k] = bx + ux * d;
            self.pathz[k] = bz + uz * d;
        }
    }

    fn meet(&self, i: usize) -> (f32, f32, f32) {
        if let Some(px) = self.px[i] {
            let pz = self.pz[i].unwrap_or(0.0);
            for k in 0..=STEPS {
                let dx = px - self.pathx[k];
                let dz = pz - self.pathz[k];
                let d = (dx * dx + dz * dz).sqrt();
                if d <= (k as f32 * STEP - MAN_LAG).max(0.0) * MAN_V + 1.0 {
                    return (k as f32 * STEP + d / 1000.0, self.pathx[k], self.pathz[k]);
                }
            }
            let dx = px - self.pathx[STEPS];
            let dz = pz - self.pathz[STEPS];
            return (
                STEPS as f32 * STEP + (dx * dx + dz * dz).sqrt() / MAN_V,
                self.pathx[STEPS],
                self.pathz[STEPS],
            );
        }
        (99.0, self.pathx[STEPS], self.pathz[STEPS])
    }

    fn cut_meet(&self, i: usize) -> (f32, f32, f32) {
        if let Some(px) = self.px[i] {
            let pz = self.pz[i].unwrap_or(0.0);
            for k in 0..=STEPS {
                let dx = px - self.pathx[k];
                let dz = pz - self.pathz[k];
                let d = (dx * dx + dz * dz).sqrt();
                if d <= (k as f32 * STEP - CUT_LAG).max(0.0) * MAN_V + CUT_LEG {
                    return (k as f32 * STEP + d / 1000.0, self.pathx[k], self.pathz[k]);
                }
            }
        }
        (99.0, self.pathx[STEPS], self.pathz[STEPS])
    }

    fn toward(&self, i: usize, tx: f32, tz: f32) -> (f32, f32) {
        let (Some(px), Some(pz)) = (self.px[i], self.pz[i]) else {
            return (0.0, 0.0);
        };
        let (dx, dz) = (tx - px, tz - pz);
        let d = (dx * dx + dz * dz).sqrt();
        let (vx, vz) = (self.vx[i], self.vz[i]);
        let v = (vx * vx + vz * vz).sqrt();
        if d < 0.01 || v < 0.01 {
            return (0.0, 0.0);
        }
        let along = (vx * dx + vz * dz) / d;
        (along, along / v)
    }

    fn running(&self, i: usize, least: f32) -> bool {
        let (_, mx, mz) = self.meet(i);
        let (a1, s1) = self.toward(i, mx, mz);
        let (a2, s2) = self.toward(i, self.pathx[0], self.pathz[0]);
        if (a1 >= least && s1 >= 0.7) || (a2 >= least && s2 >= 0.7) {
            return true;
        }
        self.state[i] == Some(5) && (a1 >= 0.5 || a2 >= 0.5)
    }

    fn chasing(&self, i: usize) -> bool {
        let Some(d2) = self.d2[i] else { return false };
        if d2 <= ON_BALL {
            return true;
        }
        if d2 > 900.0 {
            return false;
        }
        if let Some(px) = self.px[i] {
            let pz = self.pz[i].unwrap_or(0.0);
            for k in 0..=10 {
                let (dx, dz) = (px - self.pathx[k], pz - self.pathz[k]);
                if dx * dx + dz * dz <= ON_BALL {
                    return true;
                }
            }
        }
        self.running(i, RUN)
    }

    fn forget(&mut self, t: usize) {
        self.tm[t] = Tm {
            man: None,
            quiet: None,
            ..Tm::default()
        };
    }

    fn find_last(&mut self) {
        let (a, b) = (self.px[0], self.px[11]);
        if let (Some(a), Some(b)) = (a, b)
            && a.abs() > 25.0
            && b.abs() > 25.0
            && a * b < 0.0
        {
            self.side[0] = Some(if a > 0.0 { 1.0 } else { -1.0 });
            self.side[1] = Some(if b > 0.0 { 1.0 } else { -1.0 });
        }
        for t in 0..2 {
            let Some(s) = self.side[t] else {
                self.last_def[t] = None;
                self.first[t] = None;
                continue;
            };
            let mut deep: Option<f32> = None;
            let mut who = None;
            let mut high: Option<f32> = None;
            let mut top = None;
            let mut n = 0;
            for i in t * 11 + 1..=t * 11 + 10 {
                if let Some(x) = self.px[i] {
                    n += 1;
                    let v = x * s;
                    if deep.is_none_or(|d| v > d) {
                        deep = Some(v);
                        who = Some(i);
                    }
                    if high.is_none_or(|h| v < h) {
                        high = Some(v);
                        top = Some(i);
                    }
                }
            }
            self.last_def[t] = who;
            self.first[t] = if n >= MOST_FORWARD_MIN { top } else { None };
        }
    }

    fn stays_home(&self, i: usize) -> bool {
        let t = Self::team_of(i);
        if !self.cfg.last_defender_stays || self.last_def[t] != Some(i) {
            return false;
        }
        let Some(s) = self.side[t] else { return false };
        let (_, mx, mz) = self.meet(i);
        let (Some(px), Some(pz)) = (self.px[i], self.pz[i]) else {
            return false;
        };
        let (dx, dz) = (mx - px, mz - pz);
        if dx * dx + dz * dz <= LAST_NEAR * LAST_NEAR {
            return false;
        }
        (px - mx) * s > LAST_STEP
    }

    fn stays_up(&self, i: usize) -> bool {
        let t = Self::team_of(i);
        if !self.cfg.striker_stays_up || self.first[t] != Some(i) {
            return false;
        }
        let Some(s) = self.side[t] else { return false };
        let (_, mx, mz) = self.meet(i);
        let (Some(px), Some(pz)) = (self.px[i], self.pz[i]) else {
            return false;
        };
        let (dx, dz) = (mx - px, mz - pz);
        if dx * dx + dz * dz <= LAST_NEAR * LAST_NEAR {
            return false;
        }
        (mx - px) * s > LAST_STEP
    }

    fn in_range(&self, i: usize) -> bool {
        !i.is_multiple_of(11)
            && self.mark[i]
            && !self.bad[i]
            && self.d2[i].is_some_and(|d| d <= self.cfg.reach * self.cfg.reach)
    }

    fn can_send(&self, i: usize) -> bool {
        self.in_range(i) && !self.out[Self::team_of(i)] && !self.stays_home(i) && !self.stays_up(i)
    }

    fn others_going(&self, t: usize, except: Option<usize>) -> (bool, f32) {
        let mut best: Option<f32> = None;
        for i in t * 11 + 1..=t * 11 + 10 {
            if self.can_send(i) {
                let tm = self.meet(i).0;
                if best.is_none_or(|b| tm < b) {
                    best = Some(tm);
                }
            }
        }
        let mut any = false;
        let mut near = 1e9f32;
        for i in t * 11..=t * 11 + 10 {
            if Some(i) == except || !self.chasing(i) {
                continue;
            }
            let d2 = self.d2[i].unwrap_or(1e9);
            if d2 <= ON_BALL || best.is_none_or(|b| self.meet(i).0 <= b + ABOUT) {
                any = true;
                near = near.min(d2);
            }
        }
        (any, near)
    }

    fn keeper_can(&self, t: usize, going: bool) -> bool {
        let k = t * 11;
        if !self.cfg.sweeper_keeper
            || self.out[t]
            || !(self.side[t].is_some() && self.mark[k] && self.d2[k].is_some() && !self.bad[k])
        {
            return false;
        }
        let s = self.side[t].unwrap_or(1.0);
        let (tk, mx, mz) = self.meet(k);
        let from_line = 52.5 - mx * s;
        if from_line < 0.0 || from_line > self.cfg.keeper_out + if going { 3.0 } else { 0.0 } {
            return false;
        }
        if mz.abs() > GK_WIDE + if going { 3.0 } else { 0.0 } || tk > 2.8 {
            return false;
        }
        for i in 0..22 {
            if i == k || self.d2[i].is_none() {
                continue;
            }
            let need = if (i < 11) == (k < 11) { GK_OWN } else { GK_OPP };
            if self.meet(i).0 < tk + if going { 0.0 } else { need } {
                return false;
            }
        }
        true
    }

    fn decide(&mut self, t: usize, now: f64, arm: bool) -> (u32, bool) {
        let k = t * 11;
        let mut tm = self.tm[t].clone();
        let clear = self.keeper_can(t, tm.man == Some(k));
        if clear {
            tm.ksafe.get_or_insert(now);
        } else {
            tm.ksafe = None;
        }
        if clear && (tm.man == Some(k) || now - tm.ksafe.unwrap_or(now) >= GK_SURE) {
            if tm.man != Some(k) {
                tm.man = Some(k);
                tm.since = now;
                tm.moved = true;
                tm.count = self.shared.count[t].load(std::sync::atomic::Ordering::Relaxed);
                if arm {
                    self.sent += 1;
                    self.gk_sent += 1;
                }
            }
            self.tm[t] = tm;
            return (k as u32, true);
        } else if tm.man == Some(k) {
            tm.man = None;
            tm.quiet = None;
        }
        let (other, near) = self.others_going(t, tm.man);
        if let Some(i) = tm.man {
            if self.d2[i].is_some()
                && (self.d2[i].unwrap_or(99.0) <= ON_BALL || self.running(i, 1.0))
            {
                tm.moved = true;
            }
            let too_far =
                self.d2[i].is_none_or(|d| d > (self.cfg.reach + 4.0) * (self.cfg.reach + 4.0));
            if !self.d2[i].is_some()
                || !self.mark[i]
                || too_far
                || self.out[t]
                || self.stays_home(i)
                || self.stays_up(i)
                || (other && near.sqrt() < self.d2[i].unwrap_or(99.0).sqrt() - 1.0)
            {
                tm.man = None;
            } else if arm
                && !tm.moved
                && now - tm.since >= GIVE_UP
                && self.shared.count[t].load(std::sync::atomic::Ordering::Relaxed) != tm.count
            {
                self.bad[i] = true;
                tm.man = None;
            }
        }
        if tm.man.is_none() {
            if other {
                tm.quiet = None;
            } else {
                tm.quiet.get_or_insert(now);
                if now - tm.quiet.unwrap_or(now) >= GRACE {
                    let mut best: Option<usize> = None;
                    let mut bt = f32::INFINITY;
                    for i in t * 11 + 1..=t * 11 + 10 {
                        if self.can_send(i) {
                            let tm_i = self.meet(i).0;
                            if tm_i < bt {
                                best = Some(i);
                                bt = tm_i;
                            }
                        }
                    }
                    if self.out[t] {
                        if !tm.outed && (t * 11 + 1..=t * 11 + 10).any(|i| self.in_range(i)) {
                            tm.outed = true;
                            if arm {
                                self.stats.out += 1;
                            }
                        }
                    } else {
                        if let Some(q) = self.last_def[t]
                            && self.in_range(q)
                            && self.stays_home(q)
                            && best.is_none_or(|b| self.meet(q).0 < self.meet(b).0)
                        {
                            if !tm.homed && arm {
                                self.stats.home += 1;
                            }
                            tm.homed = true;
                        }
                        if let Some(f) = self.first[t]
                            && Some(f) != self.last_def[t]
                            && self.in_range(f)
                            && self.stays_up(f)
                            && best.is_none_or(|b| self.meet(f).0 < self.meet(b).0)
                        {
                            if !tm.upped && arm {
                                self.stats.up += 1;
                            }
                            tm.upped = true;
                        }
                    }
                    if let Some(best) = best {
                        tm.man = Some(best);
                        tm.since = now;
                        tm.moved = false;
                        tm.count = self.shared.count[t].load(std::sync::atomic::Ordering::Relaxed);
                        if arm {
                            self.sent += 1;
                        }
                    }
                }
            }
        }
        let pick = tm.man.map_or(NOBODY, |m| m as u32);
        self.tm[t] = tm;
        (pick, other)
    }

    fn find_out(&mut self) {
        self.out = [false, false];
        if !self.cfg.let_it_run_out {
            return;
        }
        let Some(p) = self.last_toucher_last else {
            return;
        };
        let mut gone = None;
        for k in 1..=STEPS {
            if self.pathx[k].abs() > 52.5 + OUT_BY || self.pathz[k].abs() > 34.0 + OUT_BY {
                gone = Some(k);
                break;
            }
        }
        let Some(gone) = gone else { return };
        let first = if p < 11 { 0 } else { 11 };
        for i in first..=first + 10 {
            if self.d2[i].is_some()
                && self.meet(i).0 < gone as f32 * STEP
                && (i != p || self.running(i, RUN))
            {
                return;
            }
        }
        self.out[if p < 11 { 1 } else { 0 }] = true;
    }

    fn owned(&self, p: Option<usize>) -> Option<bool> {
        let p = p?;
        let d = self.d2[p]?;
        let mine = d.sqrt();
        if mine <= 1.5 {
            return Some(true);
        }
        if mine > self.cfg.keep {
            return Some(false);
        }
        for i in 0..22 {
            if let Some(di) = self.d2[i]
                && (i < 11) != (p < 11)
                && di.sqrt() < mine - 1.0
            {
                return Some(false);
            }
        }
        Some(true)
    }

    fn episode(&mut self, free: bool, now: f64) {
        if free {
            self.ep.lost = None;
            self.ep.since.get_or_insert(now);
            if !self.ep.active && now - self.ep.since.unwrap_or(now) >= WAIT {
                self.ep.active = true;
                self.ep.n += 1;
                self.ep.start = self.ep.since.unwrap_or(now);
                self.ep.watched = [false; 2];
                self.ep.idle = [0.0; 2];
                self.ep.calls = stats::pair(&self.shared.calls);
                self.ep.had = stats::pair(&self.shared.had);
                self.bad = [false; 22];
                self.forget(0);
                self.forget(1);
            }
        } else {
            self.ep.since = None;
            if self.ep.active {
                self.ep.lost.get_or_insert(now);
                if now - self.ep.lost.unwrap_or(now) >= GAP {
                    if self.cfg.detail {
                        let mut calls = stats::pair(&self.shared.calls);
                        let mut had = stats::pair(&self.shared.had);
                        for t in 0..2 {
                            calls[t] = calls[t].wrapping_sub(self.ep.calls[t]);
                            had[t] = had[t].wrapping_sub(self.ep.had[t]);
                        }
                        crate::runtime::wlog(format!(
                            "episode {} {:.2}s calls {calls:?} had {had:?} idle {:.2?} watched {:?}",
                            self.ep.n,
                            self.ep.lost.unwrap_or(now) - self.ep.start,
                            self.ep.idle,
                            self.ep.watched
                        ));
                    }
                    self.ep.active = false;
                    self.ep.lost = None;
                }
            }
        }
    }

    fn keep_going(
        &mut self,
        now: f64,
        mm: usize,
        bx: Option<f32>,
        by: f32,
        bz: f32,
        bv: f32,
        his: Option<bool>,
        sending: bool,
    ) -> Option<usize> {
        let jumped = mm != self.hs.mm
            || bx.is_some_and(|x| {
                self.hs.bx.is_some_and(|old| (x - old).abs() > 5.0)
                    || self.hs.bz.is_some_and(|old| (bz - old).abs() > 5.0)
            });
        self.hs.mm = mm;
        self.hs.bx = bx;
        self.hs.bz = bx.map(|_| bz);
        let c = self.shared.asked();
        if c != self.hs.asked {
            self.hs.asked = c;
            self.hs.asked_at = now;
        }
        let on = self.cfg.hold && self.cfg.mode == 1 && sending && bx.is_some() && self.seen > 0;
        let holder = self.stats.holder;
        let mut first = None;
        for t in 0..2 {
            if self.picks[t] != NOBODY {
                let i = self.picks[t] as usize;
                if on && !i.is_multiple_of(11) {
                    match &mut self.hold[t] {
                        Some(h) if h.i != i => *h = Hold { i, from: None },
                        Some(h) => h.from = None,
                        None => self.hold[t] = Some(Hold { i, from: None }),
                    }
                } else {
                    self.hold[t] = None;
                }
                continue;
            }
            let Some(mut h) = self.hold[t].clone() else {
                continue;
            };
            let i = h.i;
            let mut why: Option<&str> = None;
            if !on {
                why = Some("turned off");
            } else if t == self.my_team().unwrap_or(2) {
                why = Some("the team you control");
            } else if jumped {
                why = Some("no open play");
            } else if holder.is_some_and(|h| h != NOBODY as i32) {
                why = Some("a player has it");
            } else if holder.is_none() && his.unwrap_or(false) {
                why = Some("already there");
            } else if bx.is_none_or(|x| x.abs() >= 52.5 || bz.abs() >= 34.0) {
                why = Some("outside the pitch");
            } else if by >= 2.5 {
                why = Some("too high");
            } else if bv > self.cfg.speed / 3.6 {
                why = Some("too fast");
            } else if now - self.hs.asked_at > 2.0 {
                why = Some("stopped");
            } else if h.from.is_some_and(|f| now - f > HOLD_MAX) {
                why = Some("over 5 seconds");
            } else if !self.mark[i]
                || self.d2[i].is_none()
                || self.d2[i].unwrap_or(99.0) > (self.cfg.reach + 4.0) * (self.cfg.reach + 4.0)
            {
                why = Some("too far");
            } else if self.stays_home(i) {
                why = Some("defender kept back");
            } else if self.stays_up(i) {
                why = Some("striker kept forward");
            } else if self.out[t] {
                why = Some("left to go out");
            } else {
                let (any, near) = self.others_going(t, Some(i));
                if any && near.sqrt() < self.d2[i].unwrap_or(99.0).sqrt() - 1.0 {
                    why = Some("another player is nearer");
                }
            }
            if why.is_some() {
                self.hold[t] = None;
            } else {
                self.picks[t] = i as u32;
                if h.from.is_none() {
                    h.from = Some(now);
                    self.hold[t] = Some(h);
                }
                first.get_or_insert(i);
            }
        }
        first
    }

    fn cut_time(&self, i: usize, recv: f32) -> Option<f32> {
        if !(self.mark[i] && self.d2[i].is_some() && !self.bad[i]) {
            return None;
        }
        let (tm, mx, mz) = self.cut_meet(i);
        let (px, pz) = (self.px[i]?, self.pz[i]?);
        let (dx, dz) = (mx - px, mz - pz);
        if tm > CUT_MAXT
            || tm > recv - CUT_LEAD
            || dx * dx + dz * dz > self.cfg.cut_run * self.cfg.cut_run
            || mx.abs() > 52.5
            || mz.abs() > 34.0
            || self.stays_home(i)
            || self.stays_up(i)
        {
            return None;
        }
        Some(tm)
    }

    fn cut_step(
        &mut self,
        now: f64,
        sending: bool,
        paused: bool,
        bx: Option<f32>,
        by: f32,
        bz: f32,
        bv: f32,
    ) {
        let Some(bx) = bx.filter(|_| self.seen != 0) else {
            self.cut = Cut::default();
            return;
        };
        let jumped = self.cut.bx.is_some_and(|old| {
            (bx - old).abs() > 5.0 || (bz - self.cut.bz.unwrap_or(bz)).abs() > 5.0
        });
        self.cut.bx = Some(bx);
        self.cut.bz = Some(bz);
        let p = self.last_toucher_last;
        let inside = bx.abs() < 52.5 && bz.abs() < 34.0;
        if let Some(cp) = self.cut.p
            && (jumped
                || p.is_some_and(|i| i != cp)
                || !inside
                || by > CUT_HIGH + 0.4
                || self.d2[cp].is_some_and(|d| d <= ON_BALL)
                || (!paused && now - self.cut.from > 4.0))
        {
            let won = if jumped {
                None
            } else if let Some(i) = p.filter(|&i| i != cp) {
                Some(Self::team_of(i) == self.cut.team)
            } else if !inside || (!paused && now - self.cut.from > 4.0) {
                Some(false)
            } else {
                None
            };
            self.stats.finish_cut(&mut self.cut, won);
        }
        if paused {
            return;
        }
        if let Some(p) = p
            && let Some(d) = self.d2[p]
        {
            if d <= 4.0 {
                self.cut.seen = None;
            } else if self.cut.p.is_none() && self.cut.seen != Some(p) {
                self.cut.seen = Some(p);
                if inside && by <= CUT_HIGH && bv >= CUT_V {
                    self.cut = Cut {
                        p: Some(p),
                        seen: Some(p),
                        bx: Some(bx),
                        bz: Some(bz),
                        team: if p < 11 { 1 } else { 0 },
                        from: now,
                        ..Cut::default()
                    };
                }
            }
        }
        let Some(cp) = self.cut.p else { return };
        if now - self.cut.from < CUT_WAIT {
            return;
        }
        let t = self.cut.team;
        if let Some(s) = self.side[t]
            && bv > 14.0
        {
            for k in 0..=STEPS {
                if self.pathx[k] * s > 52.5 {
                    if self.pathz[k].abs() < 5.0 {
                        self.stats.finish_cut(&mut self.cut, None);
                        return;
                    }
                    break;
                }
            }
        }
        let mut recv = 1e9f32;
        for i in (1 - t) * 11..=(1 - t) * 11 + 10 {
            if self.d2[i].is_some() && (i != cp || self.running(i, RUN)) {
                let tm = self.cut_meet(i).0;
                if tm < recv {
                    recv = tm;
                }
            }
        }
        if let Some(man) = self.cut.man {
            let (x, z) = (self.px[man], self.pz[man]);
            let ux = self.pathx[1] - self.pathx[0];
            let uz = self.pathz[1] - self.pathz[0];
            let s = (ux * ux + uz * uz).sqrt();
            self.cut.held = now - self.cut.t0;
            if let Some(x) = x
                && let Some(z) = z
            {
                let gain =
                    self.cut.d - ((self.cut.x - x).powi(2) + (self.cut.z - z).powi(2)).sqrt();
                if gain > self.cut.gain {
                    self.cut.gain = gain;
                }
                if gain >= 1.0 && !self.cut.ran {
                    self.cut.ran = true;
                }
            }
            if x.is_none()
                || self.d2[man].is_none()
                || (s > 0.05
                    && ((x.unwrap_or(bx) - bx) * ux + (z.unwrap_or(bz) - bz) * uz) / s < -1.0)
            {
                self.cut.man = None;
            }
        }
        if self.cut.man.is_none() {
            let mut best = None;
            let mut bt = f32::INFINITY;
            for i in t * 11 + 1..=t * 11 + 10 {
                if let Some(tm) = self.cut_time(i, recv)
                    && tm < bt
                {
                    best = Some(i);
                    bt = tm;
                }
            }
            if let Some(i) = best {
                let (_, x, z) = self.cut_meet(i);
                let d =
                    (self.px[i].unwrap_or(x) - x).powi(2) + (self.pz[i].unwrap_or(z) - z).powi(2);
                self.cut.man = Some(i);
                self.cut.x = x;
                self.cut.z = z;
                self.cut.d = d.sqrt();
                if self.cut.active.is_none() {
                    self.cut.active = Some(sending && self.cfg.cut_passes && self.test_active());
                    self.cut.first = i;
                    self.cut.initial = self.cut.d;
                    self.cut.t0 = now;
                }
            }
        }
        if let Some(man) = self.cut.man
            && sending
            && self.cfg.cut_passes
            && self.picks[t] == NOBODY
        {
            self.picks[t] = man as u32;
            self.stats.cutting = Some(man);
        }
    }

    fn your_side(&mut self, free: bool) {
        let mut mute = NOBODY;
        if let Some(me) = self.my_team()
            && self.cfg.stay > 0
            && self.cfg.mode == 1
            && free
            && self.seen > 0
        {
            if self.cfg.stay == 2 {
                mute = me as u32;
            } else if let Some(p) = self.last_toucher_last
                && Self::team_of(p) != me
            {
                mute = me as u32;
            }
        }
        self.shared
            .mute
            .store(mute, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Loose {
    pub fn step(&mut self, now: f64, r: &impl ReadMem) {
        self.frame(now, r);
    }

    fn frame(&mut self, now: f64, r: &impl ReadMem) {
        let g_match = self
            .shared
            .g_match
            .load(std::sync::atomic::Ordering::Relaxed);
        let mm = if plausible(g_match) {
            read_ptr(r, g_match).unwrap_or(0)
        } else {
            0
        };
        if mm != self.keep_mm {
            self.keep_mm = mm;
            self.reset_match();
        }
        let ball = if mm != 0 { self.ball(r, mm) } else { None };
        let (bx, by, bz, bv, bvx, bvz) = match ball {
            Some((x, y, z, v, vx, vz)) => (Some(x), y, z, v, vx, vz),
            None => (None, 0.0, 0.0, 0.0, 0.0, 0.0),
        };
        let loose = bx.is_some_and(|x| x.abs() < 52.5)
            && bz.abs() < 34.0
            && by < 2.0
            && bv >= MIN_SPEED
            && bv <= self.cfg.speed / 3.6;
        let mut near = 1e9f32;
        let mut on0 = false;
        let mut on1 = false;
        self.seen = 0;
        self.live = 0;
        for i in 0..22 {
            self.d2[i] = None;
            self.px[i] = None;
            self.pz[i] = None;
            self.mark[i] = false;
            self.state[i] = None;
        }
        if let Some(x) = bx {
            let ms = self.held(r, mm + 0x270);
            let mut active = [0u8; 22];
            let got_active = ms != 0 && r.read(ms + 0x1748, &mut active);
            for i in 0..22 {
                let marked = got_active && active[i] != 0;
                if marked {
                    self.mark[i] = true;
                }
                let at = mm + 0x1dd8 + i * 40;
                let q = if let Some(q) = read_ptr(r, at) {
                    self.live += 1;
                    self.keep.insert(at, q);
                    q
                } else {
                    self.keep.get(&at).copied().unwrap_or(0)
                };
                if q == 0 {
                    continue;
                }
                let mut buf = [0u8; 0x78];
                if r.read(q + 0x55c, &mut buf) {
                    let f = |o: usize| f32::from_le_bytes(buf[o..o + 4].try_into().unwrap());
                    let (px, pz) = (f(0), f(8));
                    if px.abs() <= 55.0 && pz.abs() <= 37.0 {
                        let dx = px - x;
                        let dz = pz - bz;
                        let d2 = dx * dx + dz * dz;
                        self.d2[i] = Some(d2);
                        self.px[i] = Some(px);
                        self.pz[i] = Some(pz);
                        self.state[i] =
                            Some(i32::from_le_bytes(buf[0x74..0x78].try_into().unwrap()));
                        self.track(i, px, pz, now);
                        self.seen += 1;
                        if d2 < near {
                            near = d2;
                        }
                        if d2 <= ON_BALL {
                            if i < 11 {
                                on0 = true;
                            } else {
                                on1 = true;
                            }
                        }
                    }
                }
            }
            self.ball_path(x, bz, bvx, bvz);
            self.find_last();
            self.last_toucher_last = self.last_toucher(r);
            self.find_out();
        } else {
            self.last_toucher_last = None;
        }
        let mut his = if bx.is_some() {
            self.owned(self.last_toucher_last)
        } else {
            None
        };
        if bx.is_some() && his.is_none() {
            his = Some(on0 != on1);
        }
        let sending = self.cfg.mode != 0 && self.cfg.send;
        // `episode` still distinguishes the module being on from the game being off.
        self.episode(loose && his != Some(true) && sending, now);

        let key = bx.map(|x| {
            (
                (x * 1000.0).round() as i32,
                (by * 1000.0).round() as i32,
                (bz * 1000.0).round() as i32,
            )
        });
        let dt = self.last_t.map_or(0.0, |t| (now - t).min(0.1));
        self.last_t = Some(now);
        let paused = self.same >= 10;
        if paused {
            for tm in &mut self.tm {
                if tm.man.is_some() {
                    tm.since += dt;
                }
                if tm.quiet.is_some() {
                    tm.quiet = tm.quiet.map(|q| q + dt);
                }
                if tm.ksafe.is_some() {
                    tm.ksafe = tm.ksafe.map(|k| k + dt);
                }
            }
        }
        let arm = self.flight(bx, bz, bv, loose && his != Some(true), dt, paused);
        let mut going = [false; 2];
        self.picks = [NOBODY, NOBODY];
        if his == Some(true) {
            self.forget(0);
            self.forget(1);
        }
        if self.ep.active && loose && his != Some(true) && sending && self.seen > 0 {
            for t in 0..2 {
                if Some(t) == self.my_team() {
                    self.forget(t);
                    going[t] = self.others_going(t, None).0;
                } else if paused {
                    let man = self.tm[t].man;
                    self.picks[t] = man.map_or(NOBODY, |m| m as u32);
                    going[t] = self.others_going(t, man).0 || man.is_some_and(|i| self.chasing(i));
                } else {
                    let (pick, other) = self.decide(t, now, arm);
                    going[t] = other || self.tm[t].man.is_some_and(|i| self.chasing(i));
                    if key != self.last_key
                        && now - self.ep.start >= GRACE
                        && (going[t]
                            || self.tm[t].man.is_some()
                            || (t * 11 + 1..=t * 11 + 10).any(|i| {
                                self.mark[i]
                                    && self.d2[i]
                                        .is_some_and(|d| d <= self.cfg.reach * self.cfg.reach)
                            }))
                    {
                        let (idle, total) = &mut self.stats.idle[usize::from(arm)];
                        *total += dt;
                        if !going[t] {
                            *idle += dt;
                            self.ep.idle[t] += dt;
                        }
                    }
                    self.picks[t] = pick;
                }
            }
        }
        self.stats.holder = if bx.is_some() {
            self.game_holder(r)
        } else {
            None
        };
        let kept = self.keep_going(now, mm, bx, by, bz, bv, his, sending);
        self.stats.cutting = None;
        self.cut_step(now, sending, paused, bx, by, bz, bv);
        self.your_side(loose && his != Some(true));
        let free = loose && his != Some(true) && self.seen > 0;
        if free {
            self.free_since.get_or_insert(now);
        } else {
            self.free_since = None;
        }

        let take = if self.cfg.mine == 0 && arm && self.free_since.is_some_and(|t| now - t >= WAIT)
        {
            self.cfg.take
        } else {
            2.0
        };
        self.shared.set_take(take);
        let releasing =
            !sending || (his == Some(true) && self.picks[0] == NOBODY && self.picks[1] == NOBODY);
        self.shared
            .release
            .store(u32::from(releasing), std::sync::atomic::Ordering::Relaxed);
        self.shared
            .dry
            .store(u32::from(!arm), std::sync::atomic::Ordering::Relaxed);
        self.shared
            .on
            .store(u32::from(sending), std::sync::atomic::Ordering::Relaxed);
        for t in 0..2 {
            self.shared.pick[t].store(self.picks[t], std::sync::atomic::Ordering::Relaxed);
        }
        self.same = if key.is_some() && key == self.last_key {
            self.same + 1
        } else {
            0
        };
        self.last_key = key;
        // The original's `now:` line, the later reason winning.
        self.stats.now = match (self.stats.cutting, kept) {
            (Some(man), _) => format!("player {man} goes for the pass"),
            (None, Some(man)) => format!("player {man} runs to the ball"),
            _ if his == Some(true) => "a player has the ball".into(),
            _ if bx.is_none() => "no match".into(),
            _ if self.cfg.mode == 0 => "turned off".into(),
            _ if loose => "nobody has the ball".into(),
            _ => "the ball is in play".into(),
        };
        self.stats.state = if bx.is_none() {
            "no match"
        } else if self.cfg.mode == 0 {
            "off"
        } else if paused {
            "paused"
        } else if !arm {
            "test: game"
        } else if kept.is_some() {
            "holding runner"
        } else if self.cut.man.is_some() && sending && self.cfg.cut_passes {
            "cutting pass"
        } else if his == Some(true) {
            "held"
        } else if loose {
            "loose"
        } else {
            "not loose"
        };
        self.observe(
            r,
            now,
            bx,
            by,
            bz,
            bvx,
            bvz,
            loose,
            his == Some(true),
            arm,
            going,
        );
    }
}

fn sane(x: f32, y: f32, z: f32) -> bool {
    x.is_finite()
        && y.is_finite()
        && z.is_finite()
        && x.abs() < 80.0
        && z.abs() < 60.0
        && (-5.0..100.0).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::{SHARED, choose};
    use std::sync::atomic::Ordering::Relaxed;

    const BASE: usize = 0x1000_0000;
    struct Mem {
        data: Vec<u8>,
    }
    impl Mem {
        fn new() -> Self {
            Self {
                data: vec![0; 0x20_0000],
            }
        }
        fn u32(&mut self, off: usize, v: u32) {
            self.data[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        fn u64(&mut self, off: usize, v: u64) {
            self.data[off..off + 8].copy_from_slice(&v.to_le_bytes());
        }
        fn f32(&mut self, off: usize, v: f32) {
            self.data[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    impl ReadMem for Mem {
        fn read(&self, address: usize, out: &mut [u8]) -> bool {
            let Some(off) = address.checked_sub(BASE) else {
                return false;
            };
            let Some(src) = self.data.get(off..off + out.len()) else {
                return false;
            };
            out.copy_from_slice(src);
            true
        }
    }

    #[test]
    fn rejected_shot_needs_a_new_touch_before_it_can_be_cut() {
        static LOCAL: Shared = Shared::new();
        let mut loose = Loose::new(LooseConfig::default(), &LOCAL);
        loose.side[1] = Some(1.0);
        loose.seen = 1;
        loose.last_toucher_last = Some(2);
        loose.d2[2] = Some(25.0);
        loose.ball_path(40.0, 0.0, 20.0, 0.0);
        loose.cut_step(0.0, true, false, Some(40.0), 0.0, 0.0, 20.0);
        assert_eq!(loose.cut.p, Some(2));
        loose.cut_step(0.2, true, false, Some(44.0), 0.0, 0.0, 20.0);
        assert_eq!(loose.cut.p, None);
        loose.cut_step(0.3, true, false, Some(45.0), 0.0, 0.0, 12.0);
        assert_eq!(loose.cut.p, None);
        loose.d2[2] = Some(1.0);
        loose.cut_step(0.4, true, false, Some(46.0), 0.0, 0.0, 12.0);
        loose.d2[2] = Some(9.0);
        loose.cut_step(0.6, true, false, Some(48.0), 0.0, 0.0, 12.0);
        assert_eq!(loose.cut.p, Some(2));
    }

    #[test]
    fn sends_nearest_man_to_loose_ball() {
        SHARED.on.store(0, Relaxed);
        SHARED.release.store(1, Relaxed);
        SHARED.dry.store(0, Relaxed);
        SHARED.pick[0].store(255, Relaxed);
        SHARED.pick[1].store(255, Relaxed);
        SHARED.last[0].store(255, Relaxed);
        SHARED.last[1].store(255, Relaxed);
        SHARED.dlast[0].store(255, Relaxed);
        SHARED.dlast[1].store(255, Relaxed);
        SHARED.mute.store(255, Relaxed);
        SHARED.ai[0].store(0, Relaxed);
        SHARED.ai[1].store(0, Relaxed);
        SHARED.g_match.store(BASE + 0x100, Relaxed);
        SHARED.g_ball.store(BASE + 0x108, Relaxed);
        let mut m = Mem::new();
        let mm = 0x1000usize;
        m.u64(0x100, (BASE + mm) as u64);
        m.u64(0x108, (BASE + 0x2000) as u64);
        m.u64(0x2000 + 0x20, (BASE + 0x3000) as u64);
        // ball: x=0, y=0, z=0, vx=0.9, vy=0, vz=0
        for (i, v) in [0.0f32, 0.0, 0.0, 0.9, 0.0, 0.0].iter().enumerate() {
            m.f32(0x3000 + 0x64 + 4 * i, *v);
        }
        m.u32(0x3000 + 0x288, 255);
        // active mask holder
        m.u64(mm + 0x270, (BASE + 0x4000) as u64);
        for i in 0..22 {
            m.data[0x4000 + 0x1748 + i] = 1;
        }
        let positions: [(f32, f32); 22] = [
            (50.0, 0.0),
            (3.0, -3.0),
            (10.0, -3.0),
            (-10.0, -3.0),
            (-10.0, -3.0),
            (-10.0, -3.0),
            (-10.0, -3.0),
            (-10.0, -3.0),
            (-10.0, -3.0),
            (-10.0, -3.0),
            (-10.0, -3.0),
            (-50.0, 0.0),
            (-3.0, -3.0),
            (-10.0, -3.0),
            (10.0, -3.0),
            (10.0, -3.0),
            (10.0, -3.0),
            (10.0, -3.0),
            (10.0, -3.0),
            (10.0, -3.0),
            (10.0, -3.0),
            (10.0, -3.0),
        ];
        for (i, (x, z)) in positions.iter().enumerate() {
            let q = 0x10000 + i * 0x200;
            m.u64(mm + 0x1dd8 + i * 40, (BASE + q) as u64);
            m.f32(q + 0x55c, *x);
            m.f32(q + 0x55c + 8, *z);
            m.u32(q + 0x55c + 0x74, 1);
        }
        let cfg = LooseConfig::default();
        let mut loose = Loose::new(cfg, &SHARED);
        let mut now = 0.0;
        for _ in 0..100 {
            now += 1.0 / 60.0;
            m.f32(0x3000 + 0x64, (0.9 * now) as f32);
            loose.step(now, &m);
        }
        assert_eq!(SHARED.on.load(Relaxed), 1);
        assert_eq!(SHARED.release.load(Relaxed), 0);
        assert_eq!(SHARED.dry.load(Relaxed), 0);
        assert!((f32::from_bits(SHARED.take.load(Relaxed)) - 2.0).abs() < 1e-6);
        let p0 = SHARED.pick[0].load(Relaxed);
        let p1 = SHARED.pick[1].load(Relaxed);
        assert!(p0 <= 21 && p1 <= 21, "picks {p0} {p1}");
        assert_ne!(p0, p1);
        assert_eq!(p0, 1);
        assert_eq!(p1, 12);
        assert_eq!(choose(&SHARED, Some(0), 0x9999, 9), p0 as i32);
        m.u64(0x100, 0);
        loose.step(now + 0.1, &m);
        assert_eq!(SHARED.ai[0].load(Relaxed), 0);
        assert_eq!(SHARED.last[0].load(Relaxed), NOBODY);
        assert_eq!(SHARED.pick[0].load(Relaxed), NOBODY);
    }
}
