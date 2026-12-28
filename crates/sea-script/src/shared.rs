//! What mods have set and what game threads see of it. Each script and plugin fills its own
//! [`Part`]; after a change all parts are merged into one [`Published`] snapshot.

use crate::{
    camera::{self, Camera},
    media::Sprite,
    messages::Bus,
    rules::Rules,
    uniform::{self, Uniform},
    video::Videos,
};
use arc_swap::ArcSwap;
use sea_vfs::Vfs;
use std::{
    collections::BTreeSet,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
};

/// The folders of a mod with files that are always on, best first. The second is the name before 0.19.
pub const REPLACE_FOLDERS: [&str; 2] = ["replace_cpk", "livecpk"];

/// The rewrite rules of one script or plugin.
#[derive(Clone, Default)]
pub(crate) struct Files {
    /// Normalized game path to the file on disk that replaces it. An empty file path keeps the
    /// mod's wildcard rules away from this game path.
    pub(crate) exact: HashMap<String, PathBuf>,
    /// Oldest first. Apart from `exact`, so lookups without them cost nothing.
    pub(crate) wild: Vec<Wild>,
}

impl Files {
    pub(crate) fn is_empty(&self) -> bool {
        self.exact.is_empty() && self.wild.is_empty()
    }
}

/// A rule whose source has `*` as one folder, as the normalized text around it.
#[derive(Clone)]
pub(crate) struct Wild {
    pub(crate) prefix: String,
    pub(crate) suffix: String,
    pub(crate) target: PathBuf,
}

impl Wild {
    fn matches(&self, key: &str) -> bool {
        key.strip_prefix(&*self.prefix)
            .and_then(|rest| rest.strip_suffix(&*self.suffix))
            .is_some_and(|folder| !folder.is_empty() && !folder.contains('/'))
    }
}

/// What one script or plugin of a mod has set.
#[derive(Default)]
pub(crate) struct Part {
    pub(crate) rules: Arc<Files>,
    /// In priority order.
    pub(crate) mounts: Vec<Arc<Vfs>>,
    pub(crate) page: Option<Arc<str>>,
    pub(crate) keys: Keys,
    pub(crate) game: Arc<Rules>,
    pub(crate) images: Vec<Sprite>,
    pub(crate) camera: Camera,
    pub(crate) uniform: Uniform,
    pub(crate) video: Arc<Videos>,
}

/// The parts of one mod.
pub(crate) struct Slot {
    pub(crate) id: Arc<str>,
    pub(crate) script: Part,
    pub(crate) plugin: Part,
    /// Why its plugin does not run, if it should.
    pub(crate) failed: Option<&'static str>,
}

/// The parts of all mods and the snapshot made from them. Scripts and plugins run on their own
/// threads, so the snapshot is rebuilt under the lock.
pub(crate) struct Shared {
    /// Messages between the scripts and plugins of all mods.
    pub(crate) bus: Bus,
    pub(crate) slots: Mutex<Vec<Slot>>,
    pub(crate) published: ArcSwap<Published>,
    /// Whether `published` has images: read by every `Present`.
    pub(crate) has_images: Arc<AtomicBool>,
    /// [`camera::pack`] of all mods, apart from the snapshot: read every frame.
    pub(crate) camera: AtomicU64,
    /// [`uniform::pack`] of all mods, read by the uniform hooks.
    pub(crate) uniform: AtomicU32,
    /// The `replace_cpk` roots, which the DLL looks in itself; here for [`Shared::served`].
    pub(crate) roots: OnceLock<Arc<Vfs>>,
    /// The overlay page on screen, 0 for none and `n + 1` for page `n`.
    pub(crate) open_page: OnceLock<fn() -> usize>,
    /// The mods whose page takes keys as they are.
    pub(crate) typing: Mutex<BTreeSet<String>>,
}

impl Shared {
    pub(crate) fn update(&self, change: impl FnOnce(&mut [Slot])) {
        let mut slots = self.slots.lock().unwrap();
        change(&mut slots);
        let merged = merge(&slots);
        let images = !merged.images.is_empty();
        self.published.store(Arc::new(merged));
        self.has_images.store(images, Ordering::Release);
        // Per factor and key: mod order, and in a mod the script first.
        let parts = || slots.iter().flat_map(|slot| [&slot.script, &slot.plugin]);
        let camera = camera::pack(parts().map(|part| part.camera));
        self.camera.store(camera, Ordering::Relaxed);
        let uniform = uniform::pack(parts().map(|part| part.uniform));
        self.uniform.store(uniform, Ordering::Relaxed);
    }

    /// Whether the page on screen takes keys as they are.
    pub(crate) fn typing(&self) -> bool {
        let typing = self.typing.lock().unwrap();
        typing.iter().any(|id| self.page_open(id))
    }

    /// Whether the overlay shows the page of the mod `id` now.
    pub(crate) fn page_open(&self, id: &str) -> bool {
        let open = self.open_page.get().map_or(0, |open| open());
        let published = self.published.load();
        let page = open.checked_sub(1).and_then(|at| published.pages.get(at));
        page.is_some_and(|page| &*page.0 == id)
    }

    /// The file the game would get for `path` now if the mod in `slot`, in `folder`, were not
    /// there: its rules, mounts and [`REPLACE_FOLDERS`]. `None`: the game's own.
    pub(crate) fn served(&self, path: &str, slot: usize, folder: &Path) -> Option<PathBuf> {
        sea_vfs::normalize(path).filter(|key| !key.ends_with(".cpk"))?;
        let scripts = self.published.load().overrides(path, Some(slot));
        let rooted = std::iter::once_with(|| {
            let roots = self.roots.get()?;
            roots.resolve_without(path, &REPLACE_FOLDERS.map(|name| folder.join(name)))
        });
        let mut candidates = scripts.into_iter().map(|(_, file)| file);
        // As the game side does, pass over a file it cannot use.
        let usable = |file: &PathBuf| {
            fs::metadata(file)
                .is_ok_and(|m| m.is_file() && (1..=i32::MAX as u64).contains(&m.len()))
        };
        candidates
            .find(usable)
            .or_else(|| rooted.flatten().find(usable))
    }
}

/// The one rule between a script and a plugin of the same mod: the script comes first.
pub(crate) fn merge(slots: &[Slot]) -> Published {
    let mut published = Published::default();
    // Later images are drawn over earlier ones, and the first mod wins.
    let images = slots.iter().rev();
    let images = images.flat_map(|slot| slot.plugin.images.iter().chain(&slot.script.images));
    published.images = images.cloned().collect();
    for (at, slot) in slots.iter().enumerate() {
        let parts = [&slot.script, &slot.plugin];
        if let Some(text) = parts.iter().find_map(|part| part.page.as_ref()) {
            published.pages.push((slot.id.clone(), text.clone()));
        }
        for part in parts {
            if !part.video.is_empty() {
                published.video.push((slot.id.clone(), part.video.clone()));
            }
            if !part.game.is_empty() {
                published.game.push((slot.id.clone(), part.game.clone()));
            }
            if !part.rules.is_empty() {
                published.rules.push((at, part.rules.clone()));
            }
            let mounts = part.mounts.iter().map(|mount| (at, mount.clone()));
            published.mounts.extend(mounts);
            for (all, keys) in published.keys.iter_mut().zip(part.keys) {
                *all |= keys;
            }
        }
    }
    let failed = slots
        .iter()
        .filter_map(|slot| Some((&slot.id, slot.failed?)));
    let mut text = String::new();
    for (id, why) in failed {
        published.failed.push(id.clone());
        text.push_str(&format!("{id}: {why}\n"));
    }
    if !text.is_empty() {
        text.push_str("\nsea.log has the reason");
        published.pages.push(("Plugins off".into(), text.into()));
    }
    published
}

/// What game threads read: one snapshot, so rules and mounts change together.
#[derive(Default)]
pub(crate) struct Published {
    /// In mod order, each with its mod's place in it.
    pub(crate) rules: Vec<(usize, Arc<Files>)>,
    /// In priority order, likewise.
    pub(crate) mounts: Vec<(usize, Arc<Vfs>)>,
    /// In mod order, then one about `failed` if there are any.
    pub(crate) pages: Vec<Page>,
    /// The mods whose plugin does not run.
    pub(crate) failed: Vec<Arc<str>>,
    /// The key codes that have a handler, one bit each.
    pub(crate) keys: Keys,
    /// In drawing order.
    pub(crate) images: Arc<[Sprite]>,
    /// The `ctx.game.rule` rules of each mod that has some, in mod order.
    pub(crate) game: Vec<(Arc<str>, Arc<Rules>)>,
    /// The `ctx.game.video` rules, likewise.
    pub(crate) video: Vec<(Arc<str>, Arc<Videos>)>,
}

impl Published {
    /// The files put in place of a game path, best first, each with the call that did it. The
    /// mod in the slot `without` is left out.
    pub(crate) fn overrides(
        &self,
        path: &str,
        without: Option<usize>,
    ) -> Vec<(&'static str, PathBuf)> {
        let mut found = Vec::new();
        if self.rules.is_empty() && self.mounts.is_empty() {
            return found;
        }
        let Some(key) = sea_vfs::normalize(path) else {
            return found;
        };
        // By mod: its script and plugin follow each other.
        for parts in self.rules.chunk_by(|a, b| a.0 == b.0) {
            if Some(parts[0].0) == without {
                continue;
            }
            let mut no_wildcard = false;
            for (_, files) in parts {
                match files.exact.get(&key) {
                    Some(file) if file.as_os_str().is_empty() => no_wildcard = true,
                    Some(file) => found.push(("rewrite", file.clone())),
                    None => {}
                }
            }
            if !no_wildcard {
                for (_, files) in parts {
                    // The one added last wins.
                    let wild = files.wild.iter().rev().filter(|rule| rule.matches(&key));
                    found.extend(wild.map(|rule| ("rewrite", rule.target.clone())));
                }
            }
        }
        // A CPK is never served from a mount.
        let mounts = self.mounts.iter();
        let mounts = mounts.filter(|(at, _)| Some(*at) != without && !key.ends_with(".cpk"));
        // The path as the game spells it: under Wine a wrong case makes every open slow.
        found.extend(mounts.filter_map(|(_, mount)| Some(("mount", mount.resolve(path)?))));
        found
    }
}

/// A mod id and its overlay text. The text is the same `Arc` until the script changes it.
pub type Page = (Arc<str>, Arc<str>);
/// A set of virtual-key codes, one bit each.
pub type Keys = [u64; 4];

pub(crate) fn add_key(keys: &mut Keys, code: u8) {
    keys[usize::from(code / 64)] |= 1 << (code % 64);
}
