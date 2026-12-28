//! The overlay: script pages and images drawn over the game. [`present`] hooks the game's frames,
//! `panel` draws the text and `images` the images. The parts that need no Windows are here: pages
//! and pixels. Also compiled into `examples/overlay.rs`.

#[cfg(windows)]
mod images;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
pub mod present;

use sea_script::{Sprite, key_code, key_name};
use std::{
    borrow::Cow,
    sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError},
};

/// From the top left corner of the screen.
#[cfg(windows)]
pub(super) const MARGIN: u32 = 8;

/// What a key of the overlay does to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Toggle,
    Cycle,
    Previous,
    Next,
}

/// A mod id and its text.
pub type Page = (Arc<str>, Arc<str>);

/// Sea's own page, drawn as a bar with the logo: the id is not shown.
static OWN: LazyLock<(Arc<str>, Mutex<Arc<str>>)> =
    LazyLock::new(|| ("sea".into(), Mutex::new(own_text(&[]).into())));

/// The version, and the first of the plugins that do not run.
fn own_text(failed: &[Arc<str>]) -> String {
    const SHOWN: usize = 3;
    let mut text = concat!("Sea ", env!("CARGO_PKG_VERSION")).to_string();
    if !failed.is_empty() {
        text += " | off: ";
        text += &failed[..failed.len().min(SHOWN)].join(", ");
    }
    if failed.len() > SHOWN {
        text += &format!(" +{}", failed.len() - SHOWN);
    }
    text
}

/// Names the plugins that do not run in Sea's own page.
#[allow(dead_code)] // not in examples/overlay.rs
pub fn set_failed(failed: &[Arc<str>]) {
    *OWN.1.lock().unwrap_or_else(PoisonError::into_inner) = own_text(failed).into();
}

/// `[sea.overlay] remap`, for [`hints`].
static REMAP: OnceLock<Vec<(u8, u8)>> = OnceLock::new();

#[allow(dead_code)] // not in examples/overlay.rs
pub fn set_remap(remap: Vec<(u8, u8)>) {
    let _ = REMAP.set(remap);
}

/// `text` with each `{key:Up}` as the key the player presses for `Up`.
#[cfg(windows)]
fn hints(text: &str) -> String {
    name_keys(text, REMAP.get().map_or(&[], Vec::as_slice))
}

/// A tag with an unknown name stays as it is.
#[cfg_attr(not(windows), allow(dead_code))]
fn name_keys(text: &str, remap: &[(u8, u8)]) -> String {
    let mut parts = text.split("{key:");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let pressed = part.split_once('}').and_then(|(name, rest)| {
            let code = key_code(name)?;
            let from = remap.iter().find(|&&(_, to)| to == code);
            Some((key_name(from.map_or(code, |&(from, _)| from))?, rest))
        });
        match pressed {
            Some((name, rest)) => {
                out += &name;
                out += rest;
            }
            None => {
                out += "{key:";
                out += part;
            }
        }
    }
    out
}

/// Closed is 0, page `n` is `n + 1`. The key goes to the next page, then closes. There is always
/// one page: see [`or_own`].
pub fn cycle(open: usize, pages: usize) -> usize {
    if open < pages.max(1) { open + 1 } else { 0 }
}

/// Closes an open overlay, else opens the page that was open `last`.
pub fn flip(open: usize, last: usize, pages: usize) -> usize {
    if open == 0 {
        last.clamp(1, pages.max(1))
    } else {
        0
    }
}

/// The page after or before the open one, around the end. Closed stays closed.
pub fn step(open: usize, pages: usize, forward: bool) -> usize {
    let pages = pages.max(1);
    match open.min(pages) {
        0 => 0,
        at if forward => at % pages + 1,
        1 => pages,
        at => at - 1,
    }
}

/// `found` is the mods' page at `index`. When there is no first one, it is Sea's own, so that the
/// key always shows something.
pub fn or_own(index: usize, found: Option<Page>) -> Option<Page> {
    found.or_else(|| {
        (index == 0).then(|| {
            let text = OWN.1.lock().unwrap_or_else(PoisonError::into_inner);
            (OWN.0.clone(), text.clone())
        })
    })
}

/// Whether `page` is Sea's own. By identity: a mod may have the same id and text.
pub fn is_own(page: &Page) -> bool {
    Arc::ptr_eq(&page.0, &OWN.0)
}

/// The images to draw while `open` is on screen: one with a page shows only with that mod's.
pub fn visible<'a>(sprites: &'a [Sprite], open: Option<&Page>) -> Cow<'a, [Sprite]> {
    if sprites.iter().all(|sprite| sprite.page.is_none()) {
        return Cow::Borrowed(sprites);
    }
    let open = open.filter(|page| !is_own(page)).map(|page| &page.0);
    let shown = |sprite: &&Sprite| sprite.page.as_ref().is_none_or(|id| Some(id) == open);
    Cow::Owned(sprites.iter().filter(shown).cloned().collect())
}

/// Scales a square RGBA image of `side` pixels to `to` pixels, by the average of each area over
/// premultiplied alpha, and lays it on `background`. Both `background` and the result are BGR(A).
/// Empty for sizes that do not fit.
pub fn shrink_over(rgba: &[u8], side: usize, to: usize, background: [u8; 3]) -> Vec<u8> {
    let len = side.checked_mul(side).and_then(|n| n.checked_mul(4));
    if side == 0 || len != Some(rgba.len()) {
        return Vec::new();
    }
    // The source pixels under pixel `i` of the result, at least one.
    let span = |i: usize| {
        let start = i * side / to;
        start..((i + 1) * side / to).max(start + 1)
    };
    let mut out = Vec::with_capacity(to * to * 4);
    for y in 0..to {
        for x in 0..to {
            let (mut colour, mut alpha, mut count) = ([0u64; 3], 0, 0);
            for row in span(y) {
                for column in span(x) {
                    let at = (row * side + column) * 4;
                    let a = u64::from(rgba[at + 3]);
                    for (sum, &c) in colour.iter_mut().zip(&rgba[at..at + 3]) {
                        *sum += u64::from(c) * a;
                    }
                    alpha += a;
                    count += 1;
                }
            }
            let full = 255 * count;
            let [r, g, b] = colour;
            for (sum, under) in [b, g, r].into_iter().zip(background) {
                out.push(((sum + u64::from(under) * (full - alpha) + full / 2) / full) as u8);
            }
            out.push(255);
        }
    }
    out
}

/// Rewrites BGRA pixels, as GDI draws them, into a back buffer format (`DXGI_FORMAT`) and makes
/// them opaque. False for a format that cannot be drawn.
pub fn convert(pixels: &mut [u8], format: i32) -> bool {
    let pack: fn([u8; 4]) -> [u8; 4] = match format {
        // B8G8R8A8 and B8G8R8X8, plain and sRGB.
        87 | 88 | 91 | 93 => |[b, g, r, _]| [b, g, r, 255],
        // R8G8B8A8, plain and sRGB.
        28 | 29 => |[b, g, r, _]| [r, g, b, 255],
        // R10G10B10A2.
        24 => |[b, g, r, _]| {
            let wide = |c: u8| u32::from(c) << 2 | u32::from(c) >> 6;
            (wide(r) | wide(g) << 10 | wide(b) << 20 | 3 << 30).to_le_bytes()
        },
        _ => return false,
    };
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = pack(*pixel);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages() {
        assert_eq!([0, 1, 2].map(|open| cycle(open, 2)), [1, 2, 0]);
        // Without mod pages: Sea's own, then closed.
        assert_eq!([0, 1].map(|open| cycle(open, 0)), [1, 0]);
        let own = or_own(0, None).unwrap();
        assert_eq!(&*own.0, "sea");
        assert!(Arc::ptr_eq(&own.1, &or_own(0, None).unwrap().1));
        assert_eq!(or_own(1, None), None);
        let page: Page = (Arc::from("a"), Arc::from("b"));
        assert_eq!(or_own(0, Some(page.clone())), Some(page));
        // Pages went away while open.
        assert_eq!(cycle(3, 1), 0);
    }

    #[test]
    fn version_bar_names_plugins() {
        let ids = |n: usize| -> Vec<Arc<str>> { (0..n).map(|i| format!("p{i}").into()).collect() };
        let version = own_text(&[]);
        assert_eq!(own_text(&ids(1)), format!("{version} | off: p0"));
        assert_eq!(own_text(&ids(5)), format!("{version} | off: p0, p1, p2 +2"));
    }

    #[test]
    fn key_hints() {
        let code = |name| key_code(name).unwrap();
        let remap = [(code("I"), code("Up")), (code("Enter"), code("Home"))];
        let named = |text| name_keys(text, &remap);
        assert_eq!(
            named("{key:Up}/{key:Down} a, {key:Home}"),
            "I/Down a, Enter"
        );
        for same in ["", "{x}", "{key:Nope} b", "a {key:Up", "{key:}"] {
            assert_eq!(named(same), same);
        }
    }

    #[test]
    fn page_images() {
        let sprite = |page: Option<&str>| Sprite {
            bitmap: Arc::new(sea_script::Bitmap {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            }),
            x: 0.0,
            y: 0.0,
            width: None,
            page: page.map(Into::into),
        };
        let sprites = [sprite(None), sprite(Some("a")), sprite(Some("sea"))];
        let page: Page = (Arc::from("a"), Arc::from("text"));
        assert_eq!(visible(&sprites, None).len(), 1);
        assert_eq!(visible(&sprites, Some(&page)).len(), 2);
        // Sea's own page is no mod's, whatever a mod is called.
        assert_eq!(visible(&sprites, or_own(0, None).as_ref()).len(), 1);
    }

    #[test]
    fn logo() {
        // Opaque red, clear green, half blue, clear: the clear ones add no colour.
        let rgba = [255, 0, 0, 255, 0, 255, 0, 0, 0, 0, 255, 128, 0, 0, 0, 0];
        assert_eq!(shrink_over(&rgba, 2, 1, [32, 24, 24]), [52, 15, 79, 255]);
        assert_eq!(
            shrink_over(&rgba, 2, 2, [32, 24, 24])[..8],
            [0, 0, 255, 255, 32, 24, 24, 255]
        );
        assert_eq!(shrink_over(&rgba, 2, 3, [0; 3]).len(), 36);
        assert!(shrink_over(&rgba, 2, 0, [0; 3]).is_empty());
        assert!(shrink_over(&rgba, 3, 1, [0; 3]).is_empty());
        let own = or_own(0, None).unwrap();
        assert!(is_own(&own));
        assert!(!is_own(&(Arc::from(&*own.0), Arc::from(&*own.1))));
    }

    #[test]
    fn formats() {
        let out = |format| {
            let mut pixel = [10, 20, 255, 0];
            convert(&mut pixel, format).then_some(pixel)
        };
        assert_eq!(out(87), Some([10, 20, 255, 255]));
        assert_eq!(out(91), out(87));
        assert_eq!(out(28), Some([255, 20, 10, 255]));
        assert_eq!(out(29), out(28));
        let ten = u32::from_le_bytes(out(24).unwrap());
        assert_eq!(
            [ten & 1023, ten >> 10 & 1023, ten >> 20 & 1023, ten >> 30],
            [1023, 80, 40, 3]
        );
        // R16G16B16A16_FLOAT
        assert_eq!(out(10), None);
    }
}

#[cfg(test)]
mod turn_tests {
    use super::*;

    #[test]
    fn open_close_and_pages() {
        assert_eq!(flip(0, 0, 3), 1);
        assert_eq!(flip(0, 2, 3), 2);
        assert_eq!(flip(0, 5, 3), 3);
        assert_eq!(flip(2, 2, 3), 0);
        assert_eq!(flip(0, 4, 0), 1);
        assert_eq!([step(1, 3, true), step(3, 3, true)], [2, 1]);
        assert_eq!([step(1, 3, false), step(3, 3, false)], [3, 2]);
        assert_eq!(step(0, 3, true), 0);
        assert_eq!(step(5, 2, false), 1);
    }
}
