use super::*;
use miniz_oxide::{deflate::compress_to_vec_zlib, inflate::decompress_to_vec_zlib_with_limit};
use std::borrow::Cow;

fn le(b: &[u8], p: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(array(b, p)?) as usize)
}

pub(super) fn unpack(base: &[u8]) -> Result<Cow<'_, [u8]>> {
    if base.get(3..8) != Some(b"WESYS") {
        if base.len() > LIMIT {
            return Err("menu exceeds 64 MiB".into());
        }
        return Ok(Cow::Borrowed(base));
    }
    let size = le(base, 12)?;
    if size > LIMIT || le(base, 8)? != base.len() - 16 {
        return Err("invalid WESYS size".into());
    }
    let data =
        decompress_to_vec_zlib_with_limit(&base[16..], size).map_err(|_| "invalid WESYS stream")?;
    if data.len() != size {
        return Err("wrong unpacked size".into());
    }
    Ok(Cow::Owned(data))
}

pub(super) fn wrap(base: &[u8], data: Vec<u8>) -> Vec<u8> {
    if base.get(3..8) != Some(b"WESYS") {
        return data;
    }
    let mut out = base[..8].to_vec();
    let packed = compress_to_vec_zlib(&data, if base.get(17) == Some(&0xda) { 9 } else { 6 });
    out.extend((packed.len() as u32).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(packed);
    out
}

pub(super) struct Menu<'a> {
    prefix: &'a [u8],
    t: &'a [u8],
    padding: &'a [u8],
    pub movies: Vec<Movie>,
    afp: usize,
    shapes: usize,
    bsi: usize,
    tail: usize,
}

fn pointer(t: &[u8], p: usize) -> Result<usize> {
    let off = be(t, p)?;
    if off > t.len() {
        return Err("TXP2 offset outside file".into());
    }
    Ok(off)
}
fn entry(t: &[u8], p: usize) -> Result<(usize, &[u8])> {
    let off = pointer(t, p + 8)?;
    let data = t[off..].get(..be(t, p + 4)?).ok_or("invalid TXP2 entry")?;
    Ok((off, data))
}

impl<'a> Menu<'a> {
    pub fn read(d: &'a [u8]) -> Result<Self> {
        // Menu TXP2 directories contain a single APK.
        let off = le(d, 8)?;
        let size = le(d, 12)?;
        if le(d, 0)? != 1 || le(d, 4)? != 8 || off < 20 || off > d.len() || size > d.len() - off {
            return Err("invalid menu directory".into());
        }
        let prefix = &d[..off];
        let name = le(d, 16)?;
        if name != 0 {
            string(prefix, name)?;
        }
        let t = &d[off..off + size];
        if !t.starts_with(b"TXP2")
            || be(t, 16)? != 108
            || be(t, 20)? != 0x37fdf
            || be(t, 48)? != 0
            || be(t, 60)? != 0
        {
            return Err("unsupported TXP2".into());
        }
        let count = be(t, 76)?;
        let afp = pointer(t, 80)?;
        let shapes = pointer(t, 92)?;
        let bsi = pointer(t, 104)?;
        if count > 65536 || afp + 12 * count > shapes || shapes > bsi || bsi + 12 * count > t.len()
        {
            return Err("invalid movie tables".into());
        }
        let mut tail = bsi + 12 * count;
        let mut end = afp + 12 * count;
        let mut movies = vec![];
        for i in 0..count {
            let row = afp + 12 * i;
            let name = string(t, pointer(t, row)?)?;
            let (p, bytes) = entry(t, row)?;
            let (q, widths) = entry(t, bsi + 12 * i)?;
            if p < end || p + bytes.len() > shapes || q != tail {
                return Err("overlapping movies".into());
            }
            end = p + bytes.len();
            tail = (q + widths.len()).next_multiple_of(4);
            movies.push(Movie::read(name.to_owned(), bytes, widths)?);
        }
        if tail > t.len() {
            return Err("invalid BSI padding".into());
        }
        Ok(Self {
            prefix,
            t,
            padding: &d[off + size..],
            movies,
            afp,
            shapes,
            bsi,
            tail,
        })
    }

    pub fn build(&self, changes: &[BTreeMap<usize, Changes>]) -> Result<Vec<u8>> {
        let t = self.t;
        let mut out = self.prefix.to_vec();
        let base = out.len();
        let mut codes = vec![];
        let mut old = self.afp + self.movies.len() * 12;
        out.extend_from_slice(&t[..old]);
        for (i, m) in self.movies.iter().enumerate() {
            let row = self.afp + i * 12;
            let (p, bytes) = entry(t, row)?;
            out.extend_from_slice(&t[old..p]);
            old = p + bytes.len();
            let data = m.build(&changes[i])?;
            let pos = out.len() - base;
            put(&mut out, base + row + 8, pos)?;
            put(&mut out, base + row + 4, data.bytes.len())?;
            codes.push(data.bsi()?);
            out.extend(data.bytes);
            if out.len() > LIMIT {
                return Err("menu exceeds 64 MiB".into());
            }
        }
        // Tables between the movies and BSI move together. Only texture
        // payloads after the BSI also move by the change in BSI length.
        out.extend_from_slice(&t[old..self.bsi + 12 * codes.len()]);
        let bsi = out.len() - base - 12 * codes.len();
        for (i, code) in codes.iter().enumerate() {
            let row = base + bsi + 12 * i;
            let pos = out.len() - base;
            put(&mut out, row + 8, pos)?;
            put(&mut out, row + 4, code.len())?;
            out.extend(code);
            out.resize(base + (out.len() - base).next_multiple_of(4), 0);
        }
        let tail = out.len() - base;
        out.extend_from_slice(&t[self.tail..]);
        if out.len() > LIMIT {
            return Err("menu exceeds 64 MiB".into());
        }
        let size = out.len() - base;
        out[12..16].copy_from_slice(&(size as u32).to_le_bytes());
        if size == t.len() || !(base + t.len() + self.padding.len()).is_multiple_of(16) {
            out.extend_from_slice(self.padding);
        } else if !self.padding.is_empty() {
            out.resize(out.len().next_multiple_of(16), 0)
        }
        if out.len() > LIMIT {
            return Err("menu exceeds 64 MiB".into());
        }
        let buf = &mut out[base..];
        if size != t.len() {
            put(buf, 12, size)?
        }
        let relocate = |p: usize| {
            if p >= self.tail && self.tail > self.bsi {
                tail + (p - self.tail)
            } else if p >= self.shapes {
                bsi - (self.bsi - self.shapes) + (p - self.shapes)
            } else {
                p
            }
        };
        let patch = |buf: &mut [u8], p: usize| put(buf, relocate(p), relocate(pointer(t, p)?));
        for p in [28, 32, 40, 44, 52, 56, 64, 68, 72, 80, 84, 92, 96, 100, 104] {
            patch(buf, p)?
        }
        patch(buf, pointer(t, 100)? + 8)?;
        for field in [24, 36, 48, 60, 76, 88] {
            let count = be(t, field)?;
            let table = pointer(t, field + 4)?;
            let map = pointer(t, field + 8)?;
            let names = pointer(t, map + 24)?;
            if count > (t.len() - names) / 12
                || be(t, map)? != 0x4e414d50
                || be(t, map + 16)? != count
            {
                return Err("invalid name map".into());
            }
            patch(buf, map + 24)?;
            for i in 0..count {
                patch(buf, names + 12 * i + 8)?;
                if field != 36 {
                    let row = table + 12 * i;
                    patch(buf, row)?;
                    if field != 76 {
                        entry(t, row)?;
                        patch(buf, row + 8)?
                    }
                }
            }
        }
        Ok(out)
    }
}
