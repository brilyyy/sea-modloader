//! `[match] snow` and `[snow]`: how hard it snows. The snow's numbers are not in the packs: the game
//! writes fixed ones over them when it loads a stadium, so ours are written after that.

use crate::{
    strength,
    texture::{Flakes, Flecks, Texture},
};
use sea_sdk::{Host, memory};
use std::{
    collections::BTreeMap,
    sync::{Mutex, atomic::AtomicPtr},
};

/// The choices of `snow`; a strength is a place in this list, 0 the game's own.
pub const NAMES: [&str; 6] = ["game", "flurries", "light", "moderate", "heavy", "blizzard"];
/// What `[snow]` can set: the flakes, then the numbers of the two textures.
pub const PARAMS: [&str; 11] = [
    "count",
    "size",
    "opacity",
    "speed",
    "texture_colour",
    "texture_size",
    "texture_grains",
    "screen_texture_colour",
    "screen_texture_share",
    "screen_texture_size",
    "screen_texture_strokes",
];

/// The least and most of one of [`PARAMS`], and whether it is a whole number.
pub fn range(name: &str) -> (f64, f64, bool) {
    match name {
        "count" => (1.0, strength::MOST_DROPS.into(), true),
        "texture_colour" | "screen_texture_colour" => (0.0, 255.0, true),
        "texture_size" => (1.0, 20.0, false),
        "texture_grains" => (1.0, 32.0, true),
        "screen_texture_share" | "screen_texture_strokes" => (0.0, 1.0, false),
        "screen_texture_size" => (1.0, 32.0, false),
        _ => (0.0, f32::MAX.into(), false),
    }
}

/// The first four of [`PARAMS`]; `None` keeps the game's.
pub type Numbers = [Option<f32>; 4];

/// Count, size, opacity and fall speed (the game's: 1000, 0.04, 1.17, 3), then the textures.
type Preset = ([f32; 4], Flakes, Flecks);

const fn preset(numbers: [f32; 4], size: f64, grains: u32, share: f64, fleck: f64) -> Preset {
    let flakes = Flakes {
        colour: 235,
        size,
        grains,
    };
    let flecks = Flecks {
        colour: 220,
        share,
        size: fleck,
        strokes: 0.0,
    };
    (numbers, flakes, flecks)
}

/// For each strength after `"game"`.
const TABLE: [Preset; 5] = {
    let mut table = [
        preset([300.0, 0.030, 1.2, 2.5], 5.0, 1, 0.004, 2.0),
        preset([700.0, 0.035, 1.3, 2.8], 7.0, 2, 0.008, 2.5),
        preset([1500.0, 0.040, 1.4, 3.0], 10.0, 4, 0.015, 3.0),
        preset([3000.0, 0.045, 1.5, 3.4], 14.0, 7, 0.025, 3.5),
        preset([6000.0, 0.050, 1.6, 5.0], 17.0, 10, 0.040, 4.0),
    ];
    // A blizzard drives some of it past the lens.
    table[4].2.strokes = 0.5;
    table
};

/// The strength for the snow of one hour, cm.
pub fn from_cm(cm: f64) -> usize {
    match cm {
        cm if cm < 0.2 => 1,
        cm if cm < 0.5 => 2,
        cm if cm < 1.5 => 3,
        cm if cm < 3.0 => 4,
        _ => 5,
    }
}

/// The flakes and textures of a strength, with `[snow]` over it. `texture`: our textures always or
/// never; `None`: only with a number for them, else the game's own.
pub fn of(
    set: &BTreeMap<&'static str, f64>,
    texture: Option<bool>,
    strength: usize,
) -> (Numbers, Vec<Texture>) {
    let found = strength.checked_sub(1).and_then(|at| TABLE.get(at));
    let numbers = std::array::from_fn(|i| {
        let own = set.get(PARAMS[i]).map(|&n| n as f32);
        own.or(found.map(|p| p.0[i]))
    });
    let own = PARAMS[4..].iter().any(|name| set.contains_key(name));
    if !texture.unwrap_or(own) {
        return (numbers, Vec::new());
    }
    // Those of "light" where the strength has none.
    let &(_, mut flakes, mut flecks) = found.unwrap_or(&TABLE[1]);
    let get = |name| set.get(name).copied();
    flakes.colour = get("texture_colour").map_or(flakes.colour, |n| n as u8);
    flakes.size = get("texture_size").unwrap_or(flakes.size);
    flakes.grains = get("texture_grains").map_or(flakes.grains, |n| n as u32);
    flecks.colour = get("screen_texture_colour").map_or(flecks.colour, |n| n as u8);
    flecks.share = get("screen_texture_share").unwrap_or(flecks.share);
    flecks.size = get("screen_texture_size").unwrap_or(flecks.size);
    flecks.strokes = get("screen_texture_strokes").unwrap_or(flecks.strokes);
    (
        numbers,
        vec![Texture::Flakes(flakes), Texture::Flecks(flecks)],
    )
}

/// The function that writes the game's numbers into the snow of a stadium.
const SETUP: &str = "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 41 56 48 83 ec 20 48 8b 41 10 48 8b f1 48 2b 41 08";
/// The bytes of it that a hook moves: three whole instructions.
const SETUP_HEAD: &str = "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18";
static ORIGINAL: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());
static WANTED: Mutex<Numbers> = Mutex::new([None; 4]);

/// The numbers of the next stadium that loads.
pub fn set(numbers: Numbers) {
    if let Ok(mut wanted) = WANTED.lock() {
        *wanted = numbers;
    }
}

type Setup = unsafe extern "system" fn(usize) -> usize;

#[allow(unsafe_code)]
unsafe extern "system" fn setup(snow: usize) -> usize {
    // SAFETY: stored before the function was sent here.
    let Some(original) = (unsafe { memory::original::<Setup>(&ORIGINAL) }) else {
        return 0;
    };
    // SAFETY: the argument as it came.
    let result = unsafe { original(snow) };
    let [count, size, opacity, speed] = WANTED.lock().map_or([None; 4], |wanted| *wanted);
    // SAFETY: fields of the object the function just filled; a bad address is not written.
    unsafe {
        if let Some(count) = count {
            memory::poke(snow + 0x38, count as u32);
        }
        for (at, value) in [(0x44, size), (0x48, size), (0xec, opacity), (0x128, speed)] {
            if let Some(value) = value {
                memory::poke(snow + at, value);
            }
        }
    }
    result
}

#[allow(unsafe_code)]
pub fn install(host: &Host) {
    // SAFETY: the start of the only match, whole instructions without an address, and the detour has
    // the argument and result of the function.
    let hooked = unsafe {
        host.find(SETUP)
            .and_then(|at| host.hook(at, SETUP_HEAD, setup as Setup as *const (), &ORIGINAL))
    };
    if let Err(e) = hooked {
        host.log(&format!("the snow keeps the game's numbers: {}", e.0));
    }
}
