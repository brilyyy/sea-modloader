//! Memory of the game from a detour or a thread of your own, where [`Host`](crate::Host) cannot be used.
//! `peek` and `poke` are plain accesses; `read` and `write` go through Windows, so a wrong address is
//! an answer and not a crash.

use std::sync::atomic::AtomicPtr;

/// What the memory functions can copy: plain numbers, valid for any bytes.
pub trait Plain: Copy + sealed::Sealed {}
mod sealed {
    pub trait Sealed {}
}
macro_rules! plain {
    ($($t:ty)*) => { $(impl sealed::Sealed for $t {} impl Plain for $t {})* };
}
plain!(u8 i8 u16 i16 u32 i32 u64 usize f32 [f32; 3]);

/// Whether `address` can be a user-space pointer. Catches null, small offsets from null and garbage.
// shortcut: a range check, not a probe of the page; a dangling but plausible pointer still faults.
pub fn plausible(address: usize) -> bool {
    (0x1_0000..0x7fff_ffff_0000).contains(&address)
}

/// Reads game memory, `None` for an implausible address.
///
/// # Safety
/// A plausible `address` must be readable for a `T`: it comes from the game's own structures, in the
/// verified build, during a call that keeps them alive.
pub unsafe fn peek<T: Plain>(address: usize) -> Option<T> {
    // SAFETY: the caller's contract; any bytes are a valid `T`.
    plausible(address).then(|| unsafe { (address as *const T).read_unaligned() })
}

/// [`peek`] of a pointer that is itself plausible.
///
/// # Safety
/// As [`peek`].
pub unsafe fn peek_pointer(address: usize) -> Option<usize> {
    // SAFETY: passed on.
    unsafe { peek::<usize>(address) }.filter(|&p| plausible(p))
}

/// Writes game memory; `false` for an implausible address, with nothing written.
///
/// # Safety
/// As [`peek`], and writable, and the game must take any value of `T` there.
pub unsafe fn poke<T: Plain>(address: usize, value: T) -> bool {
    let ok = plausible(address);
    if ok {
        // SAFETY: the caller's contract.
        unsafe { (address as *mut T).write_unaligned(value) };
    }
    ok
}

/// The function a hook stored in `slot`, `None` before it did.
///
/// # Safety
/// `F` must be the function pointer type of what was stored.
pub unsafe fn original<F: Copy>(slot: &AtomicPtr<()>) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<*mut ()>()) };
    let pointer = slot.load(std::sync::atomic::Ordering::Acquire);
    // SAFETY: a non-null function pointer of the caller's type, of the same size.
    (!pointer.is_null()).then(|| unsafe { std::mem::transmute_copy(&pointer) })
}

/// Whether `bytes` are those of `pattern`, hex pairs and `??`.
pub fn matches(pattern: &str, bytes: &[u8]) -> bool {
    let mut bytes = bytes.iter();
    pattern.split_whitespace().all(|p| {
        bytes
            .next()
            .is_some_and(|&b| p == "??" || u8::from_str_radix(p, 16) == Ok(b))
    })
}

/// Copies memory, from any thread. `false` if it cannot be read.
pub fn read(address: usize, out: &mut [u8]) -> bool {
    if !plausible(address) {
        return false;
    }
    #[cfg(windows)]
    {
        let mut got = 0;
        // SAFETY: a valid output of that length; Windows checks the address.
        unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                address,
                out.as_mut_ptr(),
                out.len(),
                &mut got,
            ) != 0
                && got == out.len()
        }
    }
    #[cfg(not(windows))]
    {
        let _ = out;
        false
    }
}

/// Writes memory, from any thread. `false` if it cannot be written.
///
/// # Safety
/// As [`Host::write`](crate::Host::write).
pub unsafe fn write(address: usize, data: &[u8]) -> bool {
    if !plausible(address) {
        return false;
    }
    #[cfg(windows)]
    {
        let mut got = 0;
        // SAFETY: a valid input of that length; Windows checks the address, and the caller knows
        // what is there.
        unsafe {
            WriteProcessMemory(
                GetCurrentProcess(),
                address,
                data.as_ptr(),
                data.len(),
                &mut got,
            ) != 0
                && got == data.len()
        }
    }
    #[cfg(not(windows))]
    {
        let _ = data;
        false
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn ReadProcessMemory(
        process: *mut std::ffi::c_void,
        address: usize,
        out: *mut u8,
        size: usize,
        got: *mut usize,
    ) -> i32;
    fn WriteProcessMemory(
        process: *mut std::ffi::c_void,
        address: usize,
        data: *const u8,
        size: usize,
        got: *mut usize,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_patterns_are_checked() {
        let value = 7u32;
        let at = &raw const value as usize;
        // SAFETY: a local variable.
        assert_eq!(unsafe { peek::<u32>(at) }, Some(7));
        // SAFETY: refused before the access.
        assert_eq!(unsafe { peek::<u32>(8) }, None);
        // SAFETY: as above.
        assert!(!unsafe { poke(8, 1u32) } && !read(8, &mut [0]) && !unsafe { write(8, &[0]) });
        assert!(matches("48 ?? 05", &[0x48, 1, 5, 9]));
        assert!(!matches("48 ?? 05", &[0x48, 1]) && !matches("48", &[0x49]));
    }
}
