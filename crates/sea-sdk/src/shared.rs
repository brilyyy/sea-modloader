//! Numbers one plugin publishes and others read, also from a detour. A seqlock over a
//! [`SharedBlock`]: one writer, no lock and no allocation on either side.

use crate::abi::{SHARED_VALUES, SharedBlock};
use std::sync::atomic::{Ordering, fence};

/// The writing end, from [`Host::publish`](crate::Host::publish). Not `Clone`: one writer.
#[derive(Debug)]
pub struct Publisher(&'static SharedBlock);

impl Publisher {
    pub(crate) fn new(block: &'static SharedBlock) -> Self {
        Self(block)
    }

    /// Replaces all values at once. A `NaN`, and every place after `values`, is "not set". More
    /// than [`SHARED_VALUES`] are cut off. Takes effect at once, also when the plugin is refused.
    pub fn set(&mut self, values: &[f32]) {
        let SharedBlock { seq, data } = self.0;
        // Odd already after a clear.
        let busy = seq.load(Ordering::Relaxed) | 1;
        seq.store(busy, Ordering::Relaxed);
        fence(Ordering::Release);
        for (at, slot) in data.iter().enumerate() {
            let value = values.get(at).copied().unwrap_or(f32::NAN);
            slot.store(value.to_bits(), Ordering::Relaxed);
        }
        // Never back to 0, which means "nothing published".
        seq.store(busy.wrapping_add(1).max(2), Ordering::Release);
    }
}

/// The reading end, from [`Host::shared`](crate::Host::shared). Safe to use on a game thread.
#[derive(Clone, Copy, Debug)]
pub struct Shared(&'static SharedBlock);

impl Shared {
    pub(crate) fn new(block: &'static SharedBlock) -> Self {
        Self(block)
    }

    /// The first `N` values of one [`Publisher::set`], `NaN` where not set. `None`: nothing was
    /// published yet, the writer was busy at every try, or Sea emptied the block because its writer
    /// stopped.
    pub fn get<const N: usize>(&self) -> Option<[f32; N]> {
        const { assert!(N <= SHARED_VALUES) };
        let SharedBlock { seq, data } = self.0;
        for _ in 0..4 {
            let before = seq.load(Ordering::Acquire);
            if before == 0 {
                return None;
            }
            if before % 2 == 0 {
                let values =
                    std::array::from_fn(|at| f32::from_bits(data[at].load(Ordering::Relaxed)));
                fence(Ordering::Acquire);
                if seq.load(Ordering::Relaxed) == before {
                    return Some(values);
                }
            }
            std::hint::spin_loop();
        }
        None
    }

    /// The published values, and `fallback` for each one that is not there: give the settings of
    /// your own mod, so that they count when nobody set the value.
    pub fn get_or<const N: usize>(&self, fallback: [f32; N]) -> [f32; N] {
        let Some(values) = self.get::<N>() else {
            return fallback;
        };
        std::array::from_fn(|at| {
            if values[at].is_nan() {
                fallback[at]
            } else {
                values[at]
            }
        })
    }

    /// Changes with every [`Publisher::set`], 0 before the first one. A number that stays for long
    /// means the publisher stopped. It is odd in a block that Sea emptied.
    pub fn version(&self) -> u32 {
        self.0.seq.load(Ordering::Acquire)
    }
}
