//! Checks, without the game, that the forms Sea gives of a non-ASCII path open the same file.

#[cfg(windows)]
#[path = "../src/cpk/disk_path.rs"]
mod disk_path;

fn main() {
    #[cfg(windows)]
    app::run();
}

#[cfg(windows)]
mod app {
    use super::disk_path::{ansi, in_code_page, short};
    use std::{ffi::CString, fs, io::Read, os::windows::io::FromRawHandle, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::{GENERIC_READ, INVALID_HANDLE_VALUE},
        Globalization::{CP_UTF8, GetACP},
        Storage::FileSystem::{CreateFileA, FILE_SHARE_READ, OPEN_EXISTING},
    };

    /// What `CreateFileA` reads at `path`.
    fn read(path: Vec<u8>) -> Option<String> {
        let path = CString::new(path).unwrap();
        // SAFETY: a terminated path; no security attributes or template.
        let handle = unsafe {
            CreateFileA(
                path.as_ptr().cast(),
                GENERIC_READ,
                FILE_SHARE_READ,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: an open handle that nothing else owns.
        let mut file = unsafe { fs::File::from_raw_handle(handle) };
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        Some(text)
    }

    /// A file under a folder `name`, with the mixed separators that mounted paths have.
    fn put(name: &str) -> String {
        let root = std::env::temp_dir().join(format!("sea_disk_path_{}", std::process::id()));
        let folder = root.join(name).join("#windx11");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("face_nrm.ftex"), name).unwrap();
        format!("{}/{name}/#windx11\\face_nrm.ftex", root.display())
    }

    pub fn run() {
        // SAFETY: no preconditions.
        let acp = unsafe { GetACP() };
        println!("code page {acp}");
        for name in ["Álvaro_İnan", "Álvaro"] {
            let path = put(name);
            println!("{path}");
            for (route, bytes) in [
                ("short", short(&path)),
                ("code page", in_code_page(&path, acp)),
                ("chosen", ansi(&path)),
            ] {
                match bytes {
                    Some(bytes) => {
                        println!("  {route}: {:?}", String::from_utf8_lossy(&bytes));
                        assert_eq!(read(bytes).as_deref(), Some(name), "{route}");
                    }
                    None => println!("  {route}: none"),
                }
            }
        }
        // The routes that depend on the system's code page, forced.
        assert!(in_code_page("Álvaro", 1252).is_some_and(|b| b[0] == 0xc1));
        assert_eq!(in_code_page("İnan", 1252), None);
        assert_eq!(in_code_page("Jurić", 1252), None);
        assert_eq!(in_code_page("İnan", CP_UTF8), Some("İnan".into()));
        // No such file, so no short path.
        assert_eq!(short("C:\\no such\\İ"), None);
        assert!(
            ansi(&put("Álvaro_İnan")).is_some(),
            "no form for the bug's case"
        );
        println!("PASS");
    }
}
