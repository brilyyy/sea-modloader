use super::*;
use std::collections::{BTreeMap, HashMap};

/// AFP numeric fields are already big endian on disk. Track the BSI widths
/// alongside the bytes so opaque tags and code can be copied verbatim.
#[derive(Default)]
pub(super) struct Data {
    pub bytes: Vec<u8>,
    pub widths: Vec<u8>,
}

impl Data {
    fn read(bytes: &[u8], bsi: &[u8]) -> Result<Self> {
        let mut widths = vec![0; bytes.len()];
        let mut p = 0;
        for &pair in bsi.as_chunks::<2>().0 {
            let w = u16::from_le_bytes(pair) as usize;
            if w == 0 {
                return Ok(Self {
                    bytes: bytes.to_vec(),
                    widths,
                });
            }
            let kind = w >> 13;
            let count = (w >> 7) & 63;
            p += (w & 127) * 2;
            if kind == 0 {
                p += count * 256;
            } else {
                if kind > 3 {
                    return Err("invalid BSI width".into());
                }
                let n = 1 << kind;
                for _ in 0..=count {
                    widths.get_mut(p..p + n).ok_or("BSI outside movie")?[0] = n as u8;
                    p += n;
                }
            }
            if p > bytes.len() {
                return Err("invalid BSI skip".into());
            }
        }
        Err("missing BSI terminator".into())
    }

    pub fn bsi(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut end = 0;
        let mut p = 0;
        while p < self.widths.len() {
            let n = self.widths[p] as usize;
            if n == 0 {
                p += 1;
                continue;
            }
            let mut gap = p - end;
            if gap % 2 != 0 {
                return Err("unaligned BSI field".into());
            }
            while gap >= 256 {
                let skip = (gap >> 8).min(63) * 256 + (gap & 255);
                out.extend(((skip / 2) as u16).to_le_bytes());
                gap -= skip;
            }
            let start = p;
            p += n;
            while p - start < 64 * n && self.widths.get(p) == Some(&(n as u8)) {
                p += n
            }
            let word = (n.ilog2() as usize) << 13 | ((p - start) / n - 1) << 7 | (gap / 2);
            out.extend((word as u16).to_le_bytes());
            end = p;
        }
        out.extend([0, 0]);
        Ok(out)
    }

    fn half(&self, p: usize) -> Result<u16> {
        if self.widths.get(p) != Some(&2) {
            return Err("expected AFP halfword".into());
        }
        Ok(u16::from_be_bytes(array(&self.bytes, p)?))
    }
    fn word(&self, p: usize) -> Result<usize> {
        if self.widths.get(p) != Some(&4) {
            return Err("expected AFP word".into());
        }
        be(&self.bytes, p)
    }
    pub fn push(&mut self, bytes: &[u8]) {
        self.widths.push(bytes.len() as u8);
        self.widths.resize(self.bytes.len() + bytes.len(), 0);
        self.bytes.extend(bytes);
    }
    fn copy(&mut self, src: &Self, start: usize, end: usize) {
        self.bytes.extend_from_slice(&src.bytes[start..end]);
        self.widths.extend_from_slice(&src.widths[start..end]);
    }
}

pub(super) struct Movie {
    pub name: String,
    data: Data,
    strings: Vec<u8>,
    pub clips: Vec<Clip>,
    sprites: Vec<(usize, usize)>,
}

pub(super) struct Clip {
    pub id: u16,
    pub class: String,
    pub places: Vec<Place>,
}

pub(super) struct Place {
    pub key: (u16, u16),
    name: u16,
    start: usize,
    end: usize,
    flags: usize,
    matrix: usize,
    pub pos: [i32; 2],
    pub scale: [f64; 2],
    pub rotation: [f64; 2],
}

impl Movie {
    pub fn read(name: String, bytes: &[u8], bsi: &[u8]) -> Result<Self> {
        let data = Data::read(bytes, bsi)?;
        let d = &data;
        let root = d.word(36)?;
        let so = d.word(48)?;
        let count = d.half(66)? as usize;
        let code = d.word(60)?;
        if d.word(0)? >> 8 != 0xc1d0b2
            || d.word(4)? != bytes.len()
            || d.half(8)? != 512
            || d.word(12)? != 59
            || d.half(32)? != 0
            || d.half(34)? != 0
            || d.word(40)? != 64
            || d.word(44)? != 64
            || d.word(56)? != 64
            || d.half(64)? != 0
            || so > bytes.len()
            || d.word(52)? != bytes.len() - so
            || code != (68 + 4 * count).next_multiple_of(8)
            || d.word(code)? != 1
            || root > so
            || d.word(code + 8)? > root
            || (code + 8 + d.word(code + 8)?).next_multiple_of(4) != root
        {
            return Err("invalid AFP header".into());
        }
        let strings = bytes[so..]
            .iter()
            .enumerate()
            .map(|(i, b)| b.wrapping_sub(128).wrapping_sub(i as u8))
            .collect();
        let mut classes = HashMap::new();
        for i in 0..count {
            classes.insert(d.half(68 + i * 4)?, d.half(70 + i * 4)?);
        }
        let mut movie = Self {
            name,
            data,
            strings,
            clips: vec![],
            sprites: vec![],
        };
        movie.clip(root, so, 0, 0, &classes)?;
        Ok(movie)
    }

    #[cfg(test)]
    pub fn raw(&self, p: &Place) -> &[u8] {
        &self.data.bytes[p.start - 4..p.end]
    }

    pub fn name_of(&self, place: &Place) -> &str {
        string(&self.strings, place.name as usize).unwrap_or_default()
    }

    fn clip(
        &mut self,
        b: usize,
        end: usize,
        id: u16,
        level: u8,
        classes: &HashMap<u16, u16>,
    ) -> Result<()> {
        if level >= 32 || self.clips.len() >= 65536 {
            return Err("too many nested clips".into());
        }
        let d = &self.data;
        let h = match d.half(b)? {
            0 => 24,
            1 if d.word(b + 28)? == 32 && d.word(b + 24)? <= end / 4 => 32 + 4 * d.word(b + 24)?,
            _ => return Err("invalid clip".into()),
        };
        let frames = h + 4 * d.half(b + 2)? as usize;
        let frame_count = d.word(b + 4)?;
        if frame_count > end / 4 {
            return Err("invalid frame count".into());
        }
        let tags = frames + 4 * frame_count;
        let count = d.word(b + 8)?;
        let mut p = b + tags;
        if d.word(b + 12)? != h
            || d.word(b + 16)? != frames
            || d.word(b + 20)? != tags
            || p > end
            || count > (end - p) / 4
        {
            return Err("invalid clip offsets".into());
        }
        let index = self.clips.len();
        let class = match classes.get(&id) {
            Some(&off) => string(&self.strings, off as usize)?.to_owned(),
            None => String::new(),
        };
        self.clips.push(Clip {
            id,
            class,
            places: vec![],
        });
        for _ in 0..count {
            let d = &self.data;
            let tag = d.word(p)?;
            let start = p + 4;
            let stop = start + (tag & 0x3fffff);
            p = stop.next_multiple_of(4);
            if p > end {
                return Err("tag outside clip".into());
            }
            match tag >> 22 {
                0x79 => {
                    if stop < start + 8 || d.half(start)? != 1 || d.word(start + 4)? != 8 {
                        return Err("invalid sprite".into());
                    }
                    let child = d.half(start + 2)?;
                    self.sprites.push((start - 4, stop));
                    self.clip(start + 8, stop, child, level + 1, classes)?;
                }
                0x7f => {
                    // One shipped place has an unknown layout. Preserve it like an unknown tag.
                    if let Ok(place) = Place::read(d, start, stop) {
                        self.clips[index].places.push(place)
                    }
                }
                _ => {}
            }
        }
        if p != end {
            return Err("wrong clip length".into());
        }
        Ok(())
    }

    pub fn build(&self, changes: &BTreeMap<usize, Changes>) -> Result<Data> {
        let mut out = Data::default();
        let mut cursor = 0;
        let mut shifts = BTreeMap::new();
        for (&start, change) in changes {
            let place = change.place;
            out.copy(&self.data, cursor, start - 4);
            place.write(&self.data, &mut out, change)?;
            cursor = place.end;
            shifts.insert(cursor, out.bytes.len() as isize - cursor as isize);
        }
        out.copy(&self.data, cursor, self.data.bytes.len());
        let offset = |p: usize| {
            let shift = shifts.range(..=p).next_back().map_or(0, |(_, v)| *v);
            p.checked_add_signed(shift).ok_or("invalid movie offset")
        };
        for &(p, end) in &self.sprites {
            let len = offset(end)?
                .checked_sub(offset(p)? + 4)
                .ok_or("invalid sprite size")?;
            if len >= 1 << 22 {
                return Err("sprite too large".into());
            }
            put(&mut out.bytes, offset(p)?, 0x79 << 22 | len)?;
        }
        let len = out.bytes.len();
        put(&mut out.bytes, 4, len)?;
        put(&mut out.bytes, 48, offset(self.data.word(48)?)?)?;
        Ok(out)
    }
}

pub(super) struct Changes<'a> {
    pub place: &'a Place,
    pub movement: Option<[f64; 2]>,
    pub scale: Option<[f64; 2]>,
}

impl Place {
    pub fn editable(&self) -> bool {
        self.flags & 1 == 0 || self.flags & 4 != 0
    }
    pub fn start(&self) -> usize {
        self.start
    }

    fn read(d: &Data, start: usize, end: usize) -> Result<Self> {
        let flags = d.word(start)?;
        if flags & !0x42e7f7f != 0 || flags & 0x40100 == 0x40100 || flags & 0x80200 == 0x80200 {
            return Err("unknown place layout".into());
        }
        let key = (d.half(start + 4)?, d.half(start + 6)?);
        let mut p = start + 8;
        let mut name = 0;
        for bit in [2, 16, 32, 64] {
            if flags & bit != 0 {
                let value = d.half(p)?;
                if bit == 32 {
                    name = value
                }
                p += 2;
            }
        }
        if flags & 0x20000 != 0 {
            p += 1
        }
        p = p.next_multiple_of(4);
        let matrix = p;
        let mut scale = [1.; 2];
        let mut rotation = [0.; 2];
        let mut pos = [0; 2];
        for bit in [
            0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x40000, 0x80000,
        ] {
            if flags & bit == 0 {
                continue;
            }
            match bit {
                0x100 | 0x200 | 0x400 => {
                    let pair = [d.word(p)? as i32, d.word(p + 4)? as i32];
                    match bit {
                        0x100 => scale = pair.map(|v| v as f64 / 1024.),
                        0x200 => rotation = pair.map(|v| v as f64 / 1024.),
                        _ => pos = pair,
                    }
                    p += 8;
                }
                0x800 | 0x1000 => p += 8,
                0x2000 | 0x4000 => p += 4,
                _ => {
                    let pair = [d.half(p)?, d.half(p + 2)?].map(|v| v as i16 as f64 / 32768.);
                    if bit == 0x40000 {
                        scale = pair
                    } else {
                        rotation = pair
                    }
                    p += 4;
                }
            }
        }
        if p != end {
            return Err("bad place length".into());
        }
        Ok(Self {
            key,
            name,
            start,
            end,
            flags,
            matrix,
            pos,
            scale,
            rotation,
        })
    }

    fn write(&self, d: &Data, out: &mut Data, change: &Changes) -> Result<()> {
        let header = out.bytes.len();
        out.copy(d, self.start - 4, self.matrix);
        let mut flags = self.flags | 4;
        let mut scale = self.scale;
        let mut rot = self.rotation;
        if let Some([x, y]) = change.scale {
            flags &= !0xc0300;
            for (pair, bit) in [(&mut scale, 0x100), (&mut rot, 0x200)] {
                if bit == 0x200 && self.flags & 0x80200 == 0 {
                    continue;
                }
                pair[0] *= x;
                pair[1] *= y;
                flags |= if pair.iter().all(|v| (-1.0..1.0).contains(v)) {
                    bit << 10
                } else {
                    bit
                };
            }
        }
        if change.movement.is_some() {
            flags |= 0x400
        }
        let integer =
            |v: f64| i32::try_from(v.round_ties_even() as i64).map_err(|_| "matrix overflow");
        for (pair, bit) in [(scale, 0x100), (rot, 0x200)] {
            if flags & bit != 0 {
                for v in pair {
                    out.push(&integer(v * 1024.)?.to_be_bytes())
                }
            }
        }
        if flags & 0x400 != 0 {
            for (old, delta) in self
                .pos
                .into_iter()
                .zip(change.movement.unwrap_or_default())
            {
                let value = old
                    .checked_add(integer(delta * 20.)?)
                    .ok_or("position overflow")?;
                out.push(&value.to_be_bytes());
            }
        }
        let colours = self.matrix + 8 * (self.flags & 0x700).count_ones() as usize;
        out.copy(
            d,
            colours,
            self.end - 4 * (self.flags & 0xc0000).count_ones() as usize,
        );
        for (pair, bit) in [(scale, 0x40000), (rot, 0x80000)] {
            if flags & bit != 0 {
                for v in pair {
                    out.push(&((v * 32768.).round_ties_even() as i16).to_be_bytes())
                }
            }
        }
        let len = out.bytes.len() - header - 4;
        put(&mut out.bytes, header, 0x7f << 22 | len)?;
        put(&mut out.bytes, header + 4, flags)
    }
}
