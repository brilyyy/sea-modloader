//! The WAV files of `ctx.sound`: a RIFF header, then chunks, of which `fmt ` and `data` matter.
//! The file is untrusted, so every size in it is checked before it is used.

/// Where a file's PCM samples are and what they are.
#[derive(Debug, PartialEq)]
pub(crate) struct Wav {
    pub channels: u16,
    pub rate: u32,
    /// 8 (unsigned) or 16 (signed, little endian).
    pub bits: u16,
    /// In the file.
    pub data: std::ops::Range<usize>,
}

/// `RIFF`, the size of what follows, `WAVE`.
const RIFF_HEADER: usize = 12;
/// A chunk's name and size.
const CHUNK_HEADER: usize = 8;

/// The content of the `fmt ` chunk that is used.
#[derive(Clone, Copy)]
struct Format {
    channels: u16,
    rate: u32,
    bits: u16,
}

impl Format {
    /// Bytes of one sample of every channel.
    fn block(&self) -> u16 {
        self.channels * (self.bits / 8)
    }
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Parses a whole file.
pub(crate) fn parse(bytes: &[u8]) -> Result<Wav, &'static str> {
    if bytes.len() < RIFF_HEADER || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file");
    }
    // The size says where the chunks end; bytes after that are ignored.
    let end = (u32_at(bytes, 4) as usize)
        .checked_add(8)
        .filter(|&end| (RIFF_HEADER..=bytes.len()).contains(&end))
        .ok_or("wrong RIFF size")?;
    let mut rest = &bytes[RIFF_HEADER..end];
    let mut format = None;
    while rest.len() >= CHUNK_HEADER {
        let size = u32_at(rest, 4) as usize;
        let body = rest[CHUNK_HEADER..].get(..size).ok_or("wrong chunk size")?;
        match &rest[..4] {
            b"fmt " => format = Some(parse_format(body)?),
            b"data" => {
                let format = format.ok_or("data before fmt")?;
                if body.is_empty() || !body.len().is_multiple_of(usize::from(format.block())) {
                    return Err("wrong data size");
                }
                // `body` and `rest` are slices of `bytes`.
                let start = body.as_ptr().addr() - bytes.as_ptr().addr();
                return Ok(Wav {
                    channels: format.channels,
                    rate: format.rate,
                    bits: format.bits,
                    data: start..start + body.len(),
                });
            }
            _ => {}
        }
        // Chunks are padded to an even size.
        rest = rest
            .get(CHUNK_HEADER + size + size % 2..)
            .unwrap_or_default();
    }
    Err("no data")
}

fn parse_format(body: &[u8]) -> Result<Format, &'static str> {
    // 16 bytes, the first field 1 for PCM.
    if body.len() < 16 || u16_at(body, 0) != 1 {
        return Err("only PCM is supported");
    }
    let format = Format {
        channels: u16_at(body, 2),
        rate: u32_at(body, 4),
        bits: u16_at(body, 14),
    };
    let block = u16_at(body, 12);
    if !matches!(format.channels, 1 | 2)
        || !matches!(format.bits, 8 | 16)
        || block != format.block()
        || !(1_000..=192_000).contains(&format.rate)
    {
        return Err("only 8 or 16 bit mono or stereo, 1 to 192 kHz");
    }
    Ok(format)
}

#[cfg(test)]
fn file(channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
    let block = channels * (bits / 8);
    let mut out = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(8000u32.to_le_bytes());
    out.extend((8000 * u32::from(block)).to_le_bytes());
    out.extend(block.to_le_bytes());
    out.extend(bits.to_le_bytes());
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out.extend(&[0][..data.len() % 2]);
    let size = out.len() as u32 - 8;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_files() {
        let bytes = file(2, 16, &[0, 0x40, 0, 0xc0]);
        let wav = parse(&bytes).unwrap();
        assert_eq!((wav.channels, wav.rate, wav.bits), (2, 8000, 16));
        assert_eq!(bytes[wav.data], [0, 0x40, 0, 0xc0]);
        // Odd data length with its pad byte.
        let bytes = file(1, 8, &[0, 128, 255]);
        assert_eq!(bytes[parse(&bytes).unwrap().data], [0, 128, 255]);
    }

    #[test]
    fn every_truncation_fails() {
        let good = file(1, 16, &[1, 2, 3, 4]);
        for len in 0..good.len() {
            assert!(parse(&good[..len]).is_err(), "{len}");
            // Also with a RIFF size that matches the cut.
            if len >= 8 {
                let mut cut = good[..len].to_vec();
                cut[4..8].copy_from_slice(&(len as u32 - 8).to_le_bytes());
                assert!(parse(&cut).is_err(), "resized {len}");
            }
        }
    }

    #[test]
    fn wrong_fields_never_panic() {
        let good = file(1, 16, &[1, 2, 3, 4]);
        // RIFF size, fmt size, data size.
        for at in [4, 16, 40] {
            for value in [0u32, 1, 3, 15, 17, 1000, u32::MAX] {
                let mut bad = good.clone();
                bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
                assert!(parse(&bad).is_err(), "{at} {value}");
            }
        }
        // Every single byte changed: any result, no panic.
        for at in 0..good.len() {
            for value in [0, 1, 2, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[at] = value;
                let _ = parse(&bad);
            }
        }
        assert!(parse(&file(3, 16, &[0; 6])).is_err());
        assert!(parse(&file(1, 24, &[0; 6])).is_err());
        assert!(parse(&file(2, 16, &[0; 6])).is_err());
    }
}
