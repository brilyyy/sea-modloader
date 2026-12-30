//! What native plugins share with scripts: the published tables, their limits, and one thread
//! that delivers events. The DLL side is in `crates/sea-core`; nothing here is `unsafe`.

use crate::{
    api::{self, Mounts},
    audio::Voice,
    camera::{self, Camera},
    events::{Event, MatchInfo, Score},
    host::{Host, QUEUE_CAPACITY},
    media::{self, Images, Mixer, Placement},
    messages::{self, Answer, Item, Link, Side, TOPIC_LIMIT},
    rules::{self, Rules},
    shared::{Files, Keys, Shared, add_key},
    ui::{self, Store, key_code, set_page},
    uniform::{self, Uniform},
    video::{self, Videos},
    vm::{Budget, LOG_MESSAGE_LIMIT, Logger, mod_logger, set_rule},
};
use mlua::{FromLua, Lua, Table, Value};
use sea_sdk::env;
use serde_json::Value as Json;
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Debug)]
pub enum PluginEvent<'a> {
    MatchInfo(MatchInfo),
    Score(Score),
    FileLoaded(&'a Event),
    /// The name given to [`Native::key`].
    Key(&'a str),
    Timer,
    /// A message the plugin listens for.
    Message {
        from: &'a str,
        name: &'a str,
        value: &'a str,
    },
    /// A call of a function it exposes, to answer with [`Native::reply`].
    Call {
        id: u64,
        from: &'a str,
        name: &'a str,
        value: &'a str,
    },
    /// The end of a [`Native::call`]: the value, or the problem.
    Reply {
        id: u64,
        result: Result<&'a str, &'a str>,
    },
}

/// A loaded plugin, as the thread sees it.
pub trait Receive {
    /// False: it gets no more events.
    fn receive(&mut self, event: PluginEvent) -> bool;
}

/// From the game threads to the plugin thread.
enum Message {
    File(Event),
    Key(u8),
    /// The `match_info` or `score` slot changed.
    Wake,
}

/// The game-thread side of the plugin thread.
pub(super) struct Port {
    /// Shared only so that the bus can hold a weak end, to wake the thread.
    tx: Option<Arc<SyncSender<Message>>>,
    latest: Arc<Mutex<Option<MatchInfo>>>,
    latest_score: Arc<Mutex<Option<Score>>>,
    dropped: Arc<AtomicU64>,
    /// Whether any plugin loaded: file events and the score are wanted only then.
    loaded: Arc<AtomicBool>,
    /// Taken by `start_plugins`.
    start: Mutex<Option<Start>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

struct Start {
    rx: Receiver<Message>,
    /// The mods with a plugin, in mod order.
    mods: Vec<PluginMod>,
}

struct PluginMod {
    /// Its mod's place in mod order.
    slot: usize,
    id: String,
    folder: PathBuf,
    /// Where `host.store_set` saves: apart from the script's file, so that the two threads never
    /// write one file.
    data: PathBuf,
}

impl Port {
    pub(super) fn new(mods: &[(String, PathBuf)], native: &[String], data: &Path) -> Option<Self> {
        let mods: Vec<_> = mods
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| native.contains(id))
            .map(|(slot, (id, folder))| PluginMod {
                slot,
                id: id.clone(),
                folder: folder.clone(),
                data: data.join("plugin").join(format!("{id}.toml")),
            })
            .collect();
        if mods.is_empty() {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(QUEUE_CAPACITY);
        Some(Self {
            tx: Some(Arc::new(tx)),
            latest: Arc::default(),
            latest_score: Arc::default(),
            dropped: Arc::default(),
            loaded: Arc::default(),
            start: Mutex::new(Some(Start { rx, mods })),
            worker: Mutex::default(),
        })
    }

    /// Wakes the thread without keeping its queue open.
    pub(super) fn waker(&self) -> impl Fn() + Send + Sync + 'static {
        let weak = Arc::downgrade(self.tx.as_ref().unwrap());
        move || {
            if let Some(tx) = weak.upgrade() {
                let _ = tx.try_send(Message::Wake);
            }
        }
    }

    pub(super) fn listens(&self) -> bool {
        self.loaded.load(Ordering::Relaxed)
    }

    fn send(&self, message: Message) -> bool {
        self.tx.as_ref().unwrap().try_send(message).is_ok()
    }

    pub(super) fn emit_match(&self, info: MatchInfo) {
        // Kept until the plugins are loaded and the thread is free.
        *self.latest.lock().unwrap() = Some(info);
        self.send(Message::Wake);
    }

    pub(super) fn emit_score(&self, score: Score) {
        *self.latest_score.lock().unwrap() = Some(score);
        self.send(Message::Wake);
    }

    pub(super) fn press(&self, code: u8) {
        self.send(Message::Key(code));
    }

    pub(super) fn try_emit(&self, event: &Event) -> bool {
        let sent = self.send(Message::File(Event {
            path: event.path.clone(),
            ..*event
        }));
        if !sent {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        sent
    }
}

impl Drop for Port {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.get_mut().unwrap().take() {
            let _ = worker.join();
        }
    }
}

/// A plugin's repeating timer.
#[derive(Clone, Copy)]
struct Timer {
    period: Duration,
    next: Instant,
}

impl Timer {
    /// Due one `period` from now.
    fn start(period: Duration) -> Self {
        Self {
            period,
            next: Instant::now() + period,
        }
    }
}

/// One plugin's services. Lives on the plugin thread; changes are published when the constructor
/// or the event handler returns.
pub struct Native {
    slot: usize,
    pub id: String,
    /// The mod's own folder.
    pub folder: PathBuf,
    log: Logger,
    rules: RefCell<Arc<Files>>,
    mounts: RefCell<Mounts>,
    page: RefCell<Option<Arc<str>>>,
    keys: RefCell<HashMap<u8, String>>,
    images: RefCell<Images>,
    game: RefCell<Arc<Rules>>,
    camera: Cell<Camera>,
    uniform: Cell<Uniform>,
    video: RefCell<Arc<Videos>>,
    /// Turns the JSON of [`Native::game`] into what the checks of `ctx.game` read.
    lua: OnceCell<Lua>,
    mixer: Arc<Mixer>,
    /// The sounds started, by their id, while they play.
    playing: RefCell<HashMap<u64, Weak<Voice>>>,
    sounds: Cell<u64>,
    store: RefCell<Store>,
    shared: Arc<Shared>,
    link: Link,
    timer: Cell<Option<Timer>>,
    dirty: Cell<bool>,
}

impl Native {
    /// The full name of a shared block: `<this mod>:<name>` for one it writes, else the topic as
    /// given. [`env::TOPIC`] is Sea's name, for the weather engine: see [`Native::claim_env`].
    pub fn block_name(&self, name: &str, own: bool) -> Result<String, String> {
        if own && name != env::TOPIC {
            messages::check_name(name)?;
            Ok(format!("{}:{name}", self.id))
        } else {
            messages::check_topic(name)?;
            Ok(name.into())
        }
    }

    /// Makes this plugin the weather engine, before it gets the block [`env::TOPIC`] to write.
    /// When it is refused, panics or gets no more events, `clear` empties the block.
    pub fn claim_env(&self, clear: fn()) -> Result<(), String> {
        self.shared.bus.claim_env(self.slot, clear)
    }

    /// Same limit of 100 lines as a script has.
    pub fn log(&self, message: &str) {
        (self.log)(message);
    }

    /// The text of `config.toml`, empty without the file. Same limit as for scripts.
    pub fn config(&self) -> Result<String, String> {
        match api::read(&self.folder.join("config.toml"), api::READ_LIMIT) {
            Ok(bytes) => String::from_utf8(bytes).map_err(|e| format!("config.toml: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("config.toml: {e}")),
        }
    }

    fn changed(&self, changed: mlua::Result<bool>) -> Result<(), String> {
        if changed.map_err(|e| e.to_string())? {
            self.dirty.set(true);
        }
        Ok(())
    }

    /// As `ctx.rewrite`.
    pub fn rewrite(&self, source: &str, target: Option<&str>) -> Result<(), String> {
        let mut rules = self.rules.borrow_mut();
        self.changed(set_rule(&mut rules, &self.folder, source, target))
    }

    /// As `ctx.mount`.
    pub fn mount(&self, name: &str, on: bool) -> Result<(), String> {
        let mut mounts = self.mounts.borrow_mut();
        self.changed(mounts.set(&self.folder, name, on))
    }

    /// As `ctx.overlay.text`.
    pub fn text(&self, text: Option<&str>) -> Result<(), String> {
        let mut page = self.page.borrow_mut();
        self.changed(set_page(&mut page, text.map(Into::into)))
    }

    /// As `ctx.overlay.image`, with `None` to remove.
    pub fn image(&self, path: &str, at: Option<Placement>) -> Result<(), String> {
        let mut images = self.images.borrow_mut();
        // Budgets are for scripts; a plugin has none.
        self.changed(images.set(&self.folder, path, at, &Budget::new()))
    }

    /// Whether the overlay shows this mod's page now.
    pub fn page_open(&self) -> bool {
        self.shared.page_open(&self.id)
    }

    /// While on, and this mod's page is open, keys are not remapped.
    pub fn typing(&self, on: bool) {
        let mut typing = self.shared.typing.lock().unwrap();
        if on {
            typing.insert(self.id.clone());
        } else {
            typing.remove(&self.id);
        }
    }

    /// The file the game would get for `path` if this mod were not there: see
    /// [`Host::overrides`]. `None`: the game's own.
    pub fn served(&self, path: &str) -> Option<PathBuf> {
        self.shared.served(path, self.slot, &self.folder)
    }

    /// Names as for `ctx.key`.
    pub fn key(&self, name: &str, on: bool) -> Result<(), String> {
        let code = key_code(name).ok_or_else(|| format!("unknown key {name:?}"))?;
        let mut keys = self.keys.borrow_mut();
        if on {
            keys.insert(code, name.into());
        } else {
            keys.remove(&code);
        }
        self.dirty.set(true);
        Ok(())
    }

    /// The one repeating timer, 0.1 to 86,400 seconds. `None` stops it.
    pub fn timer(&self, seconds: Option<f64>) -> Result<(), String> {
        let timer = match seconds {
            None => None,
            // Also refuses NaN and infinity.
            Some(s) if (0.1..=86_400.0).contains(&s) => {
                Some(Timer::start(Duration::from_secs_f64(s)))
            }
            Some(_) => return Err("the timer needs 0.1 to 86400 seconds".into()),
        };
        self.timer.set(timer);
        Ok(())
    }

    /// As `ctx.emit`; `value` is JSON.
    pub fn emit(&self, name: &str, value: &str, keep: bool) -> Result<(), String> {
        let value = messages::check_json(value)?;
        if name != env::TOPIC {
            return self.link.emit(name, value, keep);
        }
        if !self.shared.bus.is_engine(self.slot) {
            return Err(format!("only the plugin that publishes {name} sends it"));
        }
        self.link.emit_env(value, keep);
        Ok(())
    }

    /// Asks for [`PluginEvent::Message`] of `<mod id>:<name>`, or stops it.
    pub fn listen(&self, topic: &str, on: bool) -> Result<(), String> {
        if on && self.link.registrations().0 >= TOPIC_LIMIT {
            return Err("message limit reached (256)".into());
        }
        self.link.listen(topic, on)
    }

    /// Lets others call `name`: [`PluginEvent::Call`]. A script of the same mod that exposes it
    /// comes first.
    pub fn expose(&self, name: &str, on: bool) -> Result<(), String> {
        if on && self.link.registrations().1 >= TOPIC_LIMIT {
            return Err("expose limit reached (256)".into());
        }
        self.link.expose(name, on)
    }

    /// As `ctx.call`: the end comes as [`PluginEvent::Reply`] with the returned id.
    pub fn call(&self, to: &str, name: &str, value: &str) -> Result<u64, String> {
        self.link.call(to, name, messages::check_json(value)?)
    }

    /// Ends a [`PluginEvent::Call`], with a JSON value or a problem.
    pub fn reply(&self, id: u64, result: Result<&str, &str>) -> Result<(), String> {
        let answer: Answer = match result {
            Ok(value) => Ok(messages::check_json(value)?),
            Err(problem) => Err(problem.into()),
        };
        self.link.reply(id, answer)
    }

    /// As `ctx.sound`. Returns the id for [`Native::stop_sound`]; the sound starts at once.
    pub fn sound(&self, path: &str, volume: f64) -> Result<u64, String> {
        let voice = media::unit("volume", volume)
            .and_then(|volume| {
                media::play_sound(&self.folder, &self.mixer, path, volume, &*self.log)
            })
            .map_err(|e| e.to_string())?;
        let id = self.sounds.get() + 1;
        self.sounds.set(id);
        let mut playing = self.playing.borrow_mut();
        playing.retain(|_, voice| voice.strong_count() != 0);
        // A sound that was ignored has an id too, which stops nothing.
        if let Some(voice) = voice {
            playing.insert(id, voice);
        }
        Ok(id)
    }

    /// Stops a sound, at once or over `fade` seconds. Nothing for one that is over.
    pub fn stop_sound(&self, id: u64, fade: f64) -> Result<(), String> {
        let fade = media::fade(fade).map_err(|e| e.to_string())?;
        if let Some(voice) = self.playing.borrow().get(&id) {
            media::stop(voice, fade);
        }
        Ok(())
    }

    fn silence(&self) {
        let playing = self.playing.take();
        playing.values().for_each(|voice| media::stop(voice, 0.0));
    }

    /// As `ctx.store.get`: the value as JSON.
    pub fn store_get(&self, key: &str) -> Option<String> {
        let value = match self.store.borrow().get(key)? {
            toml::Value::String(s) => Json::from(s.as_str()),
            toml::Value::Integer(n) => Json::from(*n),
            toml::Value::Float(n) => Json::Number(serde_json::Number::from_f64(*n)?),
            toml::Value::Boolean(b) => Json::from(*b),
            _ => return None,
        };
        Some(value.to_string())
    }

    /// As `ctx.store.set`: `json` is a string, a number, a boolean, or `null` to remove.
    pub fn store_set(&self, key: &str, json: &str) -> Result<(), String> {
        let value: Json = serde_json::from_str(json).map_err(|e| format!("not JSON: {e}"))?;
        let value = match value {
            Json::Null => None,
            Json::Bool(b) => Some(toml::Value::Boolean(b)),
            Json::String(s) => Some(toml::Value::String(s)),
            Json::Number(n) => n
                .as_i64()
                .map(toml::Value::Integer)
                .or_else(|| n.as_f64().map(ui::number)),
            _ => return Err(ui::refused_value().to_string()),
        };
        self.store
            .borrow_mut()
            .set(key.into(), value)
            .map_err(|e| e.to_string())
    }

    /// The calls of `ctx.game`, with their arguments in one JSON value: `kind` is `"rule"`
    /// (`{"when": .., "set": ..}`), `"camera"`, `"uniform"` (the table, or `null`) or `"video"`
    /// (`{"when": .., "path": ..}`).
    pub fn game(&self, kind: &str, json: &str) -> Result<(), String> {
        messages::check_json(json)?;
        let lua = self.lua.get_or_init(Lua::new);
        let changed =
            messages::decode(lua, json).and_then(|value| self.game_value(lua, kind, value));
        self.changed(changed)
    }

    fn game_value(&self, lua: &Lua, kind: &str, value: Value) -> mlua::Result<bool> {
        Ok(match kind {
            "rule" => {
                let call = arguments(lua, value, kind, "set")?;
                let set: Option<Table> = call.get("set")?;
                let when: Table = call.get("when")?;
                rules::apply(&mut self.game.borrow_mut(), &when, set.as_ref())?
            }
            "video" => {
                let call = arguments(lua, value, kind, "path")?;
                let when: Table = call.get("when")?;
                video::apply(&mut self.video.borrow_mut(), &when, call.get("path")?)?
            }
            "camera" => {
                let values = Option::<Table>::from_lua(value, lua)?;
                let next = values.as_ref().map(camera::parse).transpose()?;
                let next = next.unwrap_or_default();
                self.camera.replace(next) != next
            }
            "uniform" => {
                let values = Option::<Table>::from_lua(value, lua)?;
                let next = values.as_ref().map(uniform::parse).transpose()?;
                let next = next.unwrap_or_default();
                self.uniform.replace(next) != next
            }
            _ => return Err(mlua::Error::runtime(format!("unknown game call {kind:?}"))),
        })
    }

    /// Makes what the plugin set and sent visible to others, and saves its store.
    fn publish(&self, shared: &Shared) {
        if let Err(e) = self.store.borrow_mut().save() {
            (self.log)(&format!("store: {e}"));
        }
        self.publish_parts(shared);
        self.link.flush(&self.log, false);
    }

    fn publish_parts(&self, shared: &Shared) {
        if !self.dirty.replace(false) {
            return;
        }
        shared.update(|slots| {
            let slot = &mut slots[self.slot];
            let part = &mut slot.plugin;
            part.images = self.images.borrow().sprites(&slot.id);
            part.game = self.game.borrow().clone();
            part.camera = self.camera.get();
            part.uniform = self.uniform.get();
            part.video = self.video.borrow().clone();
            part.rules = self.rules.borrow().clone();
            part.page = self.page.borrow().clone();
            part.keys = Keys::default();
            for &code in self.keys.borrow().keys() {
                add_key(&mut part.keys, code);
            }
            part.mounts.clear();
            self.mounts.borrow().publish(&mut part.mounts);
        });
    }
}

/// A loaded plugin and its services.
struct Active {
    native: Rc<Native>,
    plugin: Box<dyn Receive>,
    stopped: bool,
}

impl Active {
    fn deliver(&mut self, event: PluginEvent, shared: &Shared) {
        if self.stopped {
            return;
        }
        let plugin = &mut self.plugin;
        // The DLL side catches its own panics; this keeps the thread for the others.
        let keep = catch_unwind(AssertUnwindSafe(|| plugin.receive(event))).unwrap_or(false);
        self.native.publish(shared);
        if !keep {
            self.stopped = true;
            self.native.timer.set(None);
            shared.bus.stop(self.native.link.end);
            shared.bus.release_env(self.native.slot);
            shared.update(|slots| slots[self.native.slot].failed = Some("stopped"));
            self.native.log("plugin gets no more events");
        }
    }
}

/// The table of a rule or video call, with no key but `when` and `other`: a mistyped key must
/// not turn into a removal.
fn arguments(lua: &Lua, value: Value, kind: &str, other: &str) -> mlua::Result<Table> {
    let table = Table::from_lua(value, lua)?;
    for pair in table.pairs::<String, Value>() {
        let (key, _) = pair?;
        if key != "when" && key != other {
            let message = format!("game.{kind}: unknown key {key:?}");
            return Err(mlua::Error::runtime(message));
        }
    }
    Ok(table)
}

impl Native {
    fn new(plugin_mod: PluginMod, log: Logger, shared: Arc<Shared>, mixer: Arc<Mixer>) -> Self {
        let PluginMod {
            slot,
            id,
            folder,
            data,
        } = plugin_mod;
        let log = mod_logger(id.clone(), log);
        let store = RefCell::new(Store::open(data, &*log));
        Self {
            slot,
            log,
            store,
            mixer,
            game: Default::default(),
            camera: Default::default(),
            uniform: Default::default(),
            video: Default::default(),
            lua: Default::default(),
            playing: Default::default(),
            sounds: Default::default(),
            id,
            folder,
            rules: Default::default(),
            mounts: Default::default(),
            page: Default::default(),
            keys: Default::default(),
            images: Default::default(),
            link: Link::new(shared.clone(), (slot, Side::Plugin)),
            shared,
            timer: Default::default(),
            dirty: Default::default(),
        }
    }
}

/// Runs `load` for each mod and keeps the plugins it accepts, with what they set published.
fn load_plugins(
    mods: Vec<PluginMod>,
    log: &Logger,
    shared: &Arc<Shared>,
    mixer: &Arc<Mixer>,
    mut load: impl FnMut(&Rc<Native>) -> Option<Box<dyn Receive>>,
) -> Vec<Active> {
    let mut plugins = Vec::new();
    for plugin_mod in mods {
        let (log, shared_of, mixer) = (log.clone(), shared.clone(), mixer.clone());
        let native = Rc::new(Native::new(plugin_mod, log, shared_of, mixer));
        let plugin = catch_unwind(AssertUnwindSafe(|| load(&native))).unwrap_or(None);
        if let Some(plugin) = plugin {
            native.publish(shared);
            plugins.push(Active {
                native,
                plugin,
                stopped: false,
            });
        } else {
            native.silence();
            shared.bus.release_env(native.slot);
            shared.update(|slots| slots[native.slot].failed = Some("did not load"));
        }
    }
    plugins
}

impl Host {
    /// Starts the plugin thread. `load` runs on it once per mod named as native, in mod order;
    /// `None` refuses that plugin and nothing it set is published. A second call does nothing.
    pub fn start_plugins(
        &self,
        log: impl Fn(&str) + Send + 'static,
        load: impl FnMut(&Rc<Native>) -> Option<Box<dyn Receive>> + Send + 'static,
    ) -> Result<(), String> {
        let Some(port) = &self.plugins else {
            return Ok(());
        };
        let Some(Start { rx, mods }) = port.start.lock().unwrap().take() else {
            return Ok(());
        };
        let shared = self.shared.clone();
        let mixer = self.mixer.clone();
        let latest = port.latest.clone();
        let latest_score = port.latest_score.clone();
        let dropped = port.dropped.clone();
        let loaded = port.loaded.clone();
        let worker = thread::Builder::new()
            .name("sea-plugins".into())
            .spawn(move || {
                let log: Logger = Rc::new(log);
                let mut plugins = load_plugins(mods, &log, &shared, &mixer, load);
                for line in shared.bus.loaded(Side::Plugin) {
                    log(&line);
                }
                loaded.store(!plugins.is_empty(), Ordering::Relaxed);
                let slots = (&*latest, &*latest_score);
                run(&rx, &mut plugins, &shared, slots, &dropped, &log);
            })
            .map_err(|e| {
                self.shared.bus.loaded(Side::Plugin);
                e.to_string()
                    .chars()
                    .take(LOG_MESSAGE_LIMIT)
                    .collect::<String>()
            })?;
        *port.worker.lock().unwrap() = Some(worker);
        Ok(())
    }
}

/// The plugin thread's loop, until [`Port`] is dropped.
fn run(
    rx: &Receiver<Message>,
    plugins: &mut [Active],
    shared: &Shared,
    (latest, latest_score): (&Mutex<Option<MatchInfo>>, &Mutex<Option<Score>>),
    dropped: &AtomicU64,
    log: &Logger,
) {
    let mut next_report = Instant::now();
    // The first state may have arrived while loading, with its wake-up dropped.
    let mut message = Some(Message::Wake);
    let mut sent = None;
    loop {
        // Taken in its own statement so no lock is held while a plugin runs.
        let info = latest.lock().unwrap().take();
        if let Some(info) = info
            && sent.replace(info) != Some(info)
        {
            for plugin in plugins.iter_mut() {
                plugin.deliver(PluginEvent::MatchInfo(info), shared);
            }
        }
        let score = latest_score.lock().unwrap().take();
        if let Some(score) = score {
            for plugin in plugins.iter_mut() {
                plugin.deliver(PluginEvent::Score(score), shared);
            }
        }
        match message {
            Some(Message::Key(code)) => deliver_key(plugins, code, shared),
            Some(Message::File(event)) => {
                for plugin in plugins.iter_mut() {
                    plugin.deliver(PluginEvent::FileLoaded(&event), shared);
                }
                if Instant::now() >= next_report {
                    let count = dropped.swap(0, Ordering::Relaxed);
                    if count != 0 {
                        log(&format!("sea-plugins dropped {count} file events"));
                        next_report = Instant::now() + Duration::from_secs(1);
                    }
                }
            }
            Some(Message::Wake) | None => {}
        }
        // After the message, so a steady flow of events cannot hold timers back.
        run_due_timers(plugins, shared);
        deliver_message(plugins, shared, log);
        message = match wait(rx, plugins, shared) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => None,
        };
    }
}

/// Delivers one item of the inbox, so that messages cannot starve the rest.
fn deliver_message(plugins: &mut [Active], shared: &Shared, log: &Logger) {
    shared.bus.expire(Side::Plugin);
    if let Some((slot, item)) = shared.bus.take(Side::Plugin)
        && let Some(plugin) = plugins.iter_mut().find(|p| p.native.slot == slot)
    {
        let event = match &item {
            Item::Message { from, name, value } => PluginEvent::Message { from, name, value },
            Item::Call {
                id,
                from,
                name,
                value,
            } => PluginEvent::Call {
                id: *id,
                from,
                name,
                value,
            },
            Item::Reply { id, answer } => PluginEvent::Reply {
                id: *id,
                result: match answer {
                    Ok(value) => Ok(value),
                    Err(problem) => Err(problem),
                },
            },
        };
        plugin.deliver(event, shared);
    }
    if let Some(count) = shared.bus.take_dropped(Side::Plugin) {
        log(&format!("sea-plugins dropped {count} messages"));
    }
}

/// Each plugin that bound the key gets it, under the name it used.
fn deliver_key(plugins: &mut [Active], code: u8, shared: &Shared) {
    for plugin in plugins.iter_mut() {
        let name = plugin.native.keys.borrow().get(&code).cloned();
        if let Some(name) = name {
            plugin.deliver(PluginEvent::Key(&name), shared);
        }
    }
}

fn run_due_timers(plugins: &mut [Active], shared: &Shared) {
    for plugin in plugins.iter_mut() {
        if let Some(timer) = plugin.native.timer.get()
            && timer.next <= Instant::now()
        {
            // Set first: the handler may stop or change it.
            plugin.native.timer.set(Some(Timer::start(timer.period)));
            plugin.deliver(PluginEvent::Timer, shared);
        }
    }
}

/// The next message. `Timeout` when a plugin's timer, the end of a call or an item of the inbox
/// is due first.
fn wait(
    rx: &Receiver<Message>,
    plugins: &[Active],
    shared: &Shared,
) -> Result<Message, RecvTimeoutError> {
    let timers = plugins.iter().filter_map(|p| p.native.timer.get());
    let timer = timers.map(|timer| timer.next).min();
    let now = shared.bus.has_work(Side::Plugin).then(Instant::now);
    let next = [timer, shared.bus.next_deadline(Side::Plugin), now];
    match next.into_iter().flatten().min() {
        Some(next) => rx.recv_timeout(next.saturating_duration_since(Instant::now())),
        None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
    }
}
