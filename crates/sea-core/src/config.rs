//! Parsers for `[sea]` in `sea.toml`. See game::settings for `[settings]`. Each setting is read on its
//! own, so that a mistake in one does not turn off the others; `startup` and `mods` log the errors.

use crate::{game::record::NO_STAGE, input::Controls};
use sea_script::key_code;
use std::{
    cmp::Ordering,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, PartialEq)]
pub struct Config {
    /// `[sea.replace_cpk] enabled`: false turns off every root, mods included.
    pub enabled: bool,
    /// Valid mod ids in priority order, `/` separated.
    pub mods: Vec<String>,
    /// The ids of `mods` written as `native:<id>`: their `plugin.dll` may load.
    pub native: Vec<String>,
    /// `[sea.replace_cpk] roots`, ranked below all mods.
    pub roots: Vec<PathBuf>,
    /// One log line per mod id that was skipped.
    pub skipped: Vec<String>,
}

/// The mods and `replace_cpk` roots. An error means that none of it can be used.
pub fn config(src: &str, game: &Path) -> Result<Config, &'static str> {
    let sea = sea(src)?;
    // `livecpk` is its name before 0.19.
    let replace = match sea.get("replace_cpk").or_else(|| sea.get("livecpk")) {
        Some(v) => Some(v.as_table().ok_or("expected [sea.replace_cpk]")?),
        None => None,
    };
    let mut config = Config {
        enabled: match replace.and_then(|s| s.get("enabled")) {
            Some(v) => v
                .as_bool()
                .ok_or("expected boolean sea.replace_cpk.enabled")?,
            None => true,
        },
        ..Config::default()
    };
    if let Some(list) = sea.get("mods") {
        add_mods(&mut config, list)?;
    }
    if config.enabled
        && let Some(list) = replace.and_then(|s| s.get("roots"))
    {
        for v in list
            .as_array()
            .ok_or("expected sea.replace_cpk.roots array")?
        {
            let root = v.as_str().ok_or("expected string root")?;
            relative(root).ok_or("expected relative root under game directory")?;
            config.roots.push(game.join(root));
        }
    }
    Ok(config)
}

/// Whether a folder directly under `sea/mods` is neither a listed mod nor the parent of one.
pub fn inactive(folder: &str, mods: &[String]) -> bool {
    let folder = folder.to_lowercase();
    !mods
        .iter()
        .any(|m| m.split('/').next().unwrap_or(m).to_lowercase() == folder)
}

/// `[sea.probe] cpk_prepare`, off by default.
pub fn enabled(src: &str) -> Result<bool, &'static str> {
    flag(src, "cpk_prepare", "expected boolean sea.probe.cpk_prepare")
}

/// `[sea.probe] match`, off by default.
pub fn match_enabled(src: &str) -> Result<bool, &'static str> {
    flag(src, "match", "expected boolean sea.probe.match")
}

/// `[sea.probe] pretend`: the tournament and stage that exhibitions are reported as, off by default.
pub fn pretend(src: &str) -> Result<Option<(u16, u32)>, &'static str> {
    const ERROR: &str =
        "expected sea.probe.pretend = { tournament = 0..=65534, stage = 0..=4095 but not 55 }";
    let sea = sea(src)?;
    let Some(probe) = sea.get("probe") else {
        return Ok(None);
    };
    let Some(value) = probe
        .as_table()
        .ok_or("expected [sea.probe]")?
        .get("pretend")
    else {
        return Ok(None);
    };
    let table = value.as_table().filter(|t| t.len() == 2).ok_or(ERROR)?;
    let number = |key, max| {
        let n = table.get(key)?.as_integer()?;
        u32::try_from(n).ok().filter(|&n| n <= max)
    };
    let tournament = number("tournament", 0xfffe).and_then(|n| u16::try_from(n).ok());
    let stage = number("stage", 0xfff).filter(|&n| n != NO_STAGE);
    tournament.zip(stage).map(Some).ok_or(ERROR)
}

/// The `warning:` lines for a `sea.toml` that exists: keys of the old layout, and a `[sea] version`
/// that does not fit `running`. Every setting is still used. Errors are left to the parsers.
pub fn warnings(src: &str, running: &str) -> Vec<String> {
    let Ok(table) = src.parse::<toml::Table>() else {
        return Vec::new();
    };
    let sea = table.get("sea").map(toml::Value::as_table);
    let mut lines = Vec::new();
    for (key, instead) in [
        ("mods", "use mods in [sea]"),
        ("native", r#"write "native:<id>" in [sea] mods"#),
        ("livecpk", "use [sea.replace_cpk]"),
        ("overlay", "use [sea.overlay]"),
        ("probe", "use [sea.probe]"),
    ] {
        if table.contains_key(key) {
            lines.push(format!(
                "warning: sea.toml: top-level {key} is ignored: {instead}"
            ));
        }
    }
    // A `sea` that is not a table is already an error.
    if sea == Some(None) {
        return lines;
    }
    let sea = sea.flatten();
    if sea.is_some_and(|s| s.contains_key("native")) {
        lines.push(
            r#"warning: sea.toml: [sea] native is ignored: write "native:<id>" in [sea] mods"#
                .into(),
        );
    }
    if let Some(sea) = sea.filter(|s| s.contains_key("livecpk")) {
        lines.push(if sea.contains_key("replace_cpk") {
            "warning: sea.toml: [sea.livecpk] is ignored: [sea.replace_cpk] is there too".into()
        } else {
            "warning: sea.toml: [sea.livecpk] is now called [sea.replace_cpk], the old name still works"
                .into()
        });
    }
    let problem = match sea.and_then(|s| s.get("version")) {
        None => format!("no [sea] version (this is Sea {running})"),
        Some(v) => match v.as_str().and_then(|v| Some((v, version(v)?))) {
            None => {
                format!(
                    r#"[sea] version is not a "major.minor.patch" string (this is Sea {running})"#
                )
            }
            Some((text, file)) => {
                // `running` is Cargo's own version, so it always parses.
                let order = version(running).map(|r| file[..2].cmp(&r[..2]));
                let age = match order {
                    Some(Ordering::Less) => "older",
                    Some(Ordering::Greater) => "newer",
                    _ => return lines,
                };
                format!("written for Sea {text}, {age} than this Sea {running}")
            }
        },
    };
    lines.push(format!(
        r#"warning: sea.toml: {problem}: compare it with starter/sea/sea.toml of {running}, then set version = "{running}" in [sea]"#
    ));
    lines
}

/// `major.minor.patch`, digits only.
fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.split('.').map(|p| {
        let digits = p.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| p.parse().ok()).flatten()
    });
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

/// The `[sea]` table, empty when the file has none.
fn sea(src: &str) -> Result<toml::Table, &'static str> {
    let mut table = src.parse::<toml::Table>().map_err(|_| "invalid TOML")?;
    match table.remove("sea") {
        Some(toml::Value::Table(sea)) => Ok(sea),
        Some(_) => Err("expected [sea]"),
        None => Ok(toml::Table::new()),
    }
}

/// `[sea.overlay]`: the keys of the overlay, `None` when turned off. What is not there keeps its
/// default; `prev = ""` turns a page key off, and `remap = {}` the remapping.
pub fn overlay(src: &str) -> Result<Option<Controls>, &'static str> {
    let sea = sea(src)?;
    let mut controls = Controls::default();
    let Some(overlay) = sea.get("overlay") else {
        return Ok(Some(controls));
    };
    let overlay = overlay.as_table().ok_or("expected [sea.overlay]")?;
    let code = |v: &toml::Value| v.as_str().and_then(key_code);
    if let Some(v) = overlay.get("key") {
        controls.key = code(v).ok_or("unknown sea.overlay.key")?;
    }
    for (name, slot) in [("prev", &mut controls.prev), ("next", &mut controls.next)] {
        match overlay.get(name) {
            None => {}
            Some(v) if v.as_str() == Some("") => *slot = None,
            Some(v) => *slot = Some(code(v).ok_or("unknown sea.overlay.prev or next")?),
        }
    }
    if let Some(v) = overlay.get("remap") {
        const ERROR: &str = "sea.overlay.remap is a table of key names, as { I = \"Up\" }";
        let table = v.as_table().ok_or(ERROR)?;
        controls.remap = table
            .iter()
            .map(|(from, to)| key_code(from).zip(code(to)).ok_or(ERROR))
            .collect::<Result<_, _>>()?;
    }
    let enabled = match overlay.get("enabled") {
        Some(v) => v.as_bool().ok_or("expected boolean sea.overlay.enabled")?,
        None => true,
    };
    Ok(enabled.then_some(controls))
}

/// `[sea.overlay] opacity`: 0 to 1, default 1.
pub fn overlay_opacity(src: &str) -> Result<f32, &'static str> {
    let sea = sea(src)?;
    let Some(overlay) = sea.get("overlay") else {
        return Ok(1.0);
    };
    let overlay = overlay.as_table().ok_or("expected [sea.overlay]")?;
    let Some(value) = overlay.get("opacity") else {
        return Ok(1.0);
    };
    let value = value
        .as_float()
        .or_else(|| value.as_integer().map(|n| n as f64))
        .filter(|v| (0.0..=1.0).contains(v))
        .ok_or("expected sea.overlay.opacity from 0 to 1")?;
    Ok(value as f32)
}

/// `[sea.overlay] image.enable`: draw images over the game, default true.
pub fn overlay_image_enabled(src: &str) -> Result<bool, &'static str> {
    let sea = sea(src)?;
    let Some(overlay) = sea.get("overlay") else {
        return Ok(true);
    };
    let overlay = overlay.as_table().ok_or("expected [sea.overlay]")?;
    let Some(image) = overlay.get("image") else {
        return Ok(true);
    };
    let image = image.as_table().ok_or("expected [sea.overlay.image]")?;
    match image.get("enable") {
        Some(v) => v
            .as_bool()
            .ok_or("expected boolean sea.overlay.image.enable"),
        None => Ok(true),
    }
}

fn add_mods(config: &mut Config, list: &toml::Value) -> Result<(), &'static str> {
    for v in list.as_array().ok_or("expected sea.mods array")? {
        let id = v.as_str().ok_or("expected string mod id")?;
        let (path, native) = match id.strip_prefix("native:") {
            Some(path) => (path, true),
            None => (id, false),
        };
        let Some(parts) = relative(path) else {
            config
                .skipped
                .push(format!("mod {id:?} skipped: invalid id"));
            continue;
        };
        let first = parts[0].trim_end_matches([' ', '.']);
        // Its names, such as `sea:env`, are not a mod's.
        if parts.len() == 1 && first.eq_ignore_ascii_case("sea") {
            config
                .skipped
                .push(format!("mod {id:?} skipped: the name sea is Sea's own"));
            continue;
        }
        let reserved = if first.eq_ignore_ascii_case(crate::cpk::shader::CACHE) {
            Some("shader")
        } else if first.eq_ignore_ascii_case(crate::cpk::menu::CACHE) {
            Some("menu")
        } else {
            None
        };
        if let Some(kind) = reserved {
            config
                .skipped
                .push(format!("mod {id:?} skipped: reserved {kind} cache name"));
            continue;
        }
        let normalized = parts.join("/");
        // Windows paths ignore case.
        if config
            .mods
            .iter()
            .any(|m| m.to_lowercase() == normalized.to_lowercase())
        {
            config
                .skipped
                .push(format!("mod {id:?} skipped: duplicate"));
            continue;
        }
        if native {
            config.native.push(normalized.clone());
        }
        config.mods.push(normalized);
    }
    Ok(())
}

/// The components of `path`, if it is a relative path that stays under its base.
fn relative(path: &str) -> Option<Vec<&str>> {
    if path.contains([':', '\0']) || path.starts_with(['/', '\\']) {
        return None;
    }
    let parts: Vec<_> = path
        .split(['/', '\\'])
        .filter(|s| !matches!(*s, "" | "."))
        .collect();
    (!parts.is_empty() && !parts.contains(&"..")).then_some(parts)
}

fn flag(src: &str, key: &str, error: &'static str) -> Result<bool, &'static str> {
    let sea = sea(src)?;
    let Some(probe) = sea.get("probe") else {
        return Ok(false);
    };
    match probe.as_table().ok_or("expected [sea.probe]")?.get(key) {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config() {
        let game = Path::new("game");
        let parse = |s: &str| config(s, game).unwrap();
        assert!(parse("").enabled && parse("").roots.is_empty());

        // `enabled` defaults to true; `roots` to empty.
        assert_eq!(
            parse("[sea.replace_cpk]\nroots=['b','a']").roots,
            [game.join("b"), game.join("a")]
        );
        for src in ["[sea]", "[sea.replace_cpk]", "[sea.replace_cpk]\nroots=[]"] {
            assert!(parse(src).enabled && parse(src).roots.is_empty());
        }

        let off = parse("[sea]\nmods=['a']\n[sea.replace_cpk]\nenabled=false\nroots=['b']");
        assert!(!off.enabled && off.roots.is_empty());

        let mods = parse("sea.mods=['b', 'add-on\\x', 'a/']");
        assert!(mods.enabled && mods.skipped.is_empty() && mods.native.is_empty());
        assert_eq!(mods.mods, ["b", "add-on/x", "a"]);

        // The old name counts only without the new one.
        let old = "[sea.livecpk]\nroots=['b']";
        assert_eq!(parse(old).roots, [game.join("b")]);
        let both = format!("{old}\n[sea.replace_cpk]\nroots=['c']");
        assert_eq!(parse(&both).roots, [game.join("c")]);

        // The old layout is not read.
        let old = parse("mods=['a']\nnative=['a']\n[livecpk]\nroots=['b']");
        assert_eq!(old, parse(""));
    }

    #[test]
    fn rejects_bad_config() {
        let game = Path::new("game");
        let bad = [
            "''",
            "'.'",
            "'/tmp'",
            "'\\x'",
            "'C:\\dir'",
            "'..\\dir'",
            "'a/../b'",
            "\"a\\u0000\"",
            "'native:'",
            "'native:../x'",
            "'native:C:\\x'",
            "'native:native:x'",
            "'Native:x'",
        ];
        for id in bad {
            let c = config(&format!("sea.mods=['ok', {id}, 'also']"), game).unwrap();
            assert_eq!(c.mods, ["ok", "also"], "{id}");
            assert!(c.native.is_empty(), "{id}");
            assert_eq!(c.skipped.len(), 1, "{id}");
            assert!(
                config(&format!("sea.replace_cpk.roots=[{id}]"), game).is_err(),
                "{id}"
            );
        }
        let own = config("sea.mods=['sea', 'native:Sea', './sea. ', 'a/sea']", game).unwrap();
        assert_eq!(
            (own.mods, own.skipped.len()),
            (vec!["a/sea".to_string()], 3)
        );
        let dup = config("sea.mods=['a/b', 'A\\B', './a//b']", game).unwrap();
        assert_eq!((dup.mods.len(), dup.skipped.len()), (1, 2));
        for src in [
            "sea=1",
            "sea.mods='a'",
            "sea.mods=[1]",
            "sea.replace_cpk=true",
            "sea.replace_cpk.enabled=1",
            "sea.replace_cpk.roots='a'",
            "sea.replace_cpk.roots=[1]",
            "[sea",
        ] {
            assert!(config(src, game).is_err(), "{src}");
        }
        assert!(overlay("sea=1").is_err());
        assert!(enabled("sea=1").is_err());
        assert!(match_enabled("sea=1").is_err());
    }

    #[test]
    fn byte_order_mark() {
        // Some editors on Windows put one at the start.
        let c = config("\u{feff}[sea]\r\nmods = ['a']\r\n", Path::new("game")).unwrap();
        assert_eq!(c.mods, ["a"]);
    }

    #[test]
    fn native_prefix() {
        let game = Path::new("game");
        let parse = |s: &str| config(s, game).unwrap();
        let c = parse("sea.mods=['native:A', 'native:add-on\\x', 'b']");
        assert_eq!(c.mods, ["A", "add-on/x", "b"]);
        assert_eq!(c.native, ["A", "add-on/x"]);
        assert!(c.skipped.is_empty());

        // The first of two wins, its permission included.
        let plain = parse("sea.mods=['a', 'native:A']");
        assert_eq!(plain.mods, ["a"]);
        assert!(plain.native.is_empty());
        assert_eq!(plain.skipped, ["mod \"native:A\" skipped: duplicate"]);
        let native = parse("sea.mods=['native:a', 'a']");
        assert_eq!(native.native, ["a"]);
        assert_eq!(native.skipped, ["mod \"a\" skipped: duplicate"]);
    }

    #[test]
    fn version_warning() {
        let check = |src: &str| warnings(src, "0.15.2");
        let file = |v: &str| check(&format!("sea.version = {v}"));
        for same in ["'0.15.2'", "'0.15.0'", "'0.15.9'"] {
            assert!(file(same).is_empty(), "{same}");
        }
        let tail = ": compare it with starter/sea/sea.toml of 0.15.2, then set version = \"0.15.2\" in [sea]";
        let one = |problem: &str| vec![format!("warning: sea.toml: {problem}{tail}")];
        for (v, age) in [("0.9.0", "older"), ("0.16.0", "newer"), ("1.0.0", "newer")] {
            assert_eq!(
                file(&format!("'{v}'")),
                one(&format!("written for Sea {v}, {age} than this Sea 0.15.2"))
            );
        }
        let missing = one("no [sea] version (this is Sea 0.15.2)");
        assert_eq!(check(""), missing);
        assert_eq!(check("[sea]\nmods = 1"), missing);
        let garbage =
            one("[sea] version is not a \"major.minor.patch\" string (this is Sea 0.15.2)");
        for v in [
            "'0.15'",
            "'0.15.0.1'",
            "'v0.15.0'",
            "'+0.15.0'",
            "'0..0'",
            "''",
            "\"a\\nb\"",
            "15",
        ] {
            assert_eq!(file(v), garbage, "{v}");
        }
        // Only a warning.
        let src = "[sea]\nversion = 1\nmods = ['native:a']";
        let c = config(src, Path::new("game")).unwrap();
        assert_eq!(c.native, ["a"]);
        // Errors are the parsers' to report.
        assert!(check("[sea").is_empty());
        assert!(check("sea = 1").is_empty());
    }

    #[test]
    fn old_layout_warnings() {
        let src = "mods=[]\nnative=[]\nlivecpk.enabled=true\noverlay.key='F1'\nprobe.match=true\n\
                   [sea]\nversion='0.15.0'\nnative=[]";
        assert_eq!(
            warnings(src, "0.15.0"),
            [
                "warning: sea.toml: top-level mods is ignored: use mods in [sea]",
                "warning: sea.toml: top-level native is ignored: write \"native:<id>\" in [sea] mods",
                "warning: sea.toml: top-level livecpk is ignored: use [sea.replace_cpk]",
                "warning: sea.toml: top-level overlay is ignored: use [sea.overlay]",
                "warning: sea.toml: top-level probe is ignored: use [sea.probe]",
                "warning: sea.toml: [sea] native is ignored: write \"native:<id>\" in [sea] mods",
            ]
        );
    }

    #[test]
    fn old_name_warnings() {
        let check =
            |tables: &str| warnings(&format!("[sea]\nversion='0.19.0'\n{tables}"), "0.19.0");
        assert!(check("[sea.replace_cpk]").is_empty());
        assert!(check("[sea.livecpk]")[0].ends_with("the old name still works"));
        assert!(check("[sea.livecpk]\n[sea.replace_cpk]")[0].contains("[sea.livecpk] is ignored"));
    }

    #[test]
    fn inactive_folders() {
        let mods = ["Add-On/x".to_string(), "b".to_string()];
        assert!(!inactive("add-on", &mods));
        assert!(!inactive("B", &mods));
        assert!(inactive("x", &mods));
        assert!(inactive("add", &mods));
    }

    #[test]
    fn starter_has_every_setting_at_its_default() {
        let src = include_str!("../../../starter/sea/sea.toml");
        let game = Path::new("game");
        let running = env!("CARGO_PKG_VERSION");
        assert_eq!(config(src, game), config("", game));
        assert_eq!(overlay(src), overlay(""));
        assert_eq!(overlay_opacity(src), Ok(1.0));
        assert_eq!(overlay_image_enabled(src), Ok(true));
        assert_eq!(enabled(src), enabled(""));
        assert_eq!(match_enabled(src), match_enabled(""));
        assert_eq!(pretend(src), pretend(""));
        assert!(warnings(src, running).is_empty());
        let sea = sea(src).unwrap();
        assert_eq!(sea["version"].as_str(), Some(running));
        // Absent means default too, so also check that each one is written out.
        fn collect(prefix: &str, table: &toml::Table, keys: &mut Vec<String>) {
            for (name, value) in table {
                let path = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}.{name}")
                };
                match value.as_table() {
                    Some(inner) => collect(&path, inner, keys),
                    None => keys.push(path),
                }
            }
        }
        let mut keys = Vec::new();
        collect("", &sea, &mut keys);
        keys.sort();
        let all = [
            "mods",
            "overlay.enabled",
            "overlay.image.enable",
            "overlay.key",
            "overlay.next",
            "overlay.opacity",
            "overlay.prev",
            "probe.cpk_prepare",
            "probe.match",
            "replace_cpk.enabled",
            "replace_cpk.roots",
            "version",
        ];
        assert_eq!(keys, all);
    }

    #[test]
    fn opt_in() {
        assert_eq!(enabled(""), Ok(false));
        assert_eq!(enabled("[sea.probe]\ncpk_prepare = false"), Ok(false));
        assert_eq!(enabled("[sea.probe]\ncpk_prepare = true # yes"), Ok(true));
        assert!(enabled("sea.probe.cpk_prepare='true'").is_err());
        assert!(enabled("[sea.probe").is_err());
    }

    #[test]
    fn match_opt_in_is_independent() {
        assert_eq!(match_enabled(""), Ok(false));
        assert_eq!(match_enabled("[sea.probe]\nmatch = true"), Ok(true));
        assert_eq!(match_enabled("[sea.probe]\nmatch = false"), Ok(false));
        let bad_match = "[sea.probe]\nmatch = 'true'\ncpk_prepare = true";
        assert!(match_enabled(bad_match).is_err());
        assert_eq!(enabled(bad_match), Ok(true));
        let bad_cpk = "[sea.probe]\nmatch = true\ncpk_prepare = 1";
        assert_eq!(match_enabled(bad_cpk), Ok(true));
        assert!(enabled(bad_cpk).is_err());
    }

    #[test]
    fn pretend_setting() {
        let of = |v: &str| pretend(&format!("sea.probe.pretend = {v}"));
        assert_eq!(pretend(""), Ok(None));
        assert_eq!(pretend("[sea.probe]\nmatch = true"), Ok(None));
        assert_eq!(of("{ tournament = 4, stage = 53 }"), Ok(Some((4, 53))));
        assert_eq!(of("{ tournament = 0, stage = 0 }"), Ok(Some((0, 0))));
        assert_eq!(
            of("{ tournament = 65534, stage = 4095 }"),
            Ok(Some((65534, 4095)))
        );
        for bad in [
            "true",
            "{}",
            "{ tournament = 4 }",
            "{ stage = 53 }",
            "{ tournament = 4, stage = 53, leg = 0 }",
            "{ tournament = 4, leg = 0 }",
            "{ tournament = 65535, stage = 53 }",
            "{ tournament = -1, stage = 53 }",
            "{ tournament = 4, stage = 55 }",
            "{ tournament = 4, stage = 4096 }",
            "{ tournament = '4', stage = 53 }",
        ] {
            assert!(of(bad).is_err(), "{bad}");
        }
        // The other settings keep working.
        let src = "[sea.probe]\nmatch = true\npretend = 1";
        assert_eq!(match_enabled(src), Ok(true));
    }

    #[test]
    fn settings() {
        assert_eq!(overlay(""), Ok(Some(Controls::default())));
        assert_eq!(overlay("[sea.overlay]"), Ok(Some(Controls::default())));
        let key = |src| overlay(src).unwrap().unwrap().key;
        assert_eq!(key("sea.overlay.key = 'Home'"), 0x24);
        let old = overlay("[sea.overlay]\nkey='F1'\nprev=''\nnext=''\nremap={}")
            .unwrap()
            .unwrap();
        assert_eq!((old.key, old.prev, old.next), (0x70, None, None));
        assert!(old.remap.is_empty());
        let one = overlay("sea.overlay.remap = { W = 'Up' }")
            .unwrap()
            .unwrap();
        assert_eq!(one.remap, [(0x57, 0x26)]);
        assert_eq!(overlay("sea.overlay.enabled = false"), Ok(None));
        for bad in [
            "sea.overlay = 1",
            "sea.overlay.enabled = 1",
            "sea.overlay.key = 'Esc'",
            "sea.overlay.key = 112",
            "sea.overlay.prev = 'Esc'",
            "sea.overlay.remap = { I = 'Nope' }",
            "sea.overlay.remap = 1",
            "[sea.overlay",
        ] {
            assert!(overlay(bad).is_err(), "{bad}");
        }
        assert_eq!(overlay_opacity(""), Ok(1.0));
        assert_eq!(overlay_opacity("sea.overlay.opacity = 0.75"), Ok(0.75));
        assert_eq!(overlay_opacity("sea.overlay.opacity = 0"), Ok(0.0));
        for bad in [
            "sea.overlay.opacity = 1.1",
            "sea.overlay.opacity = -0.1",
            "sea.overlay.opacity = '0.5'",
            "sea.overlay.opacity = nan",
            "sea.overlay = 1",
        ] {
            assert!(overlay_opacity(bad).is_err(), "{bad}");
        }
        assert_eq!(overlay_image_enabled(""), Ok(true));
        assert_eq!(
            overlay_image_enabled("sea.overlay.image.enable = false"),
            Ok(false)
        );
        assert_eq!(
            overlay_image_enabled("[sea.overlay.image]\nenable = true"),
            Ok(true)
        );
        for bad in [
            "sea.overlay.image = true",
            "sea.overlay.image.enable = 1",
            "sea.overlay = 1",
        ] {
            assert!(overlay_image_enabled(bad).is_err(), "{bad}");
        }
    }
}
