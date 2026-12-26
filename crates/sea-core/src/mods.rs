//! Turns the mod list of `sea.toml` into what is on disk under `sea/mods`, and logs every mod that
//! is not as the user meant it.

use crate::config::{self, Config};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Mods {
    /// LiveCPK roots in priority order: listed mods, then `[sea.livecpk] roots`.
    pub roots: Vec<PathBuf>,
    /// Id and folder of each active mod, for scripts.
    pub active: Vec<(String, PathBuf)>,
    /// Ids of the active mods whose plugin loads.
    pub native: Vec<String>,
}

/// `dir` is the `sea` folder, `game` the game's.
pub fn find(src: &str, dir: &Path, game: &Path, log: &mut impl Write) -> io::Result<Mods> {
    let config = match config::config(src, game) {
        Ok(config) => config,
        Err(e) => {
            writeln!(log, "livecpk disabled: sea.toml: {e}")?;
            Default::default()
        }
    };
    for line in &config.skipped {
        writeln!(log, "{line}")?;
    }
    let mut mods = Mods::default();
    for id in &config.mods {
        add(&mut mods, &config, id, dir, log)?;
    }
    log_unlisted(&config, dir, log)?;
    for root in config.roots {
        if root.is_dir() {
            mods.roots.push(root);
        } else {
            writeln!(log, "livecpk missing root {root:?}")?;
        }
    }
    Ok(mods)
}

fn add(
    mods: &mut Mods,
    config: &Config,
    id: &String,
    dir: &Path,
    log: &mut impl Write,
) -> io::Result<()> {
    let folder = dir.join("mods").join(id);
    if !folder.is_dir() {
        return writeln!(log, "mod {id:?} skipped: missing folder {folder:?}");
    }
    let off = if config.enabled {
        ""
    } else {
        " (livecpk disabled)"
    };
    writeln!(log, "mod {id:?} active{off}")?;
    let listed = config.native.contains(id);
    match (folder.join("plugin.dll").is_file(), listed) {
        (true, true) => mods.native.push(id.clone()),
        (true, false) => {
            let entry = format!("native:{id}");
            writeln!(
                log,
                "mod {id:?}: plugin.dll not enabled: write {entry:?} in mods in sea.toml"
            )?
        }
        (false, true) => writeln!(log, "mod {id:?}: marked native:, but no plugin.dll")?,
        (false, false) => {}
    }
    let root = folder.join("livecpk");
    mods.active.push((id.clone(), folder));
    if config.enabled && root.is_dir() {
        mods.roots.push(root);
    }
    Ok(())
}

/// Folders under `sea/mods` that `sea.toml` does not name.
fn log_unlisted(config: &Config, dir: &Path, log: &mut impl Write) -> io::Result<()> {
    // A missing or unreadable sea/mods just means there is nothing to report.
    let mut unlisted: Vec<_> = fs::read_dir(dir.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| config::inactive(name, &config.mods))
        .collect();
    unlisted.sort();
    for name in unlisted {
        writeln!(log, "mod {name:?} inactive: not listed in sea.toml")?;
    }
    Ok(())
}
