//! Loose Ball: sends the first player who can reach a loose ball, cuts ground passes, and keeps a
//! sent player on it while the game's own holder says nobody has it. The 60 Hz worker does the
//! decisions; the game-thread hook only swaps the game's picked player through a small table.
#![deny(unsafe_op_in_unsafe_fn)]

mod config;
mod logic;
mod overlay;
mod runtime;
mod shared;

use sea_sdk::Host;

sea_sdk::export_plugin!(|host: &Host| runtime::start(host));
