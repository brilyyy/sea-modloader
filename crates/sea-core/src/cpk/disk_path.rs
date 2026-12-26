//! Forms of a non-ASCII disk path for the game's open when it reads paths as ANSI.

use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Globalization::{CP_UTF8, GetACP, WC_NO_BEST_FIT_CHARS, WideCharToMultiByte},
    Storage::FileSystem::GetShortPathNameW,
};

/// The bytes to hand the game for `path`, if any name the same file.
pub fn ansi(path: &str) -> Option<Vec<u8>> {
    // SAFETY: no preconditions.
    short(path).or_else(|| in_code_page(path, unsafe { GetACP() }))
}

/// The short (8.3) path of an existing file, if that is ASCII.
pub fn short(path: &str) -> Option<Vec<u8>> {
    let long: Vec<u16> = path.encode_utf16().chain([0]).collect();
    // The game takes no longer path.
    let mut out = [0u16; 521];
    // SAFETY: a terminated path and a buffer of the given length.
    let n = unsafe { GetShortPathNameW(long.as_ptr(), out.as_mut_ptr(), out.len() as u32) };
    let out = out.get(..n as usize).filter(|s| !s.is_empty())?;
    out.iter()
        .map(|&c| u8::try_from(c).ok().filter(u8::is_ascii))
        .collect()
}

/// `path` in `code_page`, if nothing is lost.
pub fn in_code_page(path: &str, code_page: u32) -> Option<Vec<u8>> {
    let wide: Vec<u16> = path.encode_utf16().collect();
    let len = i32::try_from(wide.len()).ok()?;
    // No character takes more than four bytes.
    let mut out = vec![0u8; wide.len() * 4];
    let mut lost = 0;
    // UTF-8 loses nothing, and takes neither the flag nor the report.
    let (flags, report) = if code_page == CP_UTF8 {
        (0, null_mut())
    } else {
        (WC_NO_BEST_FIT_CHARS, &raw mut lost)
    };
    // SAFETY: both buffers have the given lengths; `lost` is null or writable.
    let n = unsafe {
        WideCharToMultiByte(
            code_page,
            flags,
            wide.as_ptr(),
            len,
            out.as_mut_ptr(),
            i32::try_from(out.len()).ok()?,
            null(),
            report,
        )
    };
    if n <= 0 || lost != 0 {
        return None;
    }
    out.truncate(n as usize);
    Some(out)
}
