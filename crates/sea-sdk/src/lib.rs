//! Write a native plugin for Sea. See `docs/PLUGINS.md`.
//!
//! Plugin authors use the safe [`Plugin`] and [`Host`]; [`abi`] holds the C records under them,
//! which Sea's side reads too.
//!
//! ```ignore
//! use sea_sdk::{Event, Host, Plugin, export_plugin};
//!
//! struct Snow;
//!
//! impl Plugin for Snow {
//!     fn event(&mut self, host: &Host, event: Event<'_>) {
//!         if let Event::MatchInfo(m) = event {
//!             host.log(&format!("{:?} v {:?}", m.home, m.away));
//!         }
//!     }
//! }
//!
//! export_plugin!(|host: &Host| Some(Snow));
//! ```
#![deny(unsafe_op_in_unsafe_fn)]

pub mod abi;
pub mod code;
pub mod env;
pub mod memory;
pub mod menu;
mod nav;
mod plugin;
mod shared;

pub use nav::Nav;
pub use plugin::{CallId, Error, Event, Host, Image, MatchInfo, Plugin, Score, SoundId};
#[doc(hidden)]
pub use plugin::{constructor, entry};
pub use shared::{Publisher, Shared};

/// Exports the plugin. Takes a function from `&Host` to `Option<impl Plugin>`; `None` refuses to
/// load. Use it once per DLL.
#[macro_export]
macro_rules! export_plugin {
    ($new:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn sea_plugin(
            host: *const $crate::abi::HostRecord,
            out: *mut *const $crate::abi::PluginRecord,
        ) -> u32 {
            // Outside the `unsafe` block, so that it cannot use it.
            let new = $crate::constructor($new);
            // SAFETY: Sea's arguments, passed on unchanged.
            unsafe { $crate::entry(host, out, new) }
        }
    };
}

/// Compiles the Rust of the guide.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/PLUGINS.md")]
struct Guide;

#[cfg(test)]
mod tests;
