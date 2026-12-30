//! What Sea reads and changes in the running game. Each `*_hook(s)` module and `poll` is the
//! Windows side; the module of the same subject beside it is the plain-data rules, tested anywhere.
//!
//! - the match record (`record`): `match_hooks` feeds `match_info` (event) and `rules`
//!   (`ctx.game.rule`)
//! - `poll`: the `score` event (`state`, `counter`) and the log-only probe (`probe_lines`)
//! - `uniform_hook` / `uniform`: `ctx.game.uniform`, and the log-only probe of the badge, armband
//!   and cutscene functions
//! - `video_hook` / `video`: `ctx.game.video`
//! - `camera_hook` / `camera` and `kit_hook` / `kits`: what scripts change

pub mod camera;
#[cfg(windows)]
pub mod camera_hook;
pub mod counter;
pub mod history;
#[cfg(windows)]
pub mod kit_hook;
pub mod kits;
#[cfg(windows)]
pub mod match_hooks;
pub mod match_info;
#[cfg(windows)]
pub mod poll;
pub mod probe_lines;
pub mod record;
pub mod rules;
pub mod settings;
pub mod state;
pub mod uniform;
#[cfg(windows)]
pub mod uniform_hook;
pub mod video;
#[cfg(windows)]
pub mod video_hook;
