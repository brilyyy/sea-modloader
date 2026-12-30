//! The two overlay pages, ORGANIC BALL and ORGANIC AERO: the rows, steps and limits are those of the
//! original menus, the texts are our own. `B` switches between them.
use crate::{
    config::{Config, OrganicConfig, VAR_COUNT, config_text},
    organic::Vec3,
    runtime::{self, NET_NAMES, OrganicAero},
};
use sea_sdk::Host;
use sea_sdk::menu::{self, Act, Get, Item, Press, number, onoff};

/// Three digits that count, as `%.3g` of C.
fn g3(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let decimals = (2 - v.abs().log10().floor() as i32).max(0) as usize;
    let mut text = format!("{v:.decimals$}");
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    text
}

const BALL: usize = 0;
#[cfg(test)]
const AERO: usize = 1;

/// Which page is shown, its selected row, and what each row had before `-`.
#[derive(Clone)]
pub struct Menus {
    pub page: usize,
    pub selected: [usize; 2],
    last: [[Option<f32>; 64]; 2],
}

impl Default for Menus {
    fn default() -> Self {
        Self {
            page: BALL,
            selected: [0; 2],
            last: [[None; 64]; 2],
        }
    }
}

/// What the status lines and some values read from the running game.
#[derive(Clone, Copy, Default)]
pub struct Live<'a> {
    /// Why the touch call or the ball code is not hooked.
    pub touch_why: Option<&'a str>,
    pub aero_why: Option<&'a str>,
    pub linked: bool,
    /// Contact and launch of the last kick.
    pub last_kick: Option<(u32, Vec3)>,
    /// Curl, hook, spin loss, knuckle, swerve of the last kick.
    pub shares: [f32; 5],
    pub vars: [f32; VAR_COUNT],
    pub touched: u32,
    pub seen: u32,
    pub felt: u32,
    pub turned: u32,
    pub real: u32,
    pub pitch: Option<u32>,
    pub rbhook: bool,
    pub wet: bool,
    pub snow: bool,
    pub wind: [f32; 2],
    /// The wind and the density of the air (against the measured one) from the weather engine.
    pub env_wind: bool,
    /// The pitch and the spin follow the weather engine.
    pub env_pitch: bool,
    pub env_air: Option<f32>,
    /// 0 not yet, 1 written, 2 the game's own.
    pub phys_state: u8,
    pub phys_other: u32,
    pub net: u8,
    pub hit_why: Option<&'a str>,
    pub hit_watching: bool,
    pub deflected: u32,
    pub keepers: u32,
    pub softened: u32,
}

const AFF: [&str; 8] = [
    "every kick",
    "passes",
    "crosses",
    "shots",
    "passes and crosses",
    "passes and shots",
    "crosses and shots",
    "no kick",
];

type F = Get<Config, f32>;
type B = Get<Config, bool>;
type U = Get<Config, u8>;

fn aff(v: u8) -> String {
    AFF[usize::from(v.clamp(1, 8)) - 1].into()
}

struct Rows {
    sec: &'static str,
    items: Vec<Item<Config>>,
}

impl Rows {
    fn add(
        &mut self,
        label: impl Into<String>,
        help: impl Into<String>,
        text: impl Fn(&mut Config) -> String + 'static,
        act: Act<Config>,
    ) {
        self.items.push(Item {
            section: self.sec,
            label: label.into(),
            help: help.into(),
            text: Box::new(text),
            act,
        });
    }

    fn switch(&mut self, label: &str, help: &str, get: B) {
        self.add(
            label,
            help,
            move |c| onoff(*get(c)).into(),
            Act::Switch(get),
        );
    }

    /// A number with the original's step, big step, limits and off value.
    #[allow(clippy::too_many_arguments)]
    fn num(
        &mut self,
        label: impl Into<String>,
        help: impl Into<String>,
        get: F,
        (step, big, lo, hi): (f64, f64, f64, f64),
        off: Option<f64>,
        pair: Option<(F, bool)>,
        text: impl Fn(f32, &mut Config) -> String + 'static,
    ) {
        self.add(
            label,
            help,
            move |c| {
                let v = *get(c);
                text(v, c)
            },
            Act::Num {
                get,
                step,
                big,
                lo,
                hi,
                off,
                pair,
            },
        );
    }

    fn other(
        &mut self,
        label: &str,
        help: impl Into<String>,
        text: impl Fn(&mut Config) -> String + 'static,
        step: impl Fn(&mut Config, i32, bool) + 'static,
        set: Option<menu::Switching<Config>>,
    ) {
        self.add(
            label,
            help,
            text,
            Act::Other {
                step: Box::new(step),
                set,
            },
        );
    }

    /// "This effect works on: ...".
    fn target(&mut self, label: String, help: &str, get: U) {
        self.add(
            label,
            format!("{help} \"Kicks to change\" at the top limits this too."),
            move |c| aff(*get(c)),
            Act::Other {
                step: Box::new(move |c, d, _| {
                    *get(c) = (i32::from(*get(c)) + d).clamp(1, 8) as u8;
                }),
                set: Some(Box::new(move |c, on| *get(c) = if on { 1 } else { 8 })),
            },
        );
    }
}

// ---------- ORGANIC BALL ----------

const PRESET: &str = "default";

fn ball_preset(o: &OrganicConfig) -> OrganicConfig {
    OrganicConfig {
        log: o.log,
        ..OrganicConfig::default()
    }
}

fn ball_preset_name(o: &OrganicConfig) -> String {
    if !o.enabled {
        format!("{PRESET} (not active, the switch above is off)")
    } else if *o != ball_preset(o) {
        "changed by you".into()
    } else {
        PRESET.into()
    }
}

fn pass_row(r: &mut Rows, label: &str, help: &str, get: F, max: f32) {
    r.other(
        label,
        help,
        move |c| format!("{:+}%", (*get(c) - 100.0) as i64),
        move |c, d, big| {
            let by = (d * if big { 5 } else { 1 }) as f32;
            *get(c) = (*get(c) + by).clamp(80.0, max);
        },
        // The preset's value and "off" are the same: the game's own speed.
        Some(Box::new(move |c, _| *get(c) = 100.0)),
    );
}

fn yaw_degrees(p: f32) -> f64 {
    5.08 * (f64::from(p).clamp(0.0, 2.0) / 2.0).powf(1.15)
}

fn bv_lo<const I: usize>(c: &mut Config) -> &mut f32 {
    &mut c.organic.bv_lo[I]
}
fn bv_hi<const I: usize>(c: &mut Config) -> &mut f32 {
    &mut c.organic.bv_hi[I]
}

fn ball_rows() -> Vec<Item<Config>> {
    let mut r = Rows {
        sec: "GENERAL",
        items: Vec::new(),
    };
    r.switch(
        "Change the kicks",
        "Turns this whole list on or off. When it is off, kicks are the ones of the game. {key:Minus} and {key:Home} work here too.",
        |c| &mut c.organic.enabled,
    );
    r.other(
        "Settings in use",
        "Shows whether you changed something in this list. 9 or {key:Home} on this row brings all the defaults back: no change of kick speed or aim, a different flight for each kick and a slightly different ball in each match.",
        |c| ball_preset_name(&c.organic),
        |c, d, _| {
            if d > 0 {
                c.organic = ball_preset(&c.organic);
            }
        },
        Some(Box::new(|c, on| {
            if on {
                c.organic = ball_preset(&c.organic);
            }
        })),
    );
    r.other(
        "Kicks to change",
        "Limits this list to some kinds of kick. A lob, a chip and a through ball count as passes, and a free kick counts as a shot. Rows with a choice of their own can only narrow this further.",
        |c| aff(c.organic.affects),
        |c, d, _| c.organic.affects = (i32::from(c.organic.affects) + d).clamp(1, 8) as u8,
        Some(Box::new(|c, on| {
            let a = &mut c.organic.affects;
            *a = match (on, *a) {
                (false, _) => 8,
                (true, 8) => 1,
                (true, same) => same,
            };
        })),
    );
    pass_row(
        &mut r,
        "Speed of ground passes",
        "Makes medium and long passes along the ground faster or slower than in the game. +10% is close to real football. Short passes, balls in the air and shots stay as they are. {key:Minus} or {key:Home} sets 0% again.",
        |c| &mut c.organic.pass_speed,
        130.0,
    );
    pass_row(
        &mut r,
        "Speed of ground passes in rain",
        "The row above, for a match in rain, also when the rain starts later. The game slows passes down in rain. A higher value makes up for that, for soft passes too, and +10% is the limit. {key:Minus} or {key:Home} sets 0% again.",
        |c| &mut c.organic.pass_speed_rain,
        110.0,
    );

    r.sec = "SPEED AND AIM, different for each kick";
    let (lo, hi): (F, F) = (|c| &mut c.organic.spd_lo, |c| &mut c.organic.spd_hi);
    let speed = |v: f32, _: &mut Config| {
        format!(
            "{}   (= {} %)",
            number(v, 3),
            g3(f64::from(v.clamp(0.0, 50.0)))
        )
    };
    let limits = (1.0, 5.0, 0.0, 10.0);
    r.num(
        "Extra speed, lowest",
        "The speed of each kick changes by a random percentage between this row and the next. Real players vary by 3 or 4. A shot can only get faster. A pass or a cross can also get slower, but by no more than 3%. Direction stays the same, and spin follows the speed. 0 in both rows turns it off.",
        lo,
        limits,
        Some(0.0),
        Some((hi, true)),
        speed,
    );
    r.num(
        "Extra speed, highest",
        "The largest random change of speed, in percent. The row above explains the rules.",
        hi,
        limits,
        Some(0.0),
        Some((lo, false)),
        speed,
    );
    r.target(
        "Extra speed for".into(),
        "The kinds of kick whose speed varies. All others leave the foot at the speed the game gave them. Aim is chosen separately.",
        |c| &mut c.organic.t_spd,
    );
    r.num(
        "Aim error of passes and crosses",
        "Passes and crosses can miss by less than shots, so that they still find the runner. This is their part of the error set below. Shots and free kicks always get the full error, and speed has nothing to do with it.",
        |c| &mut c.organic.calm,
        (10.0, 2.0, 0.0, 100.0),
        Some(0.0),
        None,
        |v, _| format!("{}% of the error of a shot", v as i64),
    );
    let (lo, hi): (F, F) = (|c| &mut c.organic.yaw_lo, |c| &mut c.organic.yaw_hi);
    let yaw = |v: f32, _: &mut Config| format!("{}   (= {} deg)", number(v, 3), g3(yaw_degrees(v)));
    let limits = (0.5, 1.0, 0.0, 2.0);
    r.num(
        "Aim error, lowest",
        "Each kick goes off line by a random angle, to either side, of at least this much. The angle in degrees is shown next to the value.",
        lo,
        limits,
        Some(0.0),
        Some((hi, true)),
        yaw,
    );
    r.num(
        "Aim error, highest",
        "The widest angle by which a kick can go off line.",
        hi,
        limits,
        Some(0.0),
        Some((lo, false)),
        yaw,
    );
    r.target(
        "Aim error for".into(),
        "The kinds of kick that can go off line.",
        |c| &mut c.organic.t_yaw,
    );
    r.switch(
        "Pick a new value for each kick",
        "With this on, a kick draws a value between the lowest and the highest of each pair, here and in the flight rows. With it off, all kicks use the value halfway.",
        |c| &mut c.organic.random_range,
    );

    r.sec = "FLIGHT, different for each kick (scales the ORGANIC AERO list)";
    r.switch(
        "Vary the flight",
        "Lets each kick use more or less of the flight effects set in the ORGANIC AERO list. With this off, all kicks use them exactly as they are set there.",
        |c| &mut c.organic.flight_variation,
    );
    const PRE: &str = "A kick draws one value from this pair and keeps it until the ball is touched again. 100% is the default strength, and 0 removes the effect. What you add above the default in the ORGANIC AERO list is used in full at 100%. ";
    type Flight = (&'static str, F, F, Option<U>, f64, [&'static str; 3]);
    let flights: [Flight; 5] = [
        (
            "Extra curl",
            |c| &mut c.organic.ac_lo,
            |c| &mut c.organic.ac_hi,
            None,
            1.75,
            [
                "This is the least extra curl.",
                "The most extra curl a kick can get. Only crosses, shots and free kicks get extra curl. A pass bends as the game decides.",
                "",
            ],
        ),
        (
            "Late bend",
            |c| &mut c.organic.ah_lo,
            |c| &mut c.organic.ah_hi,
            Some(|c| &mut c.organic.t_ah),
            1.75,
            [
                "This is the least late bend.",
                "The most late bend a kick can get.",
                "The kinds of kick whose late bend varies. The rest use the default strength.",
            ],
        ),
        (
            "Spin lost on the way",
            |c| &mut c.organic.as_lo,
            |c| &mut c.organic.as_hi,
            Some(|c| &mut c.organic.t_as),
            0.5,
            [
                "This is the least loss of spin.",
                "The most spin a kick can lose on its way.",
                "The kinds of kick whose loss of spin varies. The rest use the default strength.",
            ],
        ),
        (
            "Wobble without spin",
            |c| &mut c.organic.ak_lo,
            |c| &mut c.organic.ak_hi,
            None,
            1.75,
            [
                "This is the least wobble. Only shots and free kicks can wobble, whatever the other rows say.",
                "The most wobble a kick can get. It also takes a hard shot that hardly spins.",
                "",
            ],
        ),
        (
            "Late turn",
            |c| &mut c.organic.aw_lo,
            |c| &mut c.organic.aw_hi,
            Some(|c| &mut c.organic.t_aw),
            0.75,
            [
                "This is the least change of direction.",
                "The most a spinning ball can change direction late.",
                "The kinds of kick whose late turn varies. The rest use the default strength.",
            ],
        ),
    ];
    for (name, lo, hi, target, usual, [from, to, only]) in flights {
        let share = move |v: f32, _: &mut Config| {
            format!(
                "{}   (= {:.0}% of the default)",
                number(v, 3),
                f64::from(v) / usual * 100.0
            )
        };
        let limits = (0.5, 1.0, 0.0, 2.0);
        r.num(
            format!("{name}, lowest"),
            format!("{PRE}{from}"),
            lo,
            limits,
            Some(0.0),
            Some((hi, true)),
            share,
        );
        r.num(
            format!("{name}, highest"),
            to,
            hi,
            limits,
            Some(0.0),
            Some((lo, false)),
            share,
        );
        if let Some(target) = target {
            r.target(format!("{name} for"), only, target);
        }
    }

    r.sec = "THE BALL, different in each match";
    r.switch(
        "Vary the ball",
        "Each match draws a ball of its own: the values of the ball in the ORGANIC AERO list, times a percentage from the rows below. It stays the same until the end of the match, so the players judge the ball correctly.",
        |c| &mut c.organic.ball_values,
    );
    let values: [(&str, F, F); 11] = [
        ("Air resistance", bv_lo::<0>, bv_hi::<0>),
        ("Speed where drag drops", bv_lo::<1>, bv_hi::<1>),
        ("Curl", bv_lo::<2>, bv_hi::<2>),
        ("Bounce height", bv_lo::<3>, bv_hi::<3>),
        ("Rolling friction", bv_lo::<4>, bv_hi::<4>),
        ("Rolling spin", bv_lo::<5>, bv_hi::<5>),
        ("Bounce lift", bv_lo::<7>, bv_hi::<7>),
        ("Small lift", bv_lo::<8>, bv_hi::<8>),
        ("Spin given by a bounce", bv_lo::<9>, bv_hi::<9>),
        ("Landing grip", bv_lo::<10>, bv_hi::<10>),
        ("Landing skid", bv_lo::<11>, bv_hi::<11>),
    ];
    for (name, lo, hi) in values {
        let percent = |v: f32, _: &mut Config| format!("{} % of its value", number(v, 3));
        let limits = (1.0, 5.0, 50.0, 160.0);
        r.num(
            format!("{name}, lowest"),
            format!("The lowest percentage a match can draw for: {name}."),
            lo,
            limits,
            None,
            Some((hi, true)),
            percent,
        );
        r.num(
            format!("{name}, highest"),
            format!("The highest percentage a match can draw for: {name}."),
            hi,
            limits,
            None,
            Some((lo, false)),
            percent,
        );
    }

    r.sec = "LOG";
    r.switch(
        "Write kicks to sea.log",
        "Records speed, height and spin of the first 400 kicks, for people who tune the values. The match is not affected.",
        |c| &mut c.organic.log,
    );
    r.items
}

// ---------- ORGANIC AERO ----------

const MATCHBALL: &str = "default";

fn aero_apply_preset(c: &mut Config) {
    let log = c.aero.log;
    c.aero = Default::default();
    c.aero.log = log;
    c.hit = Default::default();
}

fn aero_preset_name(c: &Config) -> String {
    let mut preset = c.clone();
    aero_apply_preset(&mut preset);
    if !c.aero.enabled {
        format!("{MATCHBALL} (not active, the switch above is off)")
    } else if preset != *c {
        "changed by you".into()
    } else {
        MATCHBALL.into()
    }
}

/// How much of its speed along the ground a ball can lose in a landing, in percent.
fn grip_percent(p: f32, bwet: f32) -> f64 {
    let p = f64::from(p);
    let row = if p >= 20.0 { 1.0 } else { p.max(0.0) / 20.0 };
    60.0 * row.powf(0.75) * (1.0 - 0.6 * f64::from(bwet) / 100.0)
}

fn aero_rows(live: &Live) -> Vec<Item<Config>> {
    let &Live {
        rbhook, wet, net, ..
    } = live;
    let mut r = Rows {
        sec: "GENERAL",
        items: Vec::new(),
    };
    r.switch(
        "Change flight and bounce",
        "Turns this whole list on or off. When it is off, the ball flies by the code of the game alone.",
        |c| &mut c.aero.enabled,
    );
    r.other(
        "Settings in use",
        "Shows whether you changed something in this list. 9 or {key:Home} on this row brings all the defaults back. They follow measurements of real balls and pitches.",
        |c| aero_preset_name(c),
        |c, d, _| {
            if d > 0 {
                aero_apply_preset(c);
            }
        },
        Some(Box::new(|c, on| {
            if on {
                aero_apply_preset(c);
            }
        })),
    );
    let whole = |v: f32, _: &mut Config| (v as i64).to_string();
    let small = (1.0, 2.0, 0.0, 5.0);

    r.sec = "CURL";
    r.num(
        "Extra curl",
        "Bends the ball more than the row \"Curl\" further down. The steps up give 1.3, 1.6, 2, 2.4 and 2.8 times the bend. Below 0 the ball bends less, about 20% less at -5. While the ORGANIC BALL list is on, passes get none of it and other kicks each get a little more or less.",
        |c| &mut c.aero.curl,
        (1.0, 2.0, -5.0, 5.0),
        Some(0.0),
        None,
        whole,
    );
    r.num(
        "Late bend",
        "Lets the ball bend harder once it is slower than about 110 km/h. A free kick with much spin can start far outside the post and still come back. 1 is a light touch, and at 5 the late bend is about 2.4 times as strong. A ball without spin is not affected.",
        |c| &mut c.aero.hook,
        small,
        Some(0.0),
        None,
        whole,
    );
    r.num(
        "Spin lost on the way",
        "In the game a flying ball keeps all its spin. Here it loses some on the way, so a long ball straightens out at the end. 1 is hard to notice, 3 is easy to see, and at 5 about 80% of the spin is gone after one second.",
        |c| &mut c.aero.sdecay,
        small,
        Some(0.0),
        None,
        whole,
    );

    r.sec = "WOBBLE";
    r.num(
        "Wobble without spin",
        "A hard shot that hardly spins moves about in the air, because the air does not leave the ball evenly. This pushes such a ball slowly from side to side, between about 45 and 130 km/h. The push reaches 3.7 m/s2 at 5, 8.1 at 10, 18 at 20, 35.2 at 35 and 51.6 at 50. While the ORGANIC BALL list is on, only shots and free kicks wobble, each with its own strength up to 35. What you set above 35 is added in full. Most shots spin too much to show it.",
        |c| &mut c.aero.knuckle,
        (1.0, 10.0, 0.0, 50.0),
        Some(0.0),
        None,
        whole,
    );
    r.num(
        "Late turn",
        "Pushes a spinning ball slowly to one side or the other once it is slower than about 105 km/h, so it can end up bending against its first curve. 5 is the default, of which each kick gets a part while the ORGANIC BALL list is on. Steps above 5 are added in full, up to 10.",
        |c| &mut c.aero.swerve,
        (1.0, 2.0, 0.0, 10.0),
        Some(0.0),
        None,
        whole,
    );

    r.sec = "BOUNCE";
    r.switch(
        "Bounce of a real pitch",
        "A ball that lands loses speed and picks up spin as in the tests FIFA does on pitches. Landing at 30 degrees it keeps about 50 to 70% of its speed on dry grass and 65 to 75% in rain, where the game keeps about 90%. Each match and each part of the pitch differs a little. A pass that rolls is not affected. With this off, only the rows on grip change the bounce.",
        |c| &mut c.aero.rbounce,
    );
    r.other(
        "Wet grass",
        "On wet grass the ball slides on after it lands and rolls a bit further. Automatic follows the weather the match starts with. For rain that starts later there is the next row. It works only with \"Bounce of a real pitch\" or \"Use the values below\" on.",
        |c| ["automatic, by the weather", "always dry", "always wet"][usize::from(c.aero.wet.min(2))].into(),
        |c, d, _| c.aero.wet = (c.aero.wet + if d > 0 { 1 } else { 2 }) % 3,
        None,
    );
    r.other(
        "Pitch in rain",
        "Decides how the ball behaves while it rains, also when the rain starts during the match. A pitch that drains keeps the bounce nearly as high as on a dry day, and the ball slides. A flooded pitch is the rain of the game: half the bounce, and a slow ball soon stops.",
        |c| {
            if c.aero.rain == 2 {
                "flooded, as in the game".into()
            } else {
                "drains well, the ball slides".into()
            }
        },
        |c, _, _| c.aero.rain = if c.aero.rain == 1 { 2 } else { 1 },
        None,
    );
    let grip = move |v: f32, c: &mut Config| {
        let a = &c.aero;
        if a.rbounce && rbhook {
            let mean = (f64::from(a.bspin_lo) + f64::from(a.bspin_lo.max(a.bspin_hi))) / 2.0;
            let x = if mean < 1.5 {
                mean / 1.5
            } else {
                1.0 + (mean - 1.5) / 7.0
            };
            format!("{}   (grip x{x:.2})", v as i64)
        } else {
            format!(
                "{}   (a landing costs up to {:.1}% of the speed, wet grass {})",
                v as i64,
                grip_percent(v, a.bwet),
                a.bwet as i64
            )
        }
    };
    r.num(
        "Grip of the grass, lowest",
        "How firmly the grass takes hold of a ball that lands. With \"Bounce of a real pitch\" on, the middle of this row and the next sets the grip, from ice at 0 and 0 to one and a half times the normal grip at 5 and 5, and the distance between them sets how much the pitch varies. With it off, each landing draws a grip from the two rows, and 5 costs about 20% of the speed.",
        |c| &mut c.aero.bspin_lo,
        small,
        Some(0.0),
        None,
        grip,
    );
    r.num(
        "Grip of the grass, highest",
        "The firmest grip. The row above explains how the two work together.",
        |c| &mut c.aero.bspin_hi,
        small,
        Some(0.0),
        None,
        grip,
    );
    r.num(
        "Lower bounce after a hard landing",
        "The game gives back 70% of the landing speed, however hard the ball comes down. A real ball gives back less after a hard landing. This takes away up to about 10% of the height at 5, and nothing when the ball lands at less than about 15 km/h.",
        |c| &mut c.aero.bdamp,
        small,
        Some(0.0),
        None,
        whole,
    );
    r.num(
        "Grip lost on wet grass",
        "How slippery wet grass is: 0 keeps the most grip and 100 the least. With \"Bounce of a real pitch\" on, it matters only on a wet pitch. With it off, it always weakens the two rows on grip.",
        |c| &mut c.aero.bwet,
        (1.0, 10.0, 0.0, 100.0),
        Some(0.0),
        None,
        move |v, c| {
            let note = if c.aero.rbounce && !wet {
                "   (the pitch is dry now)"
            } else {
                ""
            };
            format!("{} %{note}", v as i64)
        },
    );
    r.num(
        "Uneven bounce, angle",
        "Some landings send the ball off to the left or right, as a bump in the pitch would. The angle shown is the limit, for a ball that comes down at 8 m/s or more. A soft landing turns by about a third of it, and a ball that nearly rolls does not turn. Height and speed vary too, by up to 8% and 4% at 5. The top of this page counts these bounces.",
        |c| &mut c.aero.bdev,
        small,
        Some(0.0),
        None,
        |v, _| {
            format!(
                "{}   (at most {} degrees)",
                v as i64,
                (f64::from(v) * 4.0 + 0.5).floor() as i64
            )
        },
    );
    r.num(
        "Uneven bounce, how often",
        "The part of all landings that is uneven, in percent. Each one draws an angle of its own. This does nothing while the angle above is 0.",
        |c| &mut c.aero.bdc,
        (5.0, 10.0, 0.0, 100.0),
        Some(0.0),
        None,
        |v, _| format!("{} %", v as i64),
    );
    r.num(
        "Sidespin turns the bounce",
        "A ball that curls keeps turning the same way when it lands. More spin and a harder landing turn it further. Each step adds up to 2 degrees, reached by a strong curl of about 20 rad/s. This is not random, and a straight ball is not affected.",
        |c| &mut c.aero.bside,
        small,
        Some(0.0),
        None,
        |v, _| {
            format!(
                "{}   (at most {} degrees, for a strong curl)",
                v as i64,
                (v * 2.0) as i64
            )
        },
    );

    r.sec = "THE BALL (values inside the game)";
    r.switch(
        "Use the values below",
        "Puts the rows below into the game. With this off, the game gets its own numbers back. While the ORGANIC BALL list varies the ball, each match starts from these values.",
        |c| &mut c.aero.phys,
    );
    r.switch(
        "Air drag of a real ball",
        "Slows the ball down as measured in a wind tunnel, for each speed. Hard shots lose more speed, and long balls stay up as they should. With this off, the formula of the game is used, with the next two rows.",
        |c| &mut c.aero.rdrag,
    );
    let ball: [(&str, F, f64, &str); 12] = [
        (
            "Air resistance",
            |c| &mut c.aero.p_air,
            3.0,
            "How strongly the air slows the ball down. While \"Air drag of a real ball\" is on, 1.10 is the measured drag. While it is off, this is the number of the game.",
        ),
        (
            "Speed where drag drops",
            |c| &mut c.aero.p_drag,
            3.0,
            "Above a certain speed the air slows a ball down much less. A higher value moves that point up, so balls of medium speed lose more. It works with either kind of drag.",
        ),
        (
            "Curl",
            |c| &mut c.aero.p_magnus,
            3.0,
            "How much spin bends the ball. \"Extra curl\" and \"Late bend\" come on top of it. At 0.70 shots and crosses bend about as much as real ones, and passes slightly less.",
        ),
        (
            "Bounce height",
            |c| &mut c.aero.p_bound,
            1.17,
            "How high the ball comes up again. The default is low because the two rows on lift add to it, and together they match a real pitch. Above 1.17 a ball would rise higher with each bounce, so that is the limit.",
        ),
        (
            "Bounce lift",
            |c| &mut c.aero.p_bcadd,
            3.0,
            "Pushes the ball up when it lands. It never comes up higher than it fell.",
        ),
        (
            "Bounce lift, low balls",
            |c| &mut c.aero.p_natb,
            3.0,
            "A weaker push that shows mostly in low bounces.",
        ),
        (
            "Friction of a slow ball",
            |c| &mut c.aero.p_base,
            3.0,
            "How soon a ball that rolls slowly comes to a stop. A lower value lets it roll on. The default gives the distance of a good real pitch.",
        ),
        (
            "Grass drag",
            |c| &mut c.aero.p_gd,
            3.0,
            "How much the grass brakes a ball that rolls. A lower value lets it roll on.",
        ),
        (
            "Landing grip",
            |c| &mut c.aero.p_rtsmax,
            3.0,
            "How much forward speed a landing costs. More grip costs more. With \"Bounce of a real pitch\" on, a dry landing at 30 degrees keeps about 60% at the default, 50% at 3.00 and 67% at 0.10. In rain it makes little difference.",
        ),
        (
            "Landing skid",
            |c| &mut c.aero.p_rtsrol,
            3.0,
            "How far a ball slides when it lands. More of it keeps more forward speed: at 3.00 a landing at 30 degrees keeps about 66% on dry grass and 74% in rain, against 60% and 67% at the default.",
        ),
        (
            "Spin given by a bounce",
            |c| &mut c.aero.p_btr,
            3.0,
            "How much a landing makes the ball spin.",
        ),
        (
            "Rolling spin",
            |c| &mut c.aero.p_g1,
            3.0,
            "How much a ball spins while it rolls. In the game a fast one mostly slides. A higher value makes it turn over like a real ball.",
        ),
    ];
    for (name, get, hi, help) in ball {
        let default = *get(&mut Config::default());
        r.num(
            name,
            format!("{help} The game has 1.00, the default here is {default:.2}."),
            get,
            (0.01, 5.0, 0.10, hi),
            Some(1.0),
            None,
            |v, _| format!("{v:.2} times the game"),
        );
    }

    r.sec = "NET";
    r.add(
        "Softer net",
        "The inside of the net gives way more, so a goal pushes it out about a third further and the ball stops less abruptly. The posts and the outside do not change. When another mod already changes the net, this row does nothing.",
        move |c| {
            let unused = match net {
                1 => "   (no effect: unknown build of the game)",
                2 => "   (no effect: another mod has the net)",
                _ => "",
            };
            format!("{}{unused}", onoff(c.aero.net))
        },
        Act::Switch(|c| &mut c.aero.net),
    );

    r.sec = "WIND AND BACKSPIN";
    r.other(
        "Wind",
        "Each match gets its own wind, which slowly rises and falls. It moves a flying ball, more so high up, and never one on the grass. The players allow for it. A normal day has 1 to 3 m/s in a stadium, a windy one twice and a storm 3.5 times that. A side wind of 3 m/s moves a long goal kick by about 3 m and a free kick by about 20 cm.",
        |c| {
            ["none", "light", "a normal day", "a windy day", "a storm"][usize::from(c.aero.wind.min(4))]
                .into()
        },
        |c, d, _| c.aero.wind = (c.aero.wind + if d > 0 { 1 } else { 4 }) % 5,
        Some(Box::new(|c, on| {
            c.aero.wind = match (on, c.aero.wind) {
                (false, _) => 0,
                (true, 0) => 2,
                (true, same) => same,
            };
        })),
    );
    r.num(
        "Backspin stops the ball",
        "How much backspin holds the ball back when it lands. 100 follows physics. More than that stops the ball sooner than in real life. It needs \"Bounce of a real pitch\".",
        |c| &mut c.aero.bite,
        (10.0, 10.0, 100.0, 200.0),
        Some(100.0),
        None,
        |v, c| {
            let note = if c.aero.rbounce {
                ""
            } else {
                "   (no effect: Bounce of a real pitch is off)"
            };
            format!("{} %{note}", v as i64)
        },
    );

    r.sec = "BALL AGAINST A BODY";
    r.switch(
        "Vary deflections",
        "When a ball of at least 43 km/h hits someone, it leaves at a slightly different angle each time, and once in a while at a very different one. This is only for balls that hit a body, not for a kick, a header, a throw, a dribble or a catch.",
        |c| &mut c.hit.deflect,
    );
    r.switch(
        "Keep the first touch low",
        "Stops a ground pass from jumping up off the player who receives it. When they control it, most of the hop is taken away and the speed along the ground stays. When it hits their body, it is slowed down and stays close.",
        |c| &mut c.hit.soft_touch,
    );
    r.switch(
        "Vary the saves of the keeper",
        "A ball the keeper pushes away takes a slightly different way each time. Balls that are held or tipped over the bar are left alone, and a save can never become a goal because of this. It needs \"Vary deflections\".",
        |c| &mut c.hit.keeper_parry,
    );

    r.sec = "LOG";
    r.switch(
        "Write the ball to sea.log",
        "Records speed and spin of the ball now and then. Turn it on when you want to report a problem.",
        |c| &mut c.aero.log,
    );
    r.items
}

// ---------- the pages ----------

fn rows(page: usize, live: &Live) -> Vec<Item<Config>> {
    if page == BALL {
        ball_rows()
    } else {
        aero_rows(live)
    }
}

fn header(page: usize) -> String {
    let (name, other) = if page == BALL {
        ("ORGANIC BALL 0.36", "ORGANIC AERO")
    } else {
        ("ORGANIC AERO 0.42", "ORGANIC BALL")
    };
    format!(
        "{name}   6 / 7 = row   8 / 9 = -1 / +1   {{key:PageDown}} / {{key:PageUp}} = big step   {{key:Minus}} / {{key:Home}} = off / on   0 = save   B = {other}"
    )
}

fn settings(out: &mut Vec<String>, items: &[Item<Config>], selected: usize, cfg: &mut Config) {
    menu::window(out, items, selected, cfg);
    if let Some(item) = items.get(selected) {
        menu::help(out, &item.help);
    }
}

fn ball_status(out: &mut Vec<String>, live: &Live) {
    if live.touch_why.is_some() {
        return;
    }
    out.push(match live.last_kick {
        Some((contact, v)) => {
            let flat = v.x.hypot(v.z);
            let what = match contact {
                5 => "shot or free kick",
                3 => "cross",
                _ => "pass",
            };
            let loft = if flat > 0.0 {
                (f64::from(v.y.atan2(flat)).to_degrees() + 0.5).floor() as i64
            } else {
                0
            };
            format!(
                "last kick: {what} (type {contact}), speed {:.2}, {loft} degrees up",
                flat.hypot(v.y)
            )
        }
        None => "last kick: none since the match started".into(),
    });
    if live.linked {
        let [curl, hook, spin, knuckle, swerve] = live.shares;
        out.push(format!(
            "its flight: wobble x{knuckle:.2}, extra curl x{curl:.2}, late bend x{hook:.2}, spin loss x{spin:.2}, late turn x{swerve:.2}"
        ));
        let names = [
            (0, "air"),
            (1, "drag drop"),
            (2, "curl"),
            (3, "bounce"),
            (4, "friction"),
            (5, "roll"),
            (7, "lift"),
            (8, "low lift"),
            (9, "bounce spin"),
            (10, "grip"),
            (11, "skid"),
        ];
        let values = names.map(|(i, name)| {
            let f = live.vars[i];
            let percent = if f > 0.5 && f < 2.0 {
                f64::from(f) * 100.0
            } else {
                100.0
            };
            format!("{name} {percent:.0}")
        });
        out.push("the ball of this match, in % of its values:".into());
        out.push(values[..6].join(" | "));
        out.push(values[6..].join(" | "));
    }
    out.push(format!(
        "kicks: {} changed, {} seen. The flight part is {}",
        live.touched,
        live.seen,
        if live.linked {
            "running"
        } else {
            "not running, so the flight rows have no effect"
        }
    ));
}

fn aero_status(out: &mut Vec<String>, live: &Live, cfg: &Config) {
    let a = &cfg.aero;
    let ok = live.aero_why.is_none();
    out.push(match live.aero_why {
        Some(why) => format!("not working: {why}"),
        None => format!("landings: {}, uneven ones: {}", live.felt, live.turned),
    });
    let state = match live.phys_state {
        1 => "in use",
        2 => "not in use, the game has its own",
        _ => "from the next match on",
    };
    let warning = if live.phys_other > 200 {
        "   Another mod changes them too. Turn it off, for example ball_squash.lua"
    } else {
        ""
    };
    out.push(format!("values of the ball: {state}{warning}"));
    if ok {
        out.push(if !live.rbhook {
            "bounce: by the game, because this build is unknown".into()
        } else if !a.rbounce {
            "bounce: by the game".into()
        } else {
            let grass = if live.wet {
                "wet"
            } else if live.pitch == Some(3) {
                "rain"
            } else {
                "dry"
            };
            let kind = match live.pitch {
                Some(0) => "fast".into(),
                Some(1) => "medium".into(),
                Some(2) => "slow".into(),
                Some(3) => "for rain".into(),
                Some(n) if n < 6 => n.to_string(),
                _ => "not known yet".to_string(),
            };
            format!(
                "bounce: {grass} grass, pitch {kind}, {} landings changed",
                live.real
            )
        });
        if live.env_pitch {
            out.push("pitch and spin: from the weather engine".into());
        }
        let [x, z] = live.wind.map(f64::from);
        let mut wind = if (a.wind == 0 && !live.env_wind) || !a.enabled {
            "wind: none".to_string()
        } else {
            let speed = x.hypot(z);
            let way = if x.abs() > 2.0 * z.abs() {
                "along the pitch"
            } else if z.abs() > 2.0 * x.abs() {
                "from side to side"
            } else {
                "at an angle"
            };
            format!("wind: {speed:.1} m/s ({:.0} km/h) {way}", speed * 3.6)
        };
        if live.env_wind {
            wind.push_str(", from the weather engine");
        }
        if let Some(air) = live.env_air {
            wind.push_str(&format!(", air at {:.0}%", air * 100.0));
        } else if live.snow && a.enabled && a.phys && a.rdrag {
            wind.push_str(", and snow makes the air denser");
        }
        out.push(wind);
        out.push(format!(
            "net: {}",
            NET_NAMES[usize::from(live.net).min(NET_NAMES.len() - 1)]
        ));
    }
    out.push(match live.hit_why {
        Some(why) => format!("ball against a body: not working, {why}"),
        None => format!(
            "ball against a body: {}. Deflections {}, by keepers {}, touches kept low {}",
            if live.hit_watching {
                "ready"
            } else {
                "no match"
            },
            live.deflected,
            live.keepers,
            live.softened
        ),
    });
}

pub fn render(menus: &Menus, cfg: &Config, live: &Live) -> String {
    let page = menus.page;
    let items = rows(page, live);
    let selected = menus.selected[page];
    let mut cfg = cfg.clone();
    let mut out = vec![header(page)];
    if page == BALL {
        if let Some(why) = live.touch_why {
            out.push(format!("not working: {why}"));
        }
        settings(&mut out, &items, selected, &mut cfg);
        ball_status(&mut out, live);
    } else {
        aero_status(&mut out, live, &cfg);
        settings(&mut out, &items, selected, &mut cfg);
    }
    menu::page(&out)
}

/// One key on the shown page. `true`: the originals save after it.
pub fn press(menus: &mut Menus, cfg: &mut Config, live: &Live, press: Press) -> bool {
    let page = menus.page;
    let items = rows(page, live);
    let selected = &mut menus.selected[page];
    match press {
        Press::Up | Press::Down => {
            *selected = menu::select(*selected, press == Press::Up, items.len());
            false
        }
        Press::Save => true,
        _ => {
            let before = cfg.clone();
            items[*selected].apply(
                cfg,
                &mut Config::default(),
                press,
                &mut menus.last[page][*selected],
            );
            *cfg != before
        }
    }
}

pub fn publish(host: &Host, plugin: &OrganicAero) {
    let Some(cfg) = runtime::current_config() else {
        return;
    };
    let page = render(&plugin.menus, &cfg, &runtime::live());
    if let Err(e) = host.overlay(Some(&page)) {
        host.log(&e.0);
    }
}

pub fn key(host: &Host, plugin: &mut OrganicAero, key: &str) {
    if !host.page_open() {
        return;
    }
    if key == "B" {
        plugin.menus.page = 1 - plugin.menus.page;
    } else {
        let (Some(action), Some(mut cfg)) = (menu::press(key), runtime::current_config()) else {
            return;
        };
        let before = cfg.clone();
        let save = self::press(&mut plugin.menus, &mut cfg, &runtime::live(), action);
        if cfg != before {
            runtime::update_config(cfg.clone());
        }
        // Like the originals' menus, every change is also saved.
        if save && let Err(e) = menu::save(host.folder(), &config_text(&cfg)) {
            host.log(&format!("config.toml not saved: {e}"));
        }
    }
    publish(host, plugin);
}

#[cfg(test)]
mod tests;
