//! One menu per loose base or distinct archive entry.
use super::{
    candidates,
    merged::{Packs, folder, read},
};
use sea_script::Host;
use sea_ui::Edit;
use sea_vfs::Vfs;
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

pub const CACHE: &str = ".ui";

fn clean(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if let Some(id) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.strip_prefix("sea-"))
            .and_then(|s| s.strip_suffix(".bin"))
            && id.len() == 16
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && entry.file_type()?.is_file()
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

impl Packs {
    pub fn menus(&mut self, dir: &Path, host: &Host, roots: Option<&Vfs>, log: impl Write) {
        if !host.menus().is_empty() {
            self.build_menus(dir, dir.parent().unwrap_or(dir), host, roots, log);
        }
    }

    fn build_menus(
        &mut self,
        dir: &Path,
        game: &Path,
        host: &Host,
        roots: Option<&Vfs>,
        mut log: impl Write,
    ) {
        let mut files = BTreeMap::<&str, Vec<Edit>>::new();
        for (id, edit) in host.menus() {
            files.entry(&edit.file).or_default().push(Edit {
                label: id,
                target: &edit.target,
                action: edit.action,
            });
        }
        let cache = match folder(dir, CACHE).and_then(|path| {
            clean(&path)?;
            Ok(path)
        }) {
            Ok(path) => path,
            Err(e) => {
                for name in files.keys() {
                    let _ = writeln!(log, "ctx.ui {name}: cache: {e}");
                }
                return;
            }
        };
        let mut next = 0u64;
        // Several archive variants can report the same missing target or conflict.
        let mut reported = HashSet::new();
        let mut merge = |name: &str,
                         edits: &[Edit],
                         entry,
                         loose_base,
                         base: Result<Vec<u8>, String>,
                         log: &mut dyn Write| {
            let result = base.and_then(|base| {
                let (bytes, reasons) = sea_ui::edit(&base, edits)?;
                for reason in reasons {
                    let line = format!("ctx.ui {name}: {reason}");
                    if !reported.contains(&line) {
                        let _ = writeln!(log, "{line}");
                        reported.insert(line);
                    }
                }
                if bytes == base {
                    return Ok(());
                }
                let path = cache.join(format!("sea-{next:016x}.bin"));
                next += 1;
                File::create_new(&path)
                    .and_then(|mut f| f.write_all(&bytes))
                    .map_err(|e| format!("{path:?}: {e}"))?;
                self.add(name, entry, path, bytes.len() as u64).loose_base = loose_base;
                Ok(())
            });
            if let Err(e) = result {
                let _ = writeln!(log, "ctx.ui {name}: {e}");
            }
        };
        files.retain(|name, edits| {
            for file in candidates(name, Some(host), roots) {
                let base = match read(&file.path, sea_ui::LIMIT) {
                    Ok(bytes) if !bytes.is_empty() => Ok(bytes),
                    Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                        Err(format!("{:?}: {e}", file.path))
                    }
                    _ => continue,
                };
                merge(name, edits, None, Some(file.path), base, &mut log);
                return false;
            }
            true
        });
        let archives = sea_ui::entries(game, files.keys().copied());
        for (name, edits) in files {
            match archives.as_ref().map(|all| all.get(name)) {
                Ok(Some(entries)) => {
                    for (&entry, paths) in entries {
                        merge(
                            name,
                            &edits,
                            Some(entry),
                            None,
                            sea_ui::original(entry, paths),
                            &mut log,
                        );
                    }
                }
                other => {
                    let why = other
                        .err()
                        .map_or_else(|| "file not found".into(), ToString::to_string);
                    for edit in edits {
                        let _ =
                            writeln!(log, "ctx.ui {name}: {}: {}: {why}", edit.label, edit.target);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_shader::cpk::Entry;
    use std::path::PathBuf;

    fn start(dir: &Path, scripts: &[(&str, &str)]) -> Host {
        let mods = scripts
            .iter()
            .map(|(id, body)| {
                let folder = dir.join(id);
                fs::create_dir_all(&folder).unwrap();
                fs::write(
                    folder.join("main.luau"),
                    format!("return {{init=function(ctx) {body} end}}"),
                )
                .unwrap();
                (id.to_string(), folder)
            })
            .collect();
        Host::start(mods, &[], &dir.join("data"), |s| panic!("{s}"))
            .unwrap()
            .unwrap()
    }

    #[test]
    fn loose_base_and_reserved_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let config = crate::config::config("[sea]\nmods=['.UI/a','native:.ui','ok']", dir).unwrap();
        assert_eq!(config.mods, ["ok"]);
        let cache = dir.join("cache/.ui");
        let mut packs = Packs::default();
        packs.menus(dir, &start(dir, &[("empty", "")]), None, io::sink());
        assert!(!cache.exists());
        fs::create_dir_all(&cache).unwrap();
        let stale = cache.join("sea-0000000000000001.bin");
        let other = cache.join("sea-keep.bin");
        fs::write(&stale, "old").unwrap();
        fs::write(&other, "keep").unwrap();
        fs::create_dir_all(dir.join("common/menu")).unwrap();
        fs::write(dir.join("common/menu/a.bin"), "invalid").unwrap();
        let host = start(
            dir,
            &[("mod", "ctx.ui.move('common/menu/a.bin','root/@1',1,2)")],
        );
        let mut log = vec![];
        packs.menus(dir, &host, Some(&Vfs::new(vec![dir.to_owned()])), &mut log);
        assert!(!stale.exists() && other.exists());
        let log = String::from_utf8(log).unwrap();
        assert!(
            log.contains("common/menu/a.bin") && !log.contains("file not found"),
            "{log}"
        );
        assert!(packs.get("common/menu/a.bin").is_none());
    }

    #[test]
    fn mount_over_archive_menu() {
        mount_over_menu(false);
    }

    #[test]
    fn mount_over_loose_menu() {
        mount_over_menu(true);
    }

    fn mount_over_menu(loose: bool) {
        use std::time::{Duration, Instant};

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let name = "common/menu/a.bin";
        let mounted = dir.join("mod/content/league").join(name);
        fs::create_dir_all(mounted.parent().unwrap()).unwrap();
        fs::write(&mounted, "league").unwrap();
        let host = start(
            dir,
            &[(
                "mod",
                "
            local on = false
            ctx.on('file_loaded', function()
                on = not on
                ctx.mount('content/league', on)
            end)",
            )],
        );
        let roots = loose.then(|| {
            fs::create_dir_all(dir.join("common/menu")).unwrap();
            fs::write(dir.join(name), "base").unwrap();
            Vfs::new(vec![dir.to_owned()])
        });
        let files = || candidates(name, Some(&host), roots.as_ref());
        let merged = dir.join("merged");
        fs::write(&merged, "edited").unwrap();
        let mut packs = Packs::default();
        let entry = (!loose).then_some(Entry {
            offset: 1,
            stored: 2,
            extracted: 2,
        });
        let pack = packs.add(name, entry, merged.clone(), 6);
        pack.loose_base = files().next().map(|f| f.path);
        assert_eq!(pack.loose_base, loose.then(|| dir.join(name)));

        for (i, expected) in [&merged, &mounted, &merged].into_iter().enumerate() {
            if i != 0 {
                assert!(host.try_emit(sea_script::Event {
                    path: name.into(),
                    len: 1,
                    replaced: false
                }));
                let end = Instant::now() + Duration::from_secs(10);
                while host.overrides(name).is_empty() != (i == 2) {
                    assert!(Instant::now() < end);
                    std::thread::yield_now();
                }
            }
            let mut warned = false;
            let query = pack
                .select(
                    Some([0, 0, 1, 2, 2, 0]),
                    || files().find(|f| File::open(&f.path).is_ok()),
                    |f| &f.path,
                    Some,
                    |reason| {
                        assert!(reason.contains("ctx.ui"));
                        warned = true;
                    },
                )
                .unwrap();
            assert_eq!(&query.path, expected);
            assert_eq!(warned, i == 1);
            assert_eq!(pack.announced().is_none(), i == 1);
            let prepare = pack.announced().into_iter().chain(files()).next().unwrap();
            assert_eq!(prepare.path, query.path);
        }
    }

    #[test]
    fn archive_selection_and_collisions() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = ["a", "b"].map(|p| tmp.path().join(p));
        let mut packs = Packs::default();
        let name = "eng/menu/a.bin";
        for (i, path) in paths.iter().enumerate() {
            fs::write(path, b"abc").unwrap();
            packs.add(
                name,
                Some(Entry {
                    offset: i as u64,
                    stored: 2,
                    extracted: 2,
                }),
                path.clone(),
                3,
            );
        }
        let pack = packs.get("ENG\\Menu\\A.bin").unwrap();
        for i in [0, 1, 0] {
            let file = pack
                .query(Some([0, 0, i, 2, 2, 0]), Some, || panic!())
                .unwrap();
            assert_eq!(file.path, paths[i as usize]);
            assert_eq!(pack.announced().unwrap().path, file.path);
        }
        assert!(pack.query(Some([0, 0, 1, 2, 3, 0]), Some, || {}).is_none());
        assert!(pack.announced().is_none());
        let entry = Entry {
            offset: 1,
            stored: 2,
            extracted: 2,
        };
        assert_eq!(sea_ui::original(entry, &paths).unwrap(), b"bc");
        fs::write(&paths[1], "abd").unwrap();
        assert!(
            sea_ui::original(entry, &paths)
                .unwrap_err()
                .contains("different bytes")
        );
    }

    #[test]
    #[ignore = "needs SEA_GAME"]
    fn game_menu_start() {
        let game = PathBuf::from(std::env::var_os("SEA_GAME").unwrap());
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let host = start(
            dir,
            &[
                (
                    "first",
                    "ctx.ui.move('COMMON/menu/general/teamSelectMatch.bin','#3/teamSelect_home',-130,0)",
                ),
                (
                    "second",
                    "ctx.ui.move('common/menu/general/teamselectmatch.bin','#3/@1',1,2)
                       ctx.ui.scale('common/menu/general/teamselectmatch.bin','#3/@1',1.1,1.1)
                       ctx.ui.move('common/menu/general/staffReport.bin','root/main',1,2)
                       ctx.ui.move('common/menu/general/staffReport.bin','root/missing',1,2)",
                ),
            ],
        );
        let mut log = vec![];
        let mut packs = Packs::default();
        let now = std::time::Instant::now();
        packs.build_menus(dir, &game, &host, None, &mut log);
        eprintln!(
            "menu merge {:?}, {} archives",
            now.elapsed(),
            sea_ui::archives(&game).unwrap().len()
        );
        let log = String::from_utf8(log).unwrap();
        assert!(
            log.contains("teamselectmatch.bin: second: #3/@1: already supplied by first"),
            "{log}"
        );
        assert_eq!(
            log.matches("staffreport.bin: second: root/missing: object not found")
                .count(),
            1,
            "{log}"
        );
        for (name, target) in [
            (
                "teamselectmatch",
                "teamSelect_home  @1  position -913 -540.35  scale 7.72",
            ),
            ("staffreport", "root/main  @1  position 961 542"),
        ] {
            let pack = packs
                .get(&format!("common/menu/general/{name}.bin"))
                .unwrap();
            eprintln!("{name}: {} entries", pack.entries.len());
            assert!(!pack.entries.is_empty());
            for entry in pack.entries.keys() {
                let candidate = pack
                    .query(
                        Some([0, 0, entry.offset, entry.stored, entry.extracted, 0]),
                        Some,
                        || panic!(),
                    )
                    .unwrap();
                let bytes = fs::read(candidate.path).unwrap();
                let mut found = false;
                sea_ui::list(&bytes, |line| found |= line.contains(target)).unwrap();
                assert!(found, "{target}");
            }
        }
    }
}
