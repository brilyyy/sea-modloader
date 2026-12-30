//! The start sequence, on a thread of its own: open the log, check that this is the known game,
//! read `sea.toml`, start scripts, then hook the game and start Sea's threads.

use crate::{
    config,
    cpk::{live, prepare},
    crash_log,
    game::{camera_hook, kit_hook, match_hooks, uniform_hook, video_hook},
    mods::{self, Mods},
    patch::{memory, signatures::CPK},
    plugin, threads,
};
use sea_script::Host;
use std::{
    ffi::c_void,
    fs,
    io::{self, Write},
    panic::catch_unwind,
    path::{Path, PathBuf},
};

/// The entry point of the thread that `DllMain` starts.
pub unsafe extern "system" fn worker(_: *mut c_void) -> u32 {
    match catch_unwind(init) {
        Ok(Ok(())) => 0,
        _ => 1,
    }
}

/// Writes each message as one line of `file`.
pub fn logger(file: fs::File) -> impl Fn(&str) + Send + 'static {
    move |message| {
        let _ = (&file).write_all(format!("{message}\n").as_bytes());
    }
}

/// The settings of `sea.toml` that are not about mods.
struct Settings {
    /// `[sea.probe] cpk_prepare`.
    probe: bool,
    /// `[sea.probe] match`.
    match_probe: bool,
    /// `[sea.probe] pretend`: tournament and stage.
    pretend: Option<(u16, u32)>,
    overlay_keys: Option<crate::input::Controls>,
    overlay_opacity: f32,
    overlay_images: bool,
}

fn init() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let dir = exe.with_file_name("sea");
    let mut log = open_log(&dir)?;
    writeln!(log, "sea {} | {}", env!("CARGO_PKG_VERSION"), exe.display())?;
    let base = verify(&mut log).inspect_err(|e| {
        let _ = writeln!(log, "CPK verification failed: {e}");
    })?;
    if let Err(e) = crash_log::install(&log) {
        writeln!(log, "crash log unavailable: {e}")?;
    }
    let src = match fs::read_to_string(dir.join("sea.toml")) {
        Ok(src) => {
            for line in config::warnings(&src, env!("CARGO_PKG_VERSION")) {
                writeln!(log, "{line}")?;
            }
            src
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return writeln!(log, "sea.toml: {e}"),
    };
    match SETTINGS_RESULT.get() {
        Some(Ok(true)) => writeln!(log, "settings: applied [settings] in memory")?,
        Some(Err(e)) => writeln!(log, "settings disabled: {e}")?,
        None if src
            .parse::<toml::Table>()
            .is_ok_and(|t| t.contains_key("settings")) =>
        {
            writeln!(
                log,
                "settings: no startup callback yet; check sea-patcher.exe status"
            )?
        }
        _ => {}
    }
    let Settings {
        probe,
        match_probe,
        pretend,
        overlay_keys,
        overlay_opacity,
        overlay_images,
    } = settings(&src, &mut log);
    let Mods {
        roots,
        active,
        native,
    } = mods::find(&src, &dir, exe.parent().unwrap(), &mut log)?;
    let host = start_scripts(active, &native, &dir, &mut log)?;
    if !probe {
        writeln!(log, "cpk_prepare probe disabled")?;
    }
    if !probe && !match_probe && roots.is_empty() && host.is_none() {
        return threads::start(overlay_keys, overlay_opacity, overlay_images, &log);
    }
    let mode = if !roots.is_empty() {
        "replace_cpk"
    } else if host.is_some() {
        "script"
    } else {
        "probe"
    };
    let mut live = (!roots.is_empty() || host.is_some()).then(|| live::Live::new(base, roots));
    if let Some(host) = &host
        && let Some(live) = &mut live
    {
        if let Some(vfs) = &live.vfs {
            host.set_roots(vfs.clone());
        }
        live.packs = crate::cpk::merged::Packs::build(
            &dir,
            host,
            live.vfs.as_deref(),
            crate::hlsl::shader,
            &log,
        );
        live.packs.menus(&dir, host, live.vfs.as_deref(), &log);
    }
    let plugin_log = (!native.is_empty()).then(|| log.try_clone()).transpose()?;
    // With any script or plugin: a reload may subscribe to match_info, set text or bind a key later.
    let scripted = host.is_some();
    if let Err(e) = prepare::install(base, &log, probe, live, host) {
        return writeln!(log, "cpk_prepare install failed: {e}");
    }
    writeln!(log, "cpk_prepare {mode} installed")?;
    install_game_hooks(base, &mut log, match_probe, pretend, scripted)?;
    threads::start(overlay_keys, overlay_opacity, overlay_images, &log)?;
    // Last: after the signatures are verified and Sea's own hooks are in.
    if let Some(file) = plugin_log
        && let Some(host) = prepare::host()
        && let Err(e) = host.start_plugins(logger(file), plugin::load)
    {
        writeln!(log, "plugins not started: {e}")?;
    }
    prepare::refresh_roots();
    Ok(())
}

/// Creates the `sea` folder and `sea.log`, keeping the previous session's log.
fn open_log(dir: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(dir)?;
    // Failure (e.g. first start) must not stop startup.
    let _ = fs::rename(dir.join("sea.log"), dir.join("sea.prev.log"));
    fs::File::create(dir.join("sea.log"))
}

/// `None` when no mod has a script, or they cannot start.
fn start_scripts(
    active: Vec<(String, PathBuf)>,
    native: &[String],
    dir: &Path,
    log: &mut fs::File,
) -> io::Result<Option<Host>> {
    let script_log = logger(log.try_clone()?);
    match Host::start(active, native, &dir.join("data"), script_log) {
        Ok(host) => Ok(host),
        Err(e) => {
            writeln!(log, "sea-script startup failed: {e}")?;
            Ok(None)
        }
    }
}

/// Finds every CPK signature in the running image and logs it. Returns the image base only if each
/// is there exactly once, where the known build has it.
fn verify(log: &mut impl Write) -> io::Result<usize> {
    #[derive(Clone, Copy, Default)]
    struct Hits {
        count: usize,
        first_rva: usize,
    }
    let (base, end) = memory::image()?;
    let mut hits = [Hits::default(); CPK.len()];
    let overlap = CPK.iter().map(|s| s.len()).max().unwrap() - 1;
    memory::scan(base, end, overlap, |chunk_rva, bytes, carry| {
        for (sig, hits) in CPK.iter().zip(&mut hits) {
            for offset in sig.matches(bytes) {
                if offset + sig.len() > carry {
                    if hits.count == 0 {
                        hits.first_rva = chunk_rva + offset;
                    }
                    hits.count += 1;
                }
            }
        }
    })?;
    let mut ok = true;
    for (sig, Hits { count, first_rva }) in CPK.iter().zip(hits) {
        let valid = count == 1 && first_rva == sig.rva;
        ok &= valid;
        writeln!(
            log,
            "{} {} expected={:#x} hits={count} first={first_rva:#x}",
            if valid { "OK" } else { "FAIL" },
            sig.name,
            sig.rva
        )?;
    }
    if !ok {
        return Err(io::Error::other("signature mismatch"));
    }
    Ok(base)
}

/// A bad setting is logged and turns off only what it configures.
fn settings(src: &str, log: &mut impl Write) -> Settings {
    let probe = config::enabled(src).unwrap_or_else(|e| {
        let _ = writeln!(log, "cpk_prepare probe disabled: sea.toml: {e}");
        false
    });
    let match_probe = config::match_enabled(src).unwrap_or_else(|e| {
        let _ = writeln!(log, "match probe disabled: sea.toml: {e}");
        false
    });
    let pretend = config::pretend(src).unwrap_or_else(|e| {
        let _ = writeln!(log, "pretend disabled: sea.toml: {e}");
        None
    });
    if let Some((tournament, stage)) = pretend {
        let _ = writeln!(
            log,
            "pretend: exhibitions are reported as tournament {tournament}, stage {stage}"
        );
    }
    let overlay_keys = config::overlay(src).unwrap_or_else(|e| {
        let _ = writeln!(log, "overlay disabled: sea.toml: {e}");
        None
    });
    let overlay_opacity = config::overlay_opacity(src).unwrap_or_else(|e| {
        let _ = writeln!(log, "overlay opacity: sea.toml: {e}; using 1");
        1.0
    });
    let overlay_images = config::overlay_image_enabled(src).unwrap_or_else(|e| {
        let _ = writeln!(log, "overlay images: sea.toml: {e}; using on");
        true
    });
    Settings {
        probe,
        match_probe,
        pretend,
        overlay_keys,
        overlay_opacity,
        overlay_images,
    }
}

/// Runs an installer that may panic.
fn guarded(install: impl FnOnce() -> io::Result<()> + std::panic::UnwindSafe) -> io::Result<()> {
    catch_unwind(install).unwrap_or_else(|_| Err(io::Error::other("install panic")))
}

/// What goes on top of the CPK hooks, for the probe or for scripts.
fn install_game_hooks(
    base: usize,
    log: &mut fs::File,
    match_probe: bool,
    pretend: Option<(u16, u32)>,
    scripted: bool,
) -> io::Result<()> {
    if match_probe || scripted {
        install_match_hooks(base, log, match_probe, pretend, scripted)?;
    }
    if (match_probe || scripted)
        && let Err(e) = guarded(|| uniform_hook::install(base, log, match_probe))
    {
        writeln!(log, "game.uniform unavailable: {e}")?;
    }
    if scripted {
        install_script_hooks(base, log)?;
    }
    Ok(())
}

fn install_match_hooks(
    base: usize,
    log: &mut fs::File,
    match_probe: bool,
    pretend: Option<(u16, u32)>,
    scripted: bool,
) -> io::Result<()> {
    match guarded(|| match_hooks::install(base, log, match_probe, pretend)) {
        Ok(()) if match_probe => writeln!(log, "match probe installed"),
        Ok(()) => writeln!(log, "match_info hooks installed"),
        Err(e) if scripted => writeln!(log, "match_info unavailable: {e}"),
        Err(e) => writeln!(log, "match probe disabled: {e}"),
    }
}

/// The hooks only scripts need. Each on its own: a failure leaves everything else as it was.
fn install_script_hooks(base: usize, log: &mut fs::File) -> io::Result<()> {
    if let Err(e) = guarded(|| camera_hook::install(base, log)) {
        writeln!(log, "game.camera unavailable: {e}")?;
    }
    if let Err(e) = guarded(|| kit_hook::install(base, log)) {
        writeln!(log, "kit rules unavailable: {e}")?;
    }
    if let Err(e) = guarded(|| video_hook::install(base, log)) {
        writeln!(log, "game.video unavailable: {e}")?;
    }
    Ok(())
}

// The patcher calls this on the game's thread, before it copies the display settings.
// The worker may still be scanning CPK signatures at this point.
static SETTINGS_RESULT: std::sync::OnceLock<Result<bool, String>> = std::sync::OnceLock::new();

#[unsafe(no_mangle)]
extern "system" fn sea_settings(address: usize) {
    crate::last_error::preserve(|| {
        let result = catch_unwind(|| override_settings(address))
            .unwrap_or_else(|_| Err("settings panic".into()));
        let _ = SETTINGS_RESULT.set(result);
    });
}

fn override_settings(address: usize) -> Result<bool, String> {
    let (base, end) = memory::image().map_err(|e| e.to_string())?;
    if address != base + 0x36f0570 || address + 20 > end {
        return Err("unexpected settings address".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let src = match fs::read_to_string(exe.with_file_name("sea").join("sea.toml")) {
        Ok(src) => src,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    let mut header = [0; 20];
    memory::read(address, &mut header).map_err(|e| e.to_string())?;
    if !crate::game::settings::apply(&src, &mut header)? {
        return Ok(false);
    }
    // SAFETY: the stub owns the validated WECF buffer until the caller resumes at 00404d9c.
    unsafe { memory::write_data(&[(address + 8, &header[8..])]) }.map_err(|e| e.to_string())?;
    Ok(true)
}
