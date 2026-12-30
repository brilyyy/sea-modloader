//! The first five little-endian words of settings.dat, after the game loads or resets them.

pub fn apply(src: &str, header: &mut [u8; 20]) -> Result<bool, String> {
    let root = src.parse::<toml::Table>().map_err(|_| "invalid sea.toml")?;
    let Some(value) = root.get("settings") else {
        return Ok(false);
    };
    let table = value.as_table().ok_or("expected [settings]")?;
    if table.is_empty() {
        return Ok(false);
    }
    if &header[..8] != b"WECFk\0\0\0" {
        return Err("unknown settings header".into());
    }
    let mut next = *header;
    let mut flags = u32::from_le_bytes(next[8..12].try_into().unwrap());
    for (key, value) in table {
        let invalid = || format!("invalid settings.{key}");
        let (mask, on) = match key.as_str() {
            "width" | "height" => {
                let size = value
                    .as_integer()
                    .filter(|n| (1..=16384).contains(n))
                    .ok_or_else(invalid)?;
                let at = if key == "width" { 12 } else { 16 };
                next[at..at + 4].copy_from_slice(&(size as u32).to_le_bytes());
                continue;
            }
            "fullscreen" => (1, value.as_bool().ok_or_else(invalid)?),
            "hdr" => (0x100, value.as_bool().ok_or_else(invalid)?),
            "xinput" => (0x10, value.as_bool().ok_or_else(invalid)?),
            "fps" | "replay_fps" => {
                let fps = value
                    .as_integer()
                    .filter(|n| matches!(n, 30 | 60))
                    .ok_or_else(invalid)?;
                (if key == "fps" { 4 } else { 8 }, fps == 60)
            }
            "vsync" => {
                let mode = value
                    .as_integer()
                    .filter(|n| (0..=2).contains(n))
                    .ok_or_else(invalid)?;
                flags = (flags & !0xe00) | (0x200 << mode);
                continue;
            }
            _ => return Err(format!("unknown settings.{key}")),
        };
        if on { flags |= mask } else { flags &= !mask }
    }
    next[8..12].copy_from_slice(&flags.to_le_bytes());
    *header = next;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ORIGINAL: [u8; 20] = *b"WECFk\0\0\0\x76\x04\0\x80\x80\x07\0\0\x38\x04\0\0";
    #[test]
    fn optional_and_atomic() {
        let mut h = ORIGINAL;
        assert!(!apply(include_str!("../../../../starter/sea/sea.toml"), &mut h).unwrap());
        for bad in [
            "fps=120",
            "replay_fps=0",
            "vsync=3",
            "height=-1",
            "width=16385",
            "hdr=1",
            "xinput=0",
            "other=true",
        ] {
            assert!(apply(&format!("[settings]\nfullscreen=true\n{bad}"), &mut h).is_err());
            assert_eq!(h, ORIGINAL);
        }
        h[4] = 0;
        assert!(apply("[settings]\nfps=30", &mut h).is_err());
    }
    #[test]
    fn selected_fields_only() {
        for mode in 0..=2 {
            let mut h = ORIGINAL;
            apply(&format!("[settings]\nvsync={mode}"), &mut h).unwrap();
            assert_eq!(
                u32::from_le_bytes(h[8..12].try_into().unwrap()),
                0x80000076 | (0x200 << mode)
            );
            assert_eq!(&h[12..], &ORIGINAL[12..]);
        }
        let mut h = ORIGINAL;
        apply("[settings]\nwidth=2560\nheight=1440\nfps=30\nreplay_fps=60\nxinput=false\nhdr=true\nfullscreen=true",&mut h).unwrap();
        assert_eq!(&h[8..], b"\x6b\x05\0\x80\0\x0a\0\0\xa0\x05\0\0");
    }
}
