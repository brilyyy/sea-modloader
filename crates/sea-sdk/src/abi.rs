//! The C records between Sea and a plugin.
//!
//! Every record starts with its size in bytes. New fields go only at the end, so a reader accepts
//! a larger record and refuses a smaller one. A change that breaks this raises [`MAJOR`].
//! Strings are UTF-8, not terminated, and borrowed for the call unless said otherwise.

use core::{
    ffi::c_void,
    mem::size_of,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering},
};

pub const MAJOR: u16 = 1;
pub const MINOR: u16 = 5;
/// Major in the high half.
pub const VERSION: u32 = (MAJOR as u32) << 16 | MINOR as u32;

/// The exported entry point, [`Entry`].
pub const ENTRY: &str = "sea_plugin";

/// Status of [`Entry`] and [`EventFn`].
pub const OK: u32 = 0;
pub const REFUSED: u32 = 1;
pub const WRONG_VERSION: u32 = 2;
pub const PANIC: u32 = 3;

pub const MATCH_INFO: u32 = 1;
pub const FILE_LOADED: u32 = 2;
pub const KEY: u32 = 3;
pub const TIMER: u32 = 4;
pub const MESSAGE: u32 = 5;
pub const CALL: u32 = 6;
pub const REPLY: u32 = 7;
pub const SCORE: u32 = 8;

/// Bits of [`EventRecord::known`].
pub const HOME: u32 = 1;
pub const AWAY: u32 = 2;
pub const TOURNAMENT: u32 = 4;
pub const STADIUM: u32 = 8;
pub const STAGE: u32 = 16;
pub const LEG: u32 = 32;
pub const HOME_KIT: u32 = 64;
pub const AWAY_KIT: u32 = 128;
pub const HOME_GK_KIT: u32 = 256;
pub const AWAY_GK_KIT: u32 = 512;
pub const HOME_PENALTIES: u32 = 1024;
pub const AWAY_PENALTIES: u32 = 2048;
pub const MINUTE: u32 = 4096;
pub const GRASS: u32 = 8192;
pub const PITCH: u32 = 16384;

/// The names behind [`EventRecord::season`], `time` and `weather`: 0 is unknown, `n + 1` is `n`.
pub const SEASONS: [&str; 2] = ["summer", "winter"];
pub const TIMES: [&str; 2] = ["day", "night"];
pub const WEATHERS: [&str; 4] = ["fine", "cloudy", "rain", "snow"];
/// Likewise for [`EventRecord::period`].
pub const PERIODS: [&str; 11] = [
    "before",
    "first_half",
    "half_time",
    "second_half",
    "full_time",
    "extra_first_half",
    "extra_half_time",
    "extra_second_half",
    "extra_full_time",
    "penalties",
    "finished",
];

/// Bits of [`ImageRecord::flags`].
pub const IMAGE_WIDTH: u32 = 1;
pub const IMAGE_PAGE: u32 = 2;
/// The image is hidden while its slot in the placement stays. A new flag; old plugins leave it 0.
pub const IMAGE_DISABLE: u32 = 4;

/// How many numbers one [`SharedBlock`] holds.
pub const SHARED_VALUES: usize = 31;

/// Numbers one plugin publishes for the others, for [`HostRecord::shared`]. A seqlock: `seq` is 0
/// before the first write and odd during one, or after [`SharedBlock::clear`]; `data` are `f32` bits, `NaN` for "not set". It never
/// moves and is never freed.
#[repr(C)]
#[derive(Debug)]
pub struct SharedBlock {
    pub seq: AtomicU32,
    pub data: [AtomicU32; SHARED_VALUES],
}

impl SharedBlock {
    pub const fn new() -> Self {
        Self {
            seq: AtomicU32::new(0),
            data: [const { AtomicU32::new(0) }; SHARED_VALUES],
        }
    }

    /// For Sea, when the writer of the block is gone: readers get `None` until the next write. `seq` is
    /// left odd and not set back to 0, so that a reader in the middle never sees the same number again.
    pub fn clear(&self) {
        if self.seq.load(Ordering::Relaxed) != 0 {
            self.seq.fetch_or(1, Ordering::Release);
        }
    }
}

impl Default for SharedBlock {
    fn default() -> Self {
        Self::new()
    }
}

/// Where an image shows, for [`HostRecord::image`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImageRecord {
    pub size: u32,
    pub flags: u32,
    pub x: f32,
    pub y: f32,
    /// Read with [`IMAGE_WIDTH`].
    pub width: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Str {
    pub ptr: *const u8,
    pub len: usize,
}

impl Str {
    pub const EMPTY: Self = Self {
        ptr: core::ptr::null(),
        len: 0,
    };

    pub fn new(s: &str) -> Self {
        Self {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    /// Empty for a null pointer or bytes that are not UTF-8.
    ///
    /// # Safety
    /// `ptr` is null or points to `len` readable bytes that outlive `'a`.
    pub unsafe fn get<'a>(self) -> &'a str {
        if self.ptr.is_null() {
            return "";
        }
        // SAFETY: the caller's contract.
        let bytes = unsafe { core::slice::from_raw_parts(self.ptr, self.len) };
        core::str::from_utf8(bytes).unwrap_or("")
    }
}

/// What Sea offers. Lives as long as the process. `ctx` is passed back to every function; all of
/// them must be called from the plugin thread. A function with an `error` output returns [`OK`],
/// or sets `error` to a message valid until the next call.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostRecord {
    pub size: u32,
    pub version: u32,
    pub ctx: *mut c_void,
    pub log: unsafe extern "C" fn(ctx: *mut c_void, message: Str),
    /// Both valid for the life of the process.
    pub config: unsafe extern "C" fn(ctx: *mut c_void) -> Str,
    pub folder: unsafe extern "C" fn(ctx: *mut c_void) -> Str,
    /// A null `target.ptr` removes the rule.
    pub rewrite:
        unsafe extern "C" fn(ctx: *mut c_void, source: Str, target: Str, error: *mut Str) -> u32,
    pub mount: unsafe extern "C" fn(ctx: *mut c_void, folder: Str, on: u32, error: *mut Str) -> u32,
    /// A null `text.ptr` removes the page.
    pub overlay: unsafe extern "C" fn(ctx: *mut c_void, text: Str, error: *mut Str) -> u32,
    pub key: unsafe extern "C" fn(ctx: *mut c_void, name: Str, on: u32, error: *mut Str) -> u32,
    /// Zero stops the timer.
    pub timer: unsafe extern "C" fn(ctx: *mut c_void, seconds: f64, error: *mut Str) -> u32,
    /// Valid for the life of the process.
    pub build: unsafe extern "C" fn(ctx: *mut c_void) -> Str,
    pub find: unsafe extern "C" fn(
        ctx: *mut c_void,
        pattern: Str,
        address: *mut usize,
        error: *mut Str,
    ) -> u32,
    pub read: unsafe extern "C" fn(
        ctx: *mut c_void,
        address: usize,
        out: *mut u8,
        len: usize,
        error: *mut Str,
    ) -> u32,
    pub write: unsafe extern "C" fn(
        ctx: *mut c_void,
        address: usize,
        data: *const u8,
        len: usize,
        error: *mut Str,
    ) -> u32,
    pub hook: unsafe extern "C" fn(
        ctx: *mut c_void,
        address: usize,
        pattern: Str,
        detour: usize,
        original: *const AtomicPtr<()>,
        error: *mut Str,
    ) -> u32,
    // Since 1.1.
    /// [`OK`] sets `file`, valid until the next call. [`REFUSED`]: the game's own file.
    pub served: unsafe extern "C" fn(ctx: *mut c_void, path: Str, file: *mut Str) -> u32,
    pub page_open: unsafe extern "C" fn(ctx: *mut c_void) -> u32,
    /// A null `options` removes the image.
    pub image: unsafe extern "C" fn(
        ctx: *mut c_void,
        path: Str,
        options: *const ImageRecord,
        error: *mut Str,
    ) -> u32,
    // Since 1.2. Values are JSON text.
    pub emit: unsafe extern "C" fn(
        ctx: *mut c_void,
        name: Str,
        json: Str,
        keep: u32,
        error: *mut Str,
    ) -> u32,
    pub listen: unsafe extern "C" fn(ctx: *mut c_void, topic: Str, on: u32, error: *mut Str) -> u32,
    pub expose: unsafe extern "C" fn(ctx: *mut c_void, name: Str, on: u32, error: *mut Str) -> u32,
    /// Sets `id`, which the [`REPLY`] event has.
    pub call: unsafe extern "C" fn(
        ctx: *mut c_void,
        mod_id: Str,
        name: Str,
        json: Str,
        id: *mut u64,
        error: *mut Str,
    ) -> u32,
    /// `text` is the problem when `failed` is not 0, else JSON.
    pub reply: unsafe extern "C" fn(
        ctx: *mut c_void,
        id: u64,
        failed: u32,
        text: Str,
        error: *mut Str,
    ) -> u32,
    /// Sets `id`, for `stop_sound`.
    pub sound: unsafe extern "C" fn(
        ctx: *mut c_void,
        path: Str,
        volume: f64,
        id: *mut u64,
        error: *mut Str,
    ) -> u32,
    pub stop_sound:
        unsafe extern "C" fn(ctx: *mut c_void, id: u64, fade: f64, error: *mut Str) -> u32,
    /// [`OK`] sets `json`, valid until the next call. [`REFUSED`]: no such value.
    pub store_get: unsafe extern "C" fn(ctx: *mut c_void, key: Str, json: *mut Str) -> u32,
    /// JSON `null` removes the value.
    pub store_set:
        unsafe extern "C" fn(ctx: *mut c_void, key: Str, json: Str, error: *mut Str) -> u32,
    /// `kind` is `rule`, `camera`, `uniform` or `video`.
    pub game: unsafe extern "C" fn(ctx: *mut c_void, kind: Str, json: Str, error: *mut Str) -> u32,
    // Since 1.4.
    /// Sets `block`, valid for the life of the process. With `own`, `name` is a name of this mod and
    /// the block may be written; else it is `<mod id>:<name>` and is only read.
    pub shared: unsafe extern "C" fn(
        ctx: *mut c_void,
        name: Str,
        own: u32,
        block: *mut *const SharedBlock,
        error: *mut Str,
    ) -> u32,
    /// Since 1.4. Whether the keys of this mod's page arrive unchanged, for typing.
    pub typing: unsafe extern "C" fn(ctx: *mut c_void, on: u32),
    // Since 1.5.
    /// Replaces the bytes at `address` that match `pattern`, which has `len` of them.
    pub patch: unsafe extern "C" fn(
        ctx: *mut c_void,
        address: usize,
        pattern: Str,
        data: *const u8,
        len: usize,
        error: *mut Str,
    ) -> u32,
    /// Sets `address` to an executable page with the code, for the life of the process.
    pub near: unsafe extern "C" fn(
        ctx: *mut c_void,
        anchor: usize,
        code: *const u8,
        len: usize,
        address: *mut usize,
        error: *mut Str,
    ) -> u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventRecord {
    pub size: u32,
    pub kind: u32,
    /// Which of the match fields are known.
    pub known: u32,
    pub home: u32,
    pub away: u32,
    pub tournament: u32,
    pub stadium: u32,
    pub replaced: u32,
    pub len: u64,
    /// The file path, the key name, or the name of a message or function.
    pub text: Str,
    // Since 1.1.
    pub stage: u32,
    pub season: u32,
    pub time: u32,
    pub weather: u32,
    // Since 1.2.
    /// The mod that sent a [`MESSAGE`] or [`CALL`].
    pub from: Str,
    /// Its JSON value, or that of a [`REPLY`], which is the problem when `failed` is not 0.
    pub value: Str,
    /// Of a [`CALL`] or [`REPLY`].
    pub id: u64,
    pub failed: u32,
    /// Of a [`MATCH_INFO`].
    pub leg: u32,
    pub home_kit: u32,
    pub away_kit: u32,
    pub home_gk_kit: u32,
    pub away_gk_kit: u32,
    /// Of a [`SCORE`], with `home` and `away` as the goals. `period` is as `season` is.
    pub home_penalties: u32,
    pub away_penalties: u32,
    pub period: u32,
    pub minute: u32,
    // Since 1.4.
    /// Of a [`MATCH_INFO`], 0 to 2, read with [`GRASS`] and [`PITCH`].
    pub grass: u32,
    pub pitch: u32,
}

impl EventRecord {
    pub fn new(kind: u32) -> Self {
        Self {
            size: size_of::<Self>() as u32,
            kind,
            known: 0,
            home: 0,
            away: 0,
            tournament: 0,
            stadium: 0,
            replaced: 0,
            len: 0,
            text: Str::EMPTY,
            stage: 0,
            season: 0,
            time: 0,
            weather: 0,
            from: Str::EMPTY,
            value: Str::EMPTY,
            id: 0,
            failed: 0,
            leg: 0,
            home_kit: 0,
            away_kit: 0,
            home_gk_kit: 0,
            away_gk_kit: 0,
            home_penalties: 0,
            away_penalties: 0,
            period: 0,
            minute: 0,
            grass: 0,
            pitch: 0,
        }
    }
}

pub type EventFn = unsafe extern "C" fn(plugin: *mut c_void, event: *const EventRecord) -> u32;

/// What a plugin gives back. Lives as long as the process.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PluginRecord {
    pub size: u32,
    pub version: u32,
    pub plugin: *mut c_void,
    pub event: Option<EventFn>,
}

/// Sets `out` when it returns [`OK`].
pub type Entry =
    unsafe extern "C" fn(host: *const HostRecord, out: *mut *const PluginRecord) -> u32;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Missing,
    TooSmall(u32),
    Version(u32),
}

impl core::fmt::Display for Refusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Missing => f.write_str("a record or function is missing"),
            Self::TooSmall(size) => write!(f, "a record of {size} bytes is too small"),
            Self::Version(v) => write!(
                f,
                "ABI version {}.{}, this is {MAJOR}.{MINOR}",
                v >> 16,
                v & 0xffff
            ),
        }
    }
}

/// The size and version every record starts with.
const HEADER_BYTES: usize = 2 * size_of::<u32>();

/// Copies the known part of a record that starts with its size and version.
///
/// # Safety
/// `record` is null or points to as many readable bytes as its first field says, at least 4.
/// `T` is a `repr(C)` record of this module that starts with `size` and `version`.
unsafe fn known<T: Copy>(record: *const T) -> Result<T, Refusal> {
    if record.is_null() {
        return Err(Refusal::Missing);
    }
    // SAFETY: the size comes first; the rest is read only when the record holds all of it.
    let size = unsafe { record.cast::<u32>().read() };
    if (size as usize) < HEADER_BYTES {
        return Err(Refusal::TooSmall(size));
    }
    // SAFETY: at least 8 bytes (`HEADER_BYTES`), the version after the size.
    let version = unsafe { record.cast::<u32>().add(1).read() };
    if version >> 16 != u32::from(MAJOR) {
        return Err(Refusal::Version(version));
    }
    if (size as usize) < size_of::<T>() {
        return Err(Refusal::TooSmall(size));
    }
    // SAFETY: the record holds at least a `T`.
    Ok(unsafe { record.read() })
}

/// # Safety
/// `record` is null or a host record as long as its size field says.
pub unsafe fn host_record(record: *const HostRecord) -> Result<HostRecord, Refusal> {
    // SAFETY: the caller's contract.
    unsafe { known(record) }
}

/// The plugin's record and its event function, as Sea accepts them.
///
/// # Safety
/// `record` is null or a plugin record as long as its size field says.
pub unsafe fn plugin_record(
    record: *const PluginRecord,
) -> Result<(PluginRecord, EventFn), Refusal> {
    // SAFETY: the caller's contract.
    let record = unsafe { known(record) }?;
    Ok((record, record.event.ok_or(Refusal::Missing)?))
}
