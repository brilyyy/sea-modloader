//! The safe side of the ABI: [`Host`] wraps Sea's function table, and `entry` and `event` turn
//! the C calls into calls on a [`Plugin`], with panics caught.

use crate::{
    abi::{self, EventRecord, HostRecord, ImageRecord, PluginRecord, Str},
    code,
    nav::Nav,
    shared::{Publisher, Shared},
};
use core::{
    ffi::c_void,
    ptr::null,
    sync::atomic::{AtomicPtr, Ordering},
};
use std::{
    any::Any,
    fmt,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    time::Duration,
};

/// What is known about the chosen match. `None` is unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchInfo {
    pub home: Option<u32>,
    pub away: Option<u32>,
    pub tournament: Option<u16>,
    pub stadium: Option<u32>,
    /// The matchday or knockout round, as `m.stage` in Luau.
    pub stage: Option<u32>,
    /// `"summer"` or `"winter"`.
    pub season: Option<&'static str>,
    /// `"day"` or `"night"`.
    pub time: Option<&'static str>,
    /// `"fine"`, `"cloudy"`, `"rain"` or `"snow"`.
    pub weather: Option<&'static str>,
    /// Of a two-legged tie, as `m.leg` in Luau.
    pub leg: Option<u32>,
    /// The kit numbers, from 1.
    pub home_kit: Option<u32>,
    pub away_kit: Option<u32>,
    pub home_gk_kit: Option<u32>,
    pub away_gk_kit: Option<u32>,
    /// Grass length (0 long, 1 normal, 2 short) and pitch condition (0 dry, 1 normal, 2 wet).
    pub grass: Option<u32>,
    pub pitch: Option<u32>,
}

impl Default for Image {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: None,
            page: false,
            enable: true,
        }
    }
}

/// The score and the clock of the running match, as `score` in Luau. All `None` is no match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub home: Option<u32>,
    pub away: Option<u32>,
    pub home_penalties: Option<u32>,
    pub away_penalties: Option<u32>,
    /// `"before"`, `"first_half"` and so on: see the scripting guide.
    pub period: Option<&'static str>,
    pub minute: Option<u32>,
}

/// Where [`Host::image`] shows a picture: the options of `ctx.overlay.image` in Luau.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Image {
    /// Of the top left corner, 0 to 1 of the screen.
    pub x: f32,
    pub y: f32,
    /// Above 0, up to 1 of the screen width. `None`: one image pixel per screen pixel.
    pub width: Option<f32>,
    /// Drawn only while this mod's overlay page is open.
    pub page: bool,
    /// `false` keeps the image loaded and placed but hides it. The default is `true`.
    pub enable: bool,
}

#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Event<'a> {
    MatchInfo(MatchInfo),
    /// Only the latest state is kept while the plugin is busy.
    Score(Score),
    /// The game loaded a file. Dropped when the queue is full.
    FileLoaded {
        path: &'a str,
        len: u64,
        replaced: bool,
    },
    /// A key bound with [`Host::bind`] was pressed.
    Key(&'a str),
    /// See [`Host::timer`].
    Timer,
    /// A message of the mod `from` that was asked for with [`Host::listen`]. `value` is JSON.
    Message {
        from: &'a str,
        name: &'a str,
        value: &'a str,
    },
    /// The mod `from` calls a function of [`Host::expose`]. Answer with [`Host::reply`], at once
    /// or later.
    Call {
        id: CallId,
        from: &'a str,
        name: &'a str,
        value: &'a str,
    },
    /// The end of a [`Host::call`]: its JSON value, or the problem.
    Reply {
        id: CallId,
        result: Result<&'a str, &'a str>,
    },
}

/// Names one sound, from [`Host::sound`].
pub type SoundId = u64;

/// Names one call, from [`Host::call`] or [`Event::Call`] to its end.
pub type CallId = u64;

/// The message Sea gave for a refused call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// For functions that give their errors as text.
impl From<Error> for String {
    fn from(error: Error) -> Self {
        error.0
    }
}

pub trait Plugin {
    /// Called on Sea's plugin thread, one event at a time. A panic ends the events.
    fn event(&mut self, host: &Host, event: Event<'_>);
}

/// Sea's services. It stays on the plugin thread.
///
/// Changes to rules, mounts, the overlay and keys take effect when the constructor or the event
/// handler returns.
pub struct Host {
    raw: HostRecord,
}

impl Host {
    #[cfg(test)]
    pub(crate) fn test(raw: HostRecord) -> Self {
        Self { raw }
    }

    /// Writes to `sea/sea.log` with the mod id, at most 100 lines per process.
    pub fn log(&self, message: &str) {
        // SAFETY: the function and context of one record.
        unsafe { (self.raw.log)(self.raw.ctx, Str::new(message)) }
    }

    /// The text of the mod's `config.toml` as it was when the plugin loaded, empty without it.
    pub fn config(&self) -> &str {
        // SAFETY: valid for the life of the process.
        unsafe { (self.raw.config)(self.raw.ctx).get() }
    }

    /// The mod's own folder.
    pub fn folder(&self) -> &Path {
        // SAFETY: valid for the life of the process.
        Path::new(unsafe { (self.raw.folder)(self.raw.ctx).get() })
    }

    fn check(&self, call: impl FnOnce(*mut Str) -> u32) -> Result<(), Error> {
        let mut error = Str::EMPTY;
        match call(&mut error) {
            abi::OK => Ok(()),
            // SAFETY: valid until the next call, and copied here.
            _ => Err(Error(unsafe { error.get() }.into())),
        }
    }

    /// As `ctx.rewrite` in Luau: `target` is a file under the mod's `content/`, `None` removes.
    pub fn rewrite(&self, source: &str, target: Option<&str>) -> Result<(), Error> {
        let target = target.map_or(Str::EMPTY, Str::new);
        // SAFETY: the function and context of one record, borrowed strings.
        self.check(|error| unsafe {
            (self.raw.rewrite)(self.raw.ctx, Str::new(source), target, error)
        })
    }

    /// As `ctx.mount` in Luau.
    pub fn mount(&self, folder: &str, on: bool) -> Result<(), Error> {
        // SAFETY: as above.
        self.check(|error| unsafe {
            (self.raw.mount)(self.raw.ctx, Str::new(folder), on.into(), error)
        })
    }

    /// The file the game would get for `path` at this moment if this mod were not there: its
    /// rules, mounts and `replace_cpk/` do not count. `None`: the game's own file.
    pub fn served(&self, path: &str) -> Option<PathBuf> {
        let mut file = Str::EMPTY;
        // SAFETY: the function and context of one record, a borrowed string, a valid output.
        let status = unsafe { (self.raw.served)(self.raw.ctx, Str::new(path), &mut file) };
        // SAFETY: valid until the next call, and copied here.
        (status == abi::OK).then(|| PathBuf::from(unsafe { file.get() }))
    }

    /// Whether the overlay shows this mod's page now; `false` when the overlay is off.
    pub fn page_open(&self) -> bool {
        // SAFETY: the function and context of one record.
        unsafe { (self.raw.page_open)(self.raw.ctx) != 0 }
    }

    /// As `ctx.overlay.image` in Luau: `path` is a PNG under the mod's `content/`, `None` removes.
    pub fn image(&self, path: &str, image: Option<Image>) -> Result<(), Error> {
        let record = image.map(|image| {
            let mut flags = 0;
            if image.width.is_some() {
                flags |= abi::IMAGE_WIDTH;
            }
            if image.page {
                flags |= abi::IMAGE_PAGE;
            }
            if !image.enable {
                flags |= abi::IMAGE_DISABLE;
            }
            ImageRecord {
                size: size_of::<ImageRecord>() as u32,
                flags,
                x: image.x,
                y: image.y,
                width: image.width.unwrap_or_default(),
            }
        });
        let options = record.as_ref().map_or(null(), std::ptr::from_ref);
        // SAFETY: as above; the record outlives the call.
        self.check(|error| unsafe {
            (self.raw.image)(self.raw.ctx, Str::new(path), options, error)
        })
    }

    /// As `ctx.overlay.text` in Luau. A script of the same mod that has text wins.
    pub fn overlay(&self, text: Option<&str>) -> Result<(), Error> {
        let text = text.map_or(Str::EMPTY, Str::new);
        // SAFETY: as above.
        self.check(|error| unsafe { (self.raw.overlay)(self.raw.ctx, text, error) })
    }

    /// Asks for [`Event::Key`], or stops it. Names as for `ctx.key` in Luau.
    pub fn bind(&self, key: &str, on: bool) -> Result<(), Error> {
        // SAFETY: as above.
        self.check(|error| unsafe { (self.raw.key)(self.raw.ctx, Str::new(key), on.into(), error) })
    }

    /// Asks for every [`Nav`] key, or stops it.
    pub fn bind_nav(&self, on: bool) -> Result<(), Error> {
        Nav::ALL.iter().try_for_each(|nav| self.bind(nav.key(), on))
    }

    /// While on, and while the overlay shows this mod's page, keys arrive as they are pressed:
    /// nothing is remapped and the page keys are plain letters. For a box the player types in.
    /// It came with ABI 1.4.
    pub fn typing(&self, on: bool) {
        // SAFETY: the function and context of one record.
        unsafe { (self.raw.typing)(self.raw.ctx, on.into()) }
    }

    /// The plugin's one repeating [`Event::Timer`], 0.1 s to a day. `None` stops it.
    pub fn timer(&self, every: Option<Duration>) -> Result<(), Error> {
        let seconds = match every {
            // Not zero, which would stop it.
            Some(every) => every.as_secs_f64().max(f64::MIN_POSITIVE),
            None => 0.0,
        };
        // SAFETY: as above.
        self.check(|error| unsafe { (self.raw.timer)(self.raw.ctx, seconds, error) })
    }

    /// As `ctx.emit` in Luau: `json` goes to whoever listens to `<this mod>:<name>`. With `keep`
    /// the last value is also given to who listens later.
    pub fn emit(&self, name: &str, json: &str, keep: bool) -> Result<(), Error> {
        let (name, json) = (Str::new(name), Str::new(json));
        // SAFETY: the function and context of one record, borrowed strings.
        self.check(|error| unsafe { (self.raw.emit)(self.raw.ctx, name, json, keep.into(), error) })
    }

    /// Asks for [`Event::Message`] of `"<mod id>:<name>"`, or stops it.
    pub fn listen(&self, topic: &str, on: bool) -> Result<(), Error> {
        // SAFETY: as above.
        self.check(|error| unsafe {
            (self.raw.listen)(self.raw.ctx, Str::new(topic), on.into(), error)
        })
    }

    /// As `ctx.expose` in Luau: asks for [`Event::Call`] of `name`, or stops it.
    pub fn expose(&self, name: &str, on: bool) -> Result<(), Error> {
        // SAFETY: as above.
        self.check(|error| unsafe {
            (self.raw.expose)(self.raw.ctx, Str::new(name), on.into(), error)
        })
    }

    /// As `ctx.call` in Luau. The end comes as [`Event::Reply`] with the returned id.
    pub fn call(&self, mod_id: &str, name: &str, json: &str) -> Result<CallId, Error> {
        let (mod_id, name, json) = (Str::new(mod_id), Str::new(name), Str::new(json));
        let mut id = 0;
        // SAFETY: as above, and a valid output.
        self.check(|error| unsafe {
            (self.raw.call)(self.raw.ctx, mod_id, name, json, &mut id, error)
        })?;
        Ok(id)
    }

    /// Ends an [`Event::Call`] with a JSON value or a problem. An error when the call has ended,
    /// for example after 10 s.
    pub fn reply(&self, id: CallId, result: Result<&str, &str>) -> Result<(), Error> {
        let failed = u32::from(result.is_err());
        let text = Str::new(result.unwrap_or_else(|problem| problem));
        // SAFETY: as above.
        self.check(|error| unsafe { (self.raw.reply)(self.raw.ctx, id, failed, text, error) })
    }

    /// As `ctx.sound` in Luau: a WAV or MP3 file under the mod's `content/`, `volume` 0 to 1.
    /// Starts at once. The id is for [`Host::stop_sound`].
    pub fn sound(&self, path: &str, volume: f32) -> Result<SoundId, Error> {
        let mut id = 0;
        // SAFETY: the function and context of one record, a borrowed string, a valid output.
        self.check(|error| unsafe {
            (self.raw.sound)(self.raw.ctx, Str::new(path), volume.into(), &mut id, error)
        })?;
        Ok(id)
    }

    /// Stops a sound at once, or fades it out over up to 60 s. Nothing for one that is over.
    pub fn stop_sound(&self, id: SoundId, fade: Duration) -> Result<(), Error> {
        // SAFETY: as above.
        self.check(|error| unsafe {
            (self.raw.stop_sound)(self.raw.ctx, id, fade.as_secs_f64(), error)
        })
    }

    /// The value saved under `key` as JSON, as `ctx.store.get` in Luau. A plugin has its own
    /// values, apart from those of the script of the same mod.
    pub fn store_get(&self, key: &str) -> Option<String> {
        let mut json = Str::EMPTY;
        // SAFETY: the function and context of one record, a borrowed string, a valid output.
        let status = unsafe { (self.raw.store_get)(self.raw.ctx, Str::new(key), &mut json) };
        // SAFETY: valid until the next call, and copied here.
        (status == abi::OK).then(|| unsafe { json.get() }.to_string())
    }

    /// Saves a JSON string, number or boolean; `"null"` removes the value.
    pub fn store_set(&self, key: &str, json: &str) -> Result<(), Error> {
        let (key, json) = (Str::new(key), Str::new(json));
        // SAFETY: as above.
        self.check(|error| unsafe { (self.raw.store_set)(self.raw.ctx, key, json, error) })
    }

    /// As `ctx.game.rule`: `{"when": {..}, "set": {..}}`, without `set` the rule goes.
    pub fn game_rule(&self, json: &str) -> Result<(), Error> {
        self.game("rule", json)
    }

    /// As `ctx.game.camera`: `{"distance": 1.4}`, or `null` for the game's own.
    pub fn camera(&self, json: &str) -> Result<(), Error> {
        self.game("camera", json)
    }

    /// As `ctx.game.uniform`: `{"right": 99}`, or `null` for the game's own.
    pub fn uniform(&self, json: &str) -> Result<(), Error> {
        self.game("uniform", json)
    }

    /// As `ctx.game.video`: `{"when": {..}, "path": "..usm"}`, without `path` the rule goes.
    pub fn video(&self, json: &str) -> Result<(), Error> {
        self.game("video", json)
    }

    fn game(&self, kind: &str, json: &str) -> Result<(), Error> {
        let (kind, json) = (Str::new(kind), Str::new(json));
        // SAFETY: the function and context of one record, borrowed strings.
        self.check(|error| unsafe { (self.raw.game)(self.raw.ctx, kind, json, error) })
    }

    /// A block of numbers this mod publishes as `<this mod>:<name>`, once per name. It came with
    /// ABI 1.4.
    pub fn publish(&self, name: &str) -> Result<Publisher, Error> {
        self.block(name, true).map(Publisher::new)
    }

    /// The block `"<mod id>:<name>"`, to read. The publisher may load later, or not at all.
    pub fn shared(&self, topic: &str) -> Result<Shared, Error> {
        self.block(topic, false).map(Shared::new)
    }

    fn block(&self, name: &str, own: bool) -> Result<&'static abi::SharedBlock, Error> {
        let mut block = null();
        // SAFETY: the function and context of one record, a borrowed string, a valid output.
        self.check(|error| unsafe {
            (self.raw.shared)(self.raw.ctx, Str::new(name), own.into(), &mut block, error)
        })?;
        // SAFETY: Sea's block, which is never moved or freed.
        unsafe { block.as_ref() }.ok_or_else(|| Error("no block".into()))
    }

    /// The name of the game build whose signatures Sea verified: a SHA-256, the same for every exe
    /// of that build, so not always that of the file on disk. A plugin that touches memory must
    /// refuse a build it was not made for.
    pub fn build(&self) -> &str {
        // SAFETY: valid for the life of the process.
        unsafe { (self.raw.build)(self.raw.ctx).get() }
    }

    /// The address of the only place in the game's image that matches, for example
    /// `"48 8b ?? ?? 90"`. No match or a second one is an error.
    ///
    /// # Safety
    /// Only finding an address is harmless; it is `unsafe` with the rest of the memory services
    /// because what it returns is only meaningful for the build the pattern was made for.
    pub unsafe fn find(&self, pattern: &str) -> Result<usize, Error> {
        let mut address = 0;
        // SAFETY: a borrowed string and a valid output.
        self.check(|error| unsafe {
            (self.raw.find)(self.raw.ctx, Str::new(pattern), &mut address, error)
        })?;
        Ok(address)
    }

    /// Copies memory. An unreadable address is an error.
    ///
    /// # Safety
    /// The game may be changing the bytes while they are copied.
    pub unsafe fn read(&self, address: usize, out: &mut [u8]) -> Result<(), Error> {
        // SAFETY: a valid output of that length.
        self.check(|error| unsafe {
            (self.raw.read)(self.raw.ctx, address, out.as_mut_ptr(), out.len(), error)
        })
    }

    /// Writes memory, also read-only and code pages, and restores their protection.
    ///
    /// # Safety
    /// Game threads keep running: the caller must know that nothing uses or runs these bytes
    /// while they change, and that the new ones are right for the build.
    pub unsafe fn write(&self, address: usize, data: &[u8]) -> Result<(), Error> {
        // SAFETY: a valid input of that length.
        self.check(|error| unsafe {
            (self.raw.write)(self.raw.ctx, address, data.as_ptr(), data.len(), error)
        })
    }

    /// Redirects the function at `address` to `detour` for good, with the other threads
    /// suspended. `pattern` must match the bytes there; it covers at least the first 14 bytes and
    /// every instruction they touch, none of which may jump, call or return. `original` receives
    /// a function that runs the replaced one, before the detour can be reached.
    ///
    /// # Safety
    /// `detour` and the original are called with the function's own ABI and signature. The detour
    /// runs on game threads: it must not unwind, and must not use `Host`.
    pub unsafe fn hook(
        &self,
        address: usize,
        pattern: &str,
        detour: *const (),
        original: &'static AtomicPtr<()>,
    ) -> Result<(), Error> {
        // SAFETY: a borrowed pattern and a slot that lives for ever.
        self.check(|error| unsafe {
            (self.raw.hook)(
                self.raw.ctx,
                address,
                Str::new(pattern),
                detour as usize,
                original,
                error,
            )
        })
    }

    /// Replaces code that [`Host::hook`] cannot, such as one `call`, with the other threads
    /// suspended outside of it. `pattern` must match the bytes there and be as long as `new`.
    /// It came with ABI 1.5.
    ///
    /// Sea takes this and [`Host::hook`] back if the plugin then refuses to load.
    ///
    /// # Safety
    /// The new bytes are right for the build, and what they jump to is ready.
    pub unsafe fn patch(&self, address: usize, pattern: &str, new: &[u8]) -> Result<(), Error> {
        // SAFETY: a borrowed pattern and a valid input of that length.
        self.check(|error| unsafe {
            (self.raw.patch)(
                self.raw.ctx,
                address,
                Str::new(pattern),
                new.as_ptr(),
                new.len(),
                error,
            )
        })
    }

    /// Sends the `call rel32` at `site` to `stub`, code that [`Host::near`] puts within reach, such as
    /// [`code::abs_jump`](crate::code::abs_jump) to a detour. Gives the function the call went to;
    /// `original` receives it too, before the stub can be reached.
    ///
    /// # Safety
    /// As [`Host::patch`]. The stub is called in place of that function, on game threads.
    pub unsafe fn patch_call(
        &self,
        site: usize,
        stub: &[u8],
        original: &AtomicPtr<()>,
    ) -> Result<usize, Error> {
        let mut old = [0; 5];
        // SAFETY: the caller's contract.
        unsafe { self.read(site, &mut old)? };
        let target =
            code::call_target(site, &old).ok_or_else(|| Error("no call at the site".into()))?;
        let page = self.near(site, stub)?;
        let mut new = old;
        new[1..].copy_from_slice(&code::rel32(site + 5, page)?);
        original.store(target as *mut (), Ordering::Release);
        let pattern: String = old.iter().map(|b| format!("{b:02x} ")).collect();
        // SAFETY: one whole instruction, and the stub is ready.
        unsafe { self.patch(site, &pattern, &new)? };
        Ok(target)
    }

    /// Puts `code`, at most 4,096 bytes, in an executable page that a `rel32` at `anchor`
    /// reaches, for good. The page is read-only. It came with ABI 1.5.
    pub fn near(&self, anchor: usize, code: &[u8]) -> Result<usize, Error> {
        let mut address = 0;
        // SAFETY: a valid input of that length and a valid output.
        self.check(|error| unsafe {
            (self.raw.near)(
                self.raw.ctx,
                anchor,
                code.as_ptr(),
                code.len(),
                &mut address,
                error,
            )
        })?;
        Ok(address)
    }
}

/// What [`PluginRecord::plugin`] points to.
struct State<P> {
    host: Host,
    plugin: P,
    /// It panicked, so it gets no more events.
    dead: bool,
}

/// Runs `f`, logging its panic instead of letting it leave the plugin.
fn contain<T>(host: &Host, f: impl FnOnce() -> T) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => Some(value),
        Err(payload) => {
            host.log(&format!("panic: {}", message(&*payload)));
            // Its drop could panic again.
            std::mem::forget(payload);
            None
        }
    }
}

fn message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown")
}

/// Gives a closure without an annotated parameter its signature.
#[doc(hidden)]
pub fn constructor<P, F: FnOnce(&Host) -> Option<P>>(new: F) -> F {
    new
}

/// What [`export_plugin!`](crate::export_plugin) calls.
///
/// # Safety
/// `host` is null or a host record that lives as long as the process; `out` is null or writable.
pub unsafe fn entry<P: Plugin + 'static>(
    host: *const HostRecord,
    out: *mut *const PluginRecord,
    new: impl FnOnce(&Host) -> Option<P>,
) -> u32 {
    // SAFETY: the caller's contract.
    let raw = match unsafe { abi::host_record(host) } {
        Ok(raw) if !out.is_null() => raw,
        Ok(_) => return abi::REFUSED,
        Err(_) => return abi::WRONG_VERSION,
    };
    let host = Host { raw };
    let plugin = match contain(&host, || new(&host)) {
        Some(Some(plugin)) => plugin,
        Some(None) => return abi::REFUSED,
        None => return abi::PANIC,
    };
    let state = Box::new(State {
        host,
        plugin,
        dead: false,
    });
    // Both leaked: a plugin is never unloaded.
    let record = Box::new(PluginRecord {
        size: size_of::<PluginRecord>() as u32,
        version: abi::VERSION,
        plugin: Box::into_raw(state).cast(),
        event: Some(event::<P>),
    });
    // SAFETY: not null, checked above.
    unsafe { out.write(Box::into_raw(record)) };
    abi::OK
}

/// # Safety
/// `state` comes from [`entry`] for the same `P`, on one thread at a time; `record` is null or an
/// event record whose text is valid for the call.
unsafe extern "C" fn event<P: Plugin>(state: *mut c_void, record: *const EventRecord) -> u32 {
    // SAFETY: the caller's contract; Sea never enters a plugin twice.
    let state = unsafe { &mut *state.cast::<State<P>>() };
    if state.dead {
        return abi::PANIC;
    }
    if record.is_null() {
        return abi::OK;
    }
    // SAFETY: the size comes first.
    if (unsafe { record.cast::<u32>().read() } as usize) < size_of::<EventRecord>() {
        return abi::OK;
    }
    // SAFETY: the record holds at least what we know of it.
    let record = unsafe { record.read() };
    // SAFETY: valid for this call.
    let text = unsafe { record.text.get() };
    // SAFETY: likewise.
    let (from, value) = unsafe { (record.from.get(), record.value.get()) };
    let Some(event) = decode(&record, text, from, value) else {
        return abi::OK;
    };
    let State { host, plugin, dead } = state;
    if contain(host, || plugin.event(host, event)).is_none() {
        *dead = true;
        return abi::PANIC;
    }
    abi::OK
}

/// The record as an [`Event`]; `None` for a kind added by a newer Sea.
fn decode<'a>(
    record: &EventRecord,
    text: &'a str,
    from: &'a str,
    value: &'a str,
) -> Option<Event<'a>> {
    let known = |bit| record.known & bit != 0;
    // `None` also for a name added by a newer Sea.
    let named =
        |names: &[&'static str], code: u32| names.get((code as usize).checked_sub(1)?).copied();
    Some(match record.kind {
        abi::MATCH_INFO => Event::MatchInfo(MatchInfo {
            home: known(abi::HOME).then_some(record.home),
            away: known(abi::AWAY).then_some(record.away),
            tournament: known(abi::TOURNAMENT).then_some(record.tournament as u16),
            stadium: known(abi::STADIUM).then_some(record.stadium),
            stage: known(abi::STAGE).then_some(record.stage),
            season: named(&abi::SEASONS, record.season),
            time: named(&abi::TIMES, record.time),
            weather: named(&abi::WEATHERS, record.weather),
            leg: known(abi::LEG).then_some(record.leg),
            home_kit: known(abi::HOME_KIT).then_some(record.home_kit),
            away_kit: known(abi::AWAY_KIT).then_some(record.away_kit),
            home_gk_kit: known(abi::HOME_GK_KIT).then_some(record.home_gk_kit),
            away_gk_kit: known(abi::AWAY_GK_KIT).then_some(record.away_gk_kit),
            grass: known(abi::GRASS).then_some(record.grass),
            pitch: known(abi::PITCH).then_some(record.pitch),
        }),
        abi::SCORE => Event::Score(Score {
            home: known(abi::HOME).then_some(record.home),
            away: known(abi::AWAY).then_some(record.away),
            home_penalties: known(abi::HOME_PENALTIES).then_some(record.home_penalties),
            away_penalties: known(abi::AWAY_PENALTIES).then_some(record.away_penalties),
            period: named(&abi::PERIODS, record.period),
            minute: known(abi::MINUTE).then_some(record.minute),
        }),
        abi::FILE_LOADED => Event::FileLoaded {
            path: text,
            len: record.len,
            replaced: record.replaced != 0,
        },
        abi::KEY => Event::Key(text),
        abi::TIMER => Event::Timer,
        abi::MESSAGE => Event::Message {
            from,
            name: text,
            value,
        },
        abi::CALL => Event::Call {
            id: record.id,
            from,
            name: text,
            value,
        },
        abi::REPLY => Event::Reply {
            id: record.id,
            result: if record.failed == 0 {
                Ok(value)
            } else {
                Err(value)
            },
        },
        _ => return None,
    })
}
