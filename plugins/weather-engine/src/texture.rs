//! Our own textures of rain and snow, served only when asked for, made from numbers: one flat light colour, the picture in the
//! alpha. Written as the game's `FTEX`, each with the format and header of the file it replaces.

use crate::chance;
use std::f32::consts::TAU;

/// One texture's numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Streaks {
    /// The grey of the streaks, 0 to 255; a little blue is added.
    pub colour: u8,
    /// The part of the pixels that the streaks cover, 0 to 1.
    pub share: f64,
    /// The mean length of a streak in pixels.
    pub length: u32,
}

/// The snow's flakes: a sheet of 4 by 4 of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flakes {
    pub colour: u8,
    /// The radius a flake's grains lie in, pixels of its cell of 64.
    pub size: f64,
    /// Grains a flake is made of.
    pub grains: u32,
}

/// The snow on the lens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flecks {
    pub colour: u8,
    /// The part of the pixels that the flecks cover, 0 to 1.
    pub share: f64,
    /// The radius of a fleck, pixels.
    pub size: f64,
    /// The part of the flecks that are slanted strokes, 0 to 1.
    pub strokes: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Texture {
    /// The falling rain.
    Drops(Streaks),
    /// The rain on the lens.
    Lens(Streaks),
    Flakes(Flakes),
    Flecks(Flecks),
}

/// The header of a file of the game, and its size.
struct Header {
    version: f32,
    /// 3 is `DXT3`, 4 is `DXT5`.
    format: u16,
    flags: u16,
    kind: u32,
    side: usize,
    mips: usize,
}

macro_rules! folder {
    ($name:literal) => {
        concat!("Asset/model/bg/common/effect/texture/#windx11/", $name)
    };
}

pub const SIZE: usize = 1024;
/// The snow's sheet, and one of its 4 by 4 cells.
const SHEET: usize = 256;
const CELL: usize = SHEET / 4;
/// The most the flecks on the lens cover the picture: the ball stays easy to see.
const FLECK: f32 = 110.0;
/// What one zlib stream of the file holds.
const CHUNK: usize = 16_384;

impl Texture {
    /// The key the game asks for.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Drops(_) => folder!("tex_rain_particle_00.ftex"),
            Self::Lens(_) => folder!("tex_rain_screen_00.ftex"),
            Self::Flakes(_) => folder!("tex_snow01_alp.ftex"),
            Self::Flecks(_) => folder!("tex_snow_screen_00.ftex"),
        }
    }

    /// The file.
    pub fn bytes(&self) -> Vec<u8> {
        let header = |version, format, flags, kind, side, mips| Header {
            version,
            format,
            flags,
            kind,
            side,
            mips,
        };
        let (header, grey, image) = match *self {
            Self::Drops(s) => (header(2.03, 3, 0x11, 3, SIZE, 11), s.colour, alpha(s, 0)),
            Self::Lens(s) => (header(2.04, 3, 0x11, 1, SIZE, 11), s.colour, alpha(s, 1)),
            Self::Flakes(f) => (header(2.04, 4, 0x111, 3, SHEET, 5), f.colour, sheet(f)),
            Self::Flecks(f) => (header(2.04, 4, 0x111, 1, SIZE, 9), f.colour, flecks(f)),
        };
        ftex(header, colour(grey), image)
    }
}

/// A soft round spot of radius `rx` by `ry`, added at its brightest; the picture goes round.
fn spot(out: &mut [u8], side: usize, (x, y): (f32, f32), (rx, ry): (f32, f32), peak: f32) -> usize {
    let mut covered = 0;
    for py in (y - ry).floor() as isize..=(y + ry).ceil() as isize {
        for px in (x - rx).floor() as isize..=(x + rx).ceil() as isize {
            let (dx, dy) = ((px as f32 - x) / rx, (py as f32 - y) / ry);
            let value = (peak * (1.0 - dx * dx - dy * dy).max(0.0).sqrt()) as u8;
            let at = py.rem_euclid(side as isize) as usize * side
                + px.rem_euclid(side as isize) as usize;
            covered += usize::from(out[at] <= 8 && value > 8);
            out[at] = out[at].max(value);
        }
    }
    covered
}

/// The same numbers for the same texture each time.
fn dice(seed: u32) -> impl FnMut() -> f32 {
    let mut n = 0;
    move || {
        n += 1;
        chance(seed, n)
    }
}

/// The alpha of the sheet: each cell one flake of uneven grains, with clear space around it.
pub fn sheet(flakes: Flakes) -> Vec<u8> {
    let mut out = vec![0u8; SHEET * SHEET];
    let mut dice = dice(0x666c_616b);
    let grains = flakes.grains.max(1);
    let most = flakes.size.clamp(1.0, 20.0) as f32;
    // The more grains, the smaller each.
    let grain = most / (grains as f32).sqrt() * 1.1;
    for cell in 0..16 {
        let centre = |i: usize| (i * CELL + CELL / 2) as f32;
        let (cx, cy) = (centre(cell % 4), centre(cell / 4));
        for n in 0..grains {
            // The first one in the middle, the others around it.
            let (way, far) = (TAU * dice(), if n == 0 { 0.0 } else { most * dice() });
            let radius = (grain * (0.6 + 0.6 * dice())).min(CELL as f32 / 2.0 - 6.0);
            // So that the grain and four clear pixels stay inside the cell.
            let room = CELL as f32 / 2.0 - 4.0 - radius * 1.25;
            let far = far.min(room.max(0.0));
            let squash = 0.75 + 0.5 * dice();
            let at = (cx + far * way.cos(), cy + far * way.sin());
            let size = (radius * squash, radius * (2.0 - squash));
            spot(&mut out, SHEET, at, size, 170.0 + 85.0 * dice());
        }
    }
    out
}

/// The alpha of the lens: faint round flecks, and strokes slanted as if driven by wind.
pub fn flecks(flecks: Flecks) -> Vec<u8> {
    let mut out = vec![0u8; SIZE * SIZE];
    let wanted = (flecks.share.clamp(0.0, 1.0) * out.len() as f64) as usize;
    let mut covered = 0;
    let mut dice = dice(0x666c_656b);
    let size = flecks.size.clamp(1.0, 32.0) as f32;
    for _ in 0..400_000 {
        if covered >= wanted {
            break;
        }
        let (x, y) = (dice() * SIZE as f32, dice() * SIZE as f32);
        let radius = size * (0.6 + 0.8 * dice());
        let peak = FLECK * (0.5 + 0.5 * dice());
        if f64::from(dice()) < flecks.strokes {
            for step in 0..8 {
                let t = step as f32 * radius * 0.6;
                let at = (x + 0.5 * t, y + t);
                covered += spot(&mut out, SIZE, at, (radius * 0.6, radius * 0.8), peak);
            }
        } else {
            covered += spot(&mut out, SIZE, (x, y), (radius, radius), peak);
        }
    }
    out
}

/// The alpha of the first mip. The same numbers give the same picture. It tiles both ways, but for the
/// drops no streak crosses the top or bottom: each drop's quad would show a cut there.
pub fn alpha(streaks: Streaks, layer: u32) -> Vec<u8> {
    let mut out = vec![0u8; SIZE * SIZE];
    let wanted = (streaks.share.clamp(0.0, 1.0) * out.len() as f64) as usize;
    let mut covered = 0;
    let mut n = 0;
    let mut dice = || {
        n += 1;
        chance(0x7261_696e + layer, n)
    };
    // A bound for a share the streaks cannot reach.
    for _ in 0..400_000 {
        if covered >= wanted {
            break;
        }
        let (x, y) = (dice(), dice());
        let length = ((streaks.length as f32 * (0.5 + dice())) as usize).clamp(2, SIZE);
        let rows = if layer == 0 { SIZE - length + 1 } else { SIZE };
        let (x, y) = ((x * SIZE as f32) as usize, (y * rows as f32) as usize);
        let width = if dice() < 0.2 { 2 } else { 1 };
        let opacity = 0.35 + 0.65 * dice();
        for j in 0..length {
            // The ends fade out.
            let end = j.min(length - 1 - j) as f32 / (0.3 * length as f32);
            let along = opacity * (0.1 + 0.9 * end.min(1.0));
            for i in 0..width {
                // The second pixel is softer.
                let side = if i == 1 { 0.5 } else { 1.0 };
                let value = (255.0 * along * side) as u8;
                let pixel = &mut out[(y + j) % SIZE * SIZE + (x + i) % SIZE];
                covered += usize::from(*pixel <= 8 && value > 8);
                *pixel = (*pixel).max(value);
            }
        }
    }
    out
}

/// The next smaller mip, the mean of each four.
fn half(image: &[u8], side: usize) -> Vec<u8> {
    let small = side / 2;
    (0..small * small)
        .map(|at| {
            let (x, y) = (at % small * 2, at / small * 2);
            let four = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
            let sum: u32 = four
                .iter()
                .map(|&(x, y)| u32::from(image[y * side + x]))
                .sum();
            ((sum + 2) / 4) as u8
        })
        .collect()
}

/// The 8 bytes of alpha of 4 by 4 pixels: `DXT3` has 4 bits each, `DXT5` the two ends and 3 bits each.
fn packed(values: [u8; 16], format: u16) -> [u8; 8] {
    if format == 3 {
        let bits = values.iter().enumerate().fold(0u64, |bits, (k, &v)| {
            bits | ((u64::from(v) * 15 + 127) / 255) << (4 * k)
        });
        return bits.to_le_bytes();
    }
    let (low, high) = values
        .iter()
        .fold((255, 0), |(l, h), &v| (v.min(l), v.max(h)));
    let step = |i: u32| {
        // The two ends, then six between them from the higher one.
        let weight = match i {
            0 => 0,
            1 => 7,
            i => i - 1,
        };
        (u32::from(high) * (7 - weight) + u32::from(low) * weight) / 7
    };
    let mut bits = 0u64;
    if high > low {
        for (k, &v) in values.iter().enumerate() {
            let best = (0..8).min_by_key(|&i| step(i).abs_diff(v.into()));
            bits |= u64::from(best.unwrap_or(0)) << (3 * k);
        }
    }
    let mut out = (bits << 16).to_le_bytes();
    (out[0], out[1]) = (high, low);
    out
}

/// Per 4 by 4 pixels the alpha, then the colour block, here one colour.
fn blocks(alpha: &[u8], side: usize, colour: u16, format: u16) -> Vec<u8> {
    let count = side.div_ceil(4);
    let mut out = Vec::with_capacity(count * count * 16);
    for block in 0..count * count {
        let values = std::array::from_fn(|k| {
            let (x, y) = (block % count * 4 + k % 4, block / count * 4 + k / 4);
            // Outside a mip of less than 4 pixels, its edge.
            alpha[y.min(side - 1) * side + x.min(side - 1)]
        });
        out.extend(packed(values, format));
        out.extend(colour.to_le_bytes());
        out.extend(colour.to_le_bytes());
        out.extend([0; 4]);
    }
    out
}

/// `RGB565` of a grey with a little blue.
fn colour(grey: u8) -> u16 {
    let grey = u16::from(grey);
    let (r, g, b) = (
        grey.saturating_sub(8),
        grey.saturating_sub(3),
        (grey + 8).min(255),
    );
    (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
}

/// One mip as it lies in the file: the table of its chunks, then their data. A chunk that does not get
/// smaller is stored as it is, which equal sizes say.
fn chunks(data: &[u8]) -> (Vec<u8>, u16) {
    let count = data.len().div_ceil(CHUNK);
    let (mut table, mut body) = (Vec::new(), Vec::<u8>::new());
    for chunk in data.chunks(CHUNK) {
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(chunk, 6);
        let kept = if packed.len() < chunk.len() {
            &packed[..]
        } else {
            chunk
        };
        table.extend((kept.len() as u16).to_le_bytes());
        table.extend((chunk.len() as u16).to_le_bytes());
        table.extend(((8 * count + body.len()) as u32).to_le_bytes());
        body.extend(kept);
    }
    table.extend(body);
    (table, count as u16)
}

/// The file with the alpha `image` of the first mip.
fn ftex(header: Header, colour: u16, mut image: Vec<u8>) -> Vec<u8> {
    let mut side = header.side;
    let mut mips = Vec::new();
    for _ in 0..header.mips {
        let data = blocks(&image, side, colour, header.format);
        mips.push((data.len(), chunks(&data)));
        if side > 1 {
            image = half(&image, side);
            side /= 2;
        }
    }

    let mut out = b"FTEX".to_vec();
    out.extend(header.version.to_le_bytes());
    // Format, width, height, depth.
    for field in [header.format, header.side as u16, header.side as u16, 1] {
        out.extend(field.to_le_bytes());
    }
    out.extend([header.mips as u8, 2]);
    out.extend(header.flags.to_le_bytes());
    for field in [1, 0, header.kind] {
        out.extend(u32::to_le_bytes(field));
    }
    out.resize(64, 0);
    // The data lies smallest mip first, after the table of the mips.
    let mut at = 64 + 16 * header.mips;
    let mut places = vec![0; header.mips];
    for (i, (_, (data, _))) in mips.iter().enumerate().rev() {
        places[i] = at;
        at += data.len();
    }
    for (i, (size, (data, count))) in mips.iter().enumerate() {
        out.extend((places[i] as u32).to_le_bytes());
        out.extend((*size as u32).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend([i as u8, 0]);
        out.extend(count.to_le_bytes());
    }
    for (_, (data, _)) in mips.iter().rev() {
        out.extend(data);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mips of a file, unpacked, the way the game's own are laid out.
    fn read(file: &[u8]) -> Vec<Vec<u8>> {
        let number = |at: usize, len: usize| {
            let mut bytes = [0; 8];
            bytes[..len].copy_from_slice(&file[at..at + len]);
            u64::from_le_bytes(bytes) as usize
        };
        (0..usize::from(file[16]))
            .map(|i| {
                let entry = 64 + 16 * i;
                let (at, size) = (number(entry, 4), number(entry + 4, 4));
                assert_eq!(number(entry + 12, 1), i);
                let mut out = Vec::new();
                for c in 0..number(entry + 14, 2) {
                    let chunk = at + 8 * c;
                    let (packed, len) = (number(chunk, 2), number(chunk + 2, 2));
                    let data = &file[at + number(chunk + 4, 4)..][..packed];
                    if packed == len {
                        out.extend(data);
                    } else {
                        let data = miniz_oxide::inflate::decompress_to_vec_zlib(data);
                        out.extend(data.unwrap());
                    }
                }
                assert_eq!(out.len(), size);
                out
            })
            .collect()
    }

    #[test]
    fn a_texture_read_back() {
        let streaks = Streaks {
            colour: 200,
            share: 0.1,
            length: 50,
        };
        for layer in 0..2 {
            let file = [Texture::Drops(streaks), Texture::Lens(streaks)][layer].bytes();
            assert_eq!((&file[..4], file[8], file[16]), (&b"FTEX"[..], 3, 11));
            let mips = read(&file);
            assert_eq!(mips.len(), 11);
            assert_eq!(mips[0].len(), SIZE * SIZE);
            assert_eq!((mips[8].len(), mips[10].len()), (16, 16));
            // Mips and chunks fill the file to its end.
            let last = u32::from_le_bytes(file[64..68].try_into().unwrap()) as usize
                + u32::from_le_bytes(file[72..76].try_into().unwrap()) as usize;
            assert_eq!(last, file.len());
            // The alpha of the first mip, to 4 bits.
            let image = alpha(streaks, layer as u32);
            for (at, block) in mips[0].chunks(16).enumerate().step_by(97) {
                let bits = u64::from_le_bytes(block[..8].try_into().unwrap());
                for k in 0..16 {
                    let pixel = image[(at / 256 * 4 + k / 4) * SIZE + at % 256 * 4 + k % 4];
                    let read = 17 * (bits >> (4 * k) & 15) as i32;
                    assert!((read - i32::from(pixel)).abs() <= 8);
                }
                assert_eq!(&block[8..10], &colour(200).to_le_bytes());
            }
        }
    }

    #[test]
    fn the_snows_textures() {
        let flakes = Texture::Flakes(Flakes {
            colour: 235,
            size: 14.0,
            grains: 7,
        });
        let file = flakes.bytes();
        assert_eq!((file[8], file[10], file[16]), (4, 0, 5));
        assert_eq!(file[11], 1);
        let mips = read(&file);
        // 4 pixels for each flake in the last.
        assert_eq!(mips[4].len(), 256);
        let Texture::Flakes(numbers) = flakes else {
            unreachable!()
        };
        let image = sheet(numbers);
        for (at, &a) in image.iter().enumerate() {
            let (x, y) = (at % SHEET % CELL, at / SHEET % CELL);
            // Clear around each flake, so that nothing bleeds.
            if x < 3 || y < 3 || x > CELL - 4 || y > CELL - 4 {
                assert_eq!(a, 0, "{x} {y}");
            }
        }
        assert!(image.iter().any(|&a| a > 150));
        // The alpha comes back from `DXT5`.
        for (at, block) in mips[0].chunks(16).enumerate() {
            let (high, low) = (u32::from(block[0]), u32::from(block[1]));
            let bits = u64::from_le_bytes(block[..8].try_into().unwrap()) >> 16;
            for k in 0..16 {
                let i = (bits >> (3 * k) & 7) as u32;
                let weight = match i {
                    0 => 0,
                    1 => 7,
                    i => i - 1,
                };
                let got = (high * (7 - weight) + low * weight) / 7;
                let pixel = image[(at / 64 * 4 + k / 4) * SHEET + at % 64 * 4 + k % 4];
                assert!(got.abs_diff(pixel.into()) <= (high - low) / 14 + 1);
            }
        }

        let lens = Flecks {
            colour: 220,
            share: 0.02,
            size: 3.0,
            strokes: 0.5,
        };
        let image = flecks(lens);
        let covered = image.iter().filter(|&&a| a > 8).count() as f64 / image.len() as f64;
        assert!((covered - 0.02).abs() < 0.001, "{covered}");
        assert!(image.iter().all(|&a| a <= 110));
        let file = Texture::Flecks(lens).bytes();
        assert_eq!((file[8], file[16], read(&file).len()), (4, 9, 9));
    }

    #[test]
    fn streaks_by_their_numbers() {
        let share = |s: f64| {
            let image = alpha(
                Streaks {
                    colour: 0,
                    share: s,
                    length: 60,
                },
                0,
            );
            let covered = image.iter().filter(|&&a| a > 8).count() as f64;
            // Upright: a streak is longer than it is wide.
            let runs = |step: usize| {
                (0..image.len() - step)
                    .filter(|&i| image[i] > 8 && image[i + step] > 8)
                    .count()
            };
            assert!(s == 0.0 || 2 * runs(SIZE) > 3 * runs(1));
            covered / image.len() as f64
        };
        assert_eq!(share(0.0), 0.0);
        assert!((share(0.03) - 0.03).abs() < 0.002 && (share(0.2) - 0.2).abs() < 0.002);
        // The drops end inside the texture, faded; the lens layer goes round.
        for layer in 0..2 {
            let image = alpha(
                Streaks {
                    colour: 0,
                    share: 0.2,
                    length: 60,
                },
                layer,
            );
            let edges = image[..SIZE].iter().chain(&image[image.len() - SIZE..]);
            let brightest = edges.copied().max().unwrap();
            assert_eq!(brightest <= 26, layer == 0, "{brightest}");
        }
        // Blue above red.
        let c = colour(200);
        assert!(c & 31 > c >> 11);
        assert_eq!(colour(0) >> 11, 0);
    }
}
