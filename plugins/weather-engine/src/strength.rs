//! `[match] rain` and `[params]`: how hard it rains. Each stadium has an effect pack for the rain, by day and by
//! night, whose XML says how the drops fall and how opaque they are. A copy with other numbers, of
//! the same length, is served in its place: a longer number takes its room from the white space
//! between tags. Our own textures of the drops are an option, see [`crate::texture`]. The files are read and written on a thread of their own.

use crate::texture::{Streaks, Texture};
use sea_sdk::Host;
use sea_shader::cpk;
use std::{
    collections::{BTreeMap, HashMap, HashSet, hash_map::DefaultHasher},
    fs::File,
    hash::{Hash, Hasher},
    io::{self, Read, Seek, SeekFrom},
    ops::Range,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
};

/// The choices of `rain`; a strength is a place in this list, 0 the game's own.
pub const NAMES: [&str; 6] = ["game", "drizzle", "light", "moderate", "heavy", "storm"];
pub const MODERATE: usize = 3;
pub const HEAVY: usize = 4;
pub const STORM: usize = 5;
/// What `[rain]` can set: the parameters of the falling rain as the game names them, and with
/// `screen_` those of the layer on the lens, with the number of the layer where there are two.
pub const PARAMS: [&str; 23] = [
    "num_unit",
    "fov",
    "width",
    "height",
    "fade_limit",
    "fade_speed",
    "near_zone_speed",
    "near_zone_dist",
    "near_zone_area_x",
    "near_zone_area_z",
    "far_zone_speed",
    "far_zone_dist",
    "far_zone_area_x",
    "far_zone_area_z",
    "screen_dist",
    "screen_speed_u_0",
    "screen_speed_u_1",
    "screen_speed_v_0",
    "screen_speed_v_1",
    "screen_wrap_rate_u_0",
    "screen_wrap_rate_u_1",
    "screen_wrap_rate_v_0",
    "screen_wrap_rate_v_1",
];
/// The numbers of our textures, of the falling drops and with `screen_` of the lens.
pub const TEXTURE_PARAMS: [&str; 6] = [
    "texture_colour",
    "texture_share",
    "texture_length",
    "screen_texture_colour",
    "screen_texture_share",
    "screen_texture_length",
];
/// The most of one of [`TEXTURE_PARAMS`].
pub fn most(name: &str) -> Option<f64> {
    Some(match name.strip_prefix("screen_").unwrap_or(name) {
        "texture_colour" => 255.0,
        "texture_share" => 1.0,
        "texture_length" => crate::texture::SIZE as f64,
        _ => return None,
    })
}
/// Those the game reads as a whole number.
pub const WHOLE: [&str; 2] = ["num_unit", "fade_speed"];
/// 4 vertices a drop with 16 bit indices: the game's buffers break beyond this.
pub const MOST_DROPS: u32 = 16_383;

/// What a pack gets in place of the game's numbers; empty keeps them all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// By a name of [`PARAMS`].
    pub numbers: BTreeMap<&'static str, f64>,
    /// Factor on the opacity.
    pub alpha: Option<f32>,
    /// Our textures; a key without one keeps the game's.
    pub textures: Vec<Texture>,
}

impl Look {
    /// Whether the stadiums' packs change.
    fn packs(&self) -> bool {
        !self.numbers.is_empty() || self.alpha.is_some()
    }
}

const fn streaks(colour: u8, share: f64, length: u32) -> Streaks {
    Streaks {
        colour,
        share,
        length,
    }
}

/// A strength: its numbers and the factor on the opacity.
type Preset = (&'static [(&'static str, f64)], f32, [Streaks; 2]);
/// For each strength after `"game"`. The game's zone speeds are 84 and 42.
const TABLE: [Preset; 5] = [
    (
        &[("num_unit", 100.0)],
        1.0,
        [streaks(185, 0.05, 22), streaks(185, 0.02, 24)],
    ),
    (
        &[("num_unit", 250.0)],
        1.4,
        [streaks(190, 0.08, 30), streaks(190, 0.03, 34)],
    ),
    (
        &[("num_unit", 500.0)],
        1.8,
        [streaks(195, 0.11, 38), streaks(195, 0.045, 44)],
    ),
    (
        &[("num_unit", 1000.0)],
        2.3,
        [streaks(200, 0.15, 46), streaks(200, 0.07, 54)],
    ),
    (
        &[
            ("num_unit", 2000.0),
            ("near_zone_speed", 109.2),
            ("far_zone_speed", 54.6),
        ],
        3.0,
        [streaks(205, 0.20, 56), streaks(205, 0.10, 66)],
    ),
];
/// The game's files that have stadiums.
const ARCHIVES: [&str; 2] = ["dt30_g4.cpk", "dt19_x64.cpk"];
/// The game's own packs are under 100 kB.
const LARGEST: u64 = 8 * 1024 * 1024;

/// The look of a strength of rain.
pub fn preset(strength: usize) -> Look {
    let found = strength.checked_sub(1).and_then(|at| TABLE.get(at));
    found.map_or_else(Look::default, |&(numbers, alpha, [drops, lens])| Look {
        numbers: numbers.iter().copied().collect(),
        alpha: Some(alpha),
        textures: vec![Texture::Drops(drops), Texture::Lens(lens)],
    })
}

/// The numbers of the two textures of a strength of rain.
pub fn streaks_of(strength: usize) -> Option<[Streaks; 2]> {
    Some(TABLE.get(strength.checked_sub(1)?)?.2)
}

pub fn light_streaks() -> [Streaks; 2] {
    TABLE[1].2
}

/// The folder of what is made from `numbers`: a hash of them.
fn folder_of(numbers: &impl std::fmt::Debug) -> String {
    let mut hash = DefaultHasher::new();
    format!("{numbers:?}").hash(&mut hash);
    format!("{:016x}", hash.finish())
}

/// The strength for the rain of one hour.
pub fn from_mm(mm: f64, thunder: bool) -> usize {
    match mm {
        _ if thunder => STORM,
        mm if mm < 0.5 => 1,
        mm if mm < 2.5 => 2,
        mm if mm < 7.6 => MODERATE,
        _ => HEAVY,
    }
}

/// The key the game asks for.
fn pack_path(stadium: u32, time: &str) -> String {
    format!("Asset/model/bg/st{stadium:03}/effect/#Win/effect_st{stadium:03}_{time}r.fpk")
}

/// A part of a file as a file of its own: a CPK inside a CPK.
struct Window<R> {
    file: R,
    start: u64,
    len: u64,
    at: u64,
}

impl<R: Read + Seek> Read for Window<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let left = self.len.saturating_sub(self.at);
        let most = out.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        self.file.seek(SeekFrom::Start(self.start + self.at))?;
        let n = self.file.read(&mut out[..most])?;
        self.at += n as u64;
        Ok(n)
    }
}

impl<R: Read + Seek> Seek for Window<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.len.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.at)
    }
}

/// Where a pack is in the game's files.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    archive: PathBuf,
    offset: u64,
    len: u64,
}

/// Adds the rain packs of the stadiums inside the CPK at `archive`.
fn scan(
    file: &mut (impl Read + Seek),
    archive: &Path,
    found: &mut HashMap<String, Place>,
    log: &mut Vec<String>,
) {
    let mut stadiums = Vec::new();
    let outer = cpk::visit(
        file,
        |dir, name| dir == "Asset/model/bg" && name.starts_with("st") && name.ends_with(".cpk"),
        |_, name, entry| {
            stadiums.push((name.to_string(), entry));
            true
        },
    );
    if let Err(e) = outer {
        log.push(format!("{}: {e}", archive.display()));
    }
    for (stadium, outer) in stadiums {
        let mut inner = Window {
            file: &mut *file,
            start: outer.offset,
            len: outer.stored,
            at: 0,
        };
        let result = cpk::visit(
            &mut inner,
            |_, name| {
                name.starts_with("effect_st")
                    && (name.ends_with("_dr.fpk") || name.ends_with("_nr.fpk"))
            },
            |dir, name, entry| {
                let place = Place {
                    archive: archive.to_path_buf(),
                    offset: outer.offset + entry.offset,
                    len: entry.stored,
                };
                found.insert(format!("{dir}/{name}"), place);
                true
            },
        );
        if let Err(e) = result {
            log.push(format!("{stadium}: {e}"));
        }
    }
}

/// The bytes of `effect_config.xml` in an FPK whose members all lie inside it.
fn config_of(fpk: &[u8]) -> Option<std::ops::Range<usize>> {
    if !fpk.starts_with(b"foxfpk") {
        return None;
    }
    let number = |at: usize| {
        let bytes = fpk.get(at..at.checked_add(8)?)?;
        usize::try_from(u64::from_le_bytes(bytes.try_into().ok()?)).ok()
    };
    let span = |at: usize| {
        let (start, len) = (number(at)?, number(at + 8)?);
        let end = start.checked_add(len)?;
        (end <= fpk.len()).then_some(start..end)
    };
    let count = u32::from_le_bytes(fpk.get(0x24..0x28)?.try_into().ok()?) as usize;
    let mut config = None;
    // An entry: where its data is, then where its name is, then a hash of the name.
    for i in 0..count {
        let at = i.checked_mul(48)?.checked_add(48)?;
        let data = span(at)?;
        if &fpk[span(at + 16)?] == b"effect_config.xml" {
            config = Some(data);
        }
    }
    config
}

fn find(all: &[u8], from: usize, what: &str) -> Option<usize> {
    let found = all.get(from..)?.windows(what.len());
    let mut found = found.map(|w| w == what.as_bytes());
    found.position(|same| same).map(|at| from + at)
}

/// The XML with its comments blanked, so that the examples in them are not found.
fn uncommented(xml: &[u8]) -> Vec<u8> {
    let mut out = xml.to_vec();
    let mut from = 0;
    while let Some(start) = find(&out, from, "<!--") {
        from = find(&out, start + 4, "-->").map_or(out.len(), |end| end + 3);
        out[start..from].fill(b' ');
    }
    out
}

/// The white space between a tag and the next one, as `(start, length)`; the length may be 0.
fn gaps(xml: &[u8]) -> impl Iterator<Item = (usize, usize)> {
    (1..xml.len())
        .filter(|&i| xml[i - 1] == b'>')
        .filter_map(|i| {
            let len = xml[i..]
                .iter()
                .take_while(|b| b.is_ascii_whitespace())
                .count();
            (xml.get(i + len) == Some(&b'<')).then_some((i, len))
        })
}

/// `xml` brought to `len` bytes by the white space between its tags. `None`: not enough of it.
fn fit(mut xml: Vec<u8>, len: usize) -> Option<Vec<u8>> {
    if xml.len() < len {
        let (at, _) = gaps(&xml).next()?;
        let spaces = std::iter::repeat_n(b' ', len - xml.len());
        xml.splice(at..at, spaces);
    }
    let gaps: Vec<_> = gaps(&xml).collect();
    // From the end, so that the places before stay true.
    for (at, spare) in gaps.into_iter().rev() {
        let take = spare.min(xml.len() - len);
        xml.drain(at..at + take);
    }
    (xml.len() == len).then_some(xml)
}

/// The value of `name="..."` in the tag at `tag`.
fn attribute(xml: &[u8], tag: Range<usize>, name: &str) -> Option<Range<usize>> {
    let open = format!(" {name}=\"");
    let start = find(&xml[..tag.end], tag.start, &open)? + open.len();
    Some(start..find(&xml[..tag.end], start, "\"")?)
}

/// The pack with the rain of `look`, of the same length, and whether an opacity was cut at 255. An error
/// says why the pack stays as it is.
fn edit(fpk: &[u8], look: &Look) -> Result<(Vec<u8>, bool), &'static str> {
    const BAD: &str = "not a rain pack that can be changed";
    let range = config_of(fpk).ok_or(BAD)?;
    let xml = uncommented(&fpk[range.clone()]);
    let mut values: Vec<(Range<usize>, String)> = Vec::new();
    let mut cut = false;
    let settings: [(&str, &str, &[&str]); 2] = [
        ("RainDemo", "", &["near_zone_colors", "far_zone_colors"]),
        ("MultiUvScrollScreen", "screen_", &["colors"]),
    ];
    for (setting, prefix, colours) in settings {
        let open = format!("<setting type=\"{setting}\"");
        let mut from = 0;
        while let Some(start) = find(&xml, from, &open) {
            let end = find(&xml, start, "</setting>").ok_or(BAD)?;
            from = end;
            let mut at = start;
            while let Some(param) = find(&xml[..end], at, "<param ") {
                let close = find(&xml[..end], param, "/>").ok_or(BAD)?;
                at = close;
                let Some(id) = attribute(&xml, param..close, "id") else {
                    continue;
                };
                let id = std::str::from_utf8(&xml[id]).map_err(|_| BAD)?;
                let value = attribute(&xml, param..close, "value").ok_or(BAD)?;
                if colours.contains(&id) {
                    let Some(factor) = look.alpha else { continue };
                    // `0xRRGGBBAA`.
                    let text = std::str::from_utf8(&xml[value.clone()]).map_err(|_| BAD)?;
                    let hex = text.strip_prefix("0x").filter(|h| h.len() == 8);
                    let colour = u32::from_str_radix(hex.ok_or(BAD)?, 16).map_err(|_| BAD)?;
                    let alpha = ((colour & 0xff) as f32 * factor).round();
                    cut |= alpha > 255.0;
                    let alpha = alpha.min(255.0) as u8;
                    values.push((value.end - 2..value.end, format!("{alpha:02x}")));
                    continue;
                }
                let name = match attribute(&xml, param..close, "index") {
                    Some(i) => format!("{prefix}{id}_{}", String::from_utf8_lossy(&xml[i])),
                    None => format!("{prefix}{id}"),
                };
                if let Some(number) = look.numbers.get(name.as_str()) {
                    values.push((value, number.to_string()));
                }
            }
        }
    }
    if values.is_empty() {
        return Err(BAD);
    }
    let mut new = fpk[range.clone()].to_vec();
    // From the end, so that the places before stay true.
    values.sort_by_key(|(at, _)| std::cmp::Reverse(at.start));
    for (at, text) in values {
        new.splice(at, text.into_bytes());
    }
    let new = fit(new, range.len()).ok_or("not enough white space for the longer numbers")?;
    let mut out = fpk.to_vec();
    out[range].copy_from_slice(&new);
    Ok((out, cut))
}

fn read(path: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
    if len > LARGEST {
        return Err("too large".into());
    }
    let mut data = vec![0; len as usize];
    File::open(path)
        .and_then(|mut file| {
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(&mut data)
        })
        .map_err(|e| e.to_string())?;
    Ok(data)
}

/// Writes the pack of `key` with `look` under `content/`, from `base` or the game's file.
/// Returns the rewrite target, and whether an opacity was cut.
fn make(
    folder: &Path,
    look: &Look,
    key: &str,
    base: Option<&Path>,
    place: Option<&Place>,
) -> Result<(String, bool), String> {
    let data = match (base, place) {
        (Some(file), _) => {
            let len = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
            read(file, 0, len)?
        }
        (None, Some(place)) => read(&place.archive, place.offset, place.len)?,
        (None, None) => return Err("no such pack".into()),
    };
    let (new, cut) = edit(&data, look)?;
    let target = format!(
        "content/rain/{}/{key}",
        folder_of(&(&look.numbers, look.alpha))
    );
    keep(folder, &target, &new)?;
    Ok((target, cut))
}

/// Writes `target` in the mod folder.
fn keep(folder: &Path, target: &str, new: &[u8]) -> Result<(), String> {
    let file = folder.join(target);
    // Kept from the last time when nothing changed; the game may have it open.
    if std::fs::read(&file).is_ok_and(|old| old == new) {
        return Ok(());
    }
    let part = file.with_extension("part");
    file.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&part, new))
        .and_then(|()| std::fs::rename(&part, &file))
        .map_err(|e| e.to_string())
}

/// Writes a texture; returns the rewrite target.
fn make_texture(folder: &Path, texture: &Texture) -> Result<String, String> {
    let target = format!("content/rain/{}/{}", folder_of(texture), texture.key());
    keep(folder, &target, &texture.bytes())?;
    Ok(target)
}

/// A pack and the file the other mods serve for it.
type Base = (String, Option<PathBuf>);

enum Done {
    /// The packs in the game's files.
    Found(Vec<String>, Vec<String>),
    /// Rewrites to set for one look, and lines about the packs that were left or cut.
    Made(Look, Vec<(String, String)>, Vec<String>),
}

fn work(folder: PathBuf, jobs: Receiver<(Look, Vec<Base>)>, done: Sender<Done>) {
    let mut places = HashMap::new();
    let mut log = Vec::new();
    let data = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("Data")))
        .unwrap_or_default();
    for name in ARCHIVES {
        let path = data.join(name);
        match File::open(&path) {
            Ok(mut file) => scan(&mut file, &path, &mut places, &mut log),
            Err(e) => log.push(format!("{name}: {e}")),
        }
    }
    let mut keys: Vec<String> = places.keys().cloned().collect();
    keys.sort();
    if done.send(Done::Found(keys, log)).is_err() {
        return;
    }
    for (look, bases) in jobs {
        let mut made = Vec::new();
        let mut left = Vec::new();
        let mut cut = false;
        let mut others = Vec::new();
        for (key, base) in bases {
            if key.ends_with(".ftex") {
                let Some(texture) = look.textures.iter().find(|t| t.key() == key) else {
                    continue;
                };
                if base.is_some() {
                    others.push(format!("rain: {key} is left to the mod that has it"));
                    continue;
                }
                match make_texture(&folder, texture) {
                    Ok(target) => made.push((key, target)),
                    Err(e) => others.push(format!("rain: {key}: {e}")),
                }
                continue;
            }
            match make(&folder, &look, &key, base.as_deref(), places.get(&key)) {
                Ok((target, was_cut)) => {
                    cut |= was_cut;
                    made.push((key, target));
                }
                Err(e) => left.push(format!("{key}: {e}")),
            }
        }
        let textures = made.iter().filter(|m| m.0.ends_with(".ftex")).count();
        let mut line = format!(
            "rain: {} packs and {textures} textures ready",
            made.len() - textures
        );
        if let Some(first) = left.first() {
            // Without the folders, the line is for the player.
            let first = first.rsplit('/').next().unwrap_or(first);
            line += &format!(", {} left as they are ({first})", left.len());
        }
        let mut notes = others;
        notes.push(line);
        if cut {
            notes.push("rain: an opacity has 8 bits and is cut at 255".into());
        }
        if done.send(Done::Made(look, made, notes)).is_err() {
            return;
        }
    }
}

struct Worker {
    jobs: Sender<(Look, Vec<Base>)>,
    done: Receiver<Done>,
}

/// The rewrites of the rain, on the plugin thread.
#[derive(Default)]
pub struct Rain {
    /// Started the first time a look is wanted.
    worker: Option<Worker>,
    packs: Vec<String>,
    /// The game's files were read.
    scanned: bool,
    look: Look,
    /// All packs were asked for.
    asked: bool,
    /// What was served for a pack when it was made.
    bases: HashMap<String, Option<PathBuf>>,
    /// The rewrites that are set.
    set: HashSet<String>,
}

impl Rain {
    fn unset(&mut self, host: &Host, key: &str) {
        if self.set.remove(key)
            && let Err(e) = host.rewrite(key, None)
        {
            host.log(&e.0);
        }
    }

    fn send(&mut self, look: Look, bases: Vec<Base>) {
        self.bases.extend(bases.iter().cloned());
        if let Some(worker) = &self.worker {
            // A worker that is gone leaves the game's rain.
            let _ = worker.jobs.send((look, bases));
        }
    }

    /// Brings the rewrites to `look` and takes what the worker made. Call it often.
    pub fn update(&mut self, host: &Host, look: Look) {
        if look != self.look {
            for key in self.set.clone() {
                self.unset(host, &key);
            }
            self.bases.clear();
            (self.look, self.asked) = (look, false);
        }
        let wanted = self.look != Look::default();
        if wanted && self.worker.is_none() {
            let (jobs, take) = mpsc::channel();
            let (give, done) = mpsc::channel();
            let folder = host.folder().to_path_buf();
            std::thread::spawn(move || work(folder, take, give));
            self.worker = Some(Worker { jobs, done });
        }
        while let Some(done) = self.worker.as_ref().and_then(|w| w.done.try_recv().ok()) {
            match done {
                Done::Found(packs, log) => {
                    log.iter().for_each(|line| host.log(line));
                    (self.packs, self.scanned) = (packs, true);
                }
                Done::Made(of, made, notes) if of == self.look => {
                    for (key, target) in made {
                        match host.rewrite(&key, Some(&target)) {
                            Ok(()) => drop(self.set.insert(key)),
                            Err(e) => host.log(&e.0),
                        }
                    }
                    notes.iter().for_each(|line| host.log(line));
                }
                Done::Made(..) => {}
            }
        }
        if wanted && !self.asked && self.scanned {
            let textures = self.look.textures.iter().map(|t| t.key().to_string());
            let packs = self.packs.iter().filter(|_| self.look.packs()).cloned();
            let bases = packs.chain(textures);
            let bases = bases
                .map(|key| {
                    let served = host.served(&key);
                    (key, served)
                })
                .collect();
            self.asked = true;
            self.send(self.look.clone(), bases);
        }
    }

    /// At Kick Off: makes the packs of the stadium again if other files are served for them now.
    pub fn stadium(&mut self, host: &Host, id: u32) {
        if !self.look.packs() || !self.asked {
            return;
        }
        let mut changed = Vec::new();
        for time in ["d", "n"] {
            let key = pack_path(id, time);
            let served = host.served(&key);
            let old = self.bases.get(&key);
            // A pack that only a mod has is new here.
            if old != Some(&served) && (old.is_some() || served.is_some()) {
                self.unset(host, &key);
                changed.push((key, served));
            }
        }
        if !changed.is_empty() {
            self.send(self.look.clone(), changed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// An `@UTF` packet with one row per item of `rows`; text columns end in `Name`.
    fn table(tag: &[u8; 4], columns: &[&str], rows: &[Vec<u64>], names: &[u8]) -> Vec<u8> {
        let schema = 24 + 5 * columns.len();
        let width = 8 * columns.len();
        let strings = schema + width * rows.len();
        let mut text = names.to_vec();
        let mut body = vec![0; 24];
        body[..4].copy_from_slice(&(schema as u32).to_be_bytes());
        body[4..8].copy_from_slice(&(strings as u32).to_be_bytes());
        body[16..18].copy_from_slice(&(columns.len() as u16).to_be_bytes());
        body[18..20].copy_from_slice(&(width as u16).to_be_bytes());
        body[20..24].copy_from_slice(&(rows.len() as u32).to_be_bytes());
        for name in columns {
            // Per row: a string offset of 4 bytes, or a number of 8.
            body.push(if name.ends_with("Name") { 0x5a } else { 0x56 });
            body.extend((text.len() as u32).to_be_bytes());
            text.extend(name.as_bytes());
            text.push(0);
        }
        let width: usize = columns
            .iter()
            .map(|c| if c.ends_with("Name") { 4 } else { 8 })
            .sum();
        body[18..20].copy_from_slice(&(width as u16).to_be_bytes());
        let strings = schema + width * rows.len();
        body[4..8].copy_from_slice(&(strings as u32).to_be_bytes());
        for row in rows {
            for (name, value) in columns.iter().zip(row) {
                if name.ends_with("Name") {
                    body.extend((*value as u32).to_be_bytes());
                } else {
                    body.extend(value.to_be_bytes());
                }
            }
        }
        body.extend(text);
        let len = body.len() as u32;
        body[8..12].copy_from_slice(&len.to_be_bytes());
        let mut packet = tag.to_vec();
        packet.extend([0; 4]);
        packet.extend((u64::from(len) + 8).to_le_bytes());
        packet.extend(b"@UTF");
        packet.extend(len.to_be_bytes());
        packet.extend(body);
        packet
    }

    /// A CPK of one file.
    fn archive(dir: &str, name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = table(
            b"CPK ",
            &["ContentOffset", "TocOffset"],
            &[vec![512, 1024]],
            b"",
        );
        out.resize(1024, 0);
        let names = format!("{dir}\0{name}\0");
        let columns = [
            "DirName",
            "FileName",
            "FileSize",
            "ExtractSize",
            "FileOffset",
        ];
        let len = data.len() as u64;
        let row = vec![0, dir.len() as u64 + 1, len, len, 2048 - 512];
        out.extend(table(b"TOC ", &columns, &[row], names.as_bytes()));
        out.resize(2048, 0);
        out.extend(data);
        out
    }

    fn fpk(members: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = vec![0; 48 + 48 * members.len()];
        out[..10].copy_from_slice(b"foxfpk\0win");
        out[0x24..0x28].copy_from_slice(&(members.len() as u32).to_le_bytes());
        for (i, (name, data)) in members.iter().enumerate() {
            let at = 48 + 48 * i;
            for (part, bytes) in [name.as_bytes(), data].into_iter().enumerate() {
                let entry = at + 16 * (1 - part);
                let start = out.len() as u64;
                out[entry..entry + 8].copy_from_slice(&start.to_le_bytes());
                out[entry + 8..entry + 16].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
                out.extend(bytes);
            }
        }
        out
    }

    const XML: &str = r#"<effect>
<!-- <setting type="RainDemo"> <param id="num_unit" value="9" /> </setting> -->
<setting type="RainDemo" index="0">
  <param id="num_unit" type="uint" value="200" />
  <param id="near_zone_colors" type="rgba" index="0" value="0xffffff18" />
  <param id="far_zone_colors" type="rgba" index="0" value="0xffffff90" />
  <param id="near_zone_speed" type="float" value="84.0" />
</setting>
<setting type="MultiUvScrollScreen" index="0">
  <param id="speed_v" type="float" index="0" value="-2.00" />
  <param id="speed_v" type="float" index="1" value="-3.5" />
  <param id="dist" type="float" value="5.0" />
  <param id="colors" type="rgba" index="0" value="0xffffff10" />
</setting>
<setting type="Other"><param id="colors" type="rgba" value="0xffffff10" /></setting>
</effect>"#;

    fn edited(xml: &str, strength: usize) -> Option<String> {
        with(xml, &preset(strength))
    }

    fn with(xml: &str, look: &Look) -> Option<String> {
        let pack = fpk(&[("a.model", b"m"), ("effect_config.xml", xml.as_bytes())]);
        let (new, _) = edit(&pack, look).ok()?;
        assert_eq!(new.len(), pack.len());
        // Nothing but the XML changed.
        let range = config_of(&pack)?;
        assert_eq!(config_of(&new)?, range);
        assert_eq!(new[..range.start], pack[..range.start]);
        assert_eq!(new[range.end..], pack[range.end..]);
        Some(String::from_utf8_lossy(&new[range]).into_owned())
    }

    fn look(numbers: &[(&'static str, f64)], alpha: Option<f32>) -> Look {
        Look {
            numbers: numbers.iter().copied().collect(),
            alpha,
            textures: Vec::new(),
        }
    }

    /// The tags without the white space between them.
    fn tags(xml: &str) -> String {
        xml.split('<')
            .map(|t| format!("<{}", t.trim_end()))
            .collect()
    }

    #[test]
    fn edit_of_the_same_length() {
        let drizzle = edited(XML, 1).unwrap();
        // 100 drops, the opacity as it is.
        let wanted = XML.replace(r#"value="200" />"#, r#"value="100" />"#);
        assert_eq!(tags(&drizzle), tags(&wanted));
        let storm = edited(XML, STORM).unwrap();
        assert!(storm.contains(r#"value="2000" />"#) && storm.contains(r#"value="109.2" />"#));
        // Capped, and tripled.
        assert!(storm.contains("0xffffffff") && storm.contains("0xffffff48"));
        assert_eq!(edited(XML, 0), None);
        assert_eq!(edited("<effect></effect>", 3), None);
    }

    #[test]
    fn longer_numbers_take_white_space() {
        let numbers = [
            ("num_unit", 16383.0),
            ("near_zone_speed", 123456.789),
            ("screen_speed_v_1", -123.5),
            ("screen_dist", 7.0),
        ];
        let new = with(XML, &look(&numbers, None)).unwrap();
        let wanted = XML
            .replace("\"200\"", "\"16383\"")
            .replace("\"84.0\"", "\"123456.789\"")
            .replace("\"-3.5\"", "\"-123.5\"")
            .replace("\"5.0\"", "\"7\"");
        assert_eq!(tags(&new), tags(&wanted));
        // The other layer keeps its number.
        assert!(new.contains(r#"index="0" value="-2.00""#));
        // No white space to take: the pack stays.
        let tight = tags(XML).replace("\n", "");
        assert_eq!(with(&tight, &look(&numbers, None)), None);
        // Shorter needs none.
        assert!(with(&tight, &look(&[("num_unit", 1.0)], None)).is_some());
    }

    #[test]
    fn one_number_leaves_the_rest() {
        let drops = with(XML, &look(&[("num_unit", 1.0)], None)).unwrap();
        assert!(drops.contains(r#"value="1" />"#) && drops.contains("0xffffff18"));
        let alpha = with(XML, &look(&[], Some(3.0))).unwrap();
        assert!(alpha.contains(r#"value="200" />"#) && alpha.contains("0xffffff48"));
        let pack = fpk(&[("effect_config.xml", XML.as_bytes())]);
        assert!(edit(&pack, &look(&[], Some(20.0))).unwrap().1);
        assert!(!edit(&pack, &look(&[], Some(1.0))).unwrap().1);
        assert_ne!(folder_of(&preset(1)), folder_of(&preset(2)));
        assert_eq!(folder_of(&preset(STORM)), folder_of(&preset(STORM)));
    }

    #[test]
    fn a_pack_that_does_not_check_out() {
        let good = fpk(&[("effect_config.xml", XML.as_bytes())]);
        let look = &preset(1);
        assert!(edit(&good, look).is_ok());
        // Its last member ends beyond the pack.
        assert!(edit(&good[..good.len() - 1], look).is_err());
        for len in 0..100 {
            assert!(edit(&good[..len], look).is_err());
        }
        for at in [0x24, 48, 56, 64, 72] {
            let mut absurd = good.clone();
            absurd[at..at + 4].fill(0xff);
            assert!(edit(&absurd, look).is_err(), "{at}");
        }
    }

    #[test]
    fn a_pack_in_a_nested_cpk() {
        let dir = "Asset/model/bg/st007/effect/#Win";
        let inner = archive(dir, "effect_st007_dr.fpk", b"the pack");
        let outer = archive("Asset/model/bg", "st007.cpk", &inner);
        let (mut found, mut log) = (HashMap::new(), Vec::new());
        scan(
            &mut Cursor::new(&outer),
            Path::new("x"),
            &mut found,
            &mut log,
        );
        assert!(log.is_empty(), "{log:?}");
        let place = &found[&pack_path(7, "d")];
        let at = place.offset as usize;
        assert_eq!(&outer[at..at + place.len as usize], b"the pack");
        // Cut short, and with an absurd packet size.
        let mut absurd = outer.clone();
        absurd[8..16].fill(0xff);
        for bad in [&outer[..outer.len() - 1], &absurd] {
            let (mut found, mut log) = (HashMap::new(), Vec::new());
            scan(&mut Cursor::new(bad), Path::new("x"), &mut found, &mut log);
            assert!(found.is_empty() && !log.is_empty());
        }
    }

    #[test]
    fn a_window_ends_where_it_says() {
        let mut window = Window {
            file: Cursor::new(b"0123456789"),
            start: 2,
            len: 3,
            at: 0,
        };
        let mut all = Vec::new();
        window.read_to_end(&mut all).unwrap();
        assert_eq!(all, b"234");
        assert_eq!(window.seek(SeekFrom::End(0)).unwrap(), 3);
        assert!(window.seek(SeekFrom::Current(-4)).is_err());
    }

    #[test]
    fn mm_to_strength() {
        let of = |mm| from_mm(mm, false);
        assert_eq!(
            [of(0.1), of(0.5), of(2.4), of(2.5), of(7.5), of(7.6)],
            [1, 2, 2, 3, 3, 4]
        );
        assert_eq!(from_mm(0.2, true), STORM);
    }
}
