//! Serves loose files in place of the ones in the game's archives. The rules that need
//! no Windows are here; [`prepare`] hooks the game and [`live`] swaps the files.

// Used by `live` only, tested everywhere.
#[cfg(windows)]
mod disk_path;
#[cfg(any(windows, test))]
mod kept;
#[cfg(windows)]
pub mod live;
pub mod loader;
pub mod menu;
pub mod merged;
#[cfg(windows)]
pub mod prepare;
pub mod shader;

use loader::Fields;
use sea_script::Host;
use sea_vfs::Vfs;
use std::path::{Path, PathBuf};

/// Where a replacement comes from, for the log.
#[derive(Clone, Copy)]
enum Source {
    /// The `ctx` call that chose it.
    Script(&'static str),
    /// A `replace_cpk` root.
    Root,
}

#[derive(Clone)]
struct Candidate {
    expected: Option<u64>,
    path: PathBuf,
    source: Source,
}

/// What may replace `name`, best first: the scripts' choices, then the `replace_cpk` roots.
fn candidates<'a>(
    name: &'a str,
    host: Option<&Host>,
    roots: Option<&'a Vfs>,
) -> impl Iterator<Item = Candidate> + 'a {
    let scripts = host.map(|host| host.overrides(name)).unwrap_or_default();
    let scripts = scripts.into_iter().map(|(call, path)| Candidate {
        path,
        source: Source::Script(call),
        expected: None,
    });
    // Looked up only if no script's file opens.
    let rooted = std::iter::once_with(move || {
        Some(Candidate {
            path: roots?.resolve(name)?,
            source: Source::Root,
            expected: None,
        })
    });
    scripts.chain(rooted.flatten())
}

/// The tables of the game's disk and memory backends, from the image base.
pub const DISK_BACKEND: usize = 0x350d180;
pub const MEMORY_BACKEND: usize = 0x350d220;

/// Whether Sea can take over a load that the backend with table `table` serves. A file in an archive
/// has a borrowed object, from disk, or from memory for a CPK inside a CPK. A new file is disk only.
pub fn servable(new: bool, borrowed: u8, table: usize) -> bool {
    if new {
        table == DISK_BACKEND
    } else {
        borrowed == 1 && matches!(table, DISK_BACKEND | MEMORY_BACKEND)
    }
}

/// Whether `name` is a file inside the game's archives, not an archive itself.
pub fn logical(name: &str) -> bool {
    !name.is_empty()
        && name.len() < crate::patch::MAX_PATH
        && !name
            .as_bytes()
            .last_chunk::<4>()
            .is_some_and(|s| s.eq_ignore_ascii_case(b".cpk"))
}

/// Whether the loader found `name` in an archive.
pub fn entry(name: &str, fields: Fields) -> bool {
    logical(name) && fields.extracted != u64::MAX && fields.stored != u64::MAX && fields.object != 0
}

/// Whether the loader is still as reset: the file is in no archive.
pub fn loose(fields: Fields, borrowed: u8) -> bool {
    borrowed == 0
        && fields.extracted == u64::MAX
        && fields.position == 0
        && fields.stored == u64::MAX
        && fields.object == 0
}

/// What `cpk_query` returns for a file that Sea replaces: the archive's entry with the new sizes, because
/// 014a9280 allocates what it hears here before it loads. Without an entry the last word is the binding
/// id: 015a2fd0 requires a nonzero one, and 015a4f70 safely rejects unknown ids.
pub fn query_info(entry: Option<[u64; 6]>, len: u64) -> [u64; 6] {
    let mut info = entry.unwrap_or([0, 0, 0, 0, 0, u32::MAX as u64]);
    info[3..5].fill(len);
    info
}

/// The root folder that `path` came from. VFS keeps the relative components, one for
/// each of the name's.
pub fn root<'a>(path: &'a Path, name: &str) -> &'a Path {
    let depth = name
        .split(['/', '\\'])
        .filter(|s| !matches!(*s, "" | "."))
        .count();
    path.ancestors().nth(depth).unwrap_or(path)
}

/// Sizes the game can hold in the signed int it reads with.
pub fn valid_len(len: u64) -> bool {
    (1..=i32::MAX as u64).contains(&len)
}

/// Which calls to log: the first 200, then every hundredth.
pub fn sample(n: u64) -> bool {
    n <= 200 || n.is_multiple_of(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields([extracted, position, stored, object]: [u64; 4]) -> Fields {
        Fields {
            extracted,
            position,
            stored,
            object,
        }
    }

    #[test]
    fn loose_lookup() {
        let reset = fields([u64::MAX, 0, u64::MAX, 0]);
        assert!(loose(reset, 0));
        assert!(!loose(reset, 1));
        assert!(!loose(fields([20, 0, 20, 1]), 0));
        assert!(!loose(fields([u64::MAX, 0, u64::MAX, 1]), 0));
        assert_eq!(query_info(None, 123), [0, 0, 0, 123, 123, 0xffff_ffff]);
        assert_eq!(
            query_info(Some([7, 8, 9, 1, 2, 5]), 123),
            [7, 8, 9, 123, 123, 5]
        );
    }

    #[test]
    fn backends() {
        for table in [DISK_BACKEND, MEMORY_BACKEND] {
            assert!(servable(false, 1, table));
            assert!(!servable(false, 0, table));
        }
        assert!(servable(true, 0, DISK_BACKEND));
        assert!(!servable(true, 0, MEMORY_BACKEND));
        assert!(!servable(false, 1, 0) && !servable(true, 0, 0));
    }

    #[test]
    fn filters() {
        assert_eq!(
            root(Path::new("game/root/A/B"), "/a//./b"),
            Path::new("game/root")
        );
        let found = fields([42, 1, 30, 2]);
        assert!(entry("/foo", found));
        assert!(!entry("a.CpK", found));
        assert!(!entry(&"a".repeat(512), found));
        assert!(!entry("a", fields([42, 0, u64::MAX, 2])));
        assert!(!entry("a", fields([u64::MAX, 0, 30, 2])));
        assert!(!entry("a", fields([42, 0, 30, 0])));
        assert!(valid_len(1) && valid_len(i32::MAX as u64));
        assert!(!valid_len(0) && !valid_len(1 << 31));
    }

    #[test]
    fn cadence() {
        assert_eq!((1..=301).filter(|&n| sample(n)).count(), 201);
        assert!(sample(200) && !sample(201) && sample(300));
    }
}
