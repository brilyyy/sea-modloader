//! Checks the crash log without the game: reads a null pointer. It must end with an access
//! violation and leave a report in `crash.log` next to the exe.

#[cfg(windows)]
#[path = "../src/crash_log.rs"]
mod crash_log;
#[cfg(windows)]
#[path = "../src/last_error.rs"]
mod last_error;
#[cfg(windows)]
#[path = "../src/patch/mod.rs"]
#[allow(dead_code)]
mod patch;

fn main() {
    #[cfg(windows)]
    {
        let path = std::env::current_exe().unwrap().with_file_name("crash.log");
        crash_log::install(&std::fs::File::create(path).unwrap()).unwrap();
        let null = std::hint::black_box(std::ptr::null::<u64>());
        // SAFETY: none: this is the crash.
        println!("{}", unsafe { null.read_volatile() });
    }
}
