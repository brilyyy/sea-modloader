//! Finds the hits in the places a ball is moved to.

/// Change of speed in m/s that counts as a hit.
const LEAST: f32 = 5.0;
/// m/s: a step that changes less is calm. A hit needs `CALM_STEPS` of them before it, or a ball
/// that is carried would be hit all the time.
const CALM: f32 = 2.0;
const CALM_STEPS: u32 = 2;
/// The game moves its balls in steps of this many a second.
const STEPS: f32 = 60.0;
/// Metres in one step and seconds between two: more is a ball put somewhere else.
const JUMP: f32 = 2.5;
const GAP: f32 = 0.1;
/// Metres between a ball and its picture, which is some steps behind.
const NEAR: f32 = 3.0;

#[derive(Clone, Copy)]
struct Hit {
    time: f32,
    /// Change of velocity, m/s.
    force: [f32; 3],
    /// Two steps are in it.
    whole: bool,
}

#[derive(Clone, Copy)]
struct Track {
    ball: usize,
    time: f32,
    at: [f32; 3],
    /// Unknown in the first step.
    speed: Option<[f32; 3]>,
    calm: u32,
    hit: Option<Hit>,
}

/// The balls that moved last: a replay has its own beside the match's.
pub struct Balls {
    tracks: [Track; 4],
    /// Number of hits and the strongest one in m/s, for the log.
    pub seen: (u32, f32),
    /// For the test: time, ball, height, speed before and after, change.
    pub list: [(f32, usize, f32, f32, f32, f32); 32],
}

fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|v| v * v).sum::<f32>().sqrt()
}

fn minus(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

impl Balls {
    pub const NEW: Self = Self {
        tracks: [Track {
            ball: 0,
            time: f32::NEG_INFINITY,
            at: [0.0; 3],
            speed: None,
            calm: 0,
            hit: None,
        }; 4],
        seen: (0, 0.0),
        list: [(0.0, 0, 0.0, 0.0, 0.0, 0.0); 32],
    };

    /// The game moves `ball` to `at`, `now` in seconds.
    pub fn moved(&mut self, ball: usize, at: [f32; 3], now: f32) {
        let i = (0..self.tracks.len())
            .find(|&i| self.tracks[i].ball == ball)
            .or_else(|| {
                (0..self.tracks.len())
                    .min_by(|&a, &b| self.tracks[a].time.total_cmp(&self.tracks[b].time))
            })
            .unwrap_or(0);
        let track = &mut self.tracks[i];
        let step = minus(at, track.at);
        // Also false for a NaN.
        let follows = track.ball == ball && now - track.time <= GAP && length(step) <= JUMP;
        if !follows {
            *track = Track {
                ball,
                time: now,
                at,
                speed: None,
                calm: 0,
                hit: None,
            };
            return;
        }
        let speed = step.map(|v| v * STEPS);
        if let Some(before) = track.speed {
            let force = minus(speed, before);
            let change = length(force);
            if change >= LEAST && track.calm >= CALM_STEPS {
                track.hit = Some(Hit {
                    time: now,
                    force,
                    whole: false,
                });
                self.list[self.seen.0 as usize % 32] =
                    (now, ball, at[1], length(before), length(speed), change);
                self.seen = (self.seen.0 + 1, self.seen.1.max(change));
            } else if let Some(hit) = &mut track.hit
                && !hit.whole
            {
                // The step after a hit: a kick is often spread over two.
                hit.whole = true;
                let both = std::array::from_fn(|i| hit.force[i] + force[i]);
                if change >= CALM && length(both) > length(hit.force) {
                    hit.force = both;
                    hit.time = now;
                    self.seen.1 = self.seen.1.max(length(both));
                }
            }
            track.calm = if change < CALM { track.calm + 1 } else { 0 };
        }
        track.speed = Some(speed);
        track.at = at;
        track.time = now;
    }

    /// The last hit of the ball drawn at `at`: direction of the force, change of speed in m/s and
    /// seconds since then.
    pub fn hit(&self, at: [f32; 3], now: f32) -> Option<([f32; 3], f32, f32)> {
        let far = |track: &Track| length(minus(track.at, at));
        let track = self
            .tracks
            .iter()
            .filter(|track| far(track) < NEAR)
            .min_by(|a, b| far(a).total_cmp(&far(b)))?;
        let hit = track.hit?;
        let change = length(hit.force);
        Some((hit.force.map(|v| v / change), change, now - hit.time))
    }
}
