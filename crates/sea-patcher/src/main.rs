#![forbid(unsafe_code)]

//! Installs, removes or reports the Sea patch in the game's exe. Only the seven exact exes it
//! knows by hash are accepted, and the file is replaced only by a verified temporary copy.

mod patch;

use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};
use tempfile::NamedTempFile;

const ORIGINAL: &str = "original";
const SEA: &str = "sea-installed";
const LEGACY: &str = "sea-legacy";
const SIDER: &str = "sider-installed";
/// The size of all known exes.
const SIZE: u64 = 461_007_872;

fn main() -> ExitCode {
    match command_line() {
        Ok(state) => {
            println!("{state}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn command_line() -> io::Result<&'static str> {
    let mut args = env::args_os().skip(1);
    let command = args.next().unwrap_or_else(|| "status".into());
    let path = args.next().unwrap_or_else(|| "FL_2027.exe".into());
    let Some(command @ ("install" | "uninstall" | "status")) = command.to_str() else {
        return Err(io::Error::other(
            "usage: sea-patcher [install|uninstall|status] [path-to-exe]",
        ));
    };
    if args.next().is_some() {
        return Err(io::Error::other("too many arguments"));
    }
    let path = Path::new(&path);
    run(command, path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

/// Carries out `command` and returns the state the exe is in afterwards.
fn run(command: &str, path: &Path) -> io::Result<&'static str> {
    let path = path.canonicalize()?;
    let mut bytes = read(&path)?;
    let before = state(&bytes);

    let after = match (command, before) {
        ("status", _) | ("install", SEA) | ("uninstall", ORIGINAL) => return Ok(before),
        ("install", ORIGINAL | LEGACY) => SEA,
        ("uninstall", SEA | LEGACY) => ORIGINAL,
        (_, SIDER) => {
            return Err(io::Error::other(
                "sider is installed in it: restore the original first (e.g. FL_2027.exe.pre-sider)",
            ));
        }
        _ => {
            return Err(io::Error::other(
                "not the build Sea knows, or another tool changed it: nothing was done",
            ));
        }
    };
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("missing parent"))?;
    let mut temp = NamedTempFile::new_in(dir)?;
    if before == LEGACY {
        patch::legacy(&mut bytes, false);
        if state(&bytes) != ORIGINAL {
            return Err(io::Error::other("legacy restoration failed"));
        }
    }
    if after == SEA {
        keep_backup(&path, dir, &bytes, before == ORIGINAL)?;
    }
    patch::apply(&mut bytes, after == SEA);
    temp.write_all(&bytes)?;
    drop(bytes);
    if state(&read(temp.path())?) != after {
        return Err(io::Error::other("temporary file verification failed"));
    }
    temp.as_file()
        .set_permissions(fs::metadata(&path)?.permissions())?;
    temp.as_file().sync_all()?;

    if state(&read(&path)?) != before {
        return Err(io::Error::other("exe changed during patching"));
    }
    temp.persist(path)?;
    Ok(after)
}

/// Keeps the original exe as `<exe>.pre-sea`. An existing backup is never replaced, only checked:
/// it must be the very exe being patched, before any patch.
fn keep_backup(exe: &Path, dir: &Path, original: &[u8], can_link: bool) -> io::Result<()> {
    let mut name = exe.as_os_str().to_owned();
    name.push(".pre-sea");
    let backup = Path::new(&name);
    // A hard link is instant; copy where the filesystem has none.
    if !backup.try_exists()? && (!can_link || fs::hard_link(exe, backup).is_err()) {
        let mut copy = NamedTempFile::new_in(dir)?;
        copy.write_all(original)?;
        copy.as_file()
            .set_permissions(fs::metadata(exe)?.permissions())?;
        copy.as_file().sync_all()?;
        copy.persist_noclobber(backup)?;
    }
    if fs::symlink_metadata(backup)?.is_symlink() || read(backup)? != original {
        return Err(io::Error::other(
            "the .pre-sea backup is not this exe; refusing to overwrite it: move or rename it, then install again",
        ));
    }
    Ok(())
}

// Pin every byte including both patch regions. Mixed and partial installs are unknown.
fn state(bytes: &[u8]) -> &'static str {
    match format!("{:x}", Sha256::digest(bytes)).as_str() {
        // The game's own exe, and the same build as SkillMod leaves it (imports SkillMod.dll).
        "ef263e8533d7bf1470c7e67b33a3ccdb5b31114bdf57ea47c3cb75b6a09642d1"
        | "8d4c47cdba44723b286a9297911e2583ac0b6d0e18d1701fc6085e03428de3b9" => ORIGINAL,
        "8abc9d36aa5c7da4c4ebc1f0cdf5b7585a3f4e88382a2c0df1879b10408c30f6"
        | "63861d19af6088a5ce1627186d4178b68dd14faefb7e1c925637b3a560b435ff" => LEGACY,
        "6b2976c4cfd4454b9ed3aef5aaadc360cc2780a3944e35591c39d89de4caca09"
        | "d6c24c913567bbee7f7fa20320883be0faf132a00e27e987afc175e7bd4ee9f3" => SEA,
        "053a55a75ea917109e427ae2a47c704874f92bce39b34600ad743f62f086c525" => SIDER,
        _ => "unknown",
    }
}

/// The whole file, or nothing if its size already shows it is none of the known exes.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    if fs::metadata(path)?.len() != SIZE {
        return Ok(Vec::new());
    }
    fs::read(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuse_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("game.exe");
        fs::write(&path, b"other").unwrap();
        for action in ["install", "uninstall"] {
            assert!(run(action, &path).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"other");
        }
    }

    #[test]
    #[ignore = "set SEA_ORIGINAL to a clean FL_2027.exe"]
    fn round_trip() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("FL_2027.exe");
        fs::copy(env::var_os("SEA_ORIGINAL").unwrap(), &path)?;
        let start = fs::read(&path)?;
        assert_eq!(run("status", &path)?, ORIGINAL);
        assert_eq!(run("install", &path)?, SEA);
        assert_eq!(run("status", &path)?, SEA);
        assert_eq!(
            run("status", &dir.path().join("FL_2027.exe.pre-sea"))?,
            ORIGINAL
        );
        assert_eq!(run("uninstall", &path)?, ORIGINAL);
        assert_eq!(run("status", &path)?, ORIGINAL);
        assert!(fs::read(&path)? == start);
        fs::remove_file(dir.path().join("FL_2027.exe.pre-sea"))?;
        let mut old = start.clone();
        patch::legacy(&mut old, true);
        fs::write(&path, old)?;
        assert_eq!(run("status", &path)?, LEGACY);
        assert_eq!(run("install", &path)?, SEA);
        assert_eq!(run("uninstall", &path)?, ORIGINAL);
        assert!(fs::read(&path)? == start);
        Ok(())
    }

    #[test]
    #[ignore = "set SEA_ORIGINAL to a clean FL_2027.exe"]
    fn refuse_other_backup() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("FL_2027.exe");
        let backup = dir.path().join("FL_2027.exe.pre-sea");
        fs::copy(env::var_os("SEA_ORIGINAL").unwrap(), &path)?;
        let start = fs::read(&path)?;
        // The other original: the two import names swapped between the game's and SkillMod's.
        let mut other = start.clone();
        for (at, own) in [
            (0x339779c, b"XINPUT1_3.dll"),
            (0x1b569d92, b"xinput1_3.dll"),
        ] {
            let name = &mut other[at..at + own.len()];
            let new = if name == own { b"SkillMod.dll\0" } else { own };
            name.copy_from_slice(new);
        }
        assert_eq!(state(&other), ORIGINAL);
        fs::write(&backup, &other)?;
        assert!(run("install", &path).is_err());
        assert!(fs::read(&path)? == start);
        assert!(fs::read(&backup)? == other);
        Ok(())
    }
}
