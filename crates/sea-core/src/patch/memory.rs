//! Reading, scanning and writing the game's memory without crashing on a bad address.

use super::{MAX_PATH, bounded};
use std::{io, ptr::null_mut};
use windows_sys::Win32::System::{
    Diagnostics::Debug::{FlushInstructionCache, ReadProcessMemory},
    LibraryLoader::GetModuleHandleW,
    Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
        PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE, PAGE_WRITECOPY, VirtualProtect, VirtualQuery,
    },
    ProcessStatus::{K32GetModuleInformation, MODULEINFO},
    Threading::GetCurrentProcess,
};

/// The start and end of the game's image.
pub fn image() -> io::Result<(usize, usize)> {
    let mut info = MODULEINFO::default();
    // SAFETY: both handles refer to the current process and info has the declared size.
    unsafe {
        let process = GetCurrentProcess();
        let module = GetModuleHandleW(null_mut());
        if module.is_null()
            || K32GetModuleInformation(process, module, &mut info, size_of::<MODULEINFO>() as u32)
                == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    let base = info.lpBaseOfDll as usize;
    Ok((base, base + info.SizeOfImage as usize))
}

/// The region at `address`, and whether it can be read.
fn region(address: usize) -> io::Result<(usize, bool)> {
    let mut region = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: VirtualQuery validates the address and writes a single region descriptor.
    if unsafe {
        VirtualQuery(
            address as _,
            &mut region,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let readable = region.State == MEM_COMMIT && region.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0;
    Ok((region.BaseAddress as usize + region.RegionSize, readable))
}

/// Reads `base..end` in chunks, skipping what cannot be read. `chunk` gets the offset of its
/// first byte from `base`, the bytes, and how many of them the chunk before already had (up to
/// `overlap`): a match that ends within those was already seen.
pub fn scan(
    base: usize,
    end: usize,
    overlap: usize,
    mut chunk: impl FnMut(usize, &[u8], usize),
) -> io::Result<()> {
    let mut cursor = base;
    let mut buf = vec![0u8; 1024 * 1024 + overlap];
    let mut carry = 0;
    while cursor < end {
        let (limit, readable) = region(cursor)?;
        let limit = end.min(limit);
        if !readable {
            carry = 0;
            cursor = limit;
            continue;
        }
        while cursor < limit {
            let n = (limit - cursor).min(buf.len() - carry);
            read(cursor, &mut buf[carry..carry + n])?;
            let len = carry + n;
            chunk(cursor - base - carry, &buf[..len], carry);
            carry = overlap.min(len);
            buf.copy_within(len - carry..len, 0);
            cursor += n;
        }
    }
    Ok(())
}

/// Whether `len` bytes at `address` are committed and writable as they are.
pub fn writable(address: usize, len: usize) -> bool {
    const WRITABLE: u32 =
        PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
    let mut region = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: VirtualQuery validates the address and writes a single region descriptor.
    let found = unsafe {
        VirtualQuery(
            address as _,
            &mut region,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    } != 0;
    found
        && region.State == MEM_COMMIT
        && region.Protect & PAGE_GUARD == 0
        && region.Protect & WRITABLE != 0
        && address
            .checked_add(len)
            .is_some_and(|last| last <= region.BaseAddress as usize + region.RegionSize)
}

/// Writes plain data the game already keeps writable. Every range is checked before the first byte
/// is written, so there is no partial write; protections are not touched.
///
/// SAFETY: nothing may rely on the old bytes while or after they change.
pub unsafe fn write_data(writes: &[(usize, &[u8])]) -> io::Result<()> {
    if !writes.iter().all(|&(at, data)| writable(at, data.len())) {
        return Err(io::Error::other("not writable memory"));
    }
    for &(address, data) in writes {
        // SAFETY: checked above; the caller owns the meaning.
        unsafe { std::ptr::copy(data.as_ptr(), address as *mut u8, data.len()) };
    }
    Ok(())
}

const PAGE: usize = 4096;

/// Writes committed memory whatever its protection, and restores it.
///
/// SAFETY: nothing may rely on the old bytes while or after they change.
pub unsafe fn write(address: usize, data: &[u8]) -> io::Result<()> {
    let end = address
        .checked_add(data.len())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut cursor = address;
    while cursor < end {
        let (limit, readable) = region(cursor)?;
        if !readable {
            return Err(io::Error::other("not writable memory"));
        }
        cursor = limit;
    }
    // Page by page: VirtualProtect reports the old protection of the first page only.
    let mut old = Vec::new();
    let mut result = Ok(());
    if !data.is_empty() {
        for page in (address - address % PAGE..end).step_by(PAGE) {
            let mut was = 0;
            // SAFETY: a committed page.
            if unsafe { VirtualProtect(page as _, PAGE, PAGE_EXECUTE_READWRITE, &mut was) } == 0 {
                result = Err(io::Error::last_os_error());
                break;
            }
            old.push((page, was));
        }
    }
    if result.is_ok() {
        // SAFETY: every page of the range is writable now; the caller owns the meaning.
        unsafe { std::ptr::copy(data.as_ptr(), address as *mut u8, data.len()) };
    }
    for (page, was) in old {
        let mut ignored = 0;
        // SAFETY: restores what was there.
        if unsafe { VirtualProtect(page as _, PAGE, was, &mut ignored) } == 0 {
            result = Err(io::Error::last_os_error());
        }
    }
    // SAFETY: the range is mapped.
    unsafe { FlushInstructionCache(GetCurrentProcess(), address as _, data.len()) };
    result
}

/// Fills `out` from `address`; an error, not a crash, if that memory cannot be read.
pub fn read(address: usize, out: &mut [u8]) -> io::Result<()> {
    let mut copied = 0;
    // SAFETY: Windows validates the source and copies into a bounded local buffer.
    if unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as _,
            out.as_mut_ptr().cast(),
            out.len(),
            &mut copied,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if copied != out.len() {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

/// The path string at `address`, up to [`MAX_PATH`] bytes, or a placeholder that says why not.
pub fn path(address: usize, buf: &mut [u8; MAX_PATH]) -> &[u8] {
    if address == 0 {
        return b"<null>";
    }
    // Split at x64 page boundaries so an inaccessible next page cannot hide a valid name.
    let split = (4096 - address % 4096).min(MAX_PATH);
    if read(address, &mut buf[..split]).is_err() {
        return b"<unreadable>";
    }
    if split < MAX_PATH
        && bounded(&buf[..split]).len() == split
        && read(address.wrapping_add(split), &mut buf[split..]).is_err()
    {
        return b"<unreadable>";
    }
    bounded(buf)
}

/// The pointer-sized value at `address`.
pub fn word(address: usize) -> io::Result<usize> {
    let mut bytes = [0; 8];
    read(address, &mut bytes)?;
    Ok(usize::from_le_bytes(bytes))
}
