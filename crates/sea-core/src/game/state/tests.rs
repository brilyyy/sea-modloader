use super::*;

#[test]
fn state_lines_and_cadence() {
    let minute = Duration::from_secs(60);
    let empty = State::default();
    assert_eq!(empty.to_string(), "P=null X=null");
    assert!(empty.due(None, Duration::ZERO));
    assert!(!empty.due(Some(&empty), minute));

    let mut s = State {
        clock_object: 0x10,
        phase: Some(3),
        // 2:05 into the second half.
        clock: Some(125.0 * 60.0),
        match_data: 0x20,
        cross: Some(true),
        goals: [[Some(0); 9]; 2],
    };
    s.goals[1][2] = Some(1);
    s.goals[1][8] = None;
    assert_eq!(
        s.to_string(),
        "P=0x10 phase=3 clock=47:05 X=0x20 cross=ok goals0=[0,0,0,0,0,0,0,0,0] \
         goals1=[0,0,1,0,0,0,0,0,-]"
    );
    let ticked = State {
        clock: Some(9000.0),
        ..s
    };
    assert!(!ticked.due(Some(&s), Duration::from_secs(59)));
    assert!(ticked.due(Some(&s), minute));
    let next = State {
        phase: Some(4),
        ..s
    };
    assert!(next.due(Some(&s), Duration::ZERO));
    let mut scored = s;
    scored.goals[0][0] = Some(1);
    assert!(scored.due(Some(&s), Duration::ZERO));
    let odd = State {
        phase: Some(11),
        clock: Some(f32::NAN),
        ..s
    };
    assert!(odd.to_string().contains("phase=11! clock=?(t=NaN)"));
}

/// A sample as in j30/sea.log: `seconds` is the match clock shown there.
fn sampled(phase: u32, seconds: u32, goals: [[u32; 9]; 2]) -> State {
    let base = if phase <= 7 {
        first_minute(phase) * 60
    } else {
        5400
    };
    State {
        clock_object: 0x1c80_4608,
        phase: Some(phase),
        clock: Some(((seconds - base) * 60) as f32),
        match_data: 0x1_ffa9_0018,
        cross: Some(true),
        goals: goals.map(|side| side.map(Some)),
    }
}

fn expect(period: &'static str, minute: Option<u32>, home: u32, away: u32) -> Score {
    Score {
        home: Some(home),
        away: Some(away),
        period: Some(period),
        minute,
        ..Score::default()
    }
}

#[test]
fn score_of_each_phase() {
    const M: fn(u32, u32) -> u32 = |minutes, seconds| minutes * 60 + seconds;
    let one = [0, 0, 1, 0, 0, 0, 0, 0, 0];
    let home = [0, 0, 1, 0, 0, 0, 2, 0, 0];
    let away = [0, 0, 1, 0, 0, 0, 0, 2, 0];
    for (phase, clock, goals, want) in [
        (0, M(0, 0), [[0; 9]; 2], expect("before", None, 0, 0)),
        // Added time of the first half.
        (
            1,
            M(46, 37),
            [one, one],
            expect("first_half", Some(46), 1, 1),
        ),
        (2, M(45, 0), [one, one], expect("half_time", Some(45), 1, 1)),
        (
            3,
            M(45, 59),
            [one, one],
            expect("second_half", Some(45), 1, 1),
        ),
        (
            3,
            M(94, 6),
            [one, one],
            expect("second_half", Some(94), 1, 1),
        ),
        (4, M(90, 0), [one, one], expect("full_time", Some(90), 1, 1)),
        (
            5,
            M(98, 28),
            [home, one],
            expect("extra_first_half", Some(98), 3, 1),
        ),
        (
            6,
            M(105, 0),
            [home, one],
            expect("extra_half_time", Some(105), 3, 1),
        ),
        (
            7,
            M(114, 19),
            [home, away],
            expect("extra_second_half", Some(114), 3, 3),
        ),
        (
            8,
            M(90, 0),
            [home, away],
            expect("extra_full_time", None, 3, 3),
        ),
    ] {
        assert_eq!(sampled(phase, clock, goals).score(), Some(want), "{phase}");
    }
}

#[test]
fn score_of_penalties() {
    let level = [[0, 0, 1, 0, 0, 0, 2, 0, 0], [0, 0, 1, 0, 0, 0, 0, 2, 0]];
    let mut shot = level;
    (shot[0][8], shot[1][8]) = (4, 1);
    let with = |period, penalties: (u32, u32)| Score {
        home_penalties: Some(penalties.0),
        away_penalties: Some(penalties.1),
        ..expect(period, None, 3, 3)
    };
    assert_eq!(
        sampled(9, 5400, level).score(),
        Some(with("penalties", (0, 0)))
    );
    assert_eq!(
        sampled(10, 5400, shot).score(),
        Some(with("finished", (4, 1)))
    );
    assert_eq!(
        sampled(10, 5400, level).score(),
        Some(expect("finished", None, 3, 3))
    );
}

#[test]
fn score_events() {
    let good = sampled(1, 900, [[0; 9]; 2]);
    let mut last = Score::default();
    // No match yet: nothing to say.
    let before = State {
        match_data: 0,
        ..good
    };
    assert_eq!(update(&mut last, &State::default()), None);
    assert_eq!(update(&mut last, &before), None);
    let first = Some(expect("first_half", Some(15), 0, 0));
    assert_eq!(update(&mut last, &good), first);
    // The same minute again.
    let later = State {
        clock: Some(901.0 * 60.0),
        ..good
    };
    assert_eq!(update(&mut last, &later), None);

    let mut goal = good;
    goal.goals[1][8] = None;
    for incomplete in [
        goal,
        State {
            phase: None,
            ..good
        },
        State {
            phase: Some(11),
            ..good
        },
        State {
            clock: None,
            ..good
        },
        State {
            clock: Some(f32::NAN),
            ..good
        },
    ] {
        assert_eq!(update(&mut last, &incomplete), None);
    }
    assert_eq!(Some(last), first);

    // Match over: first X goes, then P.
    assert_eq!(update(&mut last, &before), Some(Score::default()));
    assert_eq!(update(&mut last, &State::default()), None);
}
