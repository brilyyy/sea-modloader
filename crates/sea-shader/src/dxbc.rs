//! The compiled shader's interface. Names borrow the container.

mod skeleton;

use crate::{LIMIT, Stage, checksum::checksum};

#[derive(Debug)]
pub struct Parameter<'a> {
    pub name: &'a str,
    pub index: u32,
    pub kind: u32,
    pub register: u32,
    pub mask: u8,
    pub used: u8,
}

#[derive(Debug)]
pub struct Binding<'a> {
    pub name: &'a str,
    pub kind: u32,
    pub sample: u32,
    pub dimension: u32,
    pub samples: u32,
    pub slot: u32,
    pub count: u32,
    pub size: u32,
}

impl Binding<'_> {
    pub fn prefix(&self) -> &'static str {
        match self.kind {
            0 => "cb",
            3 => "s",
            1 | 2 | 5 | 7 => "t",
            _ => "u",
        }
    }
}

pub struct Shader<'a> {
    reflection: &'a [u8],
    pub stage: Stage,
    pub model: u8,
    pub inputs: Vec<Parameter<'a>>,
    pub outputs: Vec<Parameter<'a>>,
    pub bindings: Vec<Binding<'a>>,
}

fn word(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(offset..)?.first_chunk()?))
}

fn name<'a>(data: &'a [u8], record: &[u8]) -> Option<&'a str> {
    let bytes = data.get(word(record, 0)? as usize..)?;
    let end = bytes.iter().take(4096).position(|&b| b == 0)?;
    str::from_utf8(bytes.get(..end)?)
        .ok()
        .filter(|s| !s.is_empty())
}

fn records<'a>(
    data: &'a [u8],
    table: &[u8],
    size: usize,
    header: usize,
) -> Option<std::slice::ChunksExact<'a, u8>> {
    let count = word(table, 0)? as usize;
    let start = word(table, 4)? as usize;
    if count > 256 || (count != 0 && start < header) {
        return None;
    }
    Some(data.get(start..)?.get(..count * size)?.chunks_exact(size))
}

fn signature(data: &[u8], output: bool) -> Option<Vec<Parameter<'_>>> {
    let mut params = Vec::new();
    for p in records(data, data, 24, 8)? {
        let mask = p[20];
        let kind = word(p, 12)?;
        if !(1..=15).contains(&mask) || p[21] > 15 || !(1..=3).contains(&kind) {
            return None;
        }
        // OSGN marks components never written. ISGN marks components read.
        let used = if output { mask & !p[21] } else { p[21] };
        if used & !mask != 0 {
            return None;
        }
        params.push(Parameter {
            name: name(data, p)?,
            index: word(p, 4)?,
            kind,
            register: word(p, 16)?,
            mask,
            used,
        });
    }
    Some(params)
}

fn bindings(data: &[u8]) -> Option<Vec<Binding<'_>>> {
    data.get(..28)?;
    let mut buffers = std::collections::HashMap::new();
    for b in records(data, data, 24, 28)? {
        if buffers.insert(name(data, b)?, word(b, 12)?).is_some() {
            return None;
        }
    }
    let mut result = Vec::new();
    for b in records(data, &data[8..], 32, 28)? {
        let name = name(data, b)?;
        let kind = word(b, 4)?;
        let slot = word(b, 20)?;
        let count = word(b, 24)?;
        if kind > 11 || count == 0 || slot.checked_add(count)? > 128 {
            return None;
        }
        let binding = Binding {
            name,
            kind,
            sample: word(b, 8)?,
            dimension: word(b, 12)?,
            samples: word(b, 16)?,
            slot,
            count,
            size: if kind == 0 { *buffers.get(name)? } else { 0 },
        };
        if result.iter().any(|other: &Binding| {
            other.prefix() == binding.prefix()
                && other.slot < slot + count
                && slot < other.slot + other.count
        }) {
            return None;
        }
        result.push(binding);
    }
    Some(result)
}

pub fn read(bytes: &[u8]) -> Result<Shader<'_>, String> {
    if bytes.len() > LIMIT {
        return Err("shader exceeds 1 MiB".into());
    }
    if !bytes.starts_with(b"DXBC")
        || word(bytes, 20) != Some(1)
        || word(bytes, 24) != Some(bytes.len() as u32)
        || bytes.len() < 32
    {
        return Err("invalid DXBC header or size".into());
    }
    if checksum(&bytes[20..]) != bytes[4..20] {
        return Err("wrong DXBC checksum".into());
    }
    let bad = "invalid DXBC chunk table";
    let count = word(bytes, 28).ok_or(bad)? as usize;
    let table = bytes[32..]
        .get(..count.checked_mul(4).ok_or(bad)?)
        .ok_or(bad)?;
    let mut offsets: Vec<_> = table
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b) as usize)
        .collect();
    offsets.sort_unstable();
    let mut next = 32 + table.len();
    let (mut code, mut inputs, mut outputs, mut reflection) = (None, None, None, None);
    for offset in offsets {
        if offset != next {
            return Err(bad.into());
        }
        let chunk = bytes.get(offset..).ok_or(bad)?;
        let size = word(chunk, 4).ok_or(bad)? as usize;
        let data = chunk[8..].get(..size).ok_or(bad)?;
        next += 8 + size;
        let slot = match &chunk[..4] {
            b"SHEX" | b"SHDR" => &mut code,
            b"ISGN" => &mut inputs,
            b"OSGN" => &mut outputs,
            b"RDEF" => &mut reflection,
            _ => continue,
        };
        if slot.replace(data).is_some() {
            return Err("duplicate DXBC chunk".into());
        }
    }
    if next != bytes.len() {
        return Err(bad.into());
    }
    let code = code.ok_or("missing SHEX or SHDR")?;
    let token = word(code, 0).ok_or("missing shader model")?;
    if code.len() < 12
        || !code.len().is_multiple_of(4)
        || word(code, 4) != Some((code.len() / 4) as u32)
    {
        return Err("invalid shader program size".into());
    }
    let stage = match token >> 16 {
        0 => Stage::Ps,
        1 => Stage::Vs,
        _ => return Err("expected a vertex or pixel shader".into()),
    };
    if !matches!(token & 0xffff, 0x40 | 0x41 | 0x50) {
        return Err("expected shader model 4.0, 4.1 or 5.0".into());
    }
    let reflection = reflection.ok_or("missing RDEF, compile without stripping reflection")?;
    Ok(Shader {
        reflection,
        stage,
        model: token as u8,
        inputs: signature(inputs.ok_or("missing ISGN")?, false).ok_or("invalid ISGN")?,
        outputs: signature(outputs.ok_or("missing OSGN")?, true).ok_or("invalid OSGN")?,
        bindings: bindings(reflection).ok_or("invalid RDEF bindings")?,
    })
}
