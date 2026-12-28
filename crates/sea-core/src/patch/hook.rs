//! Redirects a game function to a detour. The overwritten instructions move to a trampoline that
//! the detour calls, and every other thread is suspended while the bytes change.

use super::{
    memory,
    relocate::{PATCH, jump, trampoline},
    signatures::Signature,
};
use std::{
    io,
    ops::Range,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
        STILL_ACTIVE,
    },
    System::{
        Diagnostics::{
            Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, FlushInstructionCache, GetThreadContext},
            ToolHelp::*,
        },
        Memory::*,
        Threading::*,
    },
};

/// Hooks the function of `sig` in the image at `base`.
///
/// SAFETY: `detour` has the ABI of that function.
pub unsafe fn install(
    base: usize,
    sig: &Signature,
    detour: usize,
    original: &'static AtomicPtr<()>,
) -> io::Result<()> {
    let matches = |bytes: &[u8]| sig.matches(bytes).next() == Some(0);
    // SAFETY: the caller's contract.
    unsafe { install_at(base, base + sig.rva, sig.len(), matches, detour, original) }
}

/// Redirects `site` to `detour` if its `len` bytes pass `matches`. The trampoline goes below
/// `near`, which is 64 KiB aligned and not above `site`, and is published in `original` first.
///
/// SAFETY: `site` is the entry of a function with the ABI of `detour`.
pub unsafe fn install_at(
    near: usize,
    site: usize,
    len: usize,
    matches: impl Fn(&[u8]) -> bool,
    detour: usize,
    original: &'static AtomicPtr<()>,
) -> io::Result<()> {
    if site % PAGE + len > PAGE || len < PATCH {
        return Err(io::Error::other("invalid patch span"));
    }
    let mut bytes = vec![0; len];
    memory::read(site, &mut bytes)?;
    if !matches(&bytes) {
        return Err(io::Error::other("signature changed"));
    }
    let page = build_trampoline(near, site, &bytes)?;
    let before = original.swap(page.0.cast(), Ordering::AcqRel);
    // SAFETY: the caller verified this function and its ABI, and the original is published.
    if let Err(e) = unsafe { patch_at(site, &bytes, &jump(detour)) } {
        original.store(before, Ordering::Release);
        return Err(e);
    }
    // The hook lives as long as the process.
    std::mem::forget(page);
    Ok(())
}

/// Replaces the first bytes of `expected` at `site` by `new`, with every other thread suspended
/// outside of them. The error says which step failed; then nothing has changed.
///
/// SAFETY: `new` is right for the code at `site`, and what it jumps to is ready.
pub unsafe fn patch_at(site: usize, expected: &[u8], new: &[u8]) -> io::Result<()> {
    if new.is_empty() || new.len() > expected.len() {
        return Err(io::Error::other("invalid patch span"));
    }
    let mut check = vec![0; expected.len()];
    let mut peers = threads()?;
    // No allocation or logging while a suspended thread might own a lock.
    // SAFETY: the caller's contract; the others are suspended for as long as `peers` lives.
    let result = unsafe {
        peers
            .suspend_outside(site..site + new.len())
            .and_then(|()| replace(site, expected, new, &mut check))
    };
    drop(peers);
    result.map_err(|(step, e)| io::Error::new(e.kind(), format!("{e} ({step})")))
}

/// The step that failed and why. Without text, which would allocate.
type Failed = (&'static str, io::Error);

/// SAFETY: as [`patch_at`], with the other threads suspended.
unsafe fn replace(
    site: usize,
    expected: &[u8],
    new: &[u8],
    check: &mut [u8],
) -> Result<(), Failed> {
    let last = |step| (step, io::Error::last_os_error());
    memory::read(site, check).map_err(|e| ("read", e))?;
    if check != expected {
        return Err(("compare", io::ErrorKind::InvalidData.into()));
    }
    let target = site as *mut u8;
    let (mut old, mut ignored) = (0, 0);
    // SAFETY: the range was just read, and the caller vouches for the new code.
    unsafe {
        if VirtualProtect(target.cast(), new.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err(last("protect"));
        }
        ptr::copy_nonoverlapping(new.as_ptr(), target, new.len());
        let failed = if FlushInstructionCache(GetCurrentProcess(), target.cast(), new.len()) == 0 {
            last("flush")
        } else if VirtualProtect(target.cast(), new.len(), old, &mut ignored) == 0 {
            last("restore")
        } else {
            return Ok(());
        };
        ptr::copy_nonoverlapping(expected.as_ptr(), target, new.len());
        FlushInstructionCache(GetCurrentProcess(), target.cast(), new.len());
        if VirtualProtect(target.cast(), new.len(), old, &mut ignored) == 0 {
            return Err(last("rollback could not restore page protection"));
        }
        Err(failed)
    }
}

/// A sealed executable page with `code`, within reach of a `rel32` at `anchor`, for good.
pub fn near(anchor: usize, code: &[u8]) -> io::Result<usize> {
    let page = allocate_below(anchor & !0xffff, anchor)?;
    seal(&page, code)?;
    let at = page.0 as usize;
    std::mem::forget(page);
    Ok(at)
}

/// Fills a fresh page and makes it executable and read-only.
fn seal(page: &Allocation, code: &[u8]) -> io::Result<()> {
    if code.is_empty() || code.len() > PAGE {
        return Err(io::Error::other("near code must fit in one page"));
    }
    let mut old = 0;
    // SAFETY: private writable page of sufficient size, sealed before publication.
    unsafe {
        ptr::copy_nonoverlapping(code.as_ptr(), page.0.cast(), code.len());
        if VirtualProtect(page.0, PAGE, PAGE_EXECUTE_READ, &mut old) == 0
            || FlushInstructionCache(GetCurrentProcess(), page.0, code.len()) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// A sealed page with the first instructions of `site` and a jump back.
fn build_trampoline(near: usize, site: usize, bytes: &[u8]) -> io::Result<Allocation> {
    let page = allocate_below(near, site)?;
    let code = trampoline(bytes, site, page.0 as usize).map_err(io::Error::other)?;
    seal(&page, &code)?;
    Ok(page)
}

/// Searches below `near`, within reach of RIP-relative operands from `site`.
fn allocate_below(near: usize, site: usize) -> io::Result<Allocation> {
    /// Windows allocates at multiples of this.
    const GRANULARITY: usize = 65536;
    let mut addr = near;
    loop {
        addr = addr
            .checked_sub(GRANULARITY)
            .filter(|a| *a != 0 && site - *a < i32::MAX as usize)
            .ok_or_else(|| io::Error::other("no near page"))?;
        // SAFETY: VirtualAlloc only reserves free memory at the requested address.
        let p = unsafe { VirtualAlloc(addr as _, PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
        if !p.is_null() {
            return Ok(Allocation(p));
        }
    }
}

#[repr(align(16))]
struct AlignedContext(CONTEXT);

/// Whether the thread has ended: there is nothing to suspend, and Windows refuses to. Allocates
/// nothing.
unsafe fn ended(thread: HANDLE) -> bool {
    let mut code = 0;
    // SAFETY: an open handle with the right to query, and a valid output.
    unsafe { GetExitCodeThread(thread, &mut code) != 0 && code != STILL_ACTIVE as u32 }
}

/// Other threads; dropping resumes those that were suspended.
struct Threads {
    handles: Vec<OwnedHandle>,
    suspended: usize,
}

impl Drop for Threads {
    fn drop(&mut self) {
        for h in self.handles[..self.suspended].iter().rev() {
            // SAFETY: each live thread had exactly one successful suspend; an ended one ignores it.
            unsafe {
                ResumeThread(h.as_raw_handle());
            }
        }
    }
}

impl Threads {
    /// Suspends them all. Fails if one is executing in `patched`.
    ///
    /// Allocates nothing: a suspended thread might own the allocator's lock.
    unsafe fn suspend_outside(&mut self, patched: Range<usize>) -> Result<(), Failed> {
        for h in &self.handles {
            // SAFETY: handles stay open; context is requested only after suspension.
            unsafe {
                if SuspendThread(h.as_raw_handle()) == u32::MAX {
                    let error = io::Error::last_os_error();
                    if !ended(h.as_raw_handle()) {
                        return Err(("suspend", error));
                    }
                    // Counted all the same: `drop` resumes the first `suspended` handles.
                    self.suspended += 1;
                    continue;
                }
                self.suspended += 1;
                let mut ctx = AlignedContext(CONTEXT {
                    ContextFlags: CONTEXT_CONTROL_AMD64,
                    ..Default::default()
                });
                if GetThreadContext(h.as_raw_handle(), &mut ctx.0) == 0 {
                    let error = io::Error::last_os_error();
                    if !ended(h.as_raw_handle()) {
                        return Err(("context", error));
                    }
                    continue;
                }
                if patched.contains(&(ctx.0.Rip as usize)) {
                    return Err(("in use", io::ErrorKind::ResourceBusy.into()));
                }
            }
        }
        Ok(())
    }
}

/// Every other thread of the process, not yet suspended.
fn threads() -> io::Result<Threads> {
    let mut handles = Vec::new();
    // SAFETY: snapshot and thread handles are checked before taking ownership.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = OwnedHandle::from_raw_handle(snapshot);
        let mut e = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as _,
            ..Default::default()
        };
        if Thread32First(snapshot.as_raw_handle(), &mut e) == 0 {
            return Err(io::Error::last_os_error());
        }
        loop {
            if e.th32OwnerProcessID == GetCurrentProcessId()
                && e.th32ThreadID != GetCurrentThreadId()
            {
                let h = OpenThread(
                    THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_LIMITED_INFORMATION,
                    0,
                    e.th32ThreadID,
                );
                if !h.is_null() {
                    let h = OwnedHandle::from_raw_handle(h);
                    if GetProcessIdOfThread(h.as_raw_handle()) != GetCurrentProcessId() {
                        return Err(io::Error::other("thread changed owner"));
                    }
                    handles.push(h);
                } else if GetLastError() != ERROR_INVALID_PARAMETER {
                    // 87 is a thread that ended since the snapshot: nothing to suspend.
                    return Err(io::Error::last_os_error());
                }
            }
            if Thread32Next(snapshot.as_raw_handle(), &mut e) == 0 {
                if GetLastError() != ERROR_NO_MORE_FILES {
                    return Err(io::Error::last_os_error());
                }
                break;
            }
        }
    }
    Ok(Threads {
        handles,
        suspended: 0,
    })
}

const PAGE: usize = 4096;

/// A page, freed on drop.
struct Allocation(*mut std::ffi::c_void);
impl Drop for Allocation {
    fn drop(&mut self) {
        // SAFETY: unpublished allocation owned by this guard.
        unsafe {
            VirtualFree(self.0, 0, MEM_RELEASE);
        }
    }
}
