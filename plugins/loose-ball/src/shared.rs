//! The lock-free block shared by the 60 Hz worker and the game's choice hook.
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

pub const NOBODY: u32 = 255;
pub const MIN_SPEED: f32 = 0.8;

pub struct Shared {
    pub g_match: AtomicUsize,
    pub g_ball: AtomicUsize,
    pub on: AtomicU32,
    pub take: AtomicU32,
    pub pick: [AtomicU32; 2],
    pub count: [AtomicU32; 2],
    pub last: [AtomicU32; 2],
    pub release: AtomicU32,
    pub dry: AtomicU32,
    pub dlast: [AtomicU32; 2],
    pub dcount: [AtomicU32; 2],
    pub calls: [AtomicU32; 2],
    pub had: [AtomicU32; 2],
    pub ai: [AtomicU64; 2],
    pub mute: AtomicU32,
    pub mlast: [AtomicU32; 2],
    pub mcount: [AtomicU32; 2],
}

impl Shared {
    pub const fn new() -> Self {
        Self {
            g_match: AtomicUsize::new(0),
            g_ball: AtomicUsize::new(0),
            on: AtomicU32::new(0),
            take: AtomicU32::new(0x4000_0000),
            pick: [AtomicU32::new(255), AtomicU32::new(255)],
            count: [AtomicU32::new(0), AtomicU32::new(0)],
            last: [AtomicU32::new(255), AtomicU32::new(255)],
            release: AtomicU32::new(1),
            dry: AtomicU32::new(0),
            dlast: [AtomicU32::new(255), AtomicU32::new(255)],
            dcount: [AtomicU32::new(0), AtomicU32::new(0)],
            calls: [AtomicU32::new(0), AtomicU32::new(0)],
            had: [AtomicU32::new(0), AtomicU32::new(0)],
            ai: [AtomicU64::new(0), AtomicU64::new(0)],
            mute: AtomicU32::new(255),
            mlast: [AtomicU32::new(255), AtomicU32::new(255)],
            mcount: [AtomicU32::new(0), AtomicU32::new(0)],
        }
    }
    pub fn set_take(&self, v: f32) {
        self.take.store(v.to_bits(), Relaxed);
    }
    pub fn asked(&self) -> u32 {
        self.calls[0]
            .load(Relaxed)
            .wrapping_add(self.calls[1].load(Relaxed))
    }
}

pub static SHARED: Shared = Shared::new();

/// The bookkeeping of the original choice hook: `ai` is the game's match/AI pointer and `choice`
/// the player the game picked. Returns the player to store.
pub fn choose(shared: &Shared, team: Option<usize>, ai: usize, choice: i32) -> i32 {
    let c = choice as u32;
    if let Some(t) = team.filter(|&t| t <= 1) {
        shared.ai[t].store(ai as u64, Relaxed);
        shared.calls[t].fetch_add(1, Relaxed);
        if c <= 0x15 {
            shared.had[t].fetch_add(1, Relaxed);
        }
    }
    let dry = shared.dry.load(Relaxed) != 0;
    let mute = shared.mute.load(Relaxed);
    if !dry && mute <= 1 && team == Some(mute as usize) && c <= 0x15 && c != 0 && c != 0xb {
        shared.mlast[mute as usize].store(c, Relaxed);
        shared.mcount[mute as usize].fetch_add(1, Relaxed);
        return NOBODY as i32;
    }
    if shared.release.load(Relaxed) != 0 {
        if !dry
            && c <= 0x15
            && let Some(t) = team.filter(|&t| t <= 1)
            && shared.last[t].load(Relaxed) == c
        {
            shared.last[t].store(NOBODY, Relaxed);
            return NOBODY as i32;
        }
    } else if shared.on.load(Relaxed) != 0
        && let Some(t) = team.filter(|&t| t <= 1)
    {
        let p = shared.pick[t].load(Relaxed);
        if p <= 0x15 {
            if !dry {
                shared.last[t].store(p, Relaxed);
                shared.count[t].fetch_add(1, Relaxed);
                return p as i32;
            }
            shared.dlast[t].store(p, Relaxed);
            shared.dcount[t].fetch_add(1, Relaxed);
        }
    }
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_follows_pick_and_holds_choices() {
        let s = Shared::new();
        s.release.store(0, Relaxed);
        s.on.store(1, Relaxed);
        s.pick[0].store(7, Relaxed);
        assert_eq!(choose(&s, Some(0), 0x1000, 9), 7);
        assert_eq!(s.count[0].load(Relaxed), 1);
        assert_eq!(s.last[0].load(Relaxed), 7);
        assert_eq!(s.calls[0].load(Relaxed), 1);
        assert_eq!(s.had[0].load(Relaxed), 1);
        // dry mode counts but lets the game's choice through
        s.dry.store(1, Relaxed);
        assert_eq!(choose(&s, Some(0), 0x1000, 9), 9);
        assert_eq!(s.dcount[0].load(Relaxed), 1);
        s.release.store(1, Relaxed);
        assert_eq!(choose(&s, Some(0), 0x1000, 7), 7);
        // release suppresses repeating the last value once
        s.dry.store(0, Relaxed);
        s.on.store(0, Relaxed);
        s.release.store(1, Relaxed);
        s.last[0].store(7, Relaxed);
        assert_eq!(choose(&s, Some(0), 0x1000, 7), 255);
        assert_eq!(s.last[0].load(Relaxed), 255);
        // mute blocks the human team's calls except 0 and 11
        s.mute.store(1, Relaxed);
        assert_eq!(choose(&s, Some(1), 0x2000, 3), 255);
        assert_eq!(choose(&s, Some(1), 0x2000, 11), 11);
    }
}
