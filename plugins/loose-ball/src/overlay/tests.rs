use super::*;
use std::{fmt::Write as _, process::Command};

/// Keys as one letter each: up/down by one, U/D by five, off, n = on.
const SCRIPTS: [&str; 13] = [
    "",
    "u",
    "d",
    "U",
    "D",
    "o",
    "n",
    "on",
    "uuuu",
    "UUUUUUUU",
    "DDDDDDDD",
    "ou",
    "DDDDDDDDn",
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

/// Two states of the running game; the Lua driver below writes the same numbers.
fn live(variant: usize) -> Live {
    if variant == 0 {
        return Live::default();
    }
    Live {
        now: "player 14 goes for the pass".into(),
        sent: 12,
        keeper: 2,
        home: 3,
        up: 4,
        out: 5,
        cuts: [[[1, 0, 0], [2, 1, 0]], [[9, 7, 3], [8, 6, 2]]],
        test: None,
    }
}

fn page_after(row: usize, script: &str, variant: usize) -> String {
    let (mut selected, mut cfg) = (row, LooseConfig::default());
    for letter in script.chars() {
        press(&mut selected, &mut cfg, action(letter));
    }
    render(selected, &cfg, &live(variant))
}

#[test]
fn nine_rows_keys_and_page_limits() {
    assert_eq!(rows().len(), 9);
    let (mut selected, mut cfg) = (0, LooseConfig::default());
    assert!(!press(&mut selected, &mut cfg, Press::Up));
    assert_eq!(selected, 8);
    press(&mut selected, &mut cfg, Press::Set(false));
    assert_eq!(cfg.cut_run, 10.0);
    assert!(press(&mut selected, &mut cfg, Press::Save));
    let worst = Live {
        sent: u32::MAX,
        keeper: u32::MAX,
        home: u32::MAX,
        up: u32::MAX,
        out: u32::MAX,
        cuts: [[[u32::MAX; 3]; 2]; 2],
        test: Some("x".repeat(300)),
        now: "player 4294967295 runs to the ball".into(),
    };
    for row in 0..9 {
        cfg.mode = 2;
        let page = render(row, &cfg, &worst);
        assert!(page.lines().count() <= 40 && page.len() <= 4096);
        assert!(page.lines().next_back().unwrap().starts_with("Sea extras"));
    }
}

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
#[ignore = "requires LOOSE_BALL_LUA (the original loose_ball.lua) and luajit"]
fn rows_and_values_match_the_original_lua() {
    let source =
        std::fs::read_to_string(std::env::var_os("LOOSE_BALL_LUA").expect("LOOSE_BALL_LUA"))
            .unwrap();
    let body = source.trim_end().strip_suffix("return m").unwrap();
    // What Sider gives a module, and nothing of Windows.
    let mut script = format!(
        "log = function() end\n\
         local real = require('ffi')\n\
         ffi = setmetatable({{ cdef = function() end, load = function() return {{}} end }}, {{ __index = real }})\n\
         {body}\n"
    );
    script.push_str(
        r#"
local DEFAULT = {}
for k, v in pairs(P) do DEFAULT[k] = v end
local CODES = { u = KEY.inc, d = KEY.dec, U = KEY.inc_big, D = KEY.dec_big, o = KEY.off1, n = KEY.on1 }
local function keys(script)
    for k, v in pairs(DEFAULT) do P[k] = v end
    ST.ok = false
    for letter in script:gmatch('.') do ST.seen = ST.frame; m.key_down(nil, CODES[letter]) end
end
local function live(variant)
    ST.ok, ST.tried = true, true
    local c = STAT.cut
    if variant == 0 then return end
    ST.shown = 'pass: man 14 goes to cut it'
    STAT.men, STAT.gk, STAT.home, STAT.up, STAT.out = 12, 2, 3, 4, 5
    c.off[0], c.off[1] = { n = 1, ran = 0, won = 0 }, { n = 2, ran = 1, won = 0 }
    c.on[0], c.on[1] = { n = 9, ran = 7, won = 3 }, { n = 8, ran = 6, won = 2 }
end
"#,
    );
    // The untouched state first: the second one stays in the module.
    let mut cases = Vec::new();
    for variant in 0..2 {
        for row in 0..9 {
            for keys in SCRIPTS {
                cases.push((row, keys, variant));
            }
        }
    }
    for (row, keys, variant) in &cases {
        writeln!(
            script,
            "ST.sel = {}; keys('{keys}'); live({variant}); io.write(m.overlay_on(), '\\1')",
            row + 1
        )
        .unwrap();
    }
    let file = std::env::temp_dir().join(format!("loose-ball-{}.lua", std::process::id()));
    std::fs::write(&file, script).unwrap();
    let output = Command::new("luajit").arg(&file).output().unwrap();
    std::fs::remove_file(file).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let expected: Vec<&str> = text.split_terminator('\u{1}').collect();
    assert_eq!(expected.len(), cases.len());
    let count = cases.len();
    let mut same = Same(Default::default());
    for ((row, keys, variant), theirs) in cases.into_iter().zip(expected) {
        same.check(row, &page_after(row, keys, variant), theirs);
    }
    println!("{count} pages with the original's rows and values");
}
