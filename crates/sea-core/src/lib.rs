//! `sea.dll`, the part of Sea that runs inside the game. `startup` is where to start reading.

#[cfg(any(windows, test))]
mod config;
#[cfg(any(windows, test))]
mod cpk;
#[cfg(windows)]
mod crash_log;
#[cfg(any(windows, test))]
mod game;
#[cfg(windows)]
mod hlsl;
#[cfg(any(windows, test))]
mod input;
#[cfg(windows)]
mod last_error;
#[cfg(any(windows, test))]
mod mods;
#[cfg(any(windows, test))]
mod overlay;
#[cfg(any(windows, test))]
mod pad;
#[cfg(any(windows, test))]
mod patch;
#[cfg(windows)]
mod plugin;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod threads;

#[cfg(windows)]
use std::{ffi::c_void, panic::catch_unwind, ptr::null_mut};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{CloseHandle, HINSTANCE},
    System::{
        LibraryLoader::DisableThreadLibraryCalls, SystemServices::DLL_PROCESS_ATTACH,
        Threading::CreateThread,
    },
};

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(module: HINSTANCE, reason: u32, _: *mut c_void) -> i32 {
    catch_unwind(|| {
        if reason == DLL_PROCESS_ATTACH {
            // SAFETY: the loader supplies our module. The worker takes no argument and the
            // game retains the LoadLibrary reference for the process lifetime.
            unsafe {
                DisableThreadLibraryCalls(module);
                let thread = CreateThread(
                    null_mut(),
                    0,
                    Some(startup::worker),
                    null_mut(),
                    0,
                    null_mut(),
                );
                if thread.is_null() {
                    return 0;
                }
                CloseHandle(thread);
            }
        }
        1
    })
    .unwrap_or(0)
}
