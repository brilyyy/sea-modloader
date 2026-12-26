//! `ctx.provide`, `ctx.served` and `require`.

use sea_script::{Event, Host};
use sea_vfs::Vfs;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::Duration,
};

struct Scripts(tempfile::TempDir);

impl Scripts {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn file(&self, path: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn script(&self, id: &str, init: &str) {
        self.file(
            &format!("{id}/main.luau"),
            format!("return {{init = function(ctx) {init} end}}"),
        );
    }

    fn start(&self, ids: &[&str]) -> (Host, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let mods = ids
            .iter()
            .map(|id| (id.to_string(), self.path(id)))
            .collect();
        let log = move |line: &str| {
            let _ = tx.send(line.to_string());
        };
        let host = Host::start(mods, &[], &self.path("data"), log);
        (host.unwrap().unwrap(), rx)
    }

    /// The names in `cache/<id>`, sorted.
    fn cached(&self, id: &str) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.path("cache").join(id))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(30)).unwrap()
}

fn event() -> Event {
    Event {
        path: "common/test.bin".into(),
        len: 1,
        replaced: false,
    }
}

/// The content of the file the game would get.
fn top(host: &Host, path: &str) -> Option<Vec<u8>> {
    let first = host.overrides(path).into_iter().next();
    first.map(|(_, file)| fs::read(file).unwrap())
}

#[test]
fn provide_writes_the_data_and_shares_it_with_rewrite() {
    let s = Scripts::new();
    s.file("a/content/file", "from content");
    s.script(
        "a",
        "ctx.provide('asset/string', '\\0\\255')
         ctx.provide('Asset\\\\Buffer', buffer.fromstring('buf'))
         ctx.provide('asset/twin', 'buf')
         ctx.provide('asset/rewritten', 'x')
         ctx.rewrite('asset/rewritten', 'content/file')
         ctx.rewrite('asset/provided', 'content/file')
         ctx.provide('asset/provided', 'made')
         ctx.provide('asset/gone', 'x')
         ctx.provide('asset/gone', nil)
         for _, bad in {{'asset/*/x', 'x'}, {'/asset', 'x'}, {'a.cpk', 'x'}, {'asset', ''},
             {'asset', buffer.create(0)}, {'asset', 1}} do
             local ok = pcall(ctx.provide, bad[1], bad[2])
             assert(not ok, bad[1])
         end
         ctx.log('done')",
    );
    let (host, rx) = s.start(&["a"]);
    assert_eq!(next(&rx), "[a] done");
    assert_eq!(top(&host, "asset/string").unwrap(), [0, 255]);
    assert_eq!(top(&host, "asset/buffer").unwrap(), b"buf");
    assert_eq!(top(&host, "asset/rewritten").unwrap(), b"from content");
    assert_eq!(top(&host, "asset/provided").unwrap(), b"made");
    assert_eq!(top(&host, "asset/gone"), None);
    assert_eq!(top(&host, "asset"), None);
    // The same content is one file, and no temporary file stays.
    let names = s.cached("a");
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(names.iter().all(|name| name.len() == 64), "{names:?}");
}

#[test]
fn provide_limits() {
    let s = Scripts::new();
    // A VM has 32 MiB, so it cannot hold a full buffer and one over at once.
    s.script(
        "b",
        "local ok, err = pcall(ctx.provide, 'over', buffer.create(16 * 1024 * 1024 + 1))
         assert(not ok and string.find(tostring(err), '16 MiB'), tostring(err))
         ctx.log('over')",
    );
    s.script(
        "a",
        "local big = buffer.create(16 * 1024 * 1024)
         for i = 1, 4 do ctx.provide('big' .. i, big) end
         local ok, err = pcall(ctx.provide, 'more', 'x')
         assert(not ok and string.find(tostring(err), '64 MiB'), tostring(err))
         ctx.provide('big1', big) -- in place of itself
         ctx.rewrite('big1', nil)
         ctx.provide('more', 'x')
         for _, path in {'big1', 'big2', 'big3', 'big4', 'more'} do ctx.provide(path, nil) end
         for i = 1, 1000 do ctx.provide('n/' .. i, 'x') end
         local ok, err = pcall(ctx.provide, 'n/1001', 'x')
         assert(not ok and string.find(tostring(err), '1000'), tostring(err))
         ctx.provide('n/1000', 'y')
         ctx.log('limits')",
    );
    let (_host, rx) = s.start(&["a", "b"]);
    assert_eq!(next(&rx), "[a] limits");
    assert_eq!(next(&rx), "[b] over");
}

#[test]
fn start_removes_only_what_sea_named() {
    let s = Scripts::new();
    let name = "0123456789abcdef".repeat(4);
    let old = s.file(&format!("cache/a/{name}"), "x");
    let half = s.file(&format!("cache/a/{name}.tmp"), "x");
    let nested = s.file(&format!("cache/pack/b/{name}"), "x");
    let kept = [
        s.file("cache/a/notes.txt", "x"),
        s.file(&format!("cache/a/{}", &"ABCDEF".repeat(11)[..64]), "x"),
        s.file(&format!("cache/a/{name}.bak"), "x"),
        s.file(&format!("cache/a/sub/{name}"), "x"),
        s.file(&format!("cache/{name}"), "x"),
        s.file(&format!("cache/unlisted/{name}"), "x"),
        s.file(&format!("elsewhere/{name}"), "x"),
    ];
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(s.path("elsewhere"), s.path("cache/linked")).unwrap();
        symlink(&kept[6], s.path(&format!("cache/a/{}", "f".repeat(64)))).unwrap();
    }
    s.script("a", "");
    let (_host, _rx) = s.start(&["a", "pack/b", "linked"]);
    assert!(!old.exists() && !half.exists() && !nested.exists());
    for file in &kept {
        assert!(file.exists(), "{file:?}");
    }
    #[cfg(unix)]
    assert!(s.path(&format!("cache/a/{}", "f".repeat(64))).exists());
}

#[test]
fn served_is_what_the_others_serve() {
    let s = Scripts::new();
    s.file("root/asset/rooted", "\u{feff}root");
    s.file("b/content/file", "from b");
    s.file("b/content/big", vec![0; 16 * 1024 * 1024 + 1]);
    s.script(
        "a",
        "ctx.provide('asset/patched', 'mine')
         ctx.on('file_loaded', function()
             assert(ctx.served('asset/patched') == 'from b')
             assert(ctx.served('asset/rooted') == '\\239\\187\\191root')
             assert(ctx.served('asset/none') == nil)
             assert(ctx.served('x.cpk') == nil)
             local ok, err = pcall(ctx.served, 'asset/big')
             assert(not ok and string.find(tostring(err), '16 MiB'), tostring(err))
             ctx.provide('asset/patched', ctx.served('asset/patched') .. ', patched')
             ctx.log('served')
         end)",
    );
    s.script(
        "b",
        "ctx.rewrite('asset/patched', 'content/file') ctx.rewrite('asset/big', 'content/big')",
    );
    let (host, rx) = s.start(&["a", "b"]);
    host.set_roots(Arc::new(Vfs::new(vec![s.path("root")])));
    // Twice: its own file never counts.
    for _ in 0..2 {
        assert!(host.try_emit(event()));
        assert_eq!(next(&rx), "[a] served");
    }
    drop(rx);
}

#[test]
fn require_resolves_caches_and_stays_inside() {
    let s = Scripts::new();
    s.file("outside.luau", "return 'secret'");
    s.file("a/lib/one.luau", "\u{feff}ran = (ran or 0) + 1\nreturn {ran = ran, two = require('./two'), top = require('../top')}");
    s.file("a/lib/two.luau", "return 'two'");
    s.file("a/top.luau", "assert(one == nil) return 'top'");
    s.file("a/nothing.luau", "return");
    s.file(
        "a/later.luau",
        "return function() return require('./lib/two') end",
    );
    s.script(
        "a",
        "local one = require('./lib/one')
         assert(one.ran == 1 and one.two == 'two' and one.top == 'top' and ran == nil)
         assert(require('./lib/one') == one and require('./lib/../lib\\\\one') == one)
         assert(require('./nothing') == nil)
         for _, path in {'', 'top', 'lib/two', '/top', './', './lib/', './lib//two', './.',
             '../outside', './lib/../../outside', './../outside', './C:/x', './missing',
             './top.luau'} do
             local ok, err = pcall(require, path)
             assert(not ok and string.find(tostring(err), 'require'), path)
         end
         local later = require('./later')
         ctx.on('file_loaded', function() ctx.log(later() .. require('./top')) end)
         ctx.log('required')",
    );
    let (host, rx) = s.start(&["a"]);
    assert_eq!(next(&rx), "[a] required");
    assert!(host.try_emit(event()));
    assert_eq!(next(&rx), "[a] twotop");
}

#[test]
fn require_reports_cycles_and_depth() {
    let s = Scripts::new();
    s.file("a/one.luau", "return require('./two')");
    s.file("a/two.luau", "return require('./one')");
    for i in 0..40 {
        s.file(
            &format!("a/deep{i}.luau"),
            format!("return require('./deep{}')", i + 1),
        );
    }
    s.script(
        "a",
        "local function fails(path, expected)
             local ok, err = pcall(require, path)
             assert(not ok and string.find(tostring(err), expected, 1, true), tostring(err))
         end
         fails('./one', 'one.luau -> two.luau -> one.luau')
         fails('./one', 'one.luau -> two.luau -> one.luau') -- the stack was unwound
         fails('./deep0', 'more than 32')
         ctx.log('cycles')",
    );
    // At the top level, `main.luau` is being run too.
    s.file("b/main.luau", "return require('./back')");
    s.file("b/back.luau", "return require('./main')");
    let (_host, rx) = s.start(&["a", "b"]);
    assert_eq!(next(&rx), "[a] cycles");
    let error = next(&rx);
    assert!(
        error.starts_with("[b] script disabled: ")
            && error.contains("main.luau -> back.luau -> main.luau"),
        "{error}"
    );
}

#[test]
fn documentation_examples() {
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let section = doc.split("## Files made by the script").nth(1).unwrap();
    let section = section.split("## Timers").next().unwrap();
    let blocks: Vec<_> = section
        .split("```luau\n")
        .skip(1)
        .map(|block| block.split("```").next().unwrap())
        .collect();
    let [provide, served, module, main, editor] = blocks[..] else {
        panic!("{}", blocks.len());
    };
    let s = Scripts::new();
    s.file("provide/main.luau", provide);
    s.file("served/main.luau", served);
    s.file("modules/lib/names.luau", module);
    s.file("modules/main.luau", main);
    s.file("editor/main.luau", editor);
    let (host, rx) = s.start(&["provide", "served", "modules", "editor"]);
    assert_eq!(next(&rx), "[modules] Arsenal");
    assert_eq!(next(&rx), "[editor] ready");
    let list = top(&host, "common/example/list.txt").unwrap();
    assert!(list.starts_with(b"line 1\nline 2"));
}
