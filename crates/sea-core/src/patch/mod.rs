//! Finding code in the game, reading and writing it safely, and hooking it.

#[cfg(windows)]
pub mod hook;
#[cfg(windows)]
pub mod memory;
pub mod pattern;
pub mod relocate;
pub mod signatures;

/// The longest path Sea reads from the game.
pub const MAX_PATH: usize = 512;

/// The bytes of a C string, at most [`MAX_PATH`] of them.
pub fn bounded(bytes: &[u8]) -> &[u8] {
    let bytes = &bytes[..bytes.len().min(MAX_PATH)];
    &bytes[..memchr::memchr(0, bytes).unwrap_or(bytes.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_bounds() {
        assert_eq!(bounded(b"abc\0secret"), b"abc");
        assert_eq!(bounded(b"\0"), b"");
        assert_eq!(bounded(&[1; 513]).len(), 512);
    }
}
