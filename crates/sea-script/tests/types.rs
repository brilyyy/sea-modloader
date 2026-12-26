//! `starter/sea/sea.d.luau` names what the real `ctx` has, no more and no less.

use sea_script::Host;
use std::{collections::BTreeSet, fs, sync::mpsc, time::Duration};

const TYPES: &str = include_str!("../../../starter/sea/sea.d.luau");

/// The fields of `export type <name> = {`, one per line at the first indent, with their types.
fn fields(name: &str) -> Option<Vec<(&str, &str)>> {
    let body = TYPES.split_once(&format!("export type {name} = {{\n"))?.1;
    let body = body.split_once("\n}")?.0;
    let field = |line: &'static str| {
        let line = line.strip_prefix("    ")?;
        let (field, kind) = line.split_once(": ")?;
        let word = field.bytes().all(|b| b == b'_' || b.is_ascii_alphabetic());
        word.then(|| (field, kind.trim_end_matches(',')))
    };
    Some(body.lines().filter_map(field).collect())
}

/// `overlay`, `overlay.text` and so on. A field whose type is a table type of its own is a table.
fn declared(name: &str, prefix: &str, to: &mut BTreeSet<String>) {
    for (field, kind) in fields(name).unwrap() {
        to.insert(format!("{prefix}{field}"));
        if fields(kind).is_some() {
            declared(kind, &format!("{prefix}{field}."), to);
        }
    }
}

#[test]
fn definitions_name_the_whole_ctx() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("a")).unwrap();
    // `config` holds the mod's own keys, none here.
    fs::write(
        dir.path().join("a/main.luau"),
        "local function walk(t, prefix, to)
             for key, value in t do
                 table.insert(to, prefix .. key)
                 if type(value) == 'table' then walk(value, prefix .. key .. '.', to) end
             end
             return to
         end
         return {init = function(ctx) ctx.log(table.concat(walk(ctx, '', {}), ' ')) end}",
    )
    .unwrap();
    let (tx, rx) = mpsc::channel();
    let mods = vec![("a".to_string(), dir.path().join("a"))];
    let log = move |line: &str| {
        let _ = tx.send(line.to_string());
    };
    let _host = Host::start(mods, &[], &dir.path().join("data"), log).unwrap();
    let line = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let real: BTreeSet<String> = line
        .strip_prefix("[a] ")
        .unwrap()
        .split(' ')
        .map(Into::into)
        .collect();

    let mut names = BTreeSet::new();
    declared("SeaContext", "", &mut names);
    assert_eq!(names, real);
}

/// Luau's own parser: the definitions are all type declarations. It does not check the types.
#[test]
fn definitions_parse() {
    mlua::Lua::new().load(TYPES).into_function().unwrap();
}
