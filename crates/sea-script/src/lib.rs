#![forbid(unsafe_code)]

//! Scripts and plugin services. Worker threads own the Luau VMs and the plugins; only plain Rust
//! data crosses to and from the game's threads. [`Host`] is the entry point.

mod api;
mod audio;
mod camera;
mod events;
mod host;
mod media;
mod messages;
mod native;
mod provide;
mod require;
mod rules;
mod settings;
mod shared;
mod ui;
mod uniform;
mod video;
mod vm;
mod wav;

pub use audio::{Stream, Voice};
pub use events::{Event, MatchInfo, Score};
pub use host::Host;
pub use media::{Bitmap, Placement, Sprite};
pub use native::{Native, PluginEvent, Receive};
pub use rules::{CHOICES, Committed, Decided, GAME_KEYS, SETTINGS};
pub use shared::{Keys, Page, REPLACE_FOLDERS};
pub use ui::{key_code, key_name};
pub use uniform::Uniform;
pub use video::Fixture;
pub use vm::UiEdit;

// What the tests in this crate take from `super::*`.
#[cfg(test)]
use {
    host::QUEUE_CAPACITY,
    std::{
        cell::Cell,
        fs,
        path::PathBuf,
        rc::Rc,
        sync::{Arc, Mutex, mpsc},
        thread,
        time::{Duration, Instant},
    },
    vm::LOG_LIMIT,
};

#[cfg(test)]
mod message_tests;
#[cfg(test)]
mod plugin_tests;
#[cfg(test)]
mod reload_tests;
