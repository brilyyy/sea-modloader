//! Organic Ball + Organic Aero in one native plugin: per-kick touch variation, ground-pass
//! speed, real ball table, flight corrections, wind, rain, and soft goal net (stepping aside
//! when another net mod would conflict).
#![deny(unsafe_op_in_unsafe_fn)]

mod aero;
mod calibration;
mod config;
mod organic;
mod overlay;
mod runtime;
mod sea_env;

use sea_sdk::{Host, export_plugin};

export_plugin!(|host: &Host| runtime::start(host));
