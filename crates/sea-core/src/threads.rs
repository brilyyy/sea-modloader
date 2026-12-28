//! Sea's own threads for what scripts ask of the player: hotkeys, sounds and the overlay. A panic
//! or failure in one does not stop the others.

use crate::{cpk::prepare, input, overlay::present, sound, startup::logger};
use sea_script::Host;
use std::{
    fs::File,
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    thread,
};

/// Without scripts, only for the overlay.
pub fn start(
    overlay: Option<input::Controls>,
    opacity: f32,
    images: bool,
    log: &File,
) -> io::Result<()> {
    if overlay.is_none() && prepare::host().is_none() {
        return Ok(());
    }
    let drawn = overlay.is_some();
    if let Some(controls) = &overlay {
        crate::overlay::set_remap(controls.remap.clone());
    }
    start_keys(overlay, log)?;
    start_sounds(log)?;
    if drawn {
        start_overlay(log, opacity, images)?;
    }
    Ok(())
}

fn start_keys(overlay: Option<input::Controls>, log: &File) -> io::Result<()> {
    let mut panic_log = log.try_clone()?;
    let pad_log = logger(log.try_clone()?);
    thread::Builder::new()
        .name("sea-keys".into())
        .spawn(move || {
            if catch_unwind(AssertUnwindSafe(|| input::run(overlay.clone(), pad_log))).is_err() {
                let _ = writeln!(panic_log, "hotkeys disabled: panic");
            }
        })?;
    Ok(())
}

fn start_sounds(log: &File) -> io::Result<()> {
    let sound_log = logger(log.try_clone()?);
    let mut panic_log = log.try_clone()?;
    thread::Builder::new()
        .name("sea-sound".into())
        .spawn(move || {
            let Some(voices) = prepare::host().and_then(|host| host.take_sounds()) else {
                return;
            };
            if catch_unwind(AssertUnwindSafe(|| sound::run(voices, sound_log))).is_err() {
                let _ = writeln!(panic_log, "sounds disabled: panic");
            }
        })?;
    Ok(())
}

/// Hooking `Present` creates a device, so not on the start thread.
fn start_overlay(log: &File, opacity: f32, images: bool) -> io::Result<()> {
    let mut log = log.try_clone()?;
    thread::Builder::new()
        .name("sea-overlay".into())
        .spawn(move || {
            let host = prepare::host();
            if let Some(host) = host {
                host.set_open_page(present::open_page);
            }
            let installed = log.try_clone().map_err(|e| e.to_string()).and_then(|file| {
                let sprites = present::Sprites {
                    any: host.map(Host::has_images).unwrap_or_default(),
                    list: Box::new(move || host.map(Host::images).unwrap_or_default()),
                };
                present::install(
                    file,
                    move |index| host?.page(index),
                    sprites,
                    present::Options {
                        opacity,
                        image_enable: images,
                    },
                )
            });
            // A failure is already logged.
            if installed.is_ok() {
                let _ = writeln!(log, "overlay installed");
            }
        })?;
    Ok(())
}
