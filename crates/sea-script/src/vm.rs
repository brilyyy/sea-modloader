//! One script: its sandboxed VM, the loading of `main.luau` with its `ctx` table, and the calls into
//! it. Also the path rules of `ctx.rewrite`, which plugins share.

use crate::{
    api::{self, Mounts, Timers},
    camera::Camera,
    events::{Event, MatchInfo, Score},
    media::{Images, Mixer},
    messages::{Calls, Link, Side, TOPIC_LIMIT, check_name, check_topic},
    provide::{Cache, Provided, Served},
    require::{self, Modules, Watch},
    rules::Rules,
    settings::Settings,
    shared::{Files, Shared, Wild},
    ui::Store,
    uniform::Uniform,
    video::Videos,
};
use mlua::{Function, Lua, Table, Value, VmState, chunk::ChunkMode};
use sea_ui::Action;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

const RULE_LIMIT: usize = 10_000;
const WILD_LIMIT: usize = 100;
pub(crate) const MEMORY_LIMIT: usize = 32 * 1024 * 1024;
pub(crate) const CALLBACK_BUDGET: Duration = Duration::from_millis(50);
// Runs once, before the hooks: room for 10,000 rules, each checked on disk.
pub(crate) const INIT_BUDGET: Duration = Duration::from_secs(5);
/// Per callback or `init`: the time in Sea's own file work that does not count against its budget.
const FILE_SPARE: Duration = Duration::from_secs(2);
pub(crate) const LOG_LIMIT: usize = 100;
pub(crate) const LOG_MESSAGE_LIMIT: usize = 1024;

pub(crate) type Logger = Rc<dyn Fn(&str)>;

/// When the running script code has to end.
pub(crate) struct Budget {
    deadline: Cell<Instant>,
    spare: Cell<Duration>,
}

impl Budget {
    /// Already spent, until [`Self::reset`].
    pub(crate) fn new() -> Self {
        Self {
            deadline: Cell::new(Instant::now()),
            spare: Cell::default(),
        }
    }

    fn reset(&self, budget: Duration) {
        self.deadline.set(Instant::now() + budget);
        self.spare.set(FILE_SPARE);
    }

    fn expired(&self) -> bool {
        Instant::now() >= self.deadline.get()
    }

    /// Runs file work: a busy disk is not the script's fault. Capped, so that a loop still ends.
    pub(crate) fn file<T>(&self, work: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let result = work();
        let free = start.elapsed().min(self.spare.get());
        self.spare.set(self.spare.get() - free);
        self.deadline.set(self.deadline.get() + free);
        result
    }
}

/// Size and mtime, `None` while the file is missing.
pub(crate) type Stamp = Option<(u64, SystemTime)>;

pub(crate) fn stamp(path: &Path) -> Stamp {
    let meta = fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// The two files whose change reloads a script.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Stamps {
    pub(crate) main: Stamp,
    config: Stamp,
}

/// A mod's script and, unless it failed to load, its VM.
pub(crate) struct Script {
    /// Its mod's place in mod order.
    pub(crate) slot: usize,
    pub(crate) id: String,
    pub(crate) path: PathBuf,
    /// Where `ctx.store` saves.
    pub(crate) data: PathBuf,
    pub(crate) mixer: Arc<Mixer>,
    /// For `ctx.overlay.is_open`.
    pub(crate) shared: Arc<Shared>,
    /// As they were when it was last loaded.
    pub(crate) stamps: Stamps,
    /// The files the last load, or the VM it gave, asked `require` for.
    pub(crate) watch: Watch,
    /// Where `ctx.provide` writes, and how much it has.
    pub(crate) cache: Cache,
    pub(crate) vm: Option<Vm>,
}

impl Script {
    /// The files as they are on disk now.
    pub(crate) fn stamps(&self) -> Stamps {
        Stamps {
            main: stamp(&self.path),
            config: stamp(&self.path.with_file_name("config.toml")),
        }
    }

    /// Whether a file `require` asked for is not as it was.
    pub(crate) fn required_changed(&self) -> bool {
        let watch = self.watch.borrow();
        watch.iter().any(|(path, seen)| stamp(path) != *seen)
    }

    /// A complete new VM, or the reason it cannot be used. The caller decides about the old one.
    pub(crate) fn load(&mut self, log: &Logger) -> Result<Vm, String> {
        self.watch = Watch::default();
        let log = mod_logger(self.id.clone(), log.clone());
        let (mixer, shared) = (self.mixer.clone(), self.shared.clone());
        let (id, data) = (self.id.clone(), self.data.clone());
        let link = Link::new(self.shared.clone(), (self.slot, Side::Script));
        let is_open = move || shared.page_open(&id);
        let (shared, slot) = (self.shared.clone(), self.slot);
        let folder = self.path.parent().unwrap().to_path_buf();
        let served = move |path: &str| shared.served(path, slot, &folder);
        let host = Hooks {
            is_open: Box::new(is_open),
            served: Box::new(served),
            cache: self.cache.clone(),
            watch: self.watch.clone(),
            link: Rc::new(link),
        };
        Vm::load(&self.path, data, mixer, host, log)
            .map_err(|e| e.to_string().chars().take(LOG_MESSAGE_LIMIT).collect())
    }
}

/// A logger for one mod: prefixes its id, keeps each message on one line and caps their number.
pub(crate) fn mod_logger(id: String, log: Logger) -> Logger {
    let count = Cell::new(0);
    Rc::new(move |message| {
        let n = count.get();
        if n < LOG_LIMIT {
            let message: String = message
                .chars()
                .take(LOG_MESSAGE_LIMIT)
                .map(|c| if matches!(c, '\r' | '\n') { ' ' } else { c })
                .collect();
            log(&format!("[{id}] {message}"));
            count.set(n + 1);
        } else if n == LOG_LIMIT {
            log(&format!("[{id}] log limit reached"));
            count.set(n + 1);
        }
    })
}

/// `ctx.rewrite`: whether the rules changed.
pub(crate) fn set_rule(
    rules: &mut Arc<Files>,
    folder: &Path,
    source: &str,
    target: Option<&str>,
) -> mlua::Result<bool> {
    let key = source_key(source)?;
    if key.contains('*') {
        return set_wild(rules, folder, &key, target);
    }
    // An empty target is a rule of its own: see `Files::exact`.
    let target = match target {
        Some("") => Some(PathBuf::new()),
        Some(target) => Some(target_path(folder, target)?),
        None => None,
    };
    set_exact(rules, key, target)
}

/// Sets or, with `None`, removes the exact rule of a normalized path to a checked file.
pub(crate) fn set_exact(
    rules: &mut Arc<Files>,
    key: String,
    target: Option<PathBuf>,
) -> mlua::Result<bool> {
    if let Some(target) = target {
        if full(rules) && !rules.exact.contains_key(&key) {
            return Err(rule_limit());
        }
        if rules.exact.get(&key) == Some(&target) {
            return Ok(false);
        }
        Arc::make_mut(rules).exact.insert(key, target);
    } else {
        if !rules.exact.contains_key(&key) {
            return Ok(false);
        }
        Arc::make_mut(rules).exact.remove(&key);
    }
    Ok(true)
}

fn full(rules: &Files) -> bool {
    rules.exact.len() + rules.wild.len() >= RULE_LIMIT
}

fn rule_limit() -> mlua::Error {
    mlua::Error::runtime("rewrite rule limit reached (10000)")
}

/// [`set_rule`] for a source with `*`.
fn set_wild(
    rules: &mut Arc<Files>,
    folder: &Path,
    key: &str,
    target: Option<&str>,
) -> mlua::Result<bool> {
    let (prefix, suffix) = key.split_once('*').unwrap_or_default();
    let whole_folder = (prefix.is_empty() || prefix.ends_with('/'))
        && suffix.starts_with('/')
        && !suffix.contains('*');
    if !whole_folder {
        return Err(mlua::Error::runtime(
            "rewrite source may have one * as a whole folder",
        ));
    }
    let at = rules
        .wild
        .iter()
        .position(|rule| rule.prefix == prefix && rule.suffix == suffix);
    let Some(target) = target else {
        let Some(at) = at else {
            return Ok(false);
        };
        Arc::make_mut(rules).wild.remove(at);
        return Ok(true);
    };
    if at.is_none() {
        // shortcut: every lookup tries each of these; index them by prefix if a mod needs more.
        if rules.wild.len() >= WILD_LIMIT {
            return Err(mlua::Error::runtime("wildcard rule limit reached (100)"));
        }
        if full(rules) {
            return Err(rule_limit());
        }
    }
    let target = target_path(folder, target)?;
    match at {
        Some(at) if rules.wild[at].target == target => return Ok(false),
        Some(at) => Arc::make_mut(rules).wild[at].target = target,
        None => Arc::make_mut(rules).wild.push(Wild {
            prefix: prefix.into(),
            suffix: suffix.into(),
            target,
        }),
    }
    Ok(true)
}

pub(crate) fn source_key(path: &str) -> mlua::Result<String> {
    // Same byte limit as the CPK detours.
    if path.len() >= 512 || path.starts_with(['/', '\\']) {
        return Err(mlua::Error::runtime("invalid rewrite source path"));
    }
    let key = sea_vfs::normalize(path)
        .ok_or_else(|| mlua::Error::runtime("invalid rewrite source path"))?;
    if key.ends_with(".cpk") {
        return Err(mlua::Error::runtime("rewrite source cannot be a CPK"));
    }
    Ok(key)
}

/// A normal relative path, with either slash, as its parts.
pub(crate) fn parts(path: &str) -> Option<std::str::Split<'_, [char; 2]>> {
    let parts = path.split(['/', '\\']);
    let bad = |part| matches!(part, "" | "." | "..");
    (!path.contains([':', '\0']) && !parts.clone().any(bad)).then_some(parts)
}

/// `content/...` in the mod's folder.
pub(crate) fn content_path(folder: &Path, path: &str) -> Option<PathBuf> {
    let mut parts = parts(path)?;
    (parts.next() == Some("content"))
        .then(|| parts.fold(folder.join("content"), |path, part| path.join(part)))
}

pub(crate) fn target_path(folder: &Path, target: &str) -> mlua::Result<PathBuf> {
    let path = content_path(folder, target).ok_or_else(|| {
        mlua::Error::runtime("rewrite target must be a normal relative path under content/")
    })?;
    let error = |e| mlua::Error::runtime(format!("rewrite target {target:?}: {e}"));
    if !fs::metadata(&path).map_err(error)?.is_file() {
        return Err(mlua::Error::runtime(
            "rewrite target must be a regular file",
        ));
    }
    Ok(path)
}

#[derive(Clone, PartialEq)]
pub struct UiEdit {
    pub file: String,
    pub target: String,
    pub action: Action,
}

fn menu_path(file: &str) -> Option<String> {
    let file = sea_vfs::normalize(file)?;
    let (lang, path) = file.split_once("/menu/")?;
    let language = lang.len() == 3 && lang.bytes().all(|b| b.is_ascii_lowercase());
    ((lang == "common" || language)
        && file.len() < 512
        && !file.chars().any(char::is_control)
        && path
            .rsplit('/')
            .next()?
            .strip_suffix(".bin")
            .is_some_and(|s| !s.is_empty()))
    .then_some(file)
}

fn menu_edit(
    edits: &mut Vec<UiEdit>,
    scale: bool,
    (file, target, x, y): (String, String, Value, Value),
) -> mlua::Result<()> {
    let file = menu_path(&file).ok_or_else(|| {
        mlua::Error::runtime(format!(
            "{file:?}: expected common/menu/...bin or <lang>/menu/...bin"
        ))
    })?;
    let error = |why: &str| mlua::Error::runtime(format!("{file}: {target:?}: {why}"));
    // Each of the three menu names occupies at most 4096 bytes including its terminator.
    if target.len() > 3 * 4096 || target.chars().any(char::is_control) {
        return Err(error("invalid menu target"));
    }
    let number = |v| match v {
        Value::Integer(n) => Ok(n as f64),
        Value::Number(n) => Ok(n),
        _ => Err(error("expected two numbers or nil")),
    };
    let action = if x.is_nil() && y.is_nil() {
        None
    } else {
        let (x, y) = (number(x)?, number(y)?);
        let action = if scale {
            Action::Scale(x, y)
        } else {
            Action::Move(x, y)
        };
        if !action.valid() {
            return Err(error("menu edit out of range"));
        }
        Some(action)
    };
    // Keep call order even when two spellings select the same object.
    if let Some(i) = edits.iter().position(|e| {
        e.file == file && e.target == target && matches!(e.action, Action::Scale(..)) == scale
    }) {
        edits.remove(i);
    }
    if let Some(action) = action {
        if edits.len() >= 1024 {
            return Err(error("menu edit limit reached (1024)"));
        }
        edits.push(UiEdit {
            file,
            target,
            action,
        });
    }
    Ok(())
}

/// A loaded script: its Luau state and everything it has registered or set.
pub(crate) struct Vm {
    pub(crate) menus: Vec<UiEdit>,
    pub(crate) shaders: HashMap<String, PathBuf>,
    pub(crate) lua: Lua,
    pub(crate) budget: Rc<Budget>,
    pub(crate) on_file: Vec<Function>,
    pub(crate) on_match: Vec<Function>,
    pub(crate) on_score: Vec<Function>,
    /// By `<mod id>:<name>`.
    pub(crate) listeners: HashMap<String, Vec<Function>>,
    pub(crate) exposed: HashMap<String, Function>,
    pub(crate) calls: Calls,
    pub(crate) link: Rc<Link>,
    /// Whether this is the script's VM: until then what it sends waits.
    live: bool,
    pub(crate) rules: Rc<RefCell<Arc<Files>>>,
    pub(crate) game: Rc<RefCell<Arc<Rules>>>,
    pub(crate) camera: Rc<Cell<Camera>>,
    pub(crate) uniform: Rc<Cell<Uniform>>,
    pub(crate) video: Rc<RefCell<Arc<Videos>>>,
    pub(crate) mounts: Rc<RefCell<Mounts>>,
    pub(crate) timers: Rc<RefCell<Timers>>,
    pub(crate) page: Rc<RefCell<Option<Arc<str>>>>,
    pub(crate) keys: Rc<RefCell<HashMap<u8, Function>>>,
    pub(crate) store: Rc<RefCell<Store>>,
    pub(crate) settings: Rc<RefCell<Settings>>,
    pub(crate) images: Rc<RefCell<Images>>,
    pub(crate) dirty: Rc<Cell<bool>>,
    pub(crate) log: Logger,
}

/// What a VM gets from the host.
pub(crate) struct Hooks {
    /// Whether the overlay shows this script's page.
    pub(crate) is_open: Box<dyn Fn() -> bool>,
    pub(crate) served: Served,
    pub(crate) cache: Cache,
    pub(crate) watch: Watch,
    pub(crate) link: Rc<Link>,
}

impl Vm {
    /// Runs `main.luau` and its `init(ctx)`.
    pub(crate) fn load(
        path: &Path,
        data: PathBuf,
        mixer: Arc<Mixer>,
        host: Hooks,
        log: Logger,
    ) -> mlua::Result<Self> {
        let source = fs::read_to_string(path).map_err(mlua::Error::external)?;
        // Some editors on Windows put a byte order mark at the start.
        let source = source.trim_start_matches('\u{feff}');
        let folder = path.parent().unwrap().to_path_buf();
        let config = api::config(&folder)?;
        let mut vm = Self::new(data, host.link.clone(), log)?;
        let modules = Modules::new(folder.clone(), host.watch.clone(), vm.budget.clone());
        let module = vm.run_main(path, source, &modules)?;
        if let Some(init) = module.get::<Option<Function>>("init")? {
            vm.run_init(init, folder, config, mixer, host)?;
        }
        Ok(vm)
    }

    /// An empty sandbox with its memory and time limits.
    fn new(data: PathBuf, link: Rc<Link>, log: Logger) -> mlua::Result<Self> {
        let lua = Lua::new();
        lua.set_memory_limit(MEMORY_LIMIT)?;
        lua.globals().set("require", Value::Nil)?;
        lua.globals().set("loadstring", Value::Nil)?;
        // Route script output through the capped ctx.log API.
        lua.globals().set("print", Value::Nil)?;
        lua.globals().set("warn", Value::Nil)?;
        lua.sandbox(true)?;
        lua.globals().set_readonly(true);

        let budget = Rc::new(Budget::new());
        let limit = budget.clone();
        lua.set_interrupt(move |_| {
            if limit.expired() {
                return Err(mlua::Error::runtime("script execution budget exceeded"));
            }
            Ok(VmState::Continue)
        });

        Ok(Self {
            lua,
            menus: vec![],
            shaders: HashMap::new(),
            budget,
            on_file: Vec::new(),
            on_match: Vec::new(),
            on_score: Vec::new(),
            listeners: HashMap::new(),
            exposed: HashMap::new(),
            calls: Calls::default(),
            link,
            live: false,
            rules: Rc::default(),
            game: Rc::default(),
            camera: Rc::default(),
            uniform: Rc::default(),
            video: Rc::default(),
            mounts: Rc::default(),
            timers: Rc::default(),
            page: Rc::default(),
            keys: Rc::default(),
            store: Rc::new(RefCell::new(Store::open(data, &*log))),
            settings: Rc::default(),
            images: Rc::default(),
            dirty: Rc::default(),
            log,
        })
    }

    /// The table `main.luau` returns. It gets its own globals, which fall back to the sandbox's.
    fn run_main(&self, path: &Path, source: &str, modules: &Rc<Modules>) -> mlua::Result<Table> {
        let env = require::environment(&self.lua, modules, Vec::new())?;
        modules.running.borrow_mut().push("main.luau".into());
        self.reset_budget(INIT_BUDGET);
        let module = self
            .lua
            .load(source)
            .set_name(path.to_string_lossy())
            .set_mode(ChunkMode::Text)
            .set_environment(env)
            .eval();
        modules.running.borrow_mut().pop();
        module
    }

    /// Makes this VM the script's and posts what it sent so far. `replaces`: a reload.
    pub(crate) fn commit(&mut self, replaces: bool) {
        self.live = true;
        let topics = self.listeners.keys().cloned().collect();
        let names = self.exposed.keys().cloned().collect();
        self.link.register(topics, names);
        self.link.flush(&self.log, replaces);
    }

    /// Builds `ctx` and calls `init(ctx)`. `ctx.on` and `ctx.expose` work only during that call.
    fn run_init(
        &mut self,
        init: Function,
        folder: PathBuf,
        config: toml::Table,
        mixer: Arc<Mixer>,
        host: Hooks,
    ) -> mlua::Result<()> {
        let ctx = self.context(folder.clone(), config, mixer, host)?;
        let mut on_file = Vec::new();
        let mut on_match = Vec::new();
        let mut on_score = Vec::new();
        let mut listeners: HashMap<String, Vec<Function>> = HashMap::new();
        let mut exposed = HashMap::new();
        let settings = self.settings.clone();
        let mut shaders = HashMap::new();
        let menus = RefCell::new(Vec::<UiEdit>::new());
        self.lua.scope(|scope| {
            let ui = self.lua.create_table()?;
            for (name, scale) in [("move", false), ("scale", true)] {
                let menus = &menus;
                ui.set(
                    name,
                    scope.create_function(move |_, args| {
                        menu_edit(&mut menus.borrow_mut(), scale, args)
                    })?,
                )?;
            }
            ctx.set("ui", ui)?;
            ctx.set(
                "shader",
                scope.create_function_mut(|_, (name, file): (String, Option<String>)| {
                    let valid = name.split_once('/').is_some_and(|(pack, half)| {
                        !pack.is_empty()
                            && pack.len() <= 255
                            && !half.contains('/')
                            && half.rsplit_once('.').is_some_and(|(shader, stage)| {
                                !shader.is_empty()
                                    && shader.len() < 255
                                    && matches!(stage, "vs" | "ps")
                            })
                    });
                    if !valid || name.contains('\\') || name.chars().any(char::is_control) {
                        return Err(mlua::Error::runtime(
                            "expected pack/shader.vs or pack/shader.ps",
                        ));
                    }
                    let Some(file) = file else {
                        shaders.remove(&name);
                        return Ok(());
                    };
                    if !file.ends_with(".cso") && !file.ends_with(".hlsl") {
                        return Err(mlua::Error::runtime(
                            "shader file must end in .cso or .hlsl",
                        ));
                    }
                    if shaders.len() >= 256 && !shaders.contains_key(&name) {
                        return Err(mlua::Error::runtime("shader limit reached (256)"));
                    }
                    let path = self
                        .budget
                        .file(|| target_path(&folder, &file))
                        .map_err(|e| mlua::Error::runtime(format!("shader {name}: {e}")))?;
                    shaders.insert(name, path);
                    Ok(())
                })?,
            )?;
            ctx.set(
                "settings",
                scope.create_function_mut(|_, (list, function): (Value, Option<Function>)| {
                    settings.borrow_mut().define(list, function)
                })?,
            )?;
            ctx.set(
                "expose",
                scope.create_function_mut(|_, (name, function): (String, Function)| {
                    check_name(&name).map_err(mlua::Error::runtime)?;
                    if exposed.len() >= TOPIC_LIMIT && !exposed.contains_key(&name) {
                        return Err(mlua::Error::runtime("expose limit reached (256)"));
                    }
                    exposed.insert(name, function);
                    Ok(())
                })?,
            )?;
            ctx.set(
                "on",
                scope.create_function_mut(|_, (event, function): (String, Function)| {
                    match event.as_str() {
                        "file_loaded" => on_file.push(function),
                        "match_info" => on_match.push(function),
                        "score" => on_score.push(function),
                        topic if topic.contains(':') => {
                            check_topic(topic).map_err(mlua::Error::runtime)?;
                            if listeners.len() >= TOPIC_LIMIT && !listeners.contains_key(topic) {
                                return Err(mlua::Error::runtime("message limit reached (256)"));
                            }
                            listeners.entry(event).or_default().push(function);
                        }
                        _ => return Err(mlua::Error::runtime("unknown event")),
                    }
                    Ok(())
                })?,
            )?;
            self.reset_budget(INIT_BUDGET);
            init.call::<()>(ctx)
        })?;
        self.menus = menus.into_inner();
        self.shaders = shaders;
        self.on_file = on_file;
        self.on_match = on_match;
        self.on_score = on_score;
        self.listeners = listeners;
        self.exposed = exposed;
        // The caller publishes a new VM whole.
        self.dirty.set(false);
        self.save();
        Ok(())
    }

    /// The `ctx` table, without `on`.
    fn context(
        &self,
        folder: PathBuf,
        config: toml::Table,
        mixer: Arc<Mixer>,
        host: Hooks,
    ) -> mlua::Result<Table> {
        let ctx = self.lua.create_table()?;
        let log = self.log.clone();
        let budget = self.budget.clone();
        ctx.set(
            "log",
            self.lua.create_function(move |_, message: String| {
                // The log is a file.
                budget.file(|| log(&message));
                Ok(())
            })?,
        )?;
        self.api(&ctx, &folder, config)?;
        self.ui(&ctx)?;
        self.game(&ctx)?;
        self.media(&ctx, folder.clone(), mixer)?;
        self.add_messages(&ctx)?;
        let Hooks {
            is_open,
            served,
            cache,
            ..
        } = host;
        let is_open: Rc<dyn Fn() -> bool> = Rc::from(is_open);
        self.settings.borrow_mut().is_open = Some(is_open.clone());
        let is_open = self.lua.create_function(move |_, ()| Ok(is_open()))?;
        ctx.get::<Table>("overlay")?.set("is_open", is_open)?;
        let rules = self.rules.clone();
        let dirty = self.dirty.clone();
        let provided = Provided::default();
        self.files(&ctx, cache, provided.clone(), served)?;
        let budget = self.budget.clone();
        ctx.set(
            "rewrite",
            self.lua
                .create_function(move |_, (source, target): (String, Option<String>)| {
                    let mut rules = rules.borrow_mut();
                    if budget.file(|| set_rule(&mut rules, &folder, &source, target.as_deref()))? {
                        dirty.set(true);
                    }
                    // A rule in its place ends what `ctx.provide` counts.
                    provided.borrow_mut().remove(&source_key(&source)?);
                    Ok(())
                })?,
        )?;
        Ok(ctx)
    }

    pub(crate) fn reset_budget(&self, budget: Duration) {
        self.budget.reset(budget);
    }

    pub(crate) fn save(&self) {
        if let Err(error) = self.store.borrow_mut().save() {
            (self.log)(&format!("store: {error}"));
        }
    }

    pub(crate) fn key(&self, code: u8, publish: impl Fn()) {
        // While the page is open, the settings have their keys to themselves.
        if self.settings.borrow().takes(code) {
            return self.settings_key(code, publish);
        }
        // Not borrowed during the call: the handler may replace itself.
        let handler = self.keys.borrow().get(&code).cloned();
        if let Some(handler) = handler {
            self.call("key", &publish, || handler.call::<()>(()));
        }
    }

    pub(crate) fn file_loaded(&self, event: &Event, publish: impl Fn()) {
        self.dispatch("file_loaded", &self.on_file, publish, |payload| {
            payload.set("path", event.path.as_str())?;
            payload.set("len", event.len)?;
            payload.set("replaced", event.replaced)
        });
    }

    pub(crate) fn match_info(&self, info: MatchInfo, publish: impl Fn()) {
        self.dispatch("match_info", &self.on_match, publish, |payload| {
            payload.set("home", info.home)?;
            payload.set("away", info.away)?;
            payload.set("tournament", info.tournament)?;
            payload.set("stadium", info.stadium)?;
            payload.set("leg", info.leg)?;
            payload.set("stage", info.stage)?;
            payload.set("season", info.season)?;
            payload.set("time", info.time)?;
            payload.set("weather", info.weather)?;
            payload.set("grass", info.grass)?;
            payload.set("pitch", info.pitch)?;
            payload.set("home_kit", info.home_kit)?;
            payload.set("away_kit", info.away_kit)?;
            payload.set("home_gk_kit", info.home_gk_kit)?;
            payload.set("away_gk_kit", info.away_gk_kit)
        });
    }

    pub(crate) fn score(&self, score: Score, publish: impl Fn()) {
        self.dispatch("score", &self.on_score, publish, |payload| {
            payload.set("home", score.home)?;
            payload.set("away", score.away)?;
            payload.set("home_penalties", score.home_penalties)?;
            payload.set("away_penalties", score.away_penalties)?;
            payload.set("period", score.period)?;
            payload.set("minute", score.minute)
        });
    }

    /// Calls every handler of an event with its own payload table, filled by `fill`.
    fn dispatch(
        &self,
        name: &str,
        handlers: &[Function],
        publish: impl Fn(),
        fill: impl Fn(&Table) -> mlua::Result<()>,
    ) {
        for handler in handlers {
            self.call(name, &publish, || {
                let payload = self.lua.create_table()?;
                fill(&payload)?;
                handler.call::<()>(payload)
            });
        }
    }

    /// One callback: its budget, then its changes, then its error.
    pub(crate) fn call(
        &self,
        name: &str,
        publish: &impl Fn(),
        run: impl FnOnce() -> mlua::Result<()>,
    ) {
        self.reset_budget(CALLBACK_BUDGET);
        let result = run();
        if self.dirty.replace(false) {
            publish();
        }
        self.save();
        if self.live {
            self.link.flush(&self.log, false);
        }
        if let Err(error) = result {
            (self.log)(&format!("{name}: {error}"));
            // Luau does not collect when an allocation fails: free the failed callback's garbage now.
            let _ = self.lua.gc_collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_work_does_not_count_up_to_the_cap() {
        let budget = Budget::new();
        budget.reset(Duration::from_millis(50));
        budget.file(|| std::thread::sleep(Duration::from_millis(80)));
        assert!(!budget.expired());
        budget.spare.set(Duration::ZERO);
        budget.file(|| std::thread::sleep(Duration::from_millis(80)));
        assert!(budget.expired());
    }
}
