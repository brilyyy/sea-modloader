//! For plugins of the one known game build: small helpers for hooks Sea's `Host::hook` cannot do: a 5-byte call site, a
//! short inline patch, and process-memory reads for the plugin's timer thread.
//! Every signature and address is checked by the caller before anything is written.
#![deny(unsafe_op_in_unsafe_fn)]

use sea_sdk::Host;
use std::sync::atomic::{AtomicPtr, Ordering};

/// SHA-256 of the original exe of the only build these addresses were read from.
pub const BUILD: &str = "8d4c47cdba44723b286a9297911e2583ac0b6d0e18d1701fc6085e03428de3b9";

/// The one `find` that gives the base: no mod touches this function.
pub const BASE_PATTERN: &str = "40 53 48 83 ec 40 f3 0f 10 42 44 48 8b d9";
pub const BASE_RVA: usize = 0x8abb30;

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

/// The memory services of [`Host`], so that the hook rules run in tests without the game.
///
/// # Safety
/// Every method is as the one of [`Host`].
#[allow(clippy::missing_safety_doc)]
pub trait Memory {
    unsafe fn find(&self, pattern: &str) -> Result<usize, String>;
    unsafe fn read(&self, address: usize, out: &mut [u8]) -> Result<(), String>;
    unsafe fn write(&self, address: usize, data: &[u8]) -> Result<(), String>;
    unsafe fn hook(
        &self,
        address: usize,
        pattern: &str,
        detour: *const (),
        original: &'static AtomicPtr<()>,
    ) -> Result<(), String>;
    unsafe fn patch(&self, _address: usize, _pattern: &str, _new: &[u8]) -> Result<(), String> {
        Err("no code to patch".into())
    }
    fn near(&self, _anchor: usize, _code: &[u8]) -> Result<usize, String> {
        Err("no code to patch".into())
    }
}

impl Memory for Host {
    unsafe fn find(&self, pattern: &str) -> Result<usize, String> {
        // SAFETY: the caller's contract, here and below.
        unsafe { Host::find(self, pattern) }.map_err(|e| e.0)
    }
    unsafe fn read(&self, address: usize, out: &mut [u8]) -> Result<(), String> {
        // SAFETY: as above.
        unsafe { Host::read(self, address, out) }.map_err(|e| e.0)
    }
    unsafe fn write(&self, address: usize, data: &[u8]) -> Result<(), String> {
        // SAFETY: as above.
        unsafe { Host::write(self, address, data) }.map_err(|e| e.0)
    }
    unsafe fn hook(
        &self,
        address: usize,
        pattern: &str,
        detour: *const (),
        original: &'static AtomicPtr<()>,
    ) -> Result<(), String> {
        // SAFETY: as above.
        unsafe { Host::hook(self, address, pattern, detour, original) }.map_err(|e| e.0)
    }
    unsafe fn patch(&self, address: usize, pattern: &str, new: &[u8]) -> Result<(), String> {
        // SAFETY: as above.
        unsafe { Host::patch(self, address, pattern, new) }.map_err(|e| e.0)
    }
    fn near(&self, anchor: usize, code: &[u8]) -> Result<usize, String> {
        Host::near(self, anchor, code).map_err(|e| e.0)
    }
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

/// A signed 32-bit relative displacement as a patch's four bytes.
pub fn rel32(from_after: usize, to: usize) -> Result<[u8; 4], String> {
    let delta = to as isize - from_after as isize;
    let delta =
        i32::try_from(delta).map_err(|_| format!("{to:x} is out of reach of {from_after:x}"))?;
    Ok(delta.to_le_bytes())
}

/// `mov rax, imm64; jmp rax`: an absolute jump for a page within rel32 reach.
pub fn abs_jump(to: usize) -> [u8; 12] {
    let mut out = [0u8; 12];
    out[0] = 0x48;
    out[1] = 0xb8;
    out[2..10].copy_from_slice(&(to as u64).to_le_bytes());
    out[10] = 0xff;
    out[11] = 0xe0;
    out
}

/// `e9 rel32` plus NOPs to fill `len` bytes (at least 5).
pub fn jump_patch(site: usize, to: usize, len: usize) -> Result<Vec<u8>, String> {
    if len < 5 {
        return Err("jump patch shorter than five bytes".into());
    }
    let mut out = vec![0x90; len];
    out[0] = 0xe9;
    out[1..5].copy_from_slice(&rel32(site + 5, to)?);
    Ok(out)
}

/// `call rel32` redirected to `to`.
pub fn call_disp(site: usize, to: usize) -> Result<[u8; 4], String> {
    rel32(site + 5, to)
}

/// The target of a `call rel32` at `call_site`, from its five bytes.
pub fn call_target(call_site: usize, bytes: &[u8]) -> Option<usize> {
    (bytes.len() >= 5 && bytes[0] == 0xe8).then(|| {
        let rel = i32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
        call_site.wrapping_add(5).wrapping_add_signed(rel as isize)
    })
}

/// Redirects the `call rel32` at `call_site` to `stub`, leaving the original target in the
/// returned `Patch`. `stub` must fit one page.
pub fn patch_call(
    memory: &impl Memory,
    call_site: usize,
    stub: &[u8],
    original: &AtomicPtr<()>,
) -> Result<Patch, String> {
    let mut bytes = [0u8; 5];
    // SAFETY: the build is verified by the caller.
    unsafe { memory.read(call_site, &mut bytes)? };
    let target = call_target(call_site, &bytes).ok_or("no call at the site")?;
    let page = memory.near(call_site, stub)?;
    let mut replacement = bytes;
    replacement[1..].copy_from_slice(&call_disp(call_site, page)?);
    // A resumed game thread can reach the detour before `patch` returns.
    original.store(target as *mut (), Ordering::Release);
    let expected: String = bytes.iter().map(|b| format!("{b:02x} ")).collect();
    // SAFETY: the whole verified instruction, and the stub is ready.
    unsafe { memory.patch(call_site, &expected, &replacement)? };
    Ok(Patch {
        call_site,
        target,
        page,
    })
}

/// Replaces the code at `site` if the current bytes match `pattern` (`??` wildcards).
pub fn patch_inline(
    memory: &impl Memory,
    site: usize,
    pattern: &str,
    replacement: &[u8],
) -> Result<(), String> {
    // SAFETY: the caller verified the build and the replacement.
    unsafe { memory.patch(site, pattern, replacement) }
}

/// Reads memory from another process context (the game). `false` on a bad address.
pub fn read_proc(address: usize, out: &mut [u8]) -> bool {
    if !(0x1_0000..0x7fff_ffff_0000).contains(&address) {
        return false;
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut got = 0usize;
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const _,
            out.as_mut_ptr() as *mut _,
            out.len(),
            &mut got,
        ) != 0
            && got == out.len()
    }
    #[cfg(not(windows))]
    {
        let _ = (address, out);
        false
    }
}

/// Writes memory in this process, also through read-only pages.
pub fn write_proc(address: usize, data: &[u8]) -> bool {
    if !(0x1_0000..0x7fff_ffff_0000).contains(&address) {
        return false;
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut got = 0usize;
        WriteProcessMemory(
            GetCurrentProcess(),
            address as *mut _,
            data.as_ptr() as *const _,
            data.len(),
            &mut got,
        ) != 0
            && got == data.len()
    }
    #[cfg(not(windows))]
    {
        let _ = (address, data);
        false
    }
}

pub struct Patch {
    pub call_site: usize,
    pub target: usize,
    pub page: usize,
}

impl Patch {
    /// Jumps to the code that was behind the call before us.
    pub fn stub_for(&self, detour: usize) -> Result<Vec<u8>, String> {
        if call_disp(self.call_site, detour).is_ok() {
            return jump_patch(self.call_site, detour, 5);
        }
        let _ = self.page;
        Ok(abs_jump(detour).to_vec())
    }
}

/// The wall clock `ago` seconds ago as `HH:MM:SS`, local time.
pub fn clock(ago: f64) -> String {
    #[cfg(windows)]
    let now = {
        let mut t = Default::default();
        // SAFETY: GetLocalTime only writes the record given to it.
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        u64::from(t.wHour) * 3600 + u64::from(t.wMinute) * 60 + u64::from(t.wSecond)
    };
    // Off Windows (tests only) UTC does.
    #[cfg(not(windows))]
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs());
    let at = (now % 86_400 + 86_400 - ago.max(0.0) as u64 % 86_400) % 86_400;
    format!("{:02}:{:02}:{:02}", at / 3600, at / 60 % 60, at % 60)
}

pub mod menu {
    //! A scrolling settings page for Sea's overlay and atomic config writes.

    use std::path::Path;

    pub const LINE: &str = "{key:Up}/{key:Down} choose  {key:Left}/{key:Right} change  0 save";

    pub struct Row {
        pub label: String,
        pub value: String,
        pub help: String,
    }

    const PAGE_ROWS: usize = 12;

    pub fn navigate(key: &str, selected: &mut usize, count: usize) -> bool {
        if count == 0 {
            return false;
        }
        let last = count - 1;
        *selected = match key {
            "Up" | "6" => selected.checked_sub(1).unwrap_or(last),
            "Down" | "7" => (*selected + 1) % count,
            "PageUp" => selected.saturating_sub(PAGE_ROWS),
            "PageDown" => (*selected + PAGE_ROWS).min(last),
            "Home" => 0,
            "End" => last,
            _ => return false,
        };
        true
    }

    /// Renders at most 40 lines and 4096 bytes. The rows scroll in pages around `selected`.
    pub fn render(
        title: &str,
        status: &[String],
        rows: &[Row],
        selected: usize,
        saved: bool,
    ) -> String {
        let mut lines: Vec<String> = Vec::new();
        if rows.len() > PAGE_ROWS {
            let index = selected.min(rows.len() - 1);
            lines.push(format!(
                "{title}   |   Page {}/{}   Row {}/{}",
                index / PAGE_ROWS + 1,
                rows.len().div_ceil(PAGE_ROWS),
                index + 1,
                rows.len()
            ));
        } else {
            lines.push(title.to_string());
        }
        for line in status.iter().take(4) {
            lines.push(line.clone());
        }
        lines.push(String::new());
        let rows_shown = PAGE_ROWS;
        if rows.is_empty() {
            lines.push("(no settings)".into());
        } else {
            let selected = selected.min(rows.len() - 1);
            let first = selected / rows_shown * rows_shown;
            let width = rows
                .iter()
                .skip(first)
                .take(rows_shown)
                .map(|r| r.label.chars().count())
                .max()
                .unwrap_or(0);
            for (i, row) in rows.iter().enumerate().skip(first).take(rows_shown) {
                lines.push(format!(
                    "{} {:width$}  {}",
                    if i == selected { '>' } else { ' ' },
                    row.label,
                    row.value
                ));
            }
        }
        lines.push(String::new());
        if let Some(row) = rows.get(selected.min(rows.len().saturating_sub(1))) {
            let mut help: String = row.help.chars().take(150).collect();
            if row.help.chars().count() > 150 {
                help.push_str("...");
            }
            lines.push(format!("? {help}"));
        } else {
            lines.push("? no setting".into());
        }
        lines.push(format!("{LINE}{}", if saved { "  saved" } else { "" }));
        while lines.len() > 40 {
            lines.pop();
        }
        let mut out = String::new();
        for line in lines {
            if out.len() + line.len() + 1 > 4096 {
                break;
            }
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    // The pages of the ported mods: the originals' rows, window, help and keys.

    /// Keys a ported page binds.
    pub const KEYS: [&str; 15] = [
        "Up", "Down", "Left", "Right", "6", "7", "8", "9", "0", "Enter", "PageUp", "PageDown",
        "Minus", "Home", "End",
    ];

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Press {
        Up,
        Down,
        Step {
            dir: i32,
            big: bool,
        },
        /// The original's `-` (off) and `+` (on).
        Set(bool),
        Save,
    }

    /// Sea has no names for the original's `,` `.` `=`: PageDown/PageUp, End or Minus, Home.
    pub fn press(key: &str) -> Option<Press> {
        let step = |dir, big| Some(Press::Step { dir, big });
        match key {
            "Up" | "6" => Some(Press::Up),
            "Down" | "7" => Some(Press::Down),
            "Left" | "8" => step(-1, false),
            "Right" | "9" => step(1, false),
            "PageDown" => step(-1, true),
            "PageUp" => step(1, true),
            "End" | "Minus" => Some(Press::Set(false)),
            "Home" => Some(Press::Set(true)),
            "0" | "Enter" => Some(Press::Save),
            _ => None,
        }
    }

    /// The row after Up or Down, wrapping.
    pub fn select(selected: usize, up: bool, count: usize) -> usize {
        (selected + if up { count - 1 } else { 1 }) % count
    }

    pub type Get<C, T> = fn(&mut C) -> &mut T;

    pub type Step<C> = Box<dyn Fn(&mut C, i32, bool)>;
    pub type Switching<C> = Box<dyn Fn(&mut C, bool)>;

    /// What the keys do to a row.
    pub enum Act<C> {
        Switch(Get<C, bool>),
        Num {
            get: Get<C, f32>,
            step: f64,
            big: f64,
            lo: f64,
            hi: f64,
            /// The value `-` sets; `None`: `-` and `+` do nothing.
            off: Option<f64>,
            /// The other end of a from - to pair, and whether this row is the from.
            pair: Option<(Get<C, f32>, bool)>,
        },
        Other {
            step: Step<C>,
            set: Option<Switching<C>>,
        },
    }

    pub struct Item<C> {
        /// Printed as `-- NAME` above the first row of it in the window; "" for none.
        pub sec: &'static str,
        pub label: String,
        /// The value as shown. Takes `&mut` only so that one accessor serves reading too.
        pub text: Box<dyn Fn(&mut C) -> String>,
        pub help: String,
        pub act: Act<C>,
    }

    impl<C> Item<C> {
        /// Applies a step or off/on. `last` keeps this row's value from before `-`.
        pub fn apply(&self, cfg: &mut C, defaults: &mut C, press: Press, last: &mut Option<f32>) {
            match (&self.act, press) {
                (Act::Switch(get), Press::Step { dir, .. }) => *get(cfg) = dir > 0,
                (Act::Switch(get), Press::Set(on)) => *get(cfg) = on,
                (
                    Act::Num {
                        get,
                        step,
                        big,
                        lo,
                        hi,
                        pair,
                        ..
                    },
                    Press::Step { dir, big: fast },
                ) => {
                    let amount = f64::from(dir) * step * if fast { *big } else { 1.0 };
                    let next = ((f64::from(*get(cfg)) + amount) * 1000.0 + 0.5).floor() / 1000.0;
                    let next = next.clamp(*lo, *hi) as f32;
                    *get(cfg) = next;
                    if let Some((other, from)) = pair {
                        let other = other(cfg);
                        if if *from { next > *other } else { next < *other } {
                            *other = next;
                        }
                    }
                }
                (
                    Act::Num {
                        get,
                        step,
                        lo,
                        hi,
                        off: Some(off),
                        ..
                    },
                    Press::Set(on),
                ) => {
                    let off = *off as f32;
                    let value = get(cfg);
                    if on {
                        if *value == off {
                            *value = last.unwrap_or(*get(defaults));
                            if *get(cfg) == off {
                                *get(cfg) = (f64::from(off) + step).clamp(*lo, *hi) as f32;
                            }
                        }
                    } else if *value != off {
                        *last = Some(*value);
                        *value = off;
                    }
                }
                (Act::Other { step, .. }, Press::Step { dir, big }) => step(cfg, dir, big),
                (Act::Other { set: Some(set), .. }, Press::Set(on)) => set(cfg, on),
                _ => {}
            }
        }
    }

    /// The originals' window of nine rows around the selection, with their section lines.
    pub fn window<C>(out: &mut Vec<String>, items: &[Item<C>], selected: usize, cfg: &mut C) {
        let first = selected
            .saturating_sub(4)
            .min(items.len().saturating_sub(9));
        let mut section = "";
        for (i, item) in items.iter().enumerate().skip(first).take(9) {
            if item.sec != section {
                section = item.sec;
                out.push(format!("-- {section}"));
            }
            out.push(line(i == selected, &item.label, &(item.text)(cfg)));
        }
    }

    pub fn line(selected: bool, label: &str, value: &str) -> String {
        let mark = if selected { "-->" } else { "   " };
        format!("{mark} {label}: {value}")
    }

    /// A blank line and the help of a row, wrapped at 105.
    pub fn what_it_does(out: &mut Vec<String>, help: &str) {
        out.push(String::new());
        let mut line = String::new();
        for word in help.split_whitespace() {
            if !line.is_empty() && line.len() + word.len() + 1 > 105 {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        if !line.is_empty() {
            out.push(line);
        }
    }

    /// The lines as one page, cut at Sea's 40 lines and 4096 bytes: it shows nothing otherwise.
    pub fn page(lines: &[String]) -> String {
        let mut out = String::new();
        for line in lines.iter().flat_map(|l| l.split('\n')).take(40) {
            if out.len() + line.len() + 1 > 4096 {
                break;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line);
        }
        out
    }

    /// Lua's `%.3g` for the small numbers of the pages.
    pub fn g3(v: f64) -> String {
        if v == 0.0 {
            return "0".into();
        }
        let decimals = (2 - v.abs().log10().floor() as i32).max(0) as usize;
        let mut text = format!("{v:.decimals$}");
        if text.contains('.') {
            text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
        }
        text
    }

    pub fn number(v: f32, decimals: usize) -> String {
        let mut text = format!("{v:.decimals$}");
        if text.contains('.') {
            while text.ends_with('0') {
                text.pop();
            }
            if text.ends_with('.') {
                text.pop();
            }
        }
        text
    }

    pub fn onoff(v: bool) -> &'static str {
        if v { "ON" } else { "off" }
    }

    /// Writes `config.toml` through a temporary file and a rename.
    pub fn save(folder: &Path, text: &str) -> Result<(), String> {
        let path = folder.join("config.toml");
        let tmp = folder.join("config.toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod menu_tests {
    use super::menu::*;

    #[test]
    fn short_last_page_and_wrap() {
        let mut selected = 0;
        for (key, want) in [
            ("Up", 24),
            ("7", 0),
            ("PageDown", 12),
            ("PageDown", 24),
            ("PageDown", 24),
            ("PageUp", 12),
            ("End", 24),
            ("Home", 0),
        ] {
            assert!(navigate(key, &mut selected, 25));
            assert_eq!(selected, want);
        }
        assert!(!navigate("Enter", &mut selected, 25));
        assert!(!navigate("Up", &mut selected, 0));
    }

    #[test]
    fn original_keys_window_and_off_on() {
        assert_eq!(press("PageDown"), Some(Press::Step { dir: -1, big: true }));
        assert_eq!(press("Minus"), Some(Press::Set(false)));
        assert_eq!(press("B"), None);
        assert_eq!(select(0, true, 5), 4);
        assert_eq!(
            (g3(2.29004), g3(50.0), g3(0.0)),
            ("2.29".into(), "50".into(), "0".into())
        );
        let item = |label: &str| Item::<f32> {
            sec: "S",
            label: label.into(),
            text: Box::new(|v| number(*v, 3)),
            help: String::new(),
            act: Act::Num {
                get: |v| v,
                step: 1.0,
                big: 5.0,
                lo: 0.0,
                hi: 8.0,
                off: Some(0.0),
                pair: None,
            },
        };
        let (mut v, mut def, mut last) = (3.0, 2.0, None);
        let row = item("a");
        for (key, want) in [
            (Press::Step { dir: 1, big: true }, 8.0),
            (Press::Set(false), 0.0),
            (Press::Set(true), 8.0),
        ] {
            row.apply(&mut v, &mut def, key, &mut last);
            assert_eq!(v, want);
        }
        let items: Vec<_> = (0..20).map(|i| item(&i.to_string())).collect();
        let mut out = Vec::new();
        window(&mut out, &items, 19, &mut v);
        assert_eq!(
            (out.len(), out[0].as_str(), out[9].as_str()),
            (10, "-- S", "--> 19: 8")
        );
        let mut out = Vec::new();
        what_it_does(&mut out, &"word ".repeat(100));
        assert!(out.iter().all(|l| l.len() <= 105) && out[1].starts_with("word"));
        assert_eq!(page(&vec!["x".into(); 60]).lines().count(), 40);
    }

    #[test]
    fn page_is_bounded() {
        let rows: Vec<_> = (0..80)
            .map(|i| Row {
                label: format!("row{i}"),
                value: "1".into(),
                help: "x".repeat(400),
            })
            .collect();
        let text = render("title", &["status".into()], &rows, 50, false);
        assert!(text.lines().count() <= 40);
        assert!(text.len() <= 4096);
        assert!(text.contains("> row50"));
        assert!(render("t", &[], &[], 0, true).contains("saved"));
        assert_eq!(number(1.50, 2), "1.5");
        assert_eq!(onoff(true), "ON");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_reach_and_stubs() {
        assert_eq!(rel32(0x1000, 0x1004).unwrap(), 4i32.to_le_bytes());
        assert!(rel32(0x1000, 0x2_0000_0000).is_err());
        assert_eq!(
            call_target(0x2000, &[0xe8, 0xfb, 0xff, 0xff, 0xff]),
            Some(0x2000)
        );
        assert_eq!(call_target(0x2000, &[0x90; 5]), None);
        let j = jump_patch(0x2000, 0x3000, 12).unwrap();
        assert_eq!(&j[..5], &[0xe9, 0xfb, 0x0f, 0x00, 0x00]);
        assert_eq!(&j[5..], &[0x90; 7]);
        let a = abs_jump(0x1_4000_1234);
        assert_eq!(&a[..2], &[0x48, 0xb8]);
        assert_eq!(&a[10..], &[0xff, 0xe0]);
    }
}
