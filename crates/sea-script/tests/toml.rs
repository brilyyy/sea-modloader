//! `ctx.toml`.

use sea_script::Host;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(10)).expect("no line")
}

fn start(mods: Vec<(String, PathBuf)>, data: &Path) -> (Host, Receiver<String>) {
    let (tx, rx) = mpsc::channel();
    let log = move |line: &str| drop(tx.send(line.to_string()));
    let host = Host::start(mods, &[], data, log);
    (host.unwrap().unwrap(), rx)
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn toml_of_the_mod_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("a");
    write(&folder.join("maps/good.toml"), "[[row]]\nids = [1, 2]\n");
    write(&folder.join("maps/bad.toml"), "a = 1\nb = \n");
    write(
        &folder.join("main.luau"),
        r#"return {init = function(ctx)
            ctx.log(`{ctx.toml("maps/good.toml").row[1].ids[2]}`)
            for _, name in {"maps/bad.toml", "maps/none.toml", "../a/maps/good.toml"} do
                local ok, problem = pcall(ctx.toml, name)
                ctx.log(`{ok} {problem}`)
            end
        end}"#,
    );
    let (_host, rx) = start(vec![("a".into(), folder)], &dir.path().join("data"));
    assert_eq!(next(&rx), "[a] 2");
    let bad = next(&rx);
    assert!(
        bad.contains("false") && bad.contains("maps/bad.toml") && bad.contains("line 2"),
        "{bad}"
    );
    assert!(next(&rx).contains("maps/none.toml: "));
    assert!(next(&rx).contains("normal relative path"));
}
