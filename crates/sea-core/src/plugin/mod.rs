//! Loads `plugin.dll` files and passes them events, through the ABI in `sea_sdk::abi`. What a
//! plugin can ask of Sea is in [`services`]. Also compiled into `examples/plugin.rs`.

mod services;

use crate::patch::hook;
use sea_script::{Native, PluginEvent, Receive};
use sea_sdk::abi::{self, EventRecord, HostRecord, PluginRecord, Str};
use std::{
    cell::RefCell,
    io,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::null,
    rc::Rc,
    thread::{self, ThreadId},
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};

/// What the services of one plugin work on.
struct Context {
    native: Rc<Native>,
    /// Everything here is for this thread only.
    thread: ThreadId,
    folder: String,
    config: String,
    error: RefCell<String>,
    /// The code the plugin changed, while it loads. `None` afterwards.
    changes: RefCell<Option<Vec<Change>>>,
}

/// Code of the game that a plugin replaced.
struct Change {
    address: usize,
    old: Vec<u8>,
    new: Vec<u8>,
}

impl Context {
    fn changed(&self, change: Change) {
        if let Some(changes) = &mut *self.changes.borrow_mut() {
            changes.push(change);
        }
    }

    /// Puts back what a refused plugin changed, the last first. The DLL and its pages stay: a
    /// thread of the game may be in them.
    fn take_back(&self, changes: Vec<Change>) {
        for Change { address, old, new } in changes.into_iter().rev() {
            // SAFETY: the bytes that were there before, if nobody else changed them since.
            if let Err(e) = unsafe { hook::patch_at(address, &new, &old) } {
                self.native
                    .log(&format!("change at {address:x} not taken back: {e}"));
            }
        }
    }
}

struct Loaded {
    plugin: PluginRecord,
    event: abi::EventFn,
}

/// `None`, with a log line, if the plugin cannot be used. The DLL is never unloaded.
pub fn load(native: &Rc<Native>) -> Option<Box<dyn Receive>> {
    match open(native) {
        Ok(loaded) => {
            native.log("plugin loaded");
            Some(Box::new(loaded))
        }
        Err(e) => {
            native.log(&format!("plugin refused: {e}"));
            None
        }
    }
}

fn open(native: &Rc<Native>) -> Result<Loaded, String> {
    let config = native.config()?;
    let folder = native.folder.to_str().ok_or("folder is not Unicode")?;
    // Both leaked: the DLL is never unloaded and may keep the pointers.
    let context = Box::leak(Box::new(Context {
        native: native.clone(),
        thread: thread::current().id(),
        folder: folder.into(),
        config,
        error: RefCell::default(),
        changes: RefCell::new(Some(Vec::new())),
    }));
    let host = Box::leak(Box::new(services::host_record(context)));
    // SAFETY: the leaked context above, only shared from here on.
    let context: &Context = unsafe { &*host.ctx.cast() };
    let loaded = start(native, host);
    let changes = context.changes.take().unwrap_or_default();
    if loaded.is_err() {
        context.take_back(changes);
    }
    loaded
}

/// Loads the DLL and lets it start.
fn start(native: &Native, host: &'static HostRecord) -> Result<Loaded, String> {
    let entry = entry_point(&native.folder.join("plugin.dll"))?;
    let mut out: *const PluginRecord = null();
    // SAFETY: a whole host record that lives for ever and a valid output.
    match unsafe { entry(host, &mut out) } {
        abi::OK => {}
        abi::REFUSED => return Err("it refused to load".into()),
        abi::WRONG_VERSION => {
            return Err(format!(
                "it needs another ABI than {}.{}",
                abi::MAJOR,
                abi::MINOR
            ));
        }
        abi::PANIC => return Err("it panicked while loading".into()),
        status => return Err(format!("unknown status {status}")),
    }
    // SAFETY: the plugin's record, as long as it says.
    let (plugin, event) = unsafe { abi::plugin_record(out) }.map_err(|e| e.to_string())?;
    Ok(Loaded { plugin, event })
}

/// Loads the DLL and finds the function that the ABI says it exports.
fn entry_point(dll: &Path) -> Result<abi::Entry, String> {
    let path: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a terminated absolute path. The user marked this plugin `native:` in `mods`.
    let module = unsafe {
        LoadLibraryExW(
            path.as_ptr(),
            std::ptr::null_mut(),
            LOAD_WITH_ALTERED_SEARCH_PATH,
        )
    };
    if module.is_null() {
        return Err(format!("not loaded: {}", io::Error::last_os_error()));
    }
    // SAFETY: a loaded module and a terminated name.
    let entry = unsafe { GetProcAddress(module, c"sea_plugin".as_ptr().cast()) }
        .ok_or_else(|| format!("no {} entry point", abi::ENTRY))?;
    // SAFETY: the export of that name has this signature.
    Ok(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, abi::Entry>(entry) })
}

/// A name as [`EventRecord`] carries it: 0 is unknown.
fn code(names: &[&str], name: Option<&str>) -> u32 {
    let at = name.and_then(|name| names.iter().position(|&known| known == name));
    at.map_or(0, |at| at as u32 + 1)
}

impl Receive for Loaded {
    fn receive(&mut self, event: PluginEvent) -> bool {
        let mut record;
        match event {
            PluginEvent::MatchInfo(m) => {
                record = EventRecord::new(abi::MATCH_INFO);
                let mut field = |bit, value: Option<u32>| {
                    if value.is_some() {
                        record.known |= bit;
                    }
                    value.unwrap_or_default()
                };
                let home = field(abi::HOME, m.home);
                let away = field(abi::AWAY, m.away);
                let tournament = field(abi::TOURNAMENT, m.tournament.map(u32::from));
                let stadium = field(abi::STADIUM, m.stadium);
                (record.home, record.away) = (home, away);
                let stage = field(abi::STAGE, m.stage);
                (record.tournament, record.stadium) = (tournament, stadium);
                record.stage = stage;
                record.season = code(&abi::SEASONS, m.season);
                record.time = code(&abi::TIMES, m.time);
                record.weather = code(&abi::WEATHERS, m.weather);
                let mut field = |bit, value: Option<u32>| {
                    if value.is_some() {
                        record.known |= bit;
                    }
                    value.unwrap_or_default()
                };
                let leg = field(abi::LEG, m.leg);
                let kits = [
                    field(abi::HOME_KIT, m.home_kit),
                    field(abi::AWAY_KIT, m.away_kit),
                    field(abi::HOME_GK_KIT, m.home_gk_kit),
                    field(abi::AWAY_GK_KIT, m.away_gk_kit),
                ];
                let grass = field(abi::GRASS, m.grass);
                let pitch = field(abi::PITCH, m.pitch);
                (record.grass, record.pitch) = (grass, pitch);
                record.leg = leg;
                [
                    record.home_kit,
                    record.away_kit,
                    record.home_gk_kit,
                    record.away_gk_kit,
                ] = kits;
            }
            PluginEvent::Score(s) => {
                record = EventRecord::new(abi::SCORE);
                let mut field = |bit, value: Option<u32>| {
                    if value.is_some() {
                        record.known |= bit;
                    }
                    value.unwrap_or_default()
                };
                let home = field(abi::HOME, s.home);
                let away = field(abi::AWAY, s.away);
                let home_penalties = field(abi::HOME_PENALTIES, s.home_penalties);
                let away_penalties = field(abi::AWAY_PENALTIES, s.away_penalties);
                let minute = field(abi::MINUTE, s.minute);
                (record.home, record.away, record.minute) = (home, away, minute);
                record.home_penalties = home_penalties;
                record.away_penalties = away_penalties;
                record.period = code(&abi::PERIODS, s.period);
            }
            PluginEvent::FileLoaded(file) => {
                record = EventRecord::new(abi::FILE_LOADED);
                record.text = Str::new(&file.path);
                record.len = file.len;
                record.replaced = file.replaced.into();
            }
            PluginEvent::Key(name) => {
                record = EventRecord::new(abi::KEY);
                record.text = Str::new(name);
            }
            PluginEvent::Timer => record = EventRecord::new(abi::TIMER),
            PluginEvent::Message { from, name, value } => {
                record = EventRecord::new(abi::MESSAGE);
                record.from = Str::new(from);
                record.text = Str::new(name);
                record.value = Str::new(value);
            }
            PluginEvent::Call {
                id,
                from,
                name,
                value,
            } => {
                record = EventRecord::new(abi::CALL);
                record.id = id;
                record.from = Str::new(from);
                record.text = Str::new(name);
                record.value = Str::new(value);
            }
            PluginEvent::Reply { id, result } => {
                record = EventRecord::new(abi::REPLY);
                record.id = id;
                record.failed = result.is_err().into();
                record.value = Str::new(result.unwrap_or_else(|problem| problem));
            }
        }
        // SAFETY: the plugin's function and data, on its one thread; the text outlives the call.
        unsafe { (self.event)(self.plugin.plugin, &record) != abi::PANIC }
    }
}
