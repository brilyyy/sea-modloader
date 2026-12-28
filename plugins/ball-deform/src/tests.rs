use super::*;
use physics::impact;

const FLAT: f32 = 0.6;

/// Where a point of the model lands.
fn apply(m: &Matrix, p: [f32; 3]) -> [f32; 3] {
    let m = &m.0;
    std::array::from_fn(|i| p[0] * m[0][i] + p[1] * m[1][i] + p[2] * m[2][i] + m[3][i])
}

fn near(a: [f32; 3], b: [f32; 3]) {
    assert!(
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5),
        "{a:?} {b:?}"
    );
}

/// Turned a quarter around x (model y shows to world z), on the ground.
const TURNED: Matrix = Matrix([
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0, 0.0],
    [5.0, RADIUS, 7.0, 1.0],
]);

#[test]
fn flat_in_the_world_and_still_on_the_ground() {
    let flat = squash(&TURNED, [0.0, 1.0, 0.0], FLAT);
    let centre = FLAT * RADIUS;
    // Model -z is up here.
    near(apply(&flat, [0.0, 0.0, RADIUS]), [5.0, 0.0, 7.0]);
    near(
        apply(&flat, [0.0, 0.0, -RADIUS]),
        [5.0, 2.0 * FLAT * RADIUS, 7.0],
    );
    near(
        apply(&flat, [RADIUS, 0.0, 0.0]),
        [5.0 + RADIUS, centre, 7.0],
    );
    near(
        apply(&flat, [0.0, RADIUS, 0.0]),
        [5.0, centre, 7.0 + RADIUS],
    );
    assert_eq!(flat.0.map(|row| row[3]), [0.0, 0.0, 0.0, 1.0]);
}

/// Reads the mark as the shader does.
#[test]
fn the_mark_names_the_side() {
    // World directions of the force, and the model axis of `TURNED` they are closest to.
    for (n, number) in [
        ([1.0, 0.0, 0.0], 1.0),
        ([0.0, 0.6, 0.8], 2.0),
        ([0.0, -1.0, 0.0], 3.0),
        ([-1.0, 0.0, 0.0], 4.0),
        ([0.0, 0.0, -1.0], 5.0),
        ([0.0, 0.8, 0.6], 6.0),
    ] {
        let m = squash(&mark(&TURNED, n).unwrap(), n, 0.7).0;
        let gram = |i: usize, j: usize| (0..3).map(|k| m[i][k] * m[j][k]).sum::<f32>();
        let mean = (gram(0, 0) + gram(1, 1) + gram(2, 2)) / 3.0;
        let spread: f32 = (0..9)
            .map(|k| gram(k / 3, k % 3) - if k % 4 == 0 { mean } else { 0.0 })
            .map(|v| v * v)
            .sum();
        let size = (mean + (1.5 * spread).sqrt() / 3.0).sqrt();
        assert!((size - 1.0 - 0.001 * number).abs() < 1e-5, "{n:?} {size}");
        assert_eq!(m[3][3], 1.0);
    }
    let mut large = TURNED;
    large.0[1][2] = 1.5;
    assert!(mark(&large, [1.0, 0.0, 0.0]).is_none());
}

#[test]
fn full_length_changes_nothing() {
    let n = [0.6, 0.0, 0.8];
    assert_eq!(squash(&TURNED, n, 1.0).0, TURNED.0);
}

const STEP: f32 = 1.0 / 60.0;

/// Moves ball 1 from the origin with these speeds (m/s), one a step. Returns the end and the time.
fn play(balls: &mut Balls, speeds: &[[f32; 3]]) -> ([f32; 3], f32) {
    let (mut at, mut now) = ([0.0; 3], 0.0);
    balls.moved(1, at, now);
    for v in speeds {
        at = std::array::from_fn(|i| at[i] + v[i] * STEP);
        now += STEP;
        balls.moved(1, at, now);
    }
    (at, now)
}

#[test]
fn a_kick_is_a_hit_along_the_force() {
    let mut balls = Balls::NEW;
    let speeds = [[0.0; 3], [0.0; 3], [0.0; 3], [18.0, 0.0, 24.0]];
    let (at, now) = play(&mut balls, &speeds);
    let (n, change, age) = balls.hit(at, now + 0.01).unwrap();
    near(n, [0.6, 0.0, 0.8]);
    assert!((change - 30.0).abs() < 1e-3 && (age - 0.01).abs() < 1e-5);
    // Another ball, far away, has none.
    assert!(balls.hit([40.0, 0.1, 0.0], now).is_none());
}

/// Speed at a hard wall in m/s, measured depth in m and contact time in s.
#[test]
fn the_model_agrees_with_measured_balls() {
    let check = |pressure, speed, depth: f32, contact: f32| {
        let is = impact(pressure, speed);
        assert!((is.depth / depth - 1.0).abs() < 0.1, "{speed} m/s: {is:?}");
        assert!(
            (is.contact / contact - 1.0).abs() < 0.1,
            "{speed} m/s: {is:?}"
        );
    };
    // Iga et al., Basic mechanical analysis of soccer ball impact.
    check(0.9, 9.05, 0.0245, 0.0085);
    check(0.9, 11.36, 0.0313, 0.0083);
    check(0.9, 13.68, 0.0357, 0.0079);
    check(0.9, 16.27, 0.0403, 0.0077);
    check(0.9, 19.46, 0.0464, 0.0074);
    // Mills 2024, mean of 12 FIFA Quality Pro balls.
    check(0.8, 6.0, 0.0176, 0.0090);
    check(0.8, 20.0, 0.0490, 0.0077);
}

#[test]
fn a_dent_comes_and_goes() {
    let dents = Dents::new(0.8, 8.0, 1.0);
    let depths: Vec<f32> = (0..100)
        .map(|ms| dents.depth(30.0, ms as f32 / 1e3))
        .collect();
    let deepest = depths.iter().copied().fold(0.0, f32::max);
    assert!((deepest - 0.044).abs() < 0.002, "{deepest}");
    assert!(depths[0] == deepest && depths[50] > 0.0 && depths[70] == 0.0);
    assert!(depths.is_sorted_by(|a, b| a >= b));
    // A harder ball gives less, and nothing goes wrong past the table.
    let at = |pressure| Dents::new(pressure, 8.0, 1.0).depth(30.0, 0.004);
    assert!(at(0.6) > at(0.8) && at(0.8) > at(1.1));
    assert!(dents.depth(500.0, 0.004).is_finite());
}

#[test]
fn a_kick_over_two_steps_is_one_hit() {
    let mut balls = Balls::NEW;
    let mut speeds = vec![[0.0; 3]; 4];
    speeds.extend([[10.0, 0.0, 0.0], [30.0, 0.0, 0.0]]);
    let (at, now) = play(&mut balls, &speeds);
    let (_, change, _) = balls.hit(at, now).unwrap();
    assert!((change - 30.0).abs() < 0.01, "{change}");
    assert_eq!(balls.seen.0, 1);
    // It only gets deeper in the second step, never round in between.
    let dents = Dents::new(0.8, 8.0, 1.0);
    assert!(dents.depth(30.0, 0.0) > dents.depth(10.0, STEP));
    assert!((balls.seen.1 - 30.0).abs() < 0.01);
}

#[test]
fn touches_carrying_and_jumps_are_no_hits() {
    // A soft touch.
    let mut balls = Balls::NEW;
    play(&mut balls, &[[0.0; 3], [0.0; 3], [0.0; 3], [4.0, 0.0, 0.0]]);
    assert_eq!(balls.seen.0, 0);
    // In the hands: the speed never settles.
    let mut speeds = vec![[0.0; 3], [3.0, 0.0, 0.0]];
    speeds.extend((0..20).map(|i| [if i % 2 == 0 { -3.0 } else { 3.0 }, 0.0, 0.0]));
    let mut balls = Balls::NEW;
    play(&mut balls, &speeds);
    assert_eq!(balls.seen.0, 0);
    // Put somewhere else, then no number at all.
    let mut balls = Balls::NEW;
    let (_, now) = play(&mut balls, &[[0.0; 3]; 5]);
    balls.moved(1, [50.0, 0.1, 0.0], now + STEP);
    balls.moved(1, [f32::NAN; 3], now + 2.0 * STEP);
    balls.moved(1, [50.0, 0.1, 0.0], now + 3.0 * STEP);
    assert_eq!(balls.seen.0, 0);
}

#[test]
fn settings_are_kept_in_bounds() {
    let mut log = Vec::new();
    let mut parse = |text| Settings::parse(text, &mut |line| log.push(line.to_owned()));
    assert_eq!(parse(""), Settings::DEFAULT);
    let s = parse("pressure = 2\nslow = 1\nflat = false");
    assert_eq!((s.pressure, s.slow, s.flat), (1.1, 1.0, false));
    assert_eq!(parse("slow = \"big\""), Settings::DEFAULT);
    assert_eq!(parse("slow ="), Settings::DEFAULT);
    assert_eq!(log.len(), 3, "{log:?}");
}

#[test]
fn the_shipped_config_is_the_default() {
    let mut log = |line: &str| panic!("{line}");
    let shipped = Settings::parse(include_str!("../config.toml"), &mut log);
    assert_eq!(shipped, Settings::DEFAULT);
}

#[test]
#[ignore = "set SEA_ORIGINAL to a clean FL_2027.exe"]
fn signatures_match_file() {
    let bytes = std::fs::read(std::env::var_os("SEA_ORIGINAL").unwrap()).unwrap();
    for (pattern, rva) in [(UPDATE, UPDATE_RVA), (PLACE, PLACE_RVA)] {
        let pattern: Vec<Option<u8>> = pattern
            .split_whitespace()
            .map(|b| (b != "??").then(|| u8::from_str_radix(b, 16).unwrap()))
            .collect();
        let hits: Vec<usize> = bytes
            .windows(pattern.len())
            .enumerate()
            .filter(|(_, w)| {
                w.iter()
                    .zip(&pattern)
                    .all(|(a, p)| p.is_none_or(|p| p == *a))
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(hits, [rva - 0xa00]);
    }
}
