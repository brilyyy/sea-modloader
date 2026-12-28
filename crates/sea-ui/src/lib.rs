#![forbid(unsafe_code)]

//! Edit a single menu file, with requests in mod order.
mod afp;
mod txp;

use afp::{Changes, Movie};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
use txp::Menu;

pub const LIMIT: usize = 64 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;

fn array<const N: usize>(b: &[u8], p: usize) -> Result<[u8; N]> {
    b.get(p..)
        .and_then(|s| s.first_chunk())
        .copied()
        .ok_or_else(|| "truncated menu".into())
}
fn be(b: &[u8], p: usize) -> Result<usize> {
    Ok(u32::from_be_bytes(array(b, p)?) as usize)
}
fn put(b: &mut [u8], p: usize, n: usize) -> Result<()> {
    b.get_mut(p..)
        .and_then(|s| s.first_chunk_mut::<4>())
        .ok_or("bad patch offset")?
        .copy_from_slice(&(n as u32).to_be_bytes());
    Ok(())
}
fn string(b: &[u8], p: usize) -> Result<&str> {
    let s = b.get(p..).ok_or("invalid name offset")?;
    let end = s
        .iter()
        .take(4096)
        .position(|&c| c == 0)
        .ok_or("invalid name")?;
    str::from_utf8(&s[..end]).map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Move(f64, f64),
    Scale(f64, f64),
}

impl Action {
    pub fn valid(self) -> bool {
        let (x, y, range) = match self {
            Self::Move(x, y) => (x, y, -4096.0..=4096.0),
            Self::Scale(x, y) => (x, y, 0.01..=100.0),
        };
        range.contains(&x) && range.contains(&y)
    }
}

pub struct Edit<'a> {
    pub label: &'a str,
    pub target: &'a str,
    pub action: Action,
}

fn resolve<'a>(movies: &'a [Movie], target: &str) -> Result<(usize, usize, Vec<&'a afp::Place>)> {
    let (movie, path) = target
        .split_once(':')
        .map_or((None, target), |(m, p)| (Some(m), p));
    let (clip, obj) = path
        .split_once('/')
        .filter(|(c, o)| !c.is_empty() && !o.is_empty())
        .ok_or("expected [movie:]clip/object")?;
    let mut found = vec![];
    for (i, m) in movies.iter().enumerate() {
        if movie.is_some_and(|v| v != m.name) {
            continue;
        }
        for (j, c) in m.clips.iter().enumerate() {
            let matches = match clip {
                "root" => j == 0,
                _ if clip.starts_with('#') => j != 0 && clip[1..].parse() == Ok(c.id),
                _ => c.class == clip,
            };
            if matches {
                found.push((i, j))
            }
        }
    }
    let (i, j) = match found.as_slice() {
        [] => return Err("clip not found".into()),
        &[one] => one,
        _ => {
            return Err(format!(
                "ambiguous clip in {}",
                found
                    .iter()
                    .map(|&(i, _)| movies[i].name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    };
    let m = &movies[i];
    let places = &m.clips[j].places;
    let keys: HashSet<_> = places
        .iter()
        .filter(|p| match obj.strip_prefix('@') {
            Some(n) => n.parse() == Ok(p.key.0),
            None => m.name_of(p) == obj,
        })
        .map(|p| p.key)
        .collect();
    let selected: Vec<_> = places
        .iter()
        .filter(|p| keys.contains(&p.key) && p.editable())
        .collect();
    if selected.is_empty() {
        return Err("object not found".into());
    }
    Ok((i, j, selected))
}

/// Apply requests in order. Labels identify mods. The caller supplies
/// the file path when logging the returned per-target reasons.
pub fn edit(base: &[u8], edits: &[Edit]) -> Result<(Vec<u8>, Vec<String>)> {
    let plain = txp::unpack(base)?;
    let menu = Menu::read(&plain)?;
    let mut reasons = vec![];
    let mut changes: Vec<BTreeMap<usize, Changes>> =
        menu.movies.iter().map(|_| BTreeMap::new()).collect();
    let mut owners = HashMap::new();
    for &Edit {
        label,
        target,
        action,
    } in edits
    {
        let scale = matches!(action, Action::Scale(..));
        if !action.valid() {
            reasons.push(format!("{label}: {target}: out of range"));
            continue;
        }
        let (i, j, places) = match resolve(&menu.movies, target) {
            Ok(v) => v,
            Err(e) => {
                reasons.push(format!("{label}: {target}: {e}"));
                continue;
            }
        };
        let mut conflicts = HashSet::new();
        for place in places {
            let winner = *owners.entry((i, j, place.key, scale)).or_insert(label);
            if winner != label {
                if conflicts.insert(winner) {
                    reasons.push(format!("{label}: {target}: already supplied by {winner}"))
                }
                continue;
            }
            let change = changes[i].entry(place.start()).or_insert(Changes {
                place,
                movement: None,
                scale: None,
            });
            match action {
                Action::Scale(x, y) => change.scale = Some([x, y]),
                Action::Move(x, y) => change.movement = Some([x, y]),
            }
        }
    }
    if !edits.is_empty() && owners.is_empty() {
        return Ok((base.to_vec(), reasons));
    }
    let output = menu.build(&changes)?;
    Ok((txp::wrap(base, output), reasons))
}

pub fn list(base: &[u8], mut line: impl FnMut(&str)) -> Result<()> {
    let plain = txp::unpack(base)?;
    let menu = Menu::read(&plain)?;
    for m in menu.movies {
        line(&m.name);
        for (i, c) in m.clips.iter().enumerate() {
            let id = if i == 0 {
                "root".to_owned()
            } else {
                format!("#{}", c.id)
            };
            let prefix = format!("{}:{id}", m.name);
            line(&format!("{prefix}  {}", c.class));
            let mut seen = HashSet::new();
            for p in &c.places {
                if !seen.insert(p.key) {
                    continue;
                }
                let name = m.name_of(p);
                let depth = format!("@{}", p.key.0);
                let obj = if name.is_empty() { &depth } else { name };
                let [x, y] = p.pos.map(|v| v as f64 / 20.);
                let [sx, sy] = p.scale;
                line(&format!(
                    "{prefix}/{obj}  {depth}  position {x} {y}  scale {sx} {sy}"
                ));
            }
        }
    }
    Ok(())
}

pub fn archives(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = vec![];
    for dir in ["Data", "download"] {
        let entries = match fs::read_dir(root.join(dir)) {
            Err(e) if dir == "download" && e.kind() == std::io::ErrorKind::NotFound => continue,
            other => other?,
        };
        for entry in entries {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("cpk"))
            {
                files.push(path)
            }
        }
    }
    files.sort();
    Ok(files)
}

pub type Entries = HashMap<sea_shader::cpk::Entry, Vec<PathBuf>>;

/// Scan each table once. Keep the archive paths so equal entry metadata can
/// be checked against the original bytes before installing a replacement.
pub fn entries<'a>(
    root: &Path,
    names: impl Iterator<Item = &'a str>,
) -> std::io::Result<HashMap<&'a str, Entries>> {
    let wanted: HashSet<_> = names.collect();
    let mut found = HashMap::new();
    if wanted.is_empty() {
        return Ok(found);
    }
    for path in archives(root)? {
        let Ok(mut file) = fs::File::open(&path) else {
            continue;
        };
        let key = |dir: &str, name: &str| {
            if !dir.split('/').nth(1)?.eq_ignore_ascii_case("menu") {
                return None;
            }
            wanted
                .get(format!("{dir}/{name}").to_ascii_lowercase().as_str())
                .copied()
        };
        let _ = sea_shader::cpk::visit(
            &mut file,
            |d, n| key(d, n).is_some(),
            |d, n, entry| {
                if let Some(name) = key(d, n) {
                    let paths = found
                        .entry(name)
                        .or_insert_with(HashMap::new)
                        .entry(entry)
                        .or_insert_with(Vec::new);
                    if paths.last() != Some(&path) {
                        paths.push(path.clone());
                    }
                }
                true
            },
        );
    }
    Ok(found)
}

pub fn original(entry: sea_shader::cpk::Entry, paths: &[PathBuf]) -> Result<Vec<u8>> {
    let read = |path: &PathBuf| {
        let mut file = fs::File::open(path).map_err(|e| format!("{path:?}: {e}"))?;
        sea_shader::read_entry(&mut file, entry)
    };
    let (first, others) = paths.split_first().ok_or("missing archive")?;
    let base = read(first)?;
    for other in others {
        if read(other)? != base {
            return Err(format!(
                "same offset and sizes but different bytes in {first:?} and {other:?}"
            ));
        }
    }
    Ok(base)
}

#[cfg(test)]
mod tests;
