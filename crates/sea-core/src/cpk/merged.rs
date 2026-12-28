//! Files merged once at start. Only query knows which archive entry the game found.
use super::{Candidate, Source};
use sea_shader::cpk::Entry;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
pub struct Packs {
    shaders: HashMap<String, Pack>,
    menus: HashMap<String, Pack>,
}

pub struct Pack {
    pub(super) files: Vec<Candidate>,
    pub(super) entries: HashMap<Entry, usize>,
    pub(super) loose_base: Option<PathBuf>,
    announced: AtomicUsize,
}

impl Packs {
    pub fn get(&self, name: &str) -> Option<&Pack> {
        let bytes = name.as_bytes();
        let packs = if !self.shaders.is_empty()
            && bytes
                .last_chunk::<5>()
                .is_some_and(|s| s.eq_ignore_ascii_case(b".fsop"))
        {
            &self.shaders
        } else if !self.menus.is_empty()
            && bytes
                .last_chunk::<4>()
                .is_some_and(|s| s.eq_ignore_ascii_case(b".bin"))
        {
            &self.menus
        } else {
            return None;
        };
        packs.get(&sea_vfs::normalize(name)?)
    }

    pub(super) fn add(
        &mut self,
        name: &str,
        archive: Option<Entry>,
        path: PathBuf,
        len: u64,
    ) -> &mut Pack {
        let (packs, call) = if name.ends_with(".bin") {
            (&mut self.menus, "ctx.ui")
        } else {
            (&mut self.shaders, "ctx.shader")
        };
        let pack = packs.entry(name.to_owned()).or_insert_with(|| Pack {
            files: vec![],
            entries: HashMap::new(),
            loose_base: None,
            announced: AtomicUsize::new(usize::MAX),
        });
        if let Some(entry) = archive {
            pack.entries.insert(entry, pack.files.len());
        }
        pack.files.push(Candidate {
            path,
            source: Source::Script(call),
            expected: Some(len),
        });
        pack
    }
}

impl Pack {
    pub(super) fn select<T>(
        &self,
        info: Option<[u64; 6]>,
        loose: impl FnOnce() -> Option<T>,
        path: impl FnOnce(&T) -> &Path,
        open: impl FnOnce(Candidate) -> Option<T>,
        warn: impl FnOnce(&'static str),
    ) -> Option<T> {
        if matches!(self.files[0].source, Source::Script("ctx.shader")) {
            return self
                .query(info, open, || {
                    warn("shader archive entry differs from the merged base")
                })
                .or_else(loose);
        }
        // Keep the first successful open for either an override or a cache failure.
        let current = loose();
        if current.as_ref().map(path) != self.loose_base.as_deref() {
            self.announced.store(usize::MAX, Ordering::Relaxed);
            warn("ctx.ui edits are skipped while another file replaces the startup menu");
            return current;
        }
        self.query(info, open, || {
            warn("menu archive entry differs from the merged base")
        })
        .or(current)
    }

    pub(super) fn query<T>(
        &self,
        info: Option<[u64; 6]>,
        open: impl FnOnce(Candidate) -> Option<T>,
        warn: impl FnOnce(),
    ) -> Option<T> {
        let index = if self.entries.is_empty() {
            Some(0)
        } else {
            info.and_then(|i| {
                self.entries
                    .get(&Entry {
                        offset: i[2],
                        stored: i[3],
                        extracted: i[4],
                    })
                    .copied()
            })
        };
        let result = index.and_then(|i| open(self.files[i].clone()).map(|value| (i, value)));
        if index.is_none() {
            warn();
        }
        self.announced.store(
            result.as_ref().map_or(usize::MAX, |(i, _)| *i),
            Ordering::Relaxed,
        );
        result.map(|(_, value)| value)
    }

    pub(super) fn announced(&self) -> Option<Candidate> {
        self.files
            .get(self.announced.load(Ordering::Relaxed))
            .cloned()
    }
}

impl Candidate {
    pub(super) fn check_len(&self, len: u64) -> io::Result<()> {
        if self.expected.is_some_and(|n| n != len) {
            return Err(io::Error::other(match self.source {
                Source::Script("ctx.shader") => "shader cache size changed",
                _ => "menu cache size changed",
            }));
        }
        Ok(())
    }
}

pub(super) fn read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("file exceeds {limit} bytes"),
        ));
    }
    Ok(bytes)
}

pub(super) fn folder(dir: &Path, cache: &str) -> io::Result<PathBuf> {
    let mut path = dir.to_owned();
    for part in ["cache", cache] {
        path.push(part);
        match fs::create_dir(&path) {
            Err(e)
                if e.kind() == io::ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&path)?.is_dir() => {}
            result => result?,
        }
    }
    Ok(path)
}
