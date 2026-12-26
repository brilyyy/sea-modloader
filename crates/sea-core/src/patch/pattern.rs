//! Byte patterns that plugins give as text, such as `48 8b ?? 05`.
#![forbid(unsafe_code)]

/// `None` is any byte.
pub type Pattern = Vec<Option<u8>>;

const LIMIT: usize = 256;

pub fn parse(text: &str) -> Option<Pattern> {
    let pattern: Pattern = text
        .split_ascii_whitespace()
        .take(LIMIT + 1)
        .map(|word| match word {
            "??" => Some(None),
            _ if word.len() == 2 && word.bytes().all(|b| b.is_ascii_hexdigit()) => {
                u8::from_str_radix(word, 16).ok().map(Some)
            }
            _ => None,
        })
        .collect::<Option<_>>()?;
    // Nothing but wildcards would match everywhere.
    (pattern.len() <= LIMIT && pattern.iter().any(Option::is_some)).then_some(pattern)
}

pub fn matches(pattern: &[Option<u8>], bytes: &[u8]) -> bool {
    pattern.len() == bytes.len()
        && pattern
            .iter()
            .zip(bytes)
            .all(|(p, b)| p.is_none_or(|p| p == *b))
}

/// The offsets in `bytes` where the pattern starts, overlapping ones too.
pub fn find<'a>(pattern: &'a [Option<u8>], bytes: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    // Jumps between places with the first fixed byte.
    let (at, byte) = pattern
        .iter()
        .enumerate()
        .find_map(|(i, b)| Some((i, (*b)?)))
        .unwrap_or_default();
    memchr::memchr_iter(byte, bytes.get(at..).unwrap_or_default()).filter(move |&start| {
        bytes
            .get(start..start + pattern.len())
            .is_some_and(|window| matches(pattern, window))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(
            parse(" 48 ?? aF "),
            Some(vec![Some(0x48), None, Some(0xaf)])
        );
        for bad in ["", "??", "4", "488b", "+1", "gg", "48 ?"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(parse(&"00 ".repeat(LIMIT)).is_some());
        assert!(parse(&"00 ".repeat(LIMIT + 1)).is_none());
    }

    #[test]
    fn finds() {
        let all = |p: &str, bytes: &[u8]| find(&parse(p).unwrap(), bytes).collect::<Vec<_>>();
        assert_eq!(all("?? 02 ?? 02", &[1, 2, 3, 2, 5, 2]), [0, 2]);
        assert_eq!(all("01 01", &[1, 1, 1]), [0, 1]);
        assert_eq!(all("02 ??", &[1, 2]), [] as [usize; 0]);
        assert_eq!(all("?? ?? 02", &[2]), [] as [usize; 0]);
        assert!(!matches(&parse("01").unwrap(), &[1, 1]));
    }
}
