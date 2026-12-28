//! [`Host`], the handle the DLL holds, and the `sea-script` worker thread that owns the Luau VMs.
//! Game threads only send messages and read published snapshots; they never wait for a script.

use crate::{
    audio::Voice,
    camera,
    events::{Event, MatchInfo, Score},
    media::{Mixer, Sprite},
    messages::{Bus, Side},
    native, provide,
    rules::{Committed, Decided},
    settings::Settings,
    shared::{Keys, Page, Part, Shared, Slot, add_key},
    uniform::{self, Uniform},
    video::Fixture,
    vm::{Logger, Script, Stamps, UiEdit, Vm},
};
use arc_swap::ArcSwap;
use sea_vfs::Vfs;
use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(crate) const QUEUE_CAPACITY: usize = 256;
// Polled, not watched: Wine misses writes made from macOS.
pub(crate) const POLL: Duration = Duration::from_secs(1);

pub(crate) enum Message {
    File(Event),
    Key(u8),
    /// The `match_info` or `score` slot changed.
    Wake,
}

/// The running scripts and plugins of all mods. Dropping it stops their threads.
pub struct Host {
    menus: Vec<(String, UiEdit)>,
    shaders: Vec<(String, String, PathBuf)>,
    /// Shared only so that the bus can hold a weak end, to wake the worker.
    pub(crate) tx: Option<Arc<SyncSender<Message>>>,
    pub(crate) latest: Arc<Mutex<Option<MatchInfo>>>,
    pub(crate) latest_score: Arc<Mutex<Option<Score>>>,
    pub(crate) worker: Option<JoinHandle<()>>,
    pub(crate) dropped: Arc<AtomicU64>,
    pub(crate) shared: Arc<Shared>,
    pub(crate) listens: Arc<Listens>,
    pub(crate) plugins: Option<native::Port>,
    pub(crate) mixer: Arc<Mixer>,
}

/// What the loaded scripts subscribe to. A reload changes it while game threads read it.
#[derive(Default)]
pub(crate) struct Listens {
    pub(crate) files: AtomicBool,
    pub(crate) matches: AtomicBool,
    pub(crate) scores: AtomicBool,
}

impl Host {
    /// Starts active main.luau scripts in mod order and reloads them when they change. `native`
    /// names the mods whose plugin [`Host::start_plugins`] will load.
    /// Returns `None` only if no mod has a script or a plugin. `ctx.store` saves below `data`. The
    /// logger must return promptly.
    pub fn start(
        mods: Vec<(String, PathBuf)>,
        native: &[String],
        data: &Path,
        log: impl Fn(&str) + Send + 'static,
    ) -> Result<Option<Self>, String> {
        Self::spawn(mods, native, data, log, POLL)
    }

    /// [`Host::start`] with the reload poll interval, which tests shorten.
    pub(crate) fn spawn(
        mods: Vec<(String, PathBuf)>,
        native: &[String],
        data: &Path,
        log: impl Fn(&str) + Send + 'static,
        poll: Duration,
    ) -> Result<Option<Self>, String> {
        // Before any script can provide a file again.
        let cache = data.with_file_name("cache");
        provide::clean(&cache, mods.iter().map(|(id, _)| id.as_str()), &log);
        let plugins = native::Port::new(&mods, native, data);
        let shared = Arc::new(new_shared(&mods, plugins.is_some()));
        let scripts = find_scripts(mods, data, &cache);
        if scripts.is_empty() && plugins.is_none() {
            return Ok(None);
        }

        let (tx, rx) = mpsc::sync_channel(QUEUE_CAPACITY);
        let tx = Arc::new(tx);
        let weak = Arc::downgrade(&tx);
        shared.bus.on_wake(Side::Script, move || {
            if let Some(tx) = weak.upgrade() {
                let _ = tx.try_send(Message::Wake);
            }
        });
        if let Some(port) = &plugins {
            shared.bus.on_wake(Side::Plugin, port.waker());
        }
        let (ready_tx, ready_rx) = mpsc::channel();
        let mixer = Arc::new(Mixer::default());
        let latest = Arc::new(Mutex::new(None));
        let latest_score = Arc::new(Mutex::new(None));
        let dropped = Arc::new(AtomicU64::new(0));
        let listens = Arc::new(Listens::default());
        let inbox = Inbox {
            rx,
            latest: latest.clone(),
            latest_score: latest_score.clone(),
            dropped: dropped.clone(),
        };
        let worker_shared = shared.clone();
        let worker_listens = listens.clone();
        let worker_mixer = mixer.clone();
        let worker = thread::Builder::new()
            .name("sea-script".into())
            .spawn(move || {
                let mut worker = Worker {
                    scripts: scripts
                        .into_iter()
                        .map(|file| file.unloaded(worker_mixer.clone(), worker_shared.clone()))
                        .collect(),
                    shared: worker_shared,
                    listens: worker_listens,
                    log: Rc::new(log),
                    current: None,
                    current_score: None,
                    next_report: Instant::now(),
                };
                worker.load_all();
                let mut menus = Vec::new();
                let mut shaders = Vec::new();
                for script in &worker.scripts {
                    if let Some(vm) = &script.vm {
                        menus.extend(
                            vm.menus
                                .iter()
                                .map(|edit| (script.id.clone(), edit.clone())),
                        );
                        for (name, path) in &vm.shaders {
                            shaders.push((script.id.clone(), name.clone(), path.clone()));
                        }
                    }
                }
                if ready_tx.send((menus, shaders)).is_ok() {
                    worker.run(&inbox, poll);
                }
            })
            .map_err(|e| e.to_string())?;
        let (menus, shaders) = ready_rx.recv().map_err(|e| e.to_string())?;
        Ok(Some(Self {
            menus,
            shaders,
            tx: Some(tx),
            worker: Some(worker),
            dropped,
            shared,
            latest,
            latest_score,
            listens,
            plugins,
            mixer,
        }))
    }

    /// Whether any script subscribes to `file_loaded`, or a plugin is loaded.
    pub fn listens(&self) -> bool {
        self.listens.files.load(Ordering::Relaxed)
            || self.plugins.as_ref().is_some_and(native::Port::listens)
    }

    pub fn listens_match(&self) -> bool {
        self.listens.matches.load(Ordering::Relaxed)
    }

    /// Never waits for script execution. Only the latest state is kept until the worker sees it.
    pub fn emit_match(&self, info: MatchInfo) {
        // Kept even while nobody listens: a reloaded script may subscribe.
        *self.latest.lock().unwrap() = Some(info);
        if let Some(plugins) = &self.plugins {
            plugins.emit_match(info);
        }
        if self.listens_match() {
            // A full queue means the worker is busy and will check the slot anyway.
            let _ = self.tx.as_ref().unwrap().try_send(Message::Wake);
        }
    }

    /// Whether any script subscribes to `score`, or a plugin is loaded.
    pub fn listens_score(&self) -> bool {
        self.listens.scores.load(Ordering::Relaxed)
            || self.plugins.as_ref().is_some_and(native::Port::listens)
    }

    /// Like [`Host::emit_match`], for `score`.
    pub fn emit_score(&self, score: Score) {
        *self.latest_score.lock().unwrap() = Some(score);
        if let Some(plugins) = &self.plugins {
            plugins.emit_score(score);
        }
        if self.listens.scores.load(Ordering::Relaxed) {
            let _ = self.tx.as_ref().unwrap().try_send(Message::Wake);
        }
    }

    /// Menu edits in mod and call order at start.
    pub fn menus(&self) -> &[(String, UiEdit)] {
        &self.menus
    }

    /// Mod id, full shader name and compiled file, in mod order at start.
    pub fn shaders(&self) -> &[(String, String, PathBuf)] {
        &self.shaders
    }

    /// The files scripts put in place of a game path, best first, each with the call that did it.
    /// No script lock. A mount reads the disk the first time it is asked for a folder, under no
    /// more than a short read lock of its own.
    pub fn overrides(&self, path: &str) -> Vec<(&'static str, PathBuf)> {
        self.shared.published.load().overrides(path, None)
    }

    /// The `replace_cpk` roots the game side looks in after [`Host::overrides`]. The first call counts.
    pub fn set_roots(&self, roots: Arc<Vfs>) {
        let _ = self.shared.roots.set(roots);
    }

    /// Where to ask which overlay page is on screen: 0 for none, `n + 1` for [`Host::page`] `n`.
    /// The first call counts.
    pub fn set_open_page(&self, open: fn() -> usize) {
        let _ = self.shared.open_page.set(open);
    }

    /// Whether the page on screen asked for its keys as they are pressed: see [`Native::typing`].
    pub fn typing(&self) -> bool {
        self.shared.typing()
    }

    /// Notices files and folders added, removed or renamed in the folders mounted now. Reads the
    /// disk.
    pub fn refresh_mounts(&self) {
        // Not `load`: no arc-swap guard is held during disk access.
        for (_, mount) in &self.shared.published.load_full().mounts {
            mount.refresh();
        }
    }

    /// What the `ctx.game.rule` rules ask for this match. No lock: the game's thread calls it.
    pub fn game_rules(&self, m: &Committed) -> Decided {
        self.shared.decide(m)
    }

    /// The mod and path of the `ctx.game.video` rule for this match. No lock.
    pub fn video(&self, m: &Fixture) -> Option<(Arc<str>, Arc<str>)> {
        self.shared.video(m)
    }

    /// The `ctx.game.camera` factors (distance, height, field of view), `None` if no mod sets one.
    /// One atomic load: the camera hook calls it every frame.
    pub fn camera(&self) -> Option<[f32; 3]> {
        camera::unpack(self.shared.camera.load(Ordering::Relaxed))
    }

    /// What `ctx.game.uniform` asks for. One atomic load.
    pub fn uniform(&self) -> Uniform {
        uniform::unpack(self.shared.uniform.load(Ordering::Relaxed))
    }

    pub fn page_count(&self) -> usize {
        self.shared.published.load().pages.len()
    }

    /// The overlay page at `index`, in mod order. No lock.
    pub fn page(&self, index: usize) -> Option<Page> {
        self.shared.published.load().pages.get(index).cloned()
    }

    /// The mods whose plugin was refused or stopped.
    pub fn failed_plugins(&self) -> Vec<Arc<str>> {
        self.shared.published.load().failed.clone()
    }

    /// The images scripts have set, in drawing order. No lock.
    pub fn images(&self) -> Arc<[Sprite]> {
        self.shared.published.load().images.clone()
    }

    /// Whether [`Host::images`] has any: one atomic load for the render thread.
    pub fn has_images(&self) -> Arc<AtomicBool> {
        self.shared.has_images.clone()
    }

    /// The sounds scripts start, for the one player. `None` after the first call.
    pub fn take_sounds(&self) -> Option<Receiver<Arc<Voice>>> {
        self.mixer.rx.lock().unwrap().take()
    }

    /// The keys that scripts have a handler for.
    pub fn keys(&self) -> Keys {
        self.shared.published.load().keys
    }

    /// A key was pressed. Never waits; the press is lost if the queue is full.
    pub fn press(&self, code: u8) {
        if let Some(plugins) = &self.plugins {
            plugins.press(code);
        }
        let _ = self.tx.as_ref().unwrap().try_send(Message::Key(code));
    }

    /// Never waits for script execution. Returns false if the queue is full or closed.
    pub fn try_emit(&self, event: Event) -> bool {
        let plugins = self.plugins.as_ref().filter(|plugins| plugins.listens());
        let sent = plugins.is_some_and(|plugins| plugins.try_emit(&event));
        if !self.listens.files.load(Ordering::Relaxed) {
            return sent;
        }
        if self
            .tx
            .as_ref()
            .unwrap()
            .try_send(Message::File(event))
            .is_ok()
        {
            true
        } else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // Mods that answer each other must not keep the threads busy.
        self.shared.bus.close();
        self.plugins.take();
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// One empty slot per mod, in mod order.
fn new_shared(mods: &[(String, PathBuf)], plugins: bool) -> Shared {
    let ids = mods.iter().map(|(id, _)| id.as_str().into()).collect();
    let slots = mods.iter().map(|(id, _)| Slot {
        id: id.as_str().into(),
        script: Part::default(),
        plugin: Part::default(),
        failed: None,
    });
    Shared {
        bus: Bus::new(ids, plugins),
        slots: Mutex::new(slots.collect()),
        published: ArcSwap::default(),
        has_images: Arc::default(),
        camera: AtomicU64::new(0),
        uniform: AtomicU32::new(0),
        roots: OnceLock::new(),
        open_page: OnceLock::new(),
        typing: Default::default(),
    }
}

/// A mod's `main.luau`, before the worker makes a [`Script`] of it.
struct ScriptFile {
    slot: usize,
    id: String,
    path: PathBuf,
    data: PathBuf,
    cache: PathBuf,
}

impl ScriptFile {
    fn unloaded(self, mixer: Arc<Mixer>, shared: Arc<Shared>) -> Script {
        Script {
            slot: self.slot,
            id: self.id,
            path: self.path,
            data: self.data,
            mixer,
            shared,
            stamps: Stamps::default(),
            watch: Default::default(),
            cache: provide::Cache {
                folder: self.cache,
                written: Default::default(),
            },
            vm: None,
        }
    }
}

/// The mods that have a `main.luau`. One that cannot be looked at is kept, so its load reports why.
fn find_scripts(mods: Vec<(String, PathBuf)>, data: &Path, cache: &Path) -> Vec<ScriptFile> {
    mods.into_iter()
        .enumerate()
        .filter_map(|(slot, (id, folder))| {
            let path = folder.join("main.luau");
            match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                _ => {
                    let data = data.join(format!("{id}.toml"));
                    let cache = cache.join(&id);
                    Some(ScriptFile {
                        slot,
                        id,
                        path,
                        data,
                        cache,
                    })
                }
            }
        })
        .collect()
}

/// What [`Host`] hands to the worker thread.
struct Inbox {
    rx: Receiver<Message>,
    latest: Arc<Mutex<Option<MatchInfo>>>,
    latest_score: Arc<Mutex<Option<Score>>>,
    /// `file_loaded` events lost to a full queue since the last report.
    dropped: Arc<AtomicU64>,
}

/// The state of the worker thread.
struct Worker {
    scripts: Vec<Script>,
    shared: Arc<Shared>,
    listens: Arc<Listens>,
    log: Logger,
    /// The last state delivered, given again to a reloaded script.
    current: Option<MatchInfo>,
    current_score: Option<Score>,
    /// Drops are not reported before this time.
    next_report: Instant,
}

impl Worker {
    fn load_all(&mut self) {
        for script in &mut self.scripts {
            // Before reading the source, so an edit during loading is seen later.
            script.stamps = script.stamps();
            match script.load(&self.log) {
                Ok(vm) => script.vm = Some(vm),
                Err(e) => (self.log)(&format!("[{}] script disabled: {e}", script.id)),
            }
        }
        publish(&self.scripts, &self.shared);
        self.listens.update(&self.scripts);
        for script in &mut self.scripts {
            if let Some(vm) = &mut script.vm {
                vm.commit(false);
            }
        }
        for line in self.shared.bus.loaded(Side::Script) {
            (self.log)(&line);
        }
    }

    /// Delivers events, runs timers and reloads changed scripts until [`Host`] is dropped.
    fn run(&mut self, inbox: &Inbox, poll: Duration) {
        self.next_report = Instant::now();
        let mut next_poll = Instant::now() + poll;
        loop {
            let tick = loaded(&self.scripts).filter_map(Vm::next_tick).min();
            let wake = tick.map_or(next_poll, |tick| tick.min(next_poll));
            let mut wait = wake.saturating_duration_since(Instant::now());
            if self.shared.bus.has_work(Side::Script) {
                wait = Duration::ZERO;
            }
            let message = match inbox.rx.recv_timeout(wait) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            // Checked before every message: a wake-up is lost when the queue is full.
            self.deliver_state(inbox);
            match message {
                Some(Message::Key(code)) => self.deliver_key(code),
                Some(Message::File(event)) => self.deliver_file(&event, &inbox.dropped),
                Some(Message::Wake) | None => {}
            }
            // After the message, so a steady flow of events cannot hold timers back.
            for vm in loaded(&self.scripts) {
                vm.tick(|| publish(&self.scripts, &self.shared));
            }
            self.deliver_message();
            if Instant::now() >= next_poll {
                self.reload_changed();
                next_poll = Instant::now() + poll;
            }
        }
    }

    /// Delivers one item of the inbox, so that messages cannot starve the rest.
    fn deliver_message(&self) {
        let bus = &self.shared.bus;
        bus.expire(Side::Script);
        if let Some((slot, item)) = bus.take(Side::Script) {
            let script = self.scripts.iter().find(|script| script.slot == slot);
            if let Some(vm) = script.and_then(|script| script.vm.as_ref()) {
                vm.deliver(item, || publish(&self.scripts, &self.shared));
            }
        }
        if let Some(count) = bus.take_dropped(Side::Script) {
            (self.log)(&format!("sea-script dropped {count} messages"));
        }
    }

    /// Delivers a new `match_info` and a new `score`, if there are any.
    fn deliver_state(&mut self, inbox: &Inbox) {
        // Taken in its own statement so no lock is held while Luau runs.
        let info = inbox.latest.lock().unwrap().take();
        if let Some(info) = info {
            self.current = Some(info);
            for vm in loaded(&self.scripts) {
                vm.match_info(info, || publish(&self.scripts, &self.shared));
            }
        }
        let score = inbox.latest_score.lock().unwrap().take();
        if let Some(score) = score {
            self.current_score = Some(score);
            for vm in loaded(&self.scripts) {
                vm.score(score, || publish(&self.scripts, &self.shared));
            }
        }
    }

    fn deliver_key(&self, code: u8) {
        for vm in loaded(&self.scripts) {
            vm.key(code, || publish(&self.scripts, &self.shared));
        }
    }

    fn deliver_file(&mut self, event: &Event, dropped: &AtomicU64) {
        for vm in loaded(&self.scripts) {
            vm.file_loaded(event, || publish(&self.scripts, &self.shared));
        }
        if Instant::now() >= self.next_report {
            let count = dropped.swap(0, Ordering::Relaxed);
            if count != 0 {
                (self.log)(&format!("sea-script dropped {count} file_loaded events"));
                self.next_report = Instant::now() + Duration::from_secs(1);
            }
        }
    }

    /// Replaces the VM of every script whose files changed. A failed load keeps the old one.
    fn reload_changed(&mut self) {
        for i in 0..self.scripts.len() {
            let script = &mut self.scripts[i];
            let stamps = script.stamps();
            // A missing main.luau keeps the old script; a missing config is a change.
            if stamps.main.is_none() || stamps == script.stamps && !script.required_changed() {
                continue;
            }
            script.stamps = stamps;
            match script.load(&self.log) {
                Ok(mut vm) => {
                    let initial = script
                        .vm
                        .as_mut()
                        .map(|old| std::mem::take(&mut old.shaders))
                        .unwrap_or_default();
                    if vm.shaders != initial {
                        (self.log)(&format!(
                            "[{}] shaders change at the next start of the game",
                            script.id
                        ));
                    }
                    vm.shaders = initial;
                    let menus = script
                        .vm
                        .as_mut()
                        .map(|old| std::mem::take(&mut old.menus))
                        .unwrap_or_default();
                    let same = vm
                        .menus
                        .iter()
                        .zip(&menus)
                        .take_while(|(a, b)| a == b)
                        .count();
                    if let Some(edit) = vm.menus.get(same).or_else(|| menus.get(same)) {
                        (self.log)(&format!(
                            "[{}] {}: menu edits change at the next start of the game",
                            script.id, edit.file
                        ));
                    }
                    vm.menus = menus;
                    // Before publishing, so rules that depend on the match never vanish.
                    if let Some(info) = self.current {
                        vm.match_info(info, || {});
                    }
                    if let Some(score) = self.current_score {
                        vm.score(score, || {});
                    }
                    if let Some(old) = &script.vm {
                        let old = old.settings.borrow();
                        vm.settings.borrow_mut().select_as(&old);
                    }
                    script.vm = Some(vm);
                    let id = script.id.clone();
                    publish(&self.scripts, &self.shared);
                    self.listens.update(&self.scripts);
                    if let Some(vm) = &mut self.scripts[i].vm {
                        vm.commit(true);
                    }
                    (self.log)(&format!("[{id}] script reloaded"));
                }
                Err(e) => (self.log)(&format!("[{}] script reload failed: {e}", script.id)),
            }
        }
    }
}

impl Listens {
    pub(crate) fn update(&self, scripts: &[Script]) {
        let files = loaded(scripts).any(|vm| !vm.on_file.is_empty());
        let matches = loaded(scripts).any(|vm| !vm.on_match.is_empty());
        let scores = loaded(scripts).any(|vm| !vm.on_score.is_empty());
        self.scores.store(scores, Ordering::Relaxed);
        self.files.store(files, Ordering::Relaxed);
        self.matches.store(matches, Ordering::Relaxed);
    }
}

/// The VMs in mod order.
pub(crate) fn loaded(scripts: &[Script]) -> impl Iterator<Item = &Vm> {
    scripts.iter().filter_map(|script| script.vm.as_ref())
}

pub(crate) fn publish(scripts: &[Script], shared: &Shared) {
    shared.update(|slots| {
        for script in scripts {
            let slot = &mut slots[script.slot];
            let part = &mut slot.script;
            *part = Part::default();
            let Some(vm) = &script.vm else { continue };
            part.page = vm.shown_page();
            for &code in vm.keys.borrow().keys() {
                add_key(&mut part.keys, code);
            }
            if !vm.settings.borrow().is_empty() {
                for code in Settings::keys() {
                    add_key(&mut part.keys, code);
                }
            }
            part.rules = vm.rules.borrow().clone();
            part.game = vm.game.borrow().clone();
            part.images = vm.images.borrow().sprites(&slot.id);
            part.camera = vm.camera.get();
            part.uniform = vm.uniform.get();
            part.video = vm.video.borrow().clone();
            vm.mounts.borrow().publish(&mut part.mounts);
        }
    });
}
