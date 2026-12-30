//! Messages and calls between scripts and plugins, of one mod or of two.
//!
//! The `sea-script` and `sea-plugins` threads never wait for each other: each has an inbox in the
//! [`Bus`] and takes one item of it per turn of its loop, so that no flow of messages starves its
//! other work. What a script or plugin sends is collected in its [`Link`] and posted when its
//! callback or `init` ends. The bus lock is never held while a script or plugin runs.

use crate::{
    host::QUEUE_CAPACITY,
    shared::Shared,
    vm::{LOG_MESSAGE_LIMIT, Logger, Vm},
};
use mlua::{Function, Lua, Table, Value};
use sea_sdk::env;
use serde_json::{Map, Number, Value as Json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// Bytes of one value as JSON text.
pub(crate) const VALUE_LIMIT: usize = 64 * 1024;
/// Tables inside tables.
const DEPTH_LIMIT: usize = 16;
const NAME_LIMIT: usize = 64;
/// Bytes of values waiting in one inbox, apart from replies.
const INBOX_BYTES: usize = 4 * 1024 * 1024;
/// Calls of one script or plugin that have not ended.
pub(crate) const CALL_LIMIT: usize = 256;
/// Topics one script or plugin listens to, and functions it exposes.
pub(crate) const TOPIC_LIMIT: usize = 256;
/// Kept values of one mod, and their bytes.
const KEPT_LIMIT: usize = 32;
const KEPT_BYTES: usize = 256 * 1024;
const CALL_TIMEOUT: Duration = Duration::from_secs(10);

pub(crate) const RELOADED: &str = "the mod reloaded";
pub(crate) const NOT_RUNNING: &str = "the plugin is not running";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Side {
    Script,
    Plugin,
}

/// A script or a plugin: its mod's place in mod order, and which of the two.
pub(crate) type End = (usize, Side);

/// The value or the problem a call ended with.
pub(crate) type Answer = Result<Arc<str>, String>;

/// What a script or plugin asks of the bus.
pub(crate) enum Out {
    /// `topic` is `<mod id>:<name>`.
    Listen {
        topic: String,
        on: bool,
    },
    Expose {
        name: String,
        on: bool,
    },
    Emit {
        name: String,
        value: Arc<str>,
        keep: bool,
    },
    Call {
        id: u64,
        to: String,
        name: String,
        value: Arc<str>,
    },
    Reply {
        id: u64,
        answer: Answer,
    },
}

/// What a script or plugin is given.
pub(crate) enum Item {
    Message {
        from: Arc<str>,
        name: String,
        value: Arc<str>,
    },
    Call {
        id: u64,
        from: Arc<str>,
        name: String,
        value: Arc<str>,
    },
    Reply {
        id: u64,
        answer: Answer,
    },
}

impl Item {
    /// Replies are bounded by [`CALL_LIMIT`], so they are not counted and never dropped.
    fn bytes(&self) -> Option<usize> {
        match self {
            Self::Message { value, .. } | Self::Call { value, .. } => Some(value.len()),
            Self::Reply { .. } => None,
        }
    }
}

#[derive(Default)]
struct Inbox {
    items: VecDeque<(usize, Item)>,
    count: usize,
    bytes: usize,
    /// Messages lost to a full queue since the last report.
    dropped: u64,
    reported: Option<Instant>,
}

struct Pending {
    caller: End,
    callee: Option<End>,
    /// `None` until the call is on its way.
    deadline: Option<Instant>,
    /// Its reply is in the caller's inbox.
    answered: bool,
}

struct State {
    ids: Vec<Arc<str>>,
    listens: HashMap<String, BTreeSet<End>>,
    exposed: HashSet<(End, String)>,
    /// By mod and name, with the side that sent it.
    kept: BTreeMap<(usize, String), (Side, Arc<str>)>,
    /// The mod of the weather engine, and what empties its shared block.
    engine: Option<(usize, fn())>,
    /// Whether the engine's message has been sent, and the one that is kept.
    env_sent: bool,
    env: Option<Arc<str>>,
    pending: HashMap<u64, Pending>,
    inbox: [Inbox; 2],
    /// Sides still loading. Until both are done, what is sent waits in `held`.
    loading: [bool; 2],
    held: Vec<(End, Out)>,
    timeout: Duration,
}

impl State {
    fn push(&mut self, to: End, item: Item) -> bool {
        let inbox = &mut self.inbox[to.1 as usize];
        if let Some(bytes) = item.bytes() {
            if inbox.count >= QUEUE_CAPACITY || inbox.bytes + bytes > INBOX_BYTES {
                return false;
            }
            inbox.count += 1;
            inbox.bytes += bytes;
        }
        inbox.items.push_back((to.0, item));
        true
    }

    fn message(&mut self, to: End, from: Arc<str>, name: &str, value: Arc<str>) {
        let item = Item::Message {
            from,
            name: name.into(),
            value,
        };
        if !self.push(to, item) {
            self.inbox[to.1 as usize].dropped += 1;
        }
    }

    /// Ends a call, unless it has ended.
    fn answer(&mut self, id: u64, answer: Answer) {
        if let Some(call) = self.pending.get_mut(&id)
            && !call.answered
        {
            call.answered = true;
            let caller = call.caller;
            self.push(caller, Item::Reply { id, answer });
        }
    }

    fn keep(&mut self, from: End, name: String, value: Arc<str>) -> Result<(), String> {
        let (count, bytes) = self
            .kept
            .iter()
            .filter(|((slot, other), _)| *slot == from.0 && *other != name)
            .fold((0, 0), |(n, size), (_, (_, v))| (n + 1, size + v.len()));
        if count >= KEPT_LIMIT || bytes + value.len() > KEPT_BYTES {
            return Err(format!(
                "emit {name}: not kept, a mod keeps at most {KEPT_LIMIT} values of {} KiB in all",
                KEPT_BYTES / 1024
            ));
        }
        self.kept.insert((from.0, name), (from.1, value));
        Ok(())
    }

    /// [`env::TOPIC`] as who sends it and its name.
    fn env_name() -> (Arc<str>, &'static str) {
        let (from, name) = env::TOPIC.split_once(':').unwrap_or_default();
        (from.into(), name)
    }

    /// The weather message comes from Sea, whichever mod is the engine.
    fn send_env(&mut self, value: Arc<str>, keep: bool) {
        let (from, name) = Self::env_name();
        let ends = self.listens.get(env::TOPIC).into_iter().flatten().copied();
        for to in ends.collect::<Vec<_>>() {
            self.message(to, from.clone(), name, value.clone());
        }
        self.env_sent = true;
        if keep {
            self.env = Some(value);
        }
    }

    /// Delivers what [`Out`] says, at once.
    fn route(&mut self, from: End, out: Out) -> Option<String> {
        match out {
            Out::Listen { topic, on: true } => {
                if !self.listens.entry(topic.clone()).or_default().insert(from) {
                    return None;
                }
                if topic == env::TOPIC {
                    let (sea, name) = Self::env_name();
                    self.message(from, sea, name, self.env.clone()?);
                    return None;
                }
                let (id, name) = topic.split_once(':')?;
                let slot = self.ids.iter().position(|other| &**other == id)?;
                let (_, value) = self.kept.get(&(slot, name.into()))?;
                self.message(from, self.ids[slot].clone(), name, value.clone());
            }
            Out::Listen { topic, on: false } => {
                if let Some(ends) = self.listens.get_mut(&topic) {
                    ends.remove(&from);
                }
            }
            Out::Expose { name, on: true } => drop(self.exposed.insert((from, name))),
            Out::Expose { name, on: false } => drop(self.exposed.remove(&(from, name))),
            // Only [`Link::emit_env`] queues this name: any other has no colon.
            Out::Emit { name, value, keep } if name == env::TOPIC => self.send_env(value, keep),
            Out::Emit { name, value, keep } => {
                let topic = format!("{}:{name}", self.ids[from.0]);
                let ends = self.listens.get(&topic).into_iter().flatten().copied();
                for to in ends.collect::<Vec<_>>() {
                    self.message(to, self.ids[from.0].clone(), &name, value.clone());
                }
                if keep {
                    return self.keep(from, name, value).err();
                }
            }
            Out::Call {
                id,
                to,
                name,
                value,
            } => {
                let slot = self.ids.iter().position(|other| **other == *to);
                // The script's function comes first.
                let callee = slot.and_then(|slot| {
                    [(slot, Side::Script), (slot, Side::Plugin)]
                        .into_iter()
                        .find(|&end| self.exposed.contains(&(end, name.clone())))
                });
                let Some(callee) = callee else {
                    self.answer(id, Err("no such mod or function".into()));
                    return None;
                };
                let item = Item::Call {
                    id,
                    from: self.ids[from.0].clone(),
                    name,
                    value,
                };
                if !self.push(callee, item) {
                    self.answer(id, Err("queue full".into()));
                } else if let Some(call) = self.pending.get_mut(&id) {
                    call.callee = Some(callee);
                    call.deadline = Some(Instant::now() + self.timeout);
                }
            }
            Out::Reply { id, answer } => {
                if self
                    .pending
                    .get(&id)
                    .is_some_and(|c| c.callee == Some(from))
                {
                    self.answer(id, answer);
                }
            }
        }
        None
    }

    /// [`State::route`], or later if not all mods have loaded.
    fn accept(&mut self, from: End, out: Out) -> Option<String> {
        if let Out::Call { id, .. } = out {
            let call = Pending {
                caller: from,
                callee: None,
                deadline: None,
                answered: false,
            };
            self.pending.insert(id, call);
        }
        let registration = matches!(out, Out::Listen { .. } | Out::Expose { .. });
        if registration || self.loading == [false; 2] {
            return self.route(from, out);
        }
        if self.held.len() < QUEUE_CAPACITY {
            self.held.push((from, out));
        } else if let Out::Call { id, .. } = out {
            self.answer(id, Err("queue full".into()));
        } else {
            self.inbox[from.1 as usize].dropped += 1;
        }
        None
    }

    /// Removes what `end` registered, sent and was about to get. Calls it had not answered end
    /// with `why`; its own calls are forgotten.
    fn forget(&mut self, end: End, why: &str) {
        self.listens.retain(|_, ends| {
            ends.remove(&end);
            !ends.is_empty()
        });
        self.exposed.retain(|(other, _)| *other != end);
        self.pending.retain(|_, call| call.caller != end);
        self.held.retain(|(from, _)| *from != end);
        let inbox = &mut self.inbox[end.1 as usize];
        let (mut count, mut bytes) = (0, 0);
        inbox.items.retain(|(slot, item)| {
            let stays = *slot != end.0;
            if stays && let Some(size) = item.bytes() {
                count += 1;
                bytes += size;
            }
            stays
        });
        (inbox.count, inbox.bytes) = (count, bytes);
        let calls = self.pending.iter();
        let calls = calls.filter(|(_, call)| call.callee == Some(end));
        for id in calls.map(|(&id, _)| id).collect::<Vec<_>>() {
            self.answer(id, Err(why.into()));
        }
    }
}

pub(crate) struct Bus {
    state: Mutex<State>,
    last_call: AtomicU64,
    closed: AtomicBool,
    /// Wakes a side's thread. It must not wait.
    wake: [OnceLock<Box<dyn Fn() + Send + Sync>>; 2],
}

impl Bus {
    /// `ids` of all mods, in mod order.
    pub(crate) fn new(ids: Vec<Arc<str>>, plugins: bool) -> Self {
        Self {
            state: Mutex::new(State {
                ids,
                listens: HashMap::new(),
                exposed: HashSet::new(),
                kept: BTreeMap::new(),
                engine: None,
                env_sent: false,
                env: None,
                pending: HashMap::new(),
                inbox: Default::default(),
                loading: [true, plugins],
                held: Vec::new(),
                timeout: CALL_TIMEOUT,
            }),
            last_call: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            wake: Default::default(),
        }
    }

    pub(crate) fn on_wake(&self, side: Side, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.wake[side as usize].set(Box::new(wake));
    }

    /// Nothing is delivered any more: the threads are to stop.
    pub(crate) fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Changes the state on `side`'s thread, and wakes the other one if it got its first item.
    /// A thread with items does not sleep, so it needs no wake-up.
    fn change<T>(&self, side: Side, change: impl FnOnce(&mut State) -> T) -> T {
        let other = 1 - side as usize;
        let (result, wake) = {
            let mut state = self.state();
            let idle = state.inbox[other].items.is_empty();
            let result = change(&mut state);
            (result, idle && !state.inbox[other].items.is_empty())
        };
        if wake && let Some(wake) = self.wake[other].get() {
            wake();
        }
        result
    }

    /// Posts what `from` sent, in order. `replaces`: `from` is a new version of a script, and the
    /// old one goes in the same step. Returns the lines to log for `from`.
    pub(crate) fn post(&self, from: End, out: Vec<Out>, replaces: bool) -> Vec<String> {
        self.change(from.1, |state| {
            if replaces {
                state.forget(from, RELOADED);
                // Those the new version sends again come back below.
                state
                    .kept
                    .retain(|(slot, _), (side, _)| (*slot, *side) != from);
            }
            out.into_iter()
                .filter_map(|out| state.accept(from, out))
                .collect()
        })
    }

    /// A side has loaded its mods. Returns the lines to log.
    pub(crate) fn loaded(&self, side: Side) -> Vec<String> {
        self.change(side, |state| {
            state.loading[side as usize] = false;
            if state.loading != [false; 2] {
                return Vec::new();
            }
            std::mem::take(&mut state.held)
                .into_iter()
                .filter_map(|(from, out)| {
                    let id = state.ids[from.0].clone();
                    let line = state.route(from, out)?;
                    Some(format!("[{id}] {line}"))
                })
                .collect()
        })
    }

    /// A plugin that gets no more events. Its kept values stay.
    pub(crate) fn stop(&self, end: End) {
        self.change(end.1, |state| state.forget(end, NOT_RUNNING));
    }

    /// Makes the mod in `slot` the weather engine, unless another one is. `clear` empties the
    /// shared block, see [`Bus::release_env`].
    pub(crate) fn claim_env(&self, slot: usize, clear: fn()) -> Result<(), String> {
        let mut state = self.state();
        if let Some((other, _)) = state.engine
            && other != slot
        {
            let id = &state.ids[other];
            return Err(format!(
                "{} is published by the mod {id} already",
                env::TOPIC
            ));
        }
        state.engine = Some((slot, clear));
        Ok(())
    }

    pub(crate) fn is_engine(&self, slot: usize) -> bool {
        self.state()
            .engine
            .is_some_and(|(engine, _)| engine == slot)
    }

    /// If the plugin in `slot` is the weather engine, it is not any more: the block is emptied and
    /// the message, if there was one, becomes `{}`.
    pub(crate) fn release_env(&self, slot: usize) {
        let taken = self.state().engine.take_if(|(engine, _)| *engine == slot);
        let Some((_, clear)) = taken else { return };
        clear();
        self.change(Side::Plugin, |state| {
            if std::mem::take(&mut state.env_sent) {
                state.send_env("{}".into(), true);
                state.env_sent = false;
            }
        });
    }

    /// The next item of a side, with the mod it is for.
    pub(crate) fn take(&self, side: Side) -> Option<(usize, Item)> {
        if self.closed.load(Ordering::Relaxed) {
            return None;
        }
        let mut state = self.state();
        loop {
            let inbox = &mut state.inbox[side as usize];
            let (slot, item) = inbox.items.pop_front()?;
            if let Some(bytes) = item.bytes() {
                inbox.count -= 1;
                inbox.bytes -= bytes;
            }
            // A reply to a call that was forgotten is passed over.
            if let Item::Reply { id, .. } = item
                && state.pending.remove(&id).is_none()
            {
                continue;
            }
            return Some((slot, item));
        }
    }

    /// Whether [`Bus::take`] has something: the thread must not sleep then.
    pub(crate) fn has_work(&self, side: Side) -> bool {
        !self.closed.load(Ordering::Relaxed) && !self.state().inbox[side as usize].items.is_empty()
    }

    /// Ends the calls of `side` that got no answer in time.
    pub(crate) fn expire(&self, side: Side) {
        let now = Instant::now();
        self.change(side, |state| {
            let late: Vec<_> = state
                .pending
                .iter()
                .filter(|(_, c)| c.caller.1 == side && !c.answered)
                .filter(|(_, c)| c.deadline.is_some_and(|at| at <= now))
                .map(|(&id, _)| id)
                .collect();
            for id in late {
                state.answer(id, Err("no answer in 10 s".into()));
            }
        });
    }

    /// When [`Bus::expire`] has something to do next.
    pub(crate) fn next_deadline(&self, side: Side) -> Option<Instant> {
        let state = self.state();
        let waiting = state.pending.values();
        let waiting = waiting.filter(|c| c.caller.1 == side && !c.answered);
        waiting.filter_map(|c| c.deadline).min()
    }

    /// Messages dropped on the way to `side`, at most once a second.
    pub(crate) fn take_dropped(&self, side: Side) -> Option<u64> {
        let mut state = self.state();
        let inbox = &mut state.inbox[side as usize];
        let soon = inbox
            .reported
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1));
        if inbox.dropped == 0 || soon {
            return None;
        }
        inbox.reported = Some(Instant::now());
        Some(std::mem::take(&mut inbox.dropped))
    }

    #[cfg(test)]
    pub(crate) fn set_timeout(&self, timeout: Duration) {
        self.state().timeout = timeout;
    }
}

/// One script's or plugin's end of the bus. Lives on its thread.
pub(crate) struct Link {
    shared: Arc<Shared>,
    pub(crate) end: End,
    /// Not posted yet: dropped with the link if its `init` fails.
    out: RefCell<Vec<Out>>,
}

/// The names of functions and messages.
pub(crate) fn check_name(name: &str) -> Result<(), String> {
    let bad = |c: char| c == ':' || c.is_control();
    if name.is_empty() || name.len() > NAME_LIMIT || name.contains(bad) {
        return Err(format!("a name has 1 to {NAME_LIMIT} bytes and no colon"));
    }
    Ok(())
}

/// `<mod id>:<name>`.
pub(crate) fn check_topic(topic: &str) -> Result<(), String> {
    match topic.split_once(':') {
        Some((id, name)) if !id.is_empty() => check_name(name),
        _ => Err("a message is named <mod id>:<name>".into()),
    }
}

impl Link {
    pub(crate) fn new(shared: Arc<Shared>, end: End) -> Self {
        Self {
            shared,
            end,
            out: RefCell::default(),
        }
    }

    fn queue(&self, out: Out) {
        self.out.borrow_mut().push(out);
    }

    pub(crate) fn listen(&self, topic: &str, on: bool) -> Result<(), String> {
        check_topic(topic)?;
        self.queue(Out::Listen {
            topic: topic.into(),
            on,
        });
        Ok(())
    }

    pub(crate) fn expose(&self, name: &str, on: bool) -> Result<(), String> {
        check_name(name)?;
        self.queue(Out::Expose {
            name: name.into(),
            on,
        });
        Ok(())
    }

    /// `value` is checked JSON. A message too many for one callback is dropped and counted.
    pub(crate) fn emit(&self, name: &str, value: Arc<str>, keep: bool) -> Result<(), String> {
        check_name(name)?;
        self.queue_emit(name, value, keep);
        Ok(())
    }

    /// [`env::TOPIC`], for the weather engine only: the caller checks that.
    pub(crate) fn emit_env(&self, value: Arc<str>, keep: bool) {
        self.queue_emit(env::TOPIC, value, keep);
    }

    fn queue_emit(&self, name: &str, value: Arc<str>, keep: bool) {
        let waiting = self.out.borrow().iter().fold((0, 0), |sum, out| match out {
            Out::Emit { value, .. } => (sum.0 + 1, sum.1 + value.len()),
            _ => sum,
        });
        if waiting.0 >= QUEUE_CAPACITY || waiting.1 + value.len() > INBOX_BYTES {
            self.shared.bus.state().inbox[self.end.1 as usize].dropped += 1;
            return;
        }
        self.queue(Out::Emit {
            name: name.into(),
            value,
            keep,
        });
    }

    /// `value` is checked JSON. Returns the id its reply will have.
    pub(crate) fn call(&self, to: &str, name: &str, value: Arc<str>) -> Result<u64, String> {
        check_name(name)?;
        let calls = |out: &&Out| matches!(out, Out::Call { .. });
        let queued = self.out.borrow().iter().filter(calls).count();
        let bus = &self.shared.bus;
        let calls = bus
            .state()
            .pending
            .values()
            .fold(0, |n, call| n + usize::from(call.caller == self.end));
        if queued + calls >= CALL_LIMIT {
            return Err(format!("call limit reached ({CALL_LIMIT} not ended)"));
        }
        let id = bus.last_call.fetch_add(1, Ordering::Relaxed) + 1;
        self.queue(Out::Call {
            id,
            to: to.into(),
            name: name.into(),
            value,
        });
        Ok(id)
    }

    /// Answers a call that this end was given.
    pub(crate) fn reply(&self, id: u64, answer: Answer) -> Result<(), String> {
        let same = |out: &Out| matches!(out, Out::Reply { id: other, .. } if *other == id);
        let queued = self.out.borrow().iter().any(same);
        let open = self
            .shared
            .bus
            .state()
            .pending
            .get(&id)
            .is_some_and(|call| call.callee == Some(self.end) && !call.answered);
        if queued || !open {
            return Err("no call with this id waits for a reply".into());
        }
        let answer = answer.map_err(|text| text.chars().take(LOG_MESSAGE_LIMIT).collect());
        self.queue(Out::Reply { id, answer });
        Ok(())
    }

    /// How many topics this end listens to and functions it exposes, with those not yet posted.
    pub(crate) fn registrations(&self) -> (usize, usize) {
        let state = self.shared.bus.state();
        let listens = state.listens.values().filter(|e| e.contains(&self.end));
        let exposed = state.exposed.iter().filter(|(end, _)| *end == self.end);
        let (mut listens, mut exposed) = (listens.count(), exposed.count());
        for out in self.out.borrow().iter() {
            match out {
                Out::Listen { on: true, .. } => listens += 1,
                Out::Expose { on: true, .. } => exposed += 1,
                _ => {}
            }
        }
        (listens, exposed)
    }

    /// Posts what was collected. `replaces` as in [`Bus::post`].
    pub(crate) fn flush(&self, log: &Logger, replaces: bool) {
        let out = std::mem::take(&mut *self.out.borrow_mut());
        if !out.is_empty() || replaces {
            for line in self.shared.bus.post(self.end, out, replaces) {
                log(&line);
            }
        }
    }

    /// Puts what `init` registered before what it sent.
    pub(crate) fn register(&self, topics: Vec<String>, names: Vec<String>) {
        let topics = topics
            .into_iter()
            .map(|topic| Out::Listen { topic, on: true });
        let names = names.into_iter().map(|name| Out::Expose { name, on: true });
        self.out.borrow_mut().splice(0..0, topics.chain(names));
    }
}

/// Whether tables are inside tables no deeper than [`DEPTH_LIMIT`].
fn shallow(value: &Json, levels: usize) -> bool {
    let deeper = |v| levels > 0 && shallow(v, levels - 1);
    match value {
        Json::Array(items) => levels > 0 && items.iter().all(deeper),
        Json::Object(items) => levels > 0 && items.values().all(deeper),
        _ => true,
    }
}

/// JSON text from a plugin, checked.
pub(crate) fn check_json(text: &str) -> Result<Arc<str>, String> {
    if text.len() > VALUE_LIMIT {
        return Err(too_large());
    }
    let value: Json = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
    if !shallow(&value, DEPTH_LIMIT) {
        return Err(too_deep());
    }
    Ok(text.into())
}

fn too_large() -> String {
    format!("the value is larger than {} KiB", VALUE_LIMIT / 1024)
}

fn too_deep() -> String {
    format!("the value has more than {DEPTH_LIMIT} levels of tables")
}

/// A Luau value as JSON text.
pub(crate) fn encode(value: &Value) -> Result<Arc<str>, String> {
    let mut budget = VALUE_LIMIT;
    let json = to_json(value, &mut Vec::new(), &mut budget)?;
    let text = serde_json::to_string(&json).map_err(|e| e.to_string())?;
    if text.len() > VALUE_LIMIT {
        return Err(too_large());
    }
    Ok(text.into())
}

/// `budget` stops a small table that holds another many times from growing without end.
fn to_json(
    value: &Value,
    above: &mut Vec<*const std::ffi::c_void>,
    budget: &mut usize,
) -> Result<Json, String> {
    let mut spend = |bytes: usize| {
        *budget = budget.checked_sub(bytes).ok_or_else(too_large)?;
        Ok::<_, String>(())
    };
    let text = |s: &mlua::LuaString| match s.to_str() {
        Ok(s) => Ok(s.to_owned()),
        Err(_) => Err("a string that is not UTF-8 cannot be sent".to_string()),
    };
    spend(1)?;
    Ok(match value {
        Value::Nil => Json::Null,
        Value::Boolean(b) => Json::Bool(*b),
        Value::Integer(n) => Json::from(*n),
        Value::Number(n) => {
            // Whole numbers without ".0", for the plugins that read them.
            if n.fract() == 0.0 && n.abs() < 9e15 {
                Json::from(*n as i64)
            } else {
                let n = Number::from_f64(*n);
                Json::Number(n.ok_or("NaN and infinity cannot be sent")?)
            }
        }
        Value::String(s) => {
            spend(s.as_bytes().len())?;
            Json::String(text(s)?)
        }
        Value::Table(table) => {
            let pointer = table.to_pointer();
            if above.contains(&pointer) {
                return Err("a table that contains itself cannot be sent".into());
            }
            if above.len() == DEPTH_LIMIT {
                return Err(too_deep());
            }
            above.push(pointer);
            let mut array = BTreeMap::new();
            let mut object = Map::new();
            for pair in table.pairs::<Value, Value>() {
                let (key, item) = pair.map_err(|e| e.to_string())?;
                let item = to_json(&item, above, budget)?;
                let index = match key {
                    Value::Integer(n) => Some(n as f64),
                    Value::Number(n) => Some(n),
                    Value::String(s) => {
                        *budget = budget
                            .checked_sub(s.as_bytes().len())
                            .ok_or_else(too_large)?;
                        object.insert(text(&s)?, item);
                        continue;
                    }
                    _ => None,
                };
                let index = index
                    .filter(|n| n.fract() == 0.0 && (1.0..=VALUE_LIMIT as f64).contains(n))
                    .ok_or("table keys must be strings, or 1, 2, 3 and so on")?;
                array.insert(index as usize, item);
            }
            above.pop();
            if array.is_empty() {
                Json::Object(object)
            } else if !object.is_empty() {
                return Err("a table with both string and number keys cannot be sent".into());
            } else if array.keys().next_back() != Some(&array.len()) {
                return Err("an array with holes cannot be sent".into());
            } else {
                Json::Array(array.into_values().collect())
            }
        }
        other => return Err(format!("a {} cannot be sent", other.type_name())),
    })
}

/// Checked JSON as a Luau value. `null` in a table leaves the entry out.
pub(crate) fn decode(lua: &Lua, text: &str) -> mlua::Result<Value> {
    let value = serde_json::from_str(text).map_err(mlua::Error::external)?;
    from_json(lua, &value)
}

fn from_json(lua: &Lua, value: &Json) -> mlua::Result<Value> {
    Ok(match value {
        Json::Null => Value::Nil,
        Json::Bool(b) => Value::Boolean(*b),
        Json::Number(n) => Value::Number(n.as_f64().unwrap_or_default()),
        Json::String(s) => Value::String(lua.create_string(s)?),
        Json::Array(items) => {
            let table = lua.create_table()?;
            for (i, item) in items.iter().enumerate() {
                table.raw_set(i + 1, from_json(lua, item)?)?;
            }
            Value::Table(table)
        }
        Json::Object(items) => {
            let table = lua.create_table()?;
            for (key, item) in items {
                table.raw_set(key.as_str(), from_json(lua, item)?)?;
            }
            Value::Table(table)
        }
    })
}

/// The calls of one VM that wait for their reply: what to name them, and their callback.
pub(crate) type Calls = Rc<RefCell<HashMap<u64, (String, Option<Function>)>>>;

impl Vm {
    /// Adds `ctx.emit` and `ctx.call`. `ctx.on` and `ctx.expose` belong to `init`.
    pub(crate) fn add_messages(&self, ctx: &Table) -> mlua::Result<()> {
        let link = self.link.clone();
        ctx.set(
            "emit",
            self.lua.create_function(
                move |_, (name, value, options): (String, Value, Option<Table>)| {
                    let mut keep = false;
                    for pair in options.iter().flat_map(|t| t.pairs::<Value, Value>()) {
                        match pair? {
                            (Value::String(k), Value::Boolean(on)) if k == "keep" => keep = on,
                            _ => return Err(mlua::Error::runtime("emit takes { keep = true }")),
                        }
                    }
                    let value = encode(&value).map_err(mlua::Error::runtime)?;
                    link.emit(&name, value, keep).map_err(mlua::Error::runtime)
                },
            )?,
        )?;
        let (link, calls) = (self.link.clone(), self.calls.clone());
        ctx.set(
            "call",
            self.lua.create_function(
                move |_, (to, name, value, done): (String, String, Value, Option<Function>)| {
                    let value = encode(&value).map_err(mlua::Error::runtime)?;
                    let id = link.call(&to, &name, value);
                    let id = id.map_err(mlua::Error::runtime)?;
                    let label = format!("call {to}:{name}");
                    calls.borrow_mut().insert(id, (label, done));
                    Ok(())
                },
            )?,
        )
    }

    /// Runs what an item of the inbox asks for.
    pub(crate) fn deliver(&self, item: Item, publish: impl Fn()) {
        match item {
            Item::Message { from, name, value } => {
                let topic = format!("{from}:{name}");
                for handler in self.listeners.get(&topic).into_iter().flatten() {
                    self.call(&topic, &publish, || {
                        handler.call::<()>(decode(&self.lua, &value)?)
                    });
                }
            }
            Item::Call {
                id,
                from,
                name,
                value,
            } => {
                let Some(function) = self.exposed.get(&name) else {
                    return;
                };
                self.call(&format!("expose {name}"), &publish, || {
                    let result = decode(&self.lua, &value).and_then(|value| {
                        let result: Value = function.call((value, &*from))?;
                        encode(&result).map_err(mlua::Error::runtime)
                    });
                    let answer = result.as_ref().map(Arc::clone);
                    // Refused only when the call has ended, which its caller knows.
                    let _ = self.link.reply(id, answer.map_err(|e| e.to_string()));
                    result.map(drop)
                });
            }
            Item::Reply { id, answer } => {
                let call = self.calls.borrow_mut().remove(&id);
                let Some((label, done)) = call else { return };
                match (done, answer) {
                    (Some(done), answer) => self.call(&label, &publish, || match answer {
                        Ok(value) => done.call((decode(&self.lua, &value)?, Value::Nil)),
                        Err(problem) => done.call((Value::Nil, problem)),
                    }),
                    (None, Err(problem)) => (self.log)(&format!("{label}: {problem}")),
                    (None, Ok(_)) => {}
                }
            }
        }
    }
}
