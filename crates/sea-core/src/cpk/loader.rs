//! The game's file loader object: the fields Sea reads, and rewrites to serve a loose file.
//! Offsets are in docs/INTERNALS.md.

#[cfg(windows)]
use crate::patch::memory;
#[cfg(windows)]
use std::io;

/// The queue of the device that reads this file.
#[cfg(windows)]
const QUEUE: usize = 0x110;
/// The id of that device, a u32. The disk device is 0.
#[cfg(windows)]
pub const DEVICE: usize = 0x120;
/// Points to the table of the backend that serves this file.
#[cfg(windows)]
pub const BACKEND: usize = 0x128;
/// Set when the loader does not own its backend object.
#[cfg(windows)]
const BORROWED: usize = 0x13c;
/// The first of the four [`Fields`]; they end at [`OBJECT`].
#[cfg(windows)]
const EXTRACTED_LEN: usize = 0x1a8;
#[cfg(windows)]
const POSITION: usize = 0x1b8;
#[cfg(windows)]
const STORED_LEN: usize = 0x1c0;
#[cfg(windows)]
const OBJECT: usize = 0x1c8;

/// The size and place of the file the loader is about to read. `u64::MAX` is an unset length.
#[derive(Clone, Copy)]
pub struct Fields {
    /// Length after decompression.
    pub extracted: u64,
    /// Where the file starts in its backend object.
    pub position: u64,
    /// Length as stored.
    pub stored: u64,
    /// The backend object to read from.
    pub object: u64,
}

#[cfg(windows)]
pub fn fields(loader: usize) -> Option<Fields> {
    let mut bytes = [0; OBJECT + 8 - EXTRACTED_LEN];
    memory::read(loader.checked_add(EXTRACTED_LEN)?, &mut bytes).ok()?;
    let field = |offset: usize| {
        let at = offset - EXTRACTED_LEN;
        u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
    };
    Some(Fields {
        extracted: field(EXTRACTED_LEN),
        position: field(POSITION),
        stored: field(STORED_LEN),
        object: field(OBJECT),
    })
}

#[cfg(windows)]
pub fn borrowed(loader: usize) -> io::Result<u8> {
    let mut borrowed = [0];
    memory::read(loader + BORROWED, &mut borrowed)?;
    Ok(borrowed[0])
}

/// Points the loader at a whole file of `len` bytes that Sea has opened as `object`, and at the disk
/// device that opened it: its table and queue. A file from disk has those already, one from a CPK in
/// memory does not.
///
/// SAFETY: caller holds the game's prepare guard on this successfully initialized loader.
#[cfg(windows)]
pub unsafe fn replace(loader: usize, object: usize, len: u64, table: usize, queue: usize) {
    // SAFETY: the guarded loader is writable. Mark the Sea pin borrowed before submit.
    unsafe {
        ((loader + BORROWED) as *mut u8).write(1);
        ((loader + QUEUE) as *mut usize).write_unaligned(queue);
        ((loader + DEVICE) as *mut u32).write_unaligned(0);
        ((loader + BACKEND) as *mut usize).write_unaligned(table);
        ((loader + EXTRACTED_LEN) as *mut u64).write_unaligned(len);
        ((loader + POSITION) as *mut u64).write_unaligned(0);
        ((loader + STORED_LEN) as *mut u64).write_unaligned(len);
        ((loader + OBJECT) as *mut usize).write_unaligned(object);
    }
}
