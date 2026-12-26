//! Hooks run on the game's threads, right after or right before a game function whose thread-local
//! error the game may read. Work done in between must not change it.

use windows_sys::Win32::Foundation::{GetLastError, SetLastError};

/// Runs `work`, then puts the thread's last error back. A panic in `work` is not caught.
pub fn preserve<T>(work: impl FnOnce() -> T) -> T {
    // SAFETY: no preconditions; thread-local.
    let error = unsafe { GetLastError() };
    let result = work();
    // SAFETY: the same thread.
    unsafe { SetLastError(error) };
    result
}
