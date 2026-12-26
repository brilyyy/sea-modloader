use super::*;
use std::{cell::RefCell, collections::HashMap};

const BASE: usize = 0x1_4000_0000;
const LOGOS_AT: usize = BASE + LOGOS_RVA;
const TITLE_AT: usize = BASE + 0x00a9_a6c0;
const LOGOS_BYTE: usize = LOGOS_AT + 0x1a;
const TITLE_BYTE: usize = TITLE_AT + 0xe;
const OBJECT: usize = 0x5000;

#[derive(Default)]
struct Fake {
    bytes: RefCell<HashMap<usize, u8>>,
    /// Finds and writes, in order.
    calls: RefCell<Vec<String>>,
    missing: Option<&'static str>,
    refuse_write: Option<usize>,
    ignore_write: Option<usize>,
}

impl Fake {
    fn new() -> Self {
        let fake = Self::default();
        fake.put(LOGOS_BYTE, &[0x74]);
        fake.put(TITLE_BYTE, &[0x84]);
        fake.put(BASE + BOOT_PHASE, &0u32.to_le_bytes());
        fake
    }

    fn put(&self, address: usize, data: &[u8]) {
        let mut bytes = self.bytes.borrow_mut();
        for (i, &b) in data.iter().enumerate() {
            bytes.insert(address + i, b);
        }
    }

    fn byte(&self, address: usize) -> u8 {
        self.bytes.borrow()[&address]
    }

    fn writes(&self) -> usize {
        let calls = self.calls.borrow();
        calls.iter().filter(|c| c.starts_with("write")).count()
    }
}

impl Memory for Fake {
    fn find(&self, pattern: &str) -> Result<usize, String> {
        let (name, at) = if pattern == LOGOS.pattern {
            (LOGOS.name, LOGOS_AT)
        } else {
            (TITLE.name, TITLE_AT)
        };
        self.calls.borrow_mut().push(format!("find {name}"));
        match self.missing {
            Some(missing) if missing == name => Err("no match".into()),
            _ => Ok(at),
        }
    }

    fn read(&self, address: usize, out: &mut [u8]) -> Result<(), String> {
        let bytes = self.bytes.borrow();
        for (i, b) in out.iter_mut().enumerate() {
            *b = *bytes.get(&(address + i)).ok_or("unreadable")?;
        }
        Ok(())
    }

    fn write(&self, address: usize, data: &[u8]) -> Result<(), String> {
        self.calls.borrow_mut().push(format!("write {address:x}"));
        if self.refuse_write == Some(address) {
            return Err("refused".into());
        }
        if self.ignore_write != Some(address) {
            self.put(address, data);
        }
        Ok(())
    }
}

fn start(fake: &Fake, title: bool) -> Vec<String> {
    let mut lines = Vec::new();
    assert!(run(fake, BUILD, title, &mut |l| lines.push(l.to_owned())));
    lines
}

#[test]
fn build_is_the_one_sea_reports() {
    let services = include_str!("../../../crates/sea-core/src/plugin/services.rs");
    assert!(services.contains(BUILD));
}

#[test]
fn writes_both_in_order() {
    let fake = Fake::new();
    assert_eq!(
        start(&fake, true),
        [
            "start_logos: 74 -> eb",
            "intro: in time",
            "title_poll: 84 -> 0c"
        ]
    );
    assert_eq!(
        *fake.calls.borrow(),
        [
            "find start_logos".to_owned(),
            format!("write {LOGOS_BYTE:x}"),
            "find title_poll".to_owned(),
            format!("write {TITLE_BYTE:x}"),
        ]
    );
    assert_eq!((fake.byte(LOGOS_BYTE), fake.byte(TITLE_BYTE)), (0xeb, 0x0c));
}

#[test]
fn title_off() {
    let fake = Fake::new();
    start(&fake, false);
    assert_eq!((fake.writes(), fake.byte(TITLE_BYTE)), (1, 0x84));
}

#[test]
fn unknown_build_touches_nothing() {
    let fake = Fake::new();
    let mut lines = 0;
    assert!(!run(&fake, "other", true, &mut |_| lines += 1));
    assert_eq!(lines, 1);
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn already_done() {
    let fake = Fake::new();
    fake.put(LOGOS_BYTE, &[0xeb]);
    fake.put(TITLE_BYTE, &[0x0c]);
    assert_eq!(
        start(&fake, true),
        ["start_logos: already eb", "title_poll: already 0c"]
    );
    assert_eq!(fake.writes(), 0);
}

#[test]
fn wrong_old_byte_writes_nothing() {
    let fake = Fake::new();
    fake.put(LOGOS_BYTE, &[0x75]);
    fake.put(TITLE_BYTE, &[0x85]);
    let lines = start(&fake, true);
    assert_eq!(lines[0], "start_logos: byte is 75, not 74; nothing written");
    assert_eq!((lines.len(), fake.writes()), (2, 0));
}

#[test]
fn one_failure_leaves_the_other() {
    type Break = fn(&mut Fake);
    let breaks: [Break; 4] = [
        |f| f.missing = Some("start_logos"),
        |f| {
            f.bytes.borrow_mut().remove(&LOGOS_BYTE);
        },
        |f| f.refuse_write = Some(LOGOS_BYTE),
        |f| f.ignore_write = Some(LOGOS_BYTE),
    ];
    for break_it in breaks {
        let mut fake = Fake::new();
        break_it(&mut fake);
        let lines = start(&fake, true);
        assert_eq!(
            (lines.len(), lines[1].as_str()),
            (2, "title_poll: 84 -> 0c")
        );
        assert_eq!(fake.byte(TITLE_BYTE), 0x0c);
    }

    let mut fake = Fake::new();
    fake.missing = Some("title_poll");
    assert_eq!(start(&fake, true)[2], "title_poll: no match");
    assert_eq!(fake.byte(LOGOS_BYTE), 0xeb);
}

#[test]
fn timing_outcomes() {
    let check = |phase: u32, object: usize, state: Option<u32>| {
        let fake = Fake::new();
        fake.put(BASE + BOOT_PHASE, &phase.to_le_bytes());
        fake.put(BASE + BOOT_OBJECT, &(object as u64).to_le_bytes());
        if let Some(state) = state {
            fake.put(object + 0x28, &state.to_le_bytes());
        }
        timing(&fake, BASE)
    };
    assert_eq!(check(0, 0, None), "in time");
    assert_eq!(check(1, OBJECT, Some(5)), "in time");
    assert_eq!(check(1, OBJECT, Some(6)), "too late");
    assert_eq!(check(2, 0, None), "too late");
    assert_eq!(check(1, 0, Some(0)), "unknown");
    assert_eq!(check(1, OBJECT, None), "unknown");
    assert_eq!(check(3, 0, None), "unknown");
    assert_eq!(timing(&Fake::default(), BASE), "unknown");
}

#[test]
fn config() {
    assert_eq!(parse_config(include_str!("../config.toml")), (true, None));
    assert_eq!(parse_config(""), (true, None));
    assert_eq!(
        parse_config("\u{feff}# x\r\n title=false # y\r\n"),
        (false, None)
    );
    for bad in [
        "title = 0",
        "title = \"false\"",
        "titel = false",
        "[a]\ntitle = false",
        "title = yes",
    ] {
        let (title, message) = parse_config(bad);
        let line = bad.lines().next().unwrap();
        assert!(title, "{bad}");
        assert_eq!(
            message.unwrap(),
            format!("config.toml: not understood: {line}")
        );
    }
    // The first bad line of the file is named, and a good `title` still counts.
    assert_eq!(
        parse_config("zz = 1 # c\naa = 2\ntitle = false"),
        (false, Some("config.toml: not understood: zz = 1".into()))
    );
}

#[test]
#[ignore = "set SEA_ORIGINAL to a clean FL_2027.exe"]
fn signatures_match_file() {
    let bytes = std::fs::read(std::env::var_os("SEA_ORIGINAL").unwrap()).unwrap();
    for (patch, rva) in [(LOGOS, LOGOS_RVA), (TITLE, TITLE_AT - BASE)] {
        let pattern: Vec<Option<u8>> = patch
            .pattern
            .split_whitespace()
            .map(|b| (b != "??").then(|| u8::from_str_radix(b, 16).unwrap()))
            .collect();
        let prefix: Vec<u8> = pattern.iter().map_while(|&b| b).collect();
        let hits: Vec<usize> = memchr::memmem::find_iter(&bytes, &prefix)
            .filter(|&i| {
                bytes.get(i..i + pattern.len()).is_some_and(|w| {
                    w.iter()
                        .zip(&pattern)
                        .all(|(a, p)| p.is_none_or(|p| p == *a))
                })
            })
            .collect();
        assert_eq!(hits, [rva - 0xa00], "{}", patch.name);
        assert_eq!(bytes[hits[0] + patch.offset], patch.old, "{}", patch.name);
    }
}
