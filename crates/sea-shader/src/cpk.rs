//! Only the header and table of contents are needed to locate a stored file.

use std::io::{Read, Seek, SeekFrom};

#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub struct Entry {
    pub offset: u64,
    pub stored: u64,
    pub extracted: u64,
}

fn unmask(bytes: &mut [u8]) {
    let mut key = 0x5fu8;
    for b in bytes {
        *b ^= key;
        key = key.wrapping_mul(0x15);
    }
}

fn packet(
    file: &mut (impl Read + Seek),
    pos: u64,
    end: u64,
    tag: &[u8; 4],
) -> Result<Vec<u8>, String> {
    let mut header = [0; 16];
    file.seek(SeekFrom::Start(pos))
        .and_then(|_| file.read_exact(&mut header))
        .map_err(|e| e.to_string())?;
    let size = u64::from_le_bytes(header[8..].try_into().unwrap());
    if &header[..4] != tag
        || !(32..=64 * 1024 * 1024).contains(&size)
        || end.saturating_sub(pos) < size + 16
    {
        return Err("invalid CPK packet".into());
    }
    let mut data = vec![0; size as usize];
    file.read_exact(&mut data).map_err(|e| e.to_string())?;
    if !data.starts_with(b"@UTF") {
        unmask(&mut data);
    }
    if !data.starts_with(b"@UTF") || number(&data[4..8]) != size - 8 {
        return Err("invalid @UTF header".into());
    }
    Ok(data)
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |n, b| n << 8 | u64::from(*b))
}

fn string(strings: &[u8], index: u64) -> Option<&str> {
    let bytes = strings.get(usize::try_from(index).ok()?..)?;
    str::from_utf8(&bytes[..bytes.iter().take(4096).position(|&b| b == 0)?]).ok()
}

enum Field<'a> {
    Fixed(&'a [u8]),
    Row(std::ops::Range<usize>),
}

struct Table<'a> {
    strings: &'a [u8],
    rows: &'a [u8],
    width: usize,
    fields: std::collections::HashMap<&'a str, (u8, Field<'a>)>,
}

impl<'a> Table<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        // All three offsets count from just past the @UTF size.
        let body = data.get(8..)?;
        let rows = number(body.get(..4)?) as usize;
        let strings = number(body.get(4..8)?) as usize;
        let blobs = number(body.get(8..12)?) as usize;
        let mut schema = body.get(24..rows)?;
        let width = number(&body[18..20]) as usize;
        let count = number(&body[20..24]) as usize;
        let mut table = Self {
            strings: body.get(strings..blobs)?,
            rows: body.get(rows..strings)?,
            width,
            fields: Default::default(),
        };
        if width == 0 || count.checked_mul(width)? != table.rows.len() {
            return None;
        }
        let mut offset = 0;
        for _ in 0..number(&body[16..18]) {
            let column = schema.split_off(..5)?;
            let name = string(table.strings, number(&column[1..]))?;
            let kind = column[0] & 15;
            let size = match kind {
                0 | 1 => 1,
                2 | 3 => 2,
                4 | 5 | 8 | 10 => 4,
                6 | 7 | 9 | 11 => 8,
                _ => return None,
            };
            let field = match column[0] >> 4 {
                1 => Field::Fixed(&[0; 8][..size]),
                3 => Field::Fixed(schema.split_off(..size)?),
                5 => {
                    offset += size;
                    Field::Row(offset - size..offset)
                }
                _ => return None,
            };
            if table.fields.insert(name, (kind, field)).is_some() {
                return None;
            }
        }
        (offset == width).then_some(table)
    }

    fn get(&self, row: &[u8], key: &str, text: bool) -> Option<u64> {
        let (kind, field) = self.fields.get(key)?;
        if !matches!((text, *kind), (true, 10) | (false, 0..=7)) {
            return None;
        }
        Some(number(match field {
            Field::Fixed(bytes) => bytes,
            Field::Row(range) => row.get(range.clone())?,
        }))
    }

    fn text(&self, row: &[u8], key: &str) -> Option<&str> {
        string(self.strings, self.get(row, key, true)?)
    }
}

pub fn find(file: &mut (impl Read + Seek), path: &str) -> Result<Entry, String> {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let mut found = None;
    visit(
        file,
        |d, n| d == dir && n == name,
        |_, _, entry| {
            found = Some(entry);
            false
        },
    )?;
    found.ok_or_else(|| format!("{path} not found"))
}

/// Visit matching stored entries until the visitor returns false.
pub fn visit(
    file: &mut (impl Read + Seek),
    matches: impl Fn(&str, &str) -> bool,
    mut visitor: impl FnMut(&str, &str, Entry) -> bool,
) -> Result<(), String> {
    let end = file.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    let header = packet(file, 0, end, b"CPK ")?;
    let header = Table::read(&header).ok_or("invalid CPK header")?;
    let toc = header
        .get(header.rows, "TocOffset", false)
        .ok_or("missing TocOffset")?;
    let content = header
        .get(header.rows, "ContentOffset", false)
        .ok_or("missing ContentOffset")?;
    let data = packet(file, toc, end, b"TOC ")?;
    let table = Table::read(&data).ok_or("invalid CPK table of contents")?;
    for row in table.rows.chunks_exact(table.width) {
        let (Some(dir), Some(name)) = (table.text(row, "DirName"), table.text(row, "FileName"))
        else {
            continue;
        };
        if !matches(dir, name) {
            continue;
        }
        let field = |key| table.get(row, key, false).ok_or("invalid CPK entry");
        let offset = content
            .min(toc)
            .checked_add(field("FileOffset")?)
            .ok_or("invalid file offset")?;
        let stored = field("FileSize")?;
        let extracted = field("ExtractSize")?;
        if stored != extracted {
            let slash = if dir.is_empty() { "" } else { "/" };
            return Err(format!("{dir}{slash}{name} is compressed"));
        }
        if offset < content || offset.checked_add(stored).is_none_or(|n| n > end) {
            return Err("file outside archive".into());
        }
        if !visitor(
            dir,
            name,
            Entry {
                offset,
                stored,
                extracted,
            },
        ) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn table(tag: &[u8; 4], fields: &[(&str, u32)], masked: bool) -> Vec<u8> {
        let rows = 24 + 5 * fields.len();
        let strings = rows + 4 * fields.len();
        let mut names = b"dir\0file\0".to_vec();
        let mut body = vec![0; 24];
        body[..4].copy_from_slice(&(rows as u32).to_be_bytes());
        body[4..8].copy_from_slice(&(strings as u32).to_be_bytes());
        body[16..18].copy_from_slice(&(fields.len() as u16).to_be_bytes());
        body[18..20].copy_from_slice(&(4 * fields.len() as u16).to_be_bytes());
        body[23] = 1;
        for (name, _) in fields {
            body.push(if name.ends_with("Name") { 0x5a } else { 0x54 });
            body.extend((names.len() as u32).to_be_bytes());
            names.extend(name.as_bytes());
            names.push(0);
        }
        for (_, value) in fields {
            body.extend(value.to_be_bytes());
        }
        body.extend(names);
        let len = body.len() as u32;
        body[8..12].copy_from_slice(&len.to_be_bytes());
        let mut bytes = b"@UTF".to_vec();
        bytes.extend(len.to_be_bytes());
        bytes.extend(body);
        if masked {
            unmask(&mut bytes);
        }
        let mut packet = tag.to_vec();
        packet.extend([0; 4]);
        packet.extend((bytes.len() as u64).to_le_bytes());
        packet.extend(bytes);
        packet
    }

    #[test]
    fn stored_file_in_plain_or_masked_tables() {
        for masked in [true, false] {
            for extracted in [3, 4] {
                let mut archive = table(
                    b"CPK ",
                    &[("ContentOffset", 256), ("TocOffset", 512)],
                    masked,
                );
                archive.resize(512, 0);
                archive.extend(table(
                    b"TOC ",
                    &[
                        ("DirName", 0),
                        ("FileName", 4),
                        ("FileSize", 3),
                        ("ExtractSize", extracted),
                        ("FileOffset", 32),
                    ],
                    masked,
                ));
                let lookup = |data: &[u8]| find(&mut Cursor::new(data), "dir/file");
                if extracted != 3 {
                    assert!(lookup(&archive).unwrap_err().contains("compressed"));
                    continue;
                }
                assert_eq!(
                    lookup(&archive).unwrap(),
                    Entry {
                        offset: 288,
                        stored: 3,
                        extracted: 3
                    }
                );
                for i in 0..archive.len() {
                    assert!(lookup(&archive[..i]).is_err());
                    archive[i] ^= 255;
                    let _ = lookup(&archive);
                    archive[i] ^= 255;
                }
            }
        }
    }
}
