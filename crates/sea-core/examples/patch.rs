//! Checks that code can be patched while threads of the process come and go, as in the game. Ends
//! with `PASS`.

#[cfg(windows)]
#[path = "../src/patch/mod.rs"]
#[allow(dead_code)]
mod patch;

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use std::{
        hint::black_box,
        sync::atomic::{AtomicBool, Ordering::Relaxed},
        thread,
        time::Duration,
    };

    extern "C" fn site(x: u32) -> u32 {
        black_box(x) + 7
    }
    static STOP: AtomicBool = AtomicBool::new(false);

    // Never outlive a hang.
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(60));
        println!("FAIL timeout");
        std::process::exit(2);
    });
    for _ in 0..120 {
        thread::spawn(|| {
            loop {
                thread::sleep(Duration::from_millis(50));
            }
        });
    }
    let at = site as *const () as usize;
    let mut code = [0; 5];
    patch::memory::read(at, &mut code).unwrap();
    let mut failed = 0;
    for pause in [0, 20, 5, 1] {
        STOP.store(false, Relaxed);
        let churn = (pause > 0).then(|| {
            thread::spawn(move || {
                while !STOP.load(Relaxed) {
                    thread::spawn(|| thread::sleep(Duration::from_millis(3)));
                    thread::sleep(Duration::from_millis(pause));
                }
            })
        });
        for _ in 0..200 {
            // SAFETY: the same bytes again.
            if let Err(e) = unsafe { patch::hook::patch_at(at, &code, &code) } {
                println!("a thread every {pause} ms: {e}");
                failed += 1;
            }
        }
        STOP.store(true, Relaxed);
        if let Some(churn) = churn {
            churn.join().unwrap();
        }
    }
    let pass = failed == 0 && black_box(site as extern "C" fn(u32) -> u32)(1) == 8;
    println!(
        "{} 800 patches, {failed} failed",
        if pass { "PASS" } else { "FAIL" }
    );
    std::process::exit(i32::from(!pass));
}
