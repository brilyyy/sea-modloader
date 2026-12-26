#![forbid(unsafe_code)]

//! The file lookup of `replace_cpk`: the loose files under the mod roots. Nothing is scanned at start: a
//! folder is looked at when the game first asks for a file in it, and remembered.
//! [`Vfs::refresh`] notices changes in the folders already known.

mod path;

pub use path::normalize;

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Arc, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard},
    time::{Duration, SystemTime},
};

/// A folder changed less than this long ago is checked again: a disk clock is coarse, so a change
/// just after could leave the same time.
const SETTLE: Duration = Duration::from_secs(2);

/// The roots that hold a folder, by number, each with the folder's modified time there.
type Held = Vec<(usize, Option<SystemTime>)>;

/// One folder of the game's paths, as found under the roots. Replaced, never changed.
struct Dir {
    /// As the game first spelled it: under Wine a wrong case makes every open slow.
    path: Box<str>,
    roots: Held,
    /// The parent this was looked up with: once it is replaced, this folder is looked up again.
    parent: Option<Arc<Dir>>,
    /// Lowercased file name to the file, listed when first asked for. Never for a mere ancestor:
    /// some hold tens of thousands of entries.
    files: OnceLock<HashMap<Box<str>, PathBuf>>,
}

/// The roots and the folders looked up in them so far.
pub struct Vfs {
    roots: Vec<PathBuf>,
    /// Keyed by the [`normalize`]d folder path, "" for the top. Never locked during disk access.
    dirs: RwLock<HashMap<Box<str>, Arc<Dir>>>,
}

impl Vfs {
    /// Serve the files under `roots`, in priority order. Does not touch the disk.
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            // Fails only for an empty path or without a current directory.
            roots: roots
                .into_iter()
                .filter_map(|root| std::path::absolute(root).ok())
                .collect(),
            dirs: RwLock::default(),
        }
    }

    /// The loose file for a game path, from the first root that has it. Reads the disk only for
    /// folders not asked about before.
    pub fn resolve(&self, game_path: &str) -> Option<PathBuf> {
        let (dir, name) = self.locate(game_path)?;
        let files = dir.files.get_or_init(|| self.list(&dir, &[]));
        files.get(name.as_str()).cloned()
    }

    /// [`Vfs::resolve`] as if the folders in `without` were not among the roots.
    pub fn resolve_without(&self, game_path: &str, without: &[PathBuf]) -> Option<PathBuf> {
        let found = self.resolve(game_path)?;
        let without: Vec<_> = without
            .iter()
            .filter_map(|root| std::path::absolute(root).ok())
            .collect();
        if !without.iter().any(|root| found.starts_with(root)) {
            return Some(found);
        }
        // Not remembered: asked rarely, and never by a game thread.
        let (dir, name) = self.locate(game_path)?;
        self.list(&dir, &without).remove(name.as_str())
    }

    /// The folder of a game path, and the lowercased file name in it.
    fn locate(&self, game_path: &str) -> Option<(Arc<Dir>, String)> {
        let key = normalize(game_path)?;
        let spelled = game_path
            .split(['/', '\\'])
            .filter(|part| !matches!(*part, "" | "."))
            .collect::<Vec<_>>()
            .join("/");
        let (folder, name) = key.rsplit_once('/').unwrap_or(("", &key));
        Some((self.dir(folder, parent(&spelled)), name.to_string()))
    }

    /// Notice files and folders added, removed or renamed in the folders known so far. Edits
    /// inside a file change nothing here.
    pub fn refresh(&self) {
        let mut known: Vec<_> = self
            .read()
            .iter()
            .map(|(key, dir)| (key.clone(), Arc::clone(dir)))
            .collect();
        // A parent's key is a prefix of its child's, so it is checked first.
        known.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        for (key, old) in known {
            let above = (!key.is_empty()).then(|| Arc::clone(&self.read()[parent(&key)]));
            let moved = matches!((&old.parent, &above), (Some(a), Some(b)) if !Arc::ptr_eq(a, b));
            // The top has no parent to tell that a missing root appeared.
            let roots = if moved || key.is_empty() {
                self.probe(&old.path, above.as_deref())
            } else {
                self.stat(&old.path, old.roots.iter().map(|held| held.0))
            };
            let same = roots == old.roots && roots.iter().all(|held| held.1.is_some());
            if same && !moved {
                continue;
            }
            let new = Arc::new(Dir {
                path: old.path.clone(),
                roots,
                parent: above,
                files: if same {
                    old.files.clone()
                } else {
                    OnceLock::new()
                },
            });
            if let Some(slot) = self.write().get_mut(&key)
                && Arc::ptr_eq(slot, &old)
            {
                *slot = new;
            }
        }
    }

    /// The folder `key`, looked up after its parents if it is not known.
    fn dir(&self, key: &str, path: &str) -> Arc<Dir> {
        if let Some(dir) = self.read().get(key) {
            return Arc::clone(dir);
        }
        let above = (!key.is_empty()).then(|| self.dir(parent(key), parent(path)));
        let dir = Arc::new(Dir {
            path: path.into(),
            roots: self.probe(path, above.as_deref()),
            parent: above,
            files: OnceLock::new(),
        });
        // Another thread may have been first: keep its answer.
        Arc::clone(self.write().entry(key.into()).or_insert(dir))
    }

    /// Looks for a folder in the roots that hold its parent; for the top, in all.
    fn probe(&self, path: &str, above: Option<&Dir>) -> Held {
        match above {
            Some(above) => self.stat(path, above.roots.iter().map(|held| held.0)),
            None => self.stat(path, 0..self.roots.len()),
        }
    }

    fn stat(&self, path: &str, among: impl Iterator<Item = usize>) -> Held {
        among
            .filter_map(|root| {
                let found = fs::metadata(self.roots[root].join(path)).ok()?;
                let modified = found.modified().ok().filter(|time| {
                    // A time in the future is not settled either.
                    time.elapsed().is_ok_and(|age| age >= SETTLE)
                });
                found.is_dir().then_some((root, modified))
            })
            .collect()
    }

    fn list(&self, dir: &Dir, without: &[PathBuf]) -> HashMap<Box<str>, PathBuf> {
        let mut files = HashMap::new();
        for &(root, _) in &dir.roots {
            if without.contains(&self.roots[root]) {
                continue;
            }
            let entries = fs::read_dir(self.roots[root].join(&*dir.path));
            for entry in entries.into_iter().flatten().flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let path = entry.path();
                // Only a link needs a look at its target.
                if (kind.is_file() || kind.is_symlink() && path.is_file())
                    && let Some(name) = entry.file_name().to_str()
                {
                    files.entry(name.to_lowercase().into()).or_insert(path);
                }
            }
        }
        files
    }

    // The map is whole after every single operation, so a poisoned lock is still good.
    fn read(&self) -> RwLockReadGuard<'_, HashMap<Box<str>, Arc<Dir>>> {
        self.dirs.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, HashMap<Box<str>, Arc<Dir>>> {
        self.dirs.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The folder part of a path with `/` separators.
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::thread;
    use tempfile::tempdir;

    fn put(root: &Path, file: &str) -> PathBuf {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"x").unwrap();
        path
    }

    #[test]
    fn a_root_can_be_left_out() {
        let dir = tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        let first = put(&a, "x/both");
        let second = put(&b, "x/both");
        put(&a, "x/only");
        let vfs = Vfs::new(vec![a.clone(), b.clone()]);
        let without = |path, roots: &[&PathBuf]| {
            let roots: Vec<_> = roots.iter().map(|root| root.to_path_buf()).collect();
            vfs.resolve_without(path, &roots)
        };
        assert_eq!(without("x/both", &[&b]), Some(first));
        assert_eq!(without("x/both", &[&a]), Some(second));
        assert_eq!(without("x/both", &[&a, &b]), None);
        assert_eq!(without("x/only", &[&a]), None);
    }

    /// Makes every folder look long unchanged, so that `refresh` has to compare times.
    /// Elsewhere than unix they stay fresh and are simply checked again.
    fn settle(folder: &Path) {
        #[cfg(unix)]
        {
            let past = SystemTime::now() - Duration::from_secs(60);
            fs::File::open(folder).unwrap().set_modified(past).unwrap();
            for entry in fs::read_dir(folder).unwrap().flatten() {
                if entry.file_type().unwrap().is_dir() {
                    settle(&entry.path());
                }
            }
        }
        #[cfg(not(unix))]
        let _ = folder;
    }

    #[test]
    fn thread_safe() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Vfs>();
    }

    #[test]
    fn root_priority_and_refusals() {
        let (first, second) = (tempdir().unwrap(), tempdir().unwrap());
        let preferred = put(first.path(), "common/Foo.bin");
        put(second.path(), "common/foo.bin");
        let fallback = put(second.path(), "common/only.bin");
        let later = put(second.path(), "later/deep/file.bin");
        let top = put(second.path(), "top.bin");
        let vfs = Vfs::new(vec![first.path().into(), second.path().into()]);

        assert_eq!(vfs.resolve("\\common\\.//FOO.bin"), Some(preferred));
        assert_eq!(vfs.resolve("/common/only.bin"), Some(fallback));
        assert_eq!(vfs.resolve("later/deep/file.bin"), Some(later));
        assert_eq!(vfs.resolve("TOP.bin"), Some(top));
        for missing in [
            "common",
            "common/none.bin",
            "none/none.bin",
            "top.bin/none",
            "common/../top.bin",
            "../top.bin",
            "",
        ] {
            assert_eq!(vfs.resolve(missing), None, "{missing}");
        }
        let absolute = second.path().join("top.bin");
        assert_eq!(vfs.resolve(&format!("/{}", absolute.display())), None);
    }

    /// Folder case is left to the disk: these systems ignore it.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn folder_case() {
        let (first, second) = (tempdir().unwrap(), tempdir().unwrap());
        put(first.path(), "Common/Etc/foo.bin");
        put(second.path(), "common/etc/foo.bin");
        put(second.path(), "common/etc/only.bin");
        let vfs = Vfs::new(vec![first.path().into(), second.path().into()]);
        let found = vfs.resolve("\\COMMON\\etc\\foo.BIN").unwrap();
        assert!(found.starts_with(first.path()));
        assert!(vfs.resolve("common/ETC/only.bin").is_some());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_served() {
        let (root, elsewhere) = (tempdir().unwrap(), tempdir().unwrap());
        let target = put(elsewhere.path(), "sub/a.bin");
        std::os::unix::fs::symlink(elsewhere.path().join("sub"), root.path().join("dir")).unwrap();
        std::os::unix::fs::symlink(&target, root.path().join("file.bin")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), root.path().join("folder.bin")).unwrap();
        let vfs = Vfs::new(vec![root.path().into()]);
        assert!(vfs.resolve("dir/a.bin").is_some());
        assert!(vfs.resolve("file.bin").is_some());
        assert!(vfs.resolve("folder.bin").is_none());
    }

    #[test]
    fn refresh_sees_added_removed_and_renamed() {
        let root = tempdir().unwrap();
        put(root.path(), "a/old.bin");
        put(root.path(), "a/gone.bin");
        put(root.path(), "b/c/kept.bin");
        settle(root.path());
        let vfs = Vfs::new(vec![root.path().into()]);
        assert!(vfs.resolve("a/old.bin").is_some());
        assert!(vfs.resolve("b/c/kept.bin").is_some());
        assert!(vfs.resolve("a/new.bin").is_none());

        put(root.path(), "a/new.bin");
        fs::remove_file(root.path().join("a/gone.bin")).unwrap();
        fs::rename(
            root.path().join("a/old.bin"),
            root.path().join("a/renamed.bin"),
        )
        .unwrap();
        vfs.refresh();
        assert!(vfs.resolve("a/new.bin").is_some());
        assert!(vfs.resolve("a/renamed.bin").is_some());
        assert!(vfs.resolve("a/gone.bin").is_none());
        assert!(vfs.resolve("a/old.bin").is_none());

        fs::rename(root.path().join("b"), root.path().join("d")).unwrap();
        vfs.refresh();
        assert!(vfs.resolve("b/c/kept.bin").is_none());
        assert!(vfs.resolve("d/c/kept.bin").is_some());
    }

    #[test]
    fn refresh_finds_new_folders_and_roots() {
        let dir = tempdir().unwrap();
        let (first, second) = (dir.path().join("first"), dir.path().join("second"));
        put(&second, "a/b/file.bin");
        fs::create_dir(second.join("a/other")).unwrap();
        settle(dir.path());
        let vfs = Vfs::new(vec![first.clone(), second.clone()]);
        let from = |root: &Path| vfs.resolve("a/b/file.bin").unwrap().starts_with(root);
        assert!(from(&second));
        assert!(vfs.resolve("x/y/file.bin").is_none());

        // The first root did not exist at the start.
        put(&first, "a/b/file.bin");
        vfs.refresh();
        assert!(from(&first));

        // Two levels, new in a root that had neither.
        fs::remove_dir_all(first.join("a")).unwrap();
        settle(dir.path());
        vfs.refresh();
        assert!(from(&second));
        put(&first, "a/b/file.bin");
        put(&second, "x/y/file.bin");
        vfs.refresh();
        assert!(from(&first));
        assert!(vfs.resolve("x/y/file.bin").is_some());
    }

    #[test]
    fn ancestors_are_not_listed() {
        let root = tempdir().unwrap();
        put(root.path(), "a/b/c.bin");
        settle(root.path());
        let vfs = Vfs::new(vec![root.path().into()]);
        assert!(vfs.resolve("a/b/c.bin").is_some());
        let listed = |key: &str| vfs.read()[key].files.get().is_some();
        assert!(!listed("") && !listed("a") && listed("a/b"));
        // A refresh without changes keeps the listing, one with changes drops it.
        vfs.refresh();
        #[cfg(unix)]
        assert!(listed("a/b"));
        put(root.path(), "a/b/d.bin");
        vfs.refresh();
        assert!(!listed("a/b"));
    }

    #[test]
    fn resolve_while_refreshing() {
        let root = tempdir().unwrap();
        for folder in 0..8 {
            put(root.path(), &format!("a/{folder}/file.bin"));
        }
        let vfs = Vfs::new(vec![root.path().into()]);
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for n in 0..400 {
                        let path = format!("a/{}/file.bin", n % 8);
                        assert!(vfs.resolve(&path).is_some(), "{path}");
                    }
                });
            }
            for _ in 0..50 {
                vfs.refresh();
            }
        });
    }
}
