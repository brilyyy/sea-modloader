use super::*;
use std::collections::HashMap;

const BASE: usize = 0x1_4000_0000;
const THIS: usize = 0x1000;
const OUT: usize = 0x2000;
const ROOT_OBJECT: usize = 0x3000;
const DATABASE_OBJECT: usize = 0x4000;
const MANAGER: usize = 0x10_0000;
const M: usize = MANAGER + 0x35960;
const MOVIE: usize = 0x20_0000;
const PATH: usize = 0x5000;
/// The number of the game's own `lg1_a`.
const LG1: u32 = 0x11;

/// Memory as a map of bytes: what was never put there cannot be read.
struct Fake {
    memory: HashMap<usize, u8>,
    mode: Option<u32>,
    own: bool,
    fixture: u32,
    rule: Option<&'static str>,
    asked: std::cell::Cell<Option<Fixture>>,
}

impl Fake {
    fn put(&mut self, address: usize, data: &[u8]) {
        for (i, &byte) in data.iter().enumerate() {
            self.memory.insert(address + i, byte);
        }
    }

    fn get<const N: usize>(&self, address: usize) -> [u8; N] {
        let mut out = [0; N];
        assert!(self.read(address, &mut out));
        out
    }

    fn number(&self) -> u32 {
        u32::from_le_bytes(self.get(MOVIE + NUMBER))
    }

    /// An MSVC string with room for 15 characters.
    fn answer(&mut self, text: &str) {
        let mut string = [0; 32];
        string[..text.len()].copy_from_slice(text.as_bytes());
        string[16..24].copy_from_slice(&(text.len() as u64).to_le_bytes());
        string[24..].copy_from_slice(&15u64.to_le_bytes());
        self.put(OUT, &string);
    }

    fn answered(&self) -> String {
        let string: [u8; 32] = self.get(OUT);
        String::from_utf8(string[..usize::from(string[16])].to_vec()).unwrap()
    }
}

impl Game for Fake {
    fn read(&self, address: usize, out: &mut [u8]) -> bool {
        out.iter_mut().enumerate().all(|(i, to)| {
            self.memory
                .get(&(address + i))
                .map(|&byte| *to = byte)
                .is_some()
        })
    }

    fn write(&mut self, address: usize, data: &[u8]) -> bool {
        let known = (0..data.len()).all(|i| self.memory.contains_key(&(address + i)));
        if known {
            self.put(address, data);
        }
        known
    }

    fn mode(&self) -> Option<u32> {
        self.mode
    }

    fn own_match(&mut self) -> bool {
        self.own
    }

    fn current_fixture(&mut self, schedule: usize) -> u32 {
        assert_eq!(schedule, DATABASE_OBJECT + 0x0160_38a8);
        self.fixture
    }

    fn video(&self, m: &Fixture) -> Option<(Arc<str>, Arc<str>)> {
        self.asked.set(Some(*m));
        Some(("movieintro".into(), self.rule?.into()))
    }
}

/// Tournament 17 (seen in the game) on its first matchday in league mode (8, from the code). The
/// team words are those the game showed for Arsenal and Aston Villa.
fn game() -> Fake {
    let mut game = Fake {
        memory: HashMap::new(),
        mode: Some(8),
        own: true,
        fixture: 0,
        rule: Some("movie/intro/en1.usm"),
        asked: Default::default(),
    };
    game.put(THIS + KIND, &[0]);
    game.answer("proceed");
    game.put(BASE + ROOT, &ROOT_OBJECT.to_le_bytes());
    game.put(ROOT_OBJECT + 0x48, &DATABASE_OBJECT.to_le_bytes());
    game.put(ROOT_OBJECT + 0x50, &MANAGER.to_le_bytes());
    game.put(M + 0x08, &0u16.to_le_bytes());
    game.put(M + 0x0a, &17u16.to_le_bytes());
    game.put(M + 0x0c, &0u32.to_le_bytes());
    game.put(M + 0x10, &0u32.to_le_bytes());
    game.put(M + 0x138, &(101u32 << 14 | 0x3ffd).to_le_bytes());
    game.put(M + 0x7c8, &(107u32 << 14 | 0x3ffe).to_le_bytes());
    game.put(BASE + MOVIE_OBJECT, &MOVIE.to_le_bytes());
    game.put(MOVIE + NUMBER, &0u32.to_le_bytes());
    game.put(BASE + ENTRY, &PATH.to_le_bytes());
    game.put(BASE + ENTRY + 8, &ENTRY_FLAGS);
    game.put(PATH, ENTRY_PATH.to_bytes_with_nul());
    game
}

fn run(game: &mut Fake, strings: &Strings) -> Result<Option<Pending>, String> {
    decide(game, strings, BASE, THIS, OUT)
}

#[test]
fn twice_then_factory() {
    let mut game = game();
    let mut strings = Strings::default();
    let first = run(&mut game, &strings).unwrap().unwrap();
    assert_eq!(game.answered(), "offmovie");
    assert_eq!(
        first.fixture,
        Fixture {
            tournament: Some(17),
            stage: Some(0),
            leg: Some(0),
            home: Some(101),
            away: Some(107),
        }
    );
    assert_eq!(
        first.line(),
        "video: movieintro shows movie/intro/en1.usm (tournament 17, stage 0, leg 0)"
    );
    // The update calls it again, with a new "proceed".
    game.answer("proceed");
    assert_eq!(run(&mut game, &strings).unwrap(), Some(first.clone()));
    assert_eq!(game.answered(), "offmovie");

    let back = choose(&mut game, &mut strings, BASE, &first).unwrap();
    assert_eq!(game.number(), 0x2d);
    let at = usize::from_le_bytes(game.get(BASE + ENTRY));
    assert!(strings.has(at));
    assert_eq!(
        strings.0["movie/intro/en1.usm"],
        c"cpk_dat/movie/intro/en1.usm"
    );
    assert!(restore(&mut game, back));
    assert_eq!(game.number(), 0);

    // Entry 2d now holds Sea's string, and the same path gets the same one again.
    game.answer("proceed");
    let second = run(&mut game, &strings).unwrap().unwrap();
    choose(&mut game, &mut strings, BASE, &second).unwrap();
    assert_eq!(usize::from_le_bytes(game.get(BASE + ENTRY)), at);
    assert_eq!(strings.0.len(), 1);
}

#[test]
fn over_the_games_video_and_the_other_kind() {
    let mut game = game();
    let mut strings = Strings::default();
    // Ligue 1: the game chose its own video.
    game.put(M + 0x0a, &20u16.to_le_bytes());
    game.answer("offmovie");
    game.put(MOVIE + NUMBER, &LG1.to_le_bytes());
    let pending = run(&mut game, &strings).unwrap().unwrap();
    let back = choose(&mut game, &mut strings, BASE, &pending).unwrap();
    assert!(restore(&mut game, back));
    assert_eq!(game.number(), LG1);

    // Master League (9) has its step before the main menu.
    for (mode, kind, shown) in [(9, 1, true), (9, 0, false), (8, 1, false), (10, 1, true)] {
        game.mode = Some(mode);
        game.put(THIS + KIND, &[kind]);
        game.answer("proceed");
        assert_eq!(run(&mut game, &strings).unwrap().is_some(), shown);
    }
}

type Change = fn(&mut Fake);

#[test]
fn leaves_the_game_alone() {
    let strings = Strings::default();
    // Each case: nothing to do, and not an error.
    let cases: [Change; 5] = [
        |g| g.own = false,
        |g| g.fixture = 0xffff,
        // The record is of another match.
        |g| g.fixture = 1,
        |g| g.rule = None,
        |g| g.answer("skip"),
    ];
    for change in cases {
        let mut game = game();
        change(&mut game);
        let before = game.answered();
        assert_eq!(run(&mut game, &strings), Ok(None));
        assert_eq!(game.answered(), before);
    }
}

#[test]
fn reset_values_are_unknown() {
    let mut game = game();
    // What `reset_match` leaves, and the exhibitions' tournament.
    game.put(M + 0x0a, &0xffffu16.to_le_bytes());
    game.put(M + 0x0c, &3u32.to_le_bytes());
    game.put(M + 0x10, &0x37u32.to_le_bytes());
    game.put(M + 0x138, &u32::MAX.to_le_bytes());
    game.put(M + 0x7c8, &u32::MAX.to_le_bytes());
    run(&mut game, &Strings::default()).unwrap();
    assert_eq!(game.asked.get(), Some(Fixture::default()));
}

#[test]
fn unexpected_things_change_nothing() {
    let cases: [(Change, &str); 8] = [
        (|g| g.put(OUT + 24, &31u64.to_le_bytes()), "capacity 31"),
        (|g| g.put(THIS + KIND, &[2]), "kind 2"),
        (|g| g.mode = None, "mode"),
        (
            |g| g.put(ROOT_OBJECT + 0x48, &0usize.to_le_bytes()),
            "database",
        ),
        (
            |g| g.put(BASE + MOVIE_OBJECT, &0usize.to_le_bytes()),
            "movie object",
        ),
        (|g| g.put(BASE + ENTRY + 8, &[1, 1]), "flags"),
        (|g| g.put(BASE + ENTRY, &0usize.to_le_bytes()), "null"),
        (|g| g.put(PATH, b"cpk_dat/movie"), "unexpected path"),
    ];
    for (change, why) in cases {
        let mut game = game();
        change(&mut game);
        let before: [u8; 32] = game.get(OUT);
        let error = run(&mut game, &Strings::default()).unwrap_err();
        assert!(error.contains(why), "{why}: {error}");
        assert_eq!(game.get::<32>(OUT), before, "{why}");
    }
    // The factory checks again, and writes nothing.
    let mut game = game();
    let pending = run(&mut game, &Strings::default()).unwrap().unwrap();
    game.put(BASE + ENTRY + 16, &[1]);
    assert!(choose(&mut game, &mut Strings::default(), BASE, &pending).is_err());
    assert_eq!(game.number(), 0);
    assert_eq!(usize::from_le_bytes(game.get(BASE + ENTRY)), PATH);
}
