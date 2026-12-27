//! `ctx.overlay.image` and `ctx.sound`: what a script shows and plays. This side checks and decodes
//! the files; the DLL draws the [`Sprite`]s and plays the [`Voice`]s.

use crate::{
    api::read,
    audio::Voice,
    vm::{Budget, Vm, target_path},
};
use mlua::{Table, Value};
use std::{
    cell::RefCell,
    io::Cursor,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex, MutexGuard, Weak,
        mpsc::{self, Receiver, SyncSender},
    },
};

/// Per mod.
const IMAGE_LIMIT: usize = 8;
/// Pixels.
const IMAGE_SIDE: u32 = 2048;
/// File sizes.
const IMAGE_BYTES: usize = 8 * 1024 * 1024;
const SOUND_BYTES: usize = 10 * 1024 * 1024;
/// Sounds playing at once, over all mods.
const VOICE_LIMIT: usize = 8;

/// Decoded pixels: RGBA rows from the top, not premultiplied.
#[derive(Debug)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// An image on screen. `x`, `y` and `width` are fractions of the screen.
#[derive(Clone, Debug)]
pub struct Sprite {
    pub bitmap: Arc<Bitmap>,
    /// Of the top left corner.
    pub x: f32,
    pub y: f32,
    /// `None`: one image pixel per screen pixel.
    pub width: Option<f32>,
    /// Drawn only while the page of this mod is open.
    pub page: Option<Arc<str>>,
}

/// Where and when an image shows: the options of `ctx.overlay.image`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub width: Option<f32>,
    /// Only while the mod's page is open.
    pub page: bool,
    /// `false` hides the image without removing or reloading it.
    pub enable: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: None,
            page: false,
            enable: true,
        }
    }
}

/// A PNG of any colour type as [`Bitmap`].
fn decode(bytes: &[u8]) -> Result<Bitmap, String> {
    let error = |e: png::DecodingError| e.to_string();
    let limits = png::Limits { bytes: 32 << 20 };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(error)?;
    let (width, height) = reader.info().size();
    if width > IMAGE_SIDE || height > IMAGE_SIDE {
        return Err(format!("{width} x {height} is over {IMAGE_SIDE} pixels"));
    }
    let size = reader.output_buffer_size().ok_or("too large")?;
    let mut rgba = vec![0; size];
    let frame = reader.next_frame(&mut rgba).map_err(error)?;
    rgba.truncate(frame.buffer_size());
    match frame.color_type {
        png::ColorType::Rgba => {}
        png::ColorType::GrayscaleAlpha => {
            rgba = rgba
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[g, a]| [g, g, g, a])
                .collect();
        }
        _ => return Err("unsupported color type".into()),
    }
    Ok(Bitmap {
        width,
        height,
        rgba,
    })
}

/// An image a script has set.
struct Image {
    /// The normalized path it was set by.
    key: String,
    bitmap: Arc<Bitmap>,
    at: Placement,
}

/// One mod's images, in the order they were first set. Drawn in that order.
#[derive(Default)]
pub(super) struct Images {
    set: Vec<Image>,
}

impl Images {
    /// Reads and decodes an image under `content/`, unless the mod has its limit of images.
    fn load(&mut self, folder: &Path, path: &str, budget: &Budget) -> mlua::Result<Arc<Bitmap>> {
        if self.set.len() >= IMAGE_LIMIT {
            return Err(mlua::Error::runtime("image limit reached (8)"));
        }
        budget.file(|| {
            let file = target_path(folder, path)?;
            read(&file, IMAGE_BYTES)
                .map_err(|e| e.to_string())
                .and_then(|bytes| decode(&bytes))
                .map(Arc::new)
                .map_err(|e| mlua::Error::runtime(format!("image {path:?}: {e}")))
        })
    }

    /// Sets, moves or, with `None`, removes the image of `path`: whether anything changed.
    pub(super) fn set(
        &mut self,
        folder: &Path,
        path: &str,
        placement: Option<Placement>,
        budget: &Budget,
    ) -> mlua::Result<bool> {
        let key = sea_vfs::normalize(path);
        let at = self
            .set
            .iter()
            .position(|image| Some(&image.key) == key.as_ref());
        let Some(placement) = placement else {
            if let Some(at) = at {
                self.set.remove(at);
            }
            return Ok(at.is_some());
        };
        let Placement { x, y, width, .. } = placement;
        // Also refuses NaN.
        if let Some((name, _)) = [("x", Some(x)), ("y", Some(y)), ("width", width)]
            .into_iter()
            .find(|(_, value)| value.is_some_and(|v| !(0.0..=1.0).contains(&v)))
        {
            return Err(mlua::Error::runtime(format!("{name} must be 0 to 1")));
        }
        if width == Some(0.0) {
            return Err(mlua::Error::runtime("width must be above 0"));
        }
        match at {
            // Moving an image does not decode it again.
            Some(at) => self.set[at].at = placement,
            None => {
                let bitmap = self.load(folder, path, budget)?;
                self.set.push(Image {
                    // `target_path` passed, so the path is a relative one.
                    key: key.unwrap_or_default(),
                    bitmap,
                    at: placement,
                });
            }
        }
        Ok(true)
    }

    /// As drawn; `id` is the mod's.
    pub(super) fn sprites(&self, id: &Arc<str>) -> Vec<Sprite> {
        let sprite = |image: &Image| Sprite {
            bitmap: image.bitmap.clone(),
            x: image.at.x,
            y: image.at.y,
            width: image.at.width,
            page: image.at.page.then(|| id.clone()),
        };
        self.set
            .iter()
            .filter(|image| image.at.enable)
            .map(sprite)
            .collect()
    }
}

/// The options table of `ctx.overlay.image`.
fn placement(table: Table) -> mlua::Result<Placement> {
    let flag = |name: &str, default: bool| match table.get::<Value>(name)? {
        Value::Nil => Ok(default),
        Value::Boolean(value) => Ok(value),
        _ => Err(mlua::Error::runtime(format!(
            "{name} must be true or false"
        ))),
    };
    let page = flag("page", false)?;
    let enable = flag("enable", true)?;
    let [x, y, width] = options(Some(table), ["x", "y", "width"], &["page", "enable"])?;
    Ok(Placement {
        x: x.unwrap_or(0.0),
        y: y.unwrap_or(0.0),
        width,
        page,
        enable,
    })
}

/// The options table of a call: each of `names` that is present, a number from 0 to 1. `other`
/// is a key the caller reads itself.
fn options<const N: usize>(
    table: Option<Table>,
    names: [&str; N],
    others: &[&str],
) -> mlua::Result<[Option<f32>; N]> {
    let mut values = [None; N];
    for pair in table.iter().flat_map(|t| t.pairs::<String, Value>()) {
        let (key, _) = pair?;
        if others.contains(&&*key) {
            continue;
        }
        let value: f64 = table.as_ref().unwrap().get(&*key)?;
        let at = names
            .iter()
            .position(|&name| name == key)
            .ok_or_else(|| mlua::Error::runtime(format!("unknown option {key:?}")))?;
        values[at] = Some(unit(&key, value)?);
    }
    Ok(values)
}

/// An option from 0 to 1.
pub(crate) fn unit(key: &str, value: f64) -> mlua::Result<f32> {
    // Also refuses NaN.
    if !(0.0..=1.0).contains(&value) {
        return Err(mlua::Error::runtime(format!("{key} must be 0 to 1")));
    }
    Ok(value as f32)
}

/// The seconds of a fade-out.
pub(crate) fn fade(seconds: f64) -> mlua::Result<f64> {
    // Also refuses NaN.
    if !(0.0..=60.0).contains(&seconds) {
        return Err(mlua::Error::runtime("fade must be 0 to 60 seconds"));
    }
    Ok(seconds)
}

/// Starts a sound under `content/`; `None`, with a log line, when too many are playing.
pub(crate) fn play_sound(
    folder: &Path,
    mixer: &Mixer,
    path: &str,
    volume: f32,
    log: &dyn Fn(&str),
) -> mlua::Result<Option<Weak<Voice>>> {
    let file = target_path(folder, path)?;
    let voice = if mixer.full() {
        None
    } else {
        let error = |e: String| mlua::Error::runtime(format!("sound {path:?}: {e}"));
        let bytes = read(&file, SOUND_BYTES).map_err(|e| error(e.to_string()))?;
        let voice = Voice::new(bytes, volume).map_err(|e| error(e.into()))?;
        mixer.play(voice)
    };
    if voice.is_none() {
        log(&format!("sound {path:?} ignored: 8 are playing"));
    }
    Ok(voice)
}

pub(crate) fn stop(voice: &Weak<Voice>, seconds: f64) {
    if let Some(voice) = voice.upgrade() {
        voice.stop(seconds);
    }
}

/// The sounds of all mods, on their way to the player.
pub(crate) struct Mixer {
    live: Mutex<Vec<Weak<Voice>>>,
    tx: SyncSender<Arc<Voice>>,
    pub(super) rx: Mutex<Option<Receiver<Arc<Voice>>>>,
}

impl Default for Mixer {
    fn default() -> Self {
        // Room for voices that were stopped before the player saw them.
        let (tx, rx) = mpsc::sync_channel(4 * VOICE_LIMIT);
        Self {
            live: Mutex::default(),
            tx,
            rx: Mutex::new(Some(rx)),
        }
    }
}

impl Mixer {
    /// The voices not yet over, oldest first.
    fn live(&self) -> MutexGuard<'_, Vec<Weak<Voice>>> {
        let mut live = self.live.lock().unwrap();
        live.retain(|voice| voice.upgrade().is_some_and(|voice| !voice.stopped()));
        live
    }

    /// The oldest voice that is fading out, and so may be ended for a new one.
    fn fading(live: &[Weak<Voice>]) -> Option<usize> {
        live.iter()
            .position(|voice| voice.upgrade().is_some_and(|voice| voice.fading()))
    }

    fn full(&self) -> bool {
        let live = self.live();
        live.len() >= VOICE_LIMIT && Self::fading(&live).is_none()
    }

    fn play(&self, voice: Voice) -> Option<Weak<Voice>> {
        let voice = Arc::new(voice);
        let weak = Arc::downgrade(&voice);
        let mut live = self.live();
        let end = if live.len() >= VOICE_LIMIT {
            Some(Self::fading(&live)?)
        } else {
            None
        };
        self.tx.try_send(voice).ok()?;
        if let Some(at) = end {
            stop(&live.remove(at), 0.0);
        }
        live.push(weak.clone());
        Some(weak)
    }
}

/// One VM's sounds. They stop when it goes: reload, failed load, shutdown.
#[derive(Default)]
struct Playing(Vec<Weak<Voice>>);

impl Drop for Playing {
    fn drop(&mut self) {
        self.0.iter().for_each(|voice| stop(voice, 0.0));
    }
}

impl Vm {
    /// Adds `ctx.overlay.image` and `ctx.sound`.
    pub(super) fn media(
        &self,
        api: &Table,
        folder: PathBuf,
        mixer: Arc<Mixer>,
    ) -> mlua::Result<()> {
        self.add_image(api, folder.clone())?;
        self.add_sound(api, folder, mixer)
    }

    fn add_image(&self, api: &Table, folder: PathBuf) -> mlua::Result<()> {
        let images = self.images.clone();
        let dirty = self.dirty.clone();
        let budget = self.budget.clone();
        let image =
            self.lua
                .create_function(move |_, (path, table): (String, Option<Table>)| {
                    // No table removes the image.
                    let placement = table.map(placement).transpose()?;
                    let mut images = images.borrow_mut();
                    if images.set(&folder, &path, placement, &budget)? {
                        dirty.set(true);
                    }
                    Ok(())
                })?;
        api.get::<Table>("overlay")?.set("image", image)
    }

    fn add_sound(&self, api: &Table, folder: PathBuf, mixer: Arc<Mixer>) -> mlua::Result<()> {
        let playing = Rc::new(RefCell::new(Playing::default()));
        let log = self.log.clone();
        let budget = self.budget.clone();
        api.set(
            "sound",
            self.lua
                .create_function(move |lua, (path, table): (String, Option<Table>)| {
                    let [volume] = options(table, ["volume"], &[])?;
                    let volume = volume.unwrap_or(1.0);
                    let voice =
                        budget.file(|| play_sound(&folder, &mixer, &path, volume, &*log))?;
                    if let Some(voice) = &voice {
                        let mut playing = playing.borrow_mut();
                        playing.0.retain(|voice| voice.strong_count() != 0);
                        playing.0.push(voice.clone());
                    }
                    // `ctx.sound` returns the function that stops this sound.
                    lua.create_function(move |_, seconds: Option<f64>| {
                        let seconds = fade(seconds.unwrap_or(0.0))?;
                        voice.iter().for_each(|voice| stop(voice, seconds));
                        Ok(())
                    })
                })?,
        )
    }
}
