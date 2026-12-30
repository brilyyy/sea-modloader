//! Lightning and its thunder during a storm, now and then, one at a time.

use crate::lightning;
use sea_sdk::{Host, SoundId};
use std::time::{Duration, Instant};

const FADE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Thunder {
    next: Option<Instant>,
    /// The thunder of the last flash, on its way.
    coming: Option<(Instant, String)>,
    sound: Option<SoundId>,
}

/// Seconds until the next flash. Never more often than every second: more flashes can cause seizures.
pub fn wait((min, max): (f32, f32), chance: f32) -> Duration {
    let seconds = min + (max - min).max(0.0) * chance;
    Duration::try_from_secs_f32(seconds.max(1.0)).unwrap_or(Duration::MAX)
}

/// How far a lightning is, from `chance`: the seconds until its thunder, how bright it is, 0 to 1, and
/// the kind of its sound.
pub fn distance(chance: f32) -> (f32, f32, &'static str) {
    let kind = match chance {
        c if c < 0.35 => "near",
        c if c < 0.75 => "mid",
        _ => "far",
    };
    (0.4 + 6.0 * chance, 1.0 - 0.4 * chance, kind)
}

impl Thunder {
    /// Call it often. `chance(n)` is a number from 0 to 1.
    pub fn tick(
        &mut self,
        host: &Host,
        on: bool,
        (thunder, light): (bool, bool),
        between: (f32, f32),
        volume: f32,
        chance: impl Fn(u32) -> f32,
    ) {
        if !on {
            (self.next, self.coming) = (None, None);
            if let Some(sound) = self.sound.take()
                && let Err(e) = host.stop_sound(sound, FADE)
            {
                host.log(&e.0);
            }
            return;
        }
        let now = Instant::now();
        // Past the end of the clock is never.
        let Some(next) = now.checked_add(wait(between, chance(1))) else {
            return;
        };
        if now >= *self.next.get_or_insert(next) {
            self.next = Some(next);
            let (seconds, bright, kind) = distance(chance(3));
            host.log(&format!("lightning, {kind}"));
            if light {
                lightning::flash(bright);
            }
            let number = if chance(2) < 0.5 { 1 } else { 2 };
            let which = format!("content/thunder_{kind}_{number}.wav");
            // Flashes closer than their thunder: the first one still sounds.
            if thunder && self.coming.is_none() {
                self.coming = Some((now + Duration::from_secs_f32(seconds), which));
            }
        }
        if let Some((_, which)) = self.coming.take_if(|c| now >= c.0) {
            match host.sound(&which, volume) {
                Ok(sound) => self.sound = Some(sound),
                Err(e) => host.log(&e.0),
            }
        }
    }
}
