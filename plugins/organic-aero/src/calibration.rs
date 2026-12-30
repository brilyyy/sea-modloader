//! Fixed sample budgets. The game threads only copy values, the timer formats the log.
use crate::organic::Vec3;
use sea_sdk::Host;
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

struct Samples<T, const N: usize> {
    slots: [OnceLock<T>; N],
    next: AtomicUsize,
    read: AtomicUsize,
}

impl<T, const N: usize> Samples<T, N> {
    const fn new() -> Self {
        Self {
            slots: [const { OnceLock::new() }; N],
            next: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
        }
    }

    fn push(&self, value: T) {
        if self.next.load(Relaxed) < N
            && let Some(slot) = self.slots.get(self.next.fetch_add(1, Relaxed))
        {
            let _ = slot.set(value);
        }
    }

    fn drain(&self, mut log: impl FnMut(usize, &T)) {
        let mut i = self.read.load(Relaxed);
        while let Some(value) = self.slots.get(i).and_then(OnceLock::get) {
            i += 1;
            log(i, value);
        }
        self.read.store(i, Relaxed);
    }
}

static KICKS: Samples<(u32, Vec3, Vec3), 400> = Samples::new();
static FLIGHTS: Samples<(Vec3, Vec3, [f32; 3]), 6> = Samples::new();
static PUDDLES: Samples<(f32, f32, [f32; 2]), 10> = Samples::new();
static STEPS: AtomicUsize = AtomicUsize::new(0);

pub fn kick(contact: u32, velocity: Vec3, spin: Vec3) {
    KICKS.push((contact, velocity, spin));
}

pub fn flight(velocity: Vec3, spin: Vec3, position: [f32; 3]) {
    if STEPS.load(Relaxed) < 3600 && (STEPS.fetch_add(1, Relaxed) + 1).is_multiple_of(600) {
        FLIGHTS.push((velocity, spin, position));
    }
}

pub fn puddle(depth: f32, speed: f32, place: [f32; 2]) {
    PUDDLES.push((depth, speed, place));
}

pub fn drain(host: &Host) {
    PUDDLES.drain(|i, (depth, speed, [x, z])| {
        host.log(&format!(
            "puddle {i}/10 depth {depth:.2} speed in {speed:.1} m/s at x {x:.1} z {z:.1}"
        ));
    });
    KICKS.drain(|i, (contact,v,w)| {
        let horizontal = v.x.hypot(v.z);
        let loft = if horizontal > 0.0 {v.y.atan2(horizontal).to_degrees()} else {0.0};
        host.log(&format!("kick {i}/400 contact {contact} speed {:.3} horizontal {horizontal:.3} loft {loft:.2} velocity {v:.3?} spin {w:.3?}",v.norm()));
    });
    FLIGHTS.drain(|i, (v, w, p)| {
        host.log(&format!(
            "flight {i}/6 step {} speed {:.2} m/s spin {w:.2?} position {p:.2?}",
            i * 600,
            v.norm()
        ));
    });
}

#[test]
fn timer_reads_each_sample_once_and_stops_at_limit() {
    let samples = Samples::<_, 2>::new();
    let mut got = Vec::new();
    for value in 10..13 {
        samples.push(value);
        samples.drain(|i, v| got.push((i, *v)));
    }
    assert_eq!(got, [(1, 10), (2, 11)]);
}
