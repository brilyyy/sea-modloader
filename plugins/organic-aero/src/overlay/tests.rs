use super::*;
use crate::config::Config;
use std::{fmt::Write as _, process::Command};

/// Keys as one letter each: up/down by one, U/D by the big step, off, n = on.
const SCRIPTS: [&str; 14] = [
    "",
    "u",
    "d",
    "U",
    "D",
    "o",
    "n",
    "on",
    "uuon",
    "UUUUUUUUUUUUUUUUUUUUUUUUU",
    "DDDDDDDDDDDDDDDDDDDDDDDDD",
    "UUUUUUUUUUUUUUUUUUUUUUUUUon",
    "uuuddo",
    "ooouuu",
];

fn action(letter: char) -> Press {
    match letter {
        'u' => Press::Step { dir: 1, big: false },
        'd' => Press::Step {
            dir: -1,
            big: false,
        },
        'U' => Press::Step { dir: 1, big: true },
        'D' => Press::Step { dir: -1, big: true },
        'o' => Press::Set(false),
        _ => Press::Set(true),
    }
}

/// Four states of the running game; the Lua driver below writes the same numbers.
fn live(variant: usize) -> Live<'static> {
    let vars = std::array::from_fn(|i| 0.96 + 0.01 * i as f32);
    let base = Live {
        linked: true,
        last_kick: Some((
            3,
            Vec3 {
                x: 0.3,
                y: 0.1,
                z: 0.4,
            },
        )),
        shares: [1.5, 0.75, 0.5, 2.0, 1.25],
        vars,
        touched: 5,
        seen: 7,
        felt: 11,
        turned: 3,
        real: 9,
        pitch: Some(1),
        rbhook: true,
        wind: [1.5, 0.25],
        phys_state: 1,
        net: 4,
        hit_watching: true,
        deflected: 4,
        keepers: 1,
        softened: 2,
        ..Live::default()
    };
    match variant {
        0 => base,
        1 => Live {
            last_kick: Some((
                5,
                Vec3 {
                    x: 0.5,
                    y: 0.2,
                    z: 0.0,
                },
            )),
            pitch: Some(3),
            wet: true,
            snow: true,
            wind: [0.125, 2.0],
            phys_state: 2,
            phys_other: 500,
            net: 2,
            hit_watching: false,
            ..base
        },
        2 => Live {
            linked: false,
            last_kick: None,
            seen: 0,
            pitch: None,
            rbhook: false,
            wind: [1.0, 1.0],
            phys_state: 0,
            net: 1,
            ..base
        },
        _ => Live {
            touch_why: Some("not found"),
            aero_why: Some("not found"),
            hit_why: Some("not found"),
            linked: false,
            rbhook: false,
            phys_state: 0,
            net: 0,
            ..base
        },
    }
}

/// The rows of each page to compare; every selection is tried with every script.
const ROWS: [usize; 2] = [51, 38];

fn page_after(page: usize, row: usize, script: &str, variant: usize) -> String {
    let mut menus = Menus {
        page,
        ..Menus::default()
    };
    menus.selected[page] = row;
    let mut cfg = Config::default();
    let live = live(variant);
    for letter in script.chars() {
        press(&mut menus, &mut cfg, &live, action(letter));
    }
    render(&menus, &cfg, &live)
}

#[test]
fn three_digits() {
    assert_eq!(
        (g3(2.29004), g3(50.0), g3(0.0)),
        ("2.29".into(), "50".into(), "0".into())
    );
}

#[test]
fn row_counts_keys_and_presets() {
    for (page, count) in ROWS.into_iter().enumerate() {
        assert_eq!(rows(page, &Live::default()).len(), count);
    }
    let mut menus = Menus::default();
    let mut cfg = Config::default();
    let live = Live::default();
    assert!(!press(&mut menus, &mut cfg, &live, Press::Up));
    assert_eq!(menus.selected, [50, 0]);
    assert!(press(&mut menus, &mut cfg, &live, Press::Set(false)));
    assert!(!cfg.organic.log);
    menus.selected[BALL] = 1;
    cfg.organic.pass_speed = 110.0;
    assert_eq!(ball_preset_name(&cfg.organic), "changed by you");
    assert!(press(&mut menus, &mut cfg, &live, Press::Set(true)));
    // The preset leaves the log switch alone.
    assert_eq!((cfg.organic.pass_speed, cfg.organic.log), (100.0, false));
    assert!(press(&mut menus, &mut cfg, &live, Press::Save));
}

#[test]
fn every_page_fits_with_the_largest_values() {
    let long = "x".repeat(120);
    let live = Live {
        touched: u32::MAX,
        seen: u32::MAX,
        felt: u32::MAX,
        turned: u32::MAX,
        real: u32::MAX,
        deflected: u32::MAX,
        keepers: u32::MAX,
        softened: u32::MAX,
        phys_other: u32::MAX,
        phys_state: 2,
        shares: [10.0; 5],
        vars: [1.6; VAR_COUNT],
        env_wind: true,
        env_air: Some(1.5),
        wind: [-10.0, -10.0],
        snow: true,
        net: 2,
        last_kick: Some((
            31,
            Vec3 {
                x: -99.0,
                y: 99.0,
                z: -99.0,
            },
        )),
        ..live(0)
    };
    let refused = Live {
        hit_why: Some(&long),
        ..live
    };
    for page in [BALL, AERO] {
        for row in 0..ROWS[page] {
            for script in [
                "",
                "UUUUUUUUUUUUUUUUUUUUUUUUU",
                "DDDDDDDDDDDDDDDDDDDDDDDDD",
                "o",
            ] {
                for live in [&live, &refused] {
                    let mut menus = Menus {
                        page,
                        ..Menus::default()
                    };
                    menus.selected[page] = row;
                    let mut cfg = Config::default();
                    for letter in script.chars() {
                        press(&mut menus, &mut cfg, live, action(letter));
                    }
                    let text = render(&menus, &cfg, live);
                    assert!(text.lines().count() <= 40 && text.len() <= 4096, "{text}");
                    // Nothing was cut off the end.
                    let help = &rows(page, live)[row].help;
                    let end = if page == BALL {
                        "kicks:"
                    } else {
                        help.split_whitespace().next_back().unwrap()
                    };
                    assert!(text.lines().next_back().unwrap().contains(end), "{text}");
                }
            }
        }
    }
}

/// Runs the original module with `driver` appended, so that it sees the module's locals.
fn lua(module: &str, driver: &str) -> Vec<String> {
    let folder = std::path::PathBuf::from(std::env::var_os("ORGANIC_LUA").expect("ORGANIC_LUA"));
    let source = std::fs::read_to_string(folder.join(module)).unwrap();
    let body = source.trim_end().strip_suffix("return m").unwrap();
    let script = std::env::temp_dir().join(format!("{module}-{}.lua", std::process::id()));
    // What Sider gives a module, and nothing of Windows.
    let stubs = "log = function() end\n\
        local real = require('ffi')\n\
        ffi = setmetatable({ cdef = function() end, load = function() return {} end }, { __index = real })\n";
    std::fs::write(&script, format!("{stubs}{body}\n{driver}")).unwrap();
    let output = Command::new("luajit").arg(&script).output().unwrap();
    std::fs::remove_file(script).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    text.split_terminator('\u{1}').map(str::to_owned).collect()
}

/// Writes the game's numbers and presses keys.
const DRIVER: &str = r#"
local function at(b) return tonumber(ffi.cast('uint64_t', ffi.cast('void *', b))) end
local function f(a, v) ffi.cast('float *', a)[0] = v end
local function u(a, v) ffi.cast('uint32_t *', a)[0] = v end
local CODES = { u = KEY.inc, d = KEY.dec, U = KEY.inc10, D = KEY.dec10, o = KEY.off1, n = KEY.on1 }
local function keys(script)
    for k, v in pairs(P0) do P[k] = v end
    for k in pairs(LAST) do LAST[k] = nil end
    ST.ok, ST.page, ST.aero = false, nil, nil
    for letter in script:gmatch('.') do UI.seen = UI.frame; m.key_down(nil, CODES[letter]) end
end
"#;

const BALL_DRIVER: &str = r#"
local page_, aero_ = ffi.new('uint8_t[0x8000]'), ffi.new('uint8_t[0x4000]')
local function live(variant)
    local page, aero = at(page_), at(aero_)
    local seen, contact, v = 7, 3, { 0.3, 0.1, 0.4 }
    if variant == 1 then contact, v = 5, { 0.5, 0.2, 0 } end
    if variant == 2 then seen = 0 end
    ST.ok, ST.page, ST.why = variant ~= 3, page, 'not found'
    ST.aero = (variant < 2) and aero or nil
    u(page + OFF.idx, seen); u(page + OFF.cnt, 5)
    local r = page + RING + 6 * REC
    u(r, contact); f(r + 8, v[1]); f(r + 12, v[2]); f(r + 16, v[3])
    for i, x in ipairs({ 1.5, 0.75, 0.5, 2, 1.25 }) do f(aero + 0x13c + 4 * i, x) end
    for i = 0, 12 do f(aero + VAR_AT + 4 * i, 0.96 + 0.01 * i) end
end
"#;

const AERO_DRIVER: &str = r#"
local page_ = ffi.new('uint8_t[0x8000]')
local hit, hit_u
for i = 1, 60 do
    local name, value = debug.getupvalue(HIT.status, i)
    if not name then break end
    if name == 'ST' then hit = value elseif name == 'U' then hit_u = i end
end
local counts = ffi.new('uint32_t[128]')
counts[3], counts[98], counts[42] = 4, 1, 2
debug.setupvalue(HIT.status, hit_u, counts)
local STATES = { 'waiting for a match', 'off (not recognised on this game version)', 'off: another net mod is changing the net',
    'off (the game\'s own net)', 'soft', 'soft, waiting for a match' }
local function live(variant)
    local page = at(page_)
    ST.ok, ST.page, ST.why = variant ~= 3, page, 'not found'
    u(page + DB + D.bcnt, 11); u(page + DB + D.bdn, 3)
    u(page + NEW + 0xc3c, ({ 1, 3, 0xffffffff, 1 })[variant + 1]); u(page + NEW + 0xc40, 9)
    local wind = ({ { 1.5, 0.25 }, { 0.125, 2 }, { 1, 1 }, { 1.5, 0.25 } })[variant + 1]
    f(page + NEW + 0x600, wind[1]); f(page + NEW + 0x604, wind[2])
    ST.wet = variant == 1 and 1 or 0
    ST.weather = variant == 1 and 2 or 0
    ST.rbhook = variant < 2
    NET.state = STATES[({ 4, 2, 1, 0 })[variant + 1] + 1]
    NET.out = ({ [1] = 'another net mod', [2] = 'game version not recognised' })[variant]
    TB.state = ({ 'ON', 'off (the game\'s own numbers)', 'waiting for the ball (start a match)', 'waiting for the ball (start a match)' })[variant + 1]
    TB.other = variant == 1 and 500 or 0
    hit.ok, hit.why, hit.alive = variant ~= 3, 'not found', variant ~= 1
end
"#;

/// What must be the same as in the original although the words are ours: the numbers and ON or OFF of
/// each row, and one value of ours for each value of theirs on the selected row.
struct Same(std::collections::HashMap<(usize, bool, String), String>);

impl Same {
    fn check(&mut self, row: usize, ours: &str, theirs: &str) {
        let values = |page: &str| -> Vec<(bool, String)> {
            page.lines()
                .skip(1)
                .filter(|l| l.starts_with("--> ") || l.starts_with("    "))
                .map(|l| {
                    (
                        l.starts_with('-'),
                        l.rsplit_once(": ").unwrap().1.to_owned(),
                    )
                })
                .collect()
        };
        let facts = |value: &str| {
            let numbers: Vec<String> = value
                .split(|c: char| !(c.is_ascii_digit() || "+-.".contains(c)))
                .filter(|n| n.contains(|c: char| c.is_ascii_digit()))
                .map(str::to_owned)
                .collect();
            let switch = ["ON", "OFF"].map(|s| value.split_whitespace().next() == Some(s));
            (numbers, switch)
        };
        let (ours, theirs) = (values(ours), values(theirs));
        assert_eq!((ours.len(), theirs.len()), (9, 9));
        for ((selected, a), (theirs_selected, b)) in ours.iter().zip(&theirs) {
            assert_eq!(selected, theirs_selected, "row {row}");
            assert_eq!(facts(a), facts(b), "row {row}: {a:?} and {b:?}");
            if *selected {
                for (side, key, value) in [(false, a, b), (true, b, a)] {
                    let known = self
                        .0
                        .entry((row, side, key.clone()))
                        .or_insert(value.clone());
                    assert_eq!(known, value, "row {row}: {key:?}");
                }
            }
        }
    }
}

#[test]
#[ignore = "requires ORGANIC_LUA (the folder of the original modules) and luajit"]
fn rows_and_values_match_the_original_lua() {
    let mut compared = 0;
    for (page, module, driver) in [
        (BALL, "organic_ball.lua", BALL_DRIVER),
        (AERO, "organic_aero.lua", AERO_DRIVER),
    ] {
        // Every row with every script; the other game states on a few rows.
        let mut cases = Vec::new();
        for row in 0..ROWS[page] {
            for script in SCRIPTS {
                cases.push((row, script, 0));
            }
            for variant in 1..4 {
                for script in ["", "o", "u"] {
                    cases.push((row, script, variant));
                }
            }
        }
        let mut all = format!("{DRIVER}{driver}\nassert(#ROWS == {})\n", ROWS[page]);
        for (row, script, variant) in &cases {
            writeln!(
                all,
                "UI.sel = {}; keys('{script}'); live({variant}); io.write(m.overlay_on(), '\\1')",
                row + 1
            )
            .unwrap();
        }
        let expected = lua(module, &all);
        assert_eq!(expected.len(), cases.len());
        let mut same = Same(Default::default());
        for ((row, script, variant), theirs) in cases.into_iter().zip(expected) {
            same.check(row, &page_after(page, row, script, variant), &theirs);
            compared += 1;
        }
    }
    println!("{compared} pages with the original's rows and values");
}
