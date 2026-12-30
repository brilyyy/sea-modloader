//! The game's own "rain later": now and then it rolls dice while the weather is `"rain_later"`. The plan
//! of the engine decides what falls, so the chance is set to 0.

use sea_sdk::Host;

/// `cmp eax, 30; jae; mov dl, 1; mov rcx, rbx; call`: rain starts when the roll (0 to 99) is below.
pub const DICE: &str = "83 f8 ?? 73 ?? b2 01 48 8b cb e8";

/// The dice never start it. Only where the plan is held, else the game keeps its 30 in 100.
#[allow(unsafe_code)]
pub fn quiet(host: &Host) {
    // SAFETY: only finds an address, then changes the number of the compare, one byte, checked against
    // the pattern.
    let done = unsafe {
        host.find(DICE)
            .and_then(|at| host.patch(at, "83 f8 ??", &[0x83, 0xf8, 0]))
    };
    if let Err(e) = done {
        host.log(&format!(
            "rain_later keeps the game's own chance too: {}",
            e.0
        ));
    }
}
