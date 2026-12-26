//! Skips the logos, licence screens, opening movie and title screen with two one-byte writes to the
//! game's code in memory.
#![deny(unsafe_op_in_unsafe_fn)]

use sea_sdk::{Event, Host, Plugin, export_plugin};
use toml::de::DeTable;

/// SHA-256 of the original exe of the only build these patterns were read from.
const BUILD: &str = "8d4c47cdba44723b286a9297911e2583ac0b6d0e18d1701fc6085e03428de3b9";

struct Patch {
    name: &'static str,
    /// The byte that is written is `??`, so that the function is still found once it is.
    pattern: &'static str,
    offset: usize,
    old: u8,
    new: u8,
}

const LOGOS: Patch = Patch {
    name: "start_logos",
    pattern: "40 53 48 83 ec 20 48 8b d9 33 d2 48 8d 0d ?? ?? ?? ?? e8 ?? ?? ?? ?? 83 f8 01 ?? 20 \
              33 d2 48 8d 0d",
    offset: 0x1a,
    old: 0x74, // je
    new: 0xeb, // jmp: always the game's own skip path
};

const TITLE: Patch = Patch {
    name: "title_poll",
    pattern: "40 57 48 83 ec 20 48 8b f9 e8 ?? ?? ?? ?? ?? c0 0f 85 ?? ?? ?? ?? e8 ?? ?? ?? ?? 84 c0 \
              0f 85 ?? ?? ?? ?? 48 8d 4c 24 40 48 89 5c",
    offset: 0xe,
    old: 0x84, // test al,al
    new: 0x0c, // or al,c0: never zero, so the jne that follows accepts
};

// RVAs in this build, for the timing check.
const LOGOS_RVA: usize = 0x00a9_5870;
const BOOT_PHASE: usize = 0x036f_02fc;
const BOOT_OBJECT: usize = 0x036f_0298;

/// The memory services of [`Host`], so that the decisions run in tests without the game.
trait Memory {
    fn find(&self, pattern: &str) -> Result<usize, String>;
    fn read(&self, address: usize, out: &mut [u8]) -> Result<(), String>;
    fn write(&self, address: usize, data: &[u8]) -> Result<(), String>;
}

impl Memory for Host {
    fn find(&self, pattern: &str) -> Result<usize, String> {
        // SAFETY: only searches the image; `run` has checked the build the patterns are for.
        unsafe { Host::find(self, pattern) }.map_err(|e| e.0)
    }

    fn read(&self, address: usize, out: &mut [u8]) -> Result<(), String> {
        // SAFETY: Sea checks that the address is readable. What is read is code or one aligned
        // word of the boot state, and a stale value only changes a log line or refuses a write.
        unsafe { Host::read(self, address, out) }.map_err(|e| e.0)
    }

    fn write(&self, address: usize, data: &[u8]) -> Result<(), String> {
        // SAFETY: `apply` writes one byte that it has found by signature and checked, in the
        // verified build. A thread running there sees the old or the new instruction, both valid
        // and of the same length.
        unsafe { Host::write(self, address, data) }.map_err(|e| e.0)
    }
}

fn read_byte(memory: &impl Memory, address: usize) -> Result<u8, String> {
    let mut byte = [0];
    memory.read(address, &mut byte)?;
    Ok(byte[0])
}

/// Makes one write and logs one line. The address of the function, if the byte was written now.
fn apply(memory: &impl Memory, patch: &Patch, log: &mut impl FnMut(&str)) -> Option<usize> {
    let &Patch { name, old, new, .. } = patch;
    let attempt = || -> Result<Option<usize>, String> {
        let function = memory.find(patch.pattern)?;
        let address = function + patch.offset;
        let found = read_byte(memory, address)?;
        if found == new {
            return Ok(None);
        }
        if found != old {
            return Err(format!(
                "byte is {found:02x}, not {old:02x}; nothing written"
            ));
        }
        memory.write(address, &[new])?;
        let after = read_byte(memory, address)?;
        if after != new {
            return Err(format!("wrote {new:02x} but read back {after:02x}"));
        }
        Ok(Some(function))
    };
    let result = attempt();
    log(&match &result {
        Ok(Some(_)) => format!("{name}: {old:02x} -> {new:02x}"),
        Ok(None) => format!("{name}: already {new:02x}"),
        Err(e) => format!("{name}: {e}"),
    });
    result.ok().flatten()
}

/// Whether the game had not yet decided about the logos.
fn timing(memory: &impl Memory, base: usize) -> &'static str {
    let word = |address| {
        let mut bytes = [0; 4];
        memory.read(address, &mut bytes).ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    let state = || {
        let mut pointer = [0; 8];
        memory.read(base + BOOT_OBJECT, &mut pointer).ok()?;
        let object = usize::try_from(u64::from_le_bytes(pointer)).ok()?;
        word(object.checked_add(0x28).filter(|_| object != 0)?)
    };
    match word(base + BOOT_PHASE) {
        Some(0) => "in time",
        Some(1) => match state() {
            Some(..=5) => "in time",
            Some(_) => "too late",
            None => "unknown",
        },
        Some(2) => "too late",
        _ => "unknown",
    }
}

/// `false` refuses the build, with nothing searched or written.
fn run(memory: &impl Memory, build: &str, title: bool, log: &mut impl FnMut(&str)) -> bool {
    if build != BUILD {
        log(&format!("unknown game build {build}, nothing done"));
        return false;
    }
    // The logos first: each search takes a while, and their decision comes early.
    if let Some(function) = apply(memory, &LOGOS, log) {
        let base = function.wrapping_sub(LOGOS_RVA);
        log(&format!("intro: {}", timing(memory, base)));
    }
    if title {
        apply(memory, &TITLE, log);
    }
    true
}

/// `title = false` in `config.toml`, the only setting. The second value says what was not understood.
fn parse_config(text: &str) -> (bool, Option<String>) {
    let text = text.trim_start_matches('\u{feff}');
    // The line at a byte offset, without its comment, for the log.
    let not_understood = |at: usize| {
        let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        let line = text[start..].lines().next().unwrap_or_default();
        let line = line.split('#').next().unwrap_or_default().trim();
        format!("config.toml: not understood: {line}")
    };
    let table = match DeTable::parse(text) {
        Ok(table) => table,
        Err(e) => return (true, Some(not_understood(e.span().map_or(0, |s| s.start)))),
    };
    let mut title = true;
    let mut bad = None::<usize>;
    for (key, value) in table.get_ref() {
        match value.get_ref().as_bool() {
            Some(value) if key.get_ref() == "title" => title = value,
            // The first in the file, not in the table's order.
            _ => bad = Some(bad.map_or(key.span().start, |at| at.min(key.span().start))),
        }
    }
    (title, bad.map(not_understood))
}

struct SkipIntro;

impl Plugin for SkipIntro {
    fn event(&mut self, _: &Host, _: Event<'_>) {}
}

export_plugin!(|host: &Host| {
    let (title, bad) = parse_config(host.config());
    if let Some(bad) = bad {
        host.log(&bad);
    }
    run(host, host.build(), title, &mut |line| host.log(line)).then_some(SkipIntro)
});

#[cfg(test)]
mod tests;
