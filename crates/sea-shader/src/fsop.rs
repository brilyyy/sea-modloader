//! The shader pairs in one .fsop, in file order.

use crate::{LIMIT, Pair};
use std::collections::HashSet;

// Bound the number of allocations even in packs full of empty stages.
const MAX_PAIRS: usize = 65_536;

pub struct Shader {
    pub name: String,
    pub vs: Vec<u8>,
    pub ps: Vec<u8>,
}

impl Shader {
    pub fn pair(&self) -> Pair<'_> {
        (&self.vs, &self.ps)
    }
}

fn half(data: &mut &[u8]) -> Result<Vec<u8>, String> {
    let len = u32::from_le_bytes(
        data.split_off(..4)
            .ok_or("missing shader size")?
            .try_into()
            .unwrap(),
    ) as usize;
    if len > LIMIT {
        return Err("shader exceeds 1 MiB".into());
    }
    Ok(data
        .split_off(..len)
        .ok_or("truncated shader")?
        .iter()
        .map(|b| b ^ 0x9c)
        .collect())
}

pub fn read(mut data: &[u8]) -> Result<Vec<Shader>, String> {
    let mut shaders = Vec::new();
    let mut names = HashSet::new();
    while let Some((&len, rest)) = data.split_first() {
        if shaders.len() == MAX_PAIRS {
            return Err("too many shader pairs".into());
        }
        data = rest;
        let name = data
            .split_off(..len as usize)
            .and_then(|b| b.strip_suffix(&[0]))
            .and_then(|b| str::from_utf8(b).ok())
            .ok_or("invalid shader name")?;
        if name.is_empty() || name.contains('\0') || !names.insert(name) {
            return Err("empty or duplicate shader name".into());
        }
        shaders.push(Shader {
            name: name.into(),
            vs: half(&mut data)?,
            ps: half(&mut data)?,
        });
    }
    if shaders.is_empty() {
        return Err("empty shader pack".into());
    }
    Ok(shaders)
}

pub fn write(shaders: &[Shader]) -> Result<Vec<u8>, String> {
    if shaders.is_empty() || shaders.len() > MAX_PAIRS {
        return Err("invalid shader count".into());
    }
    let mut names = HashSet::new();
    let mut out = Vec::new();
    for shader in shaders {
        let name = &shader.name;
        if name.is_empty() || name.contains('\0') || name.len() >= 255 || !names.insert(name) {
            return Err("invalid shader name".into());
        }
        out.push(name.len() as u8 + 1);
        out.extend(name.as_bytes());
        out.push(0);
        for bytes in [&shader.vs, &shader.ps] {
            if bytes.len() > LIMIT {
                return Err("shader exceeds 1 MiB".into());
            }
            out.extend((bytes.len() as u32).to_le_bytes());
            out.extend(bytes.iter().map(|b| b ^ 0x9c));
        }
    }
    Ok(out)
}
