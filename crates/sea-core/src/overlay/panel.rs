//! The open page as a panel of text. A thread of Sea's own draws it with GDI; `Present` only
//! uploads the result and copies it onto the back buffer, so it touches no pipeline state.

use super::{
    MARGIN, convert, hints, images, is_own,
    present::{Page, disable, log},
    shrink_over,
};
use std::{
    io::Cursor,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Mutex, OnceLock,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, RECT},
        Graphics::{Direct3D11::*, Dxgi::Common::*, Gdi::*},
    },
    core::{Interface, PCWSTR, w},
};

/// A few, so that a second swap chain does not rasterise every frame.
static PANELS: Mutex<Vec<Panel>> = Mutex::new(Vec::new());
const PANEL_LIMIT: usize = 4;
static RASTER: OnceLock<SyncSender<Wanted>> = OnceLock::new();
/// Cascadia Mono, under the license beside it.
static FONT: &[u8] = include_bytes!("../../assets/cascadia-mono/CascadiaMono-Regular.ttf");
static LOGO: &[u8] = include_bytes!("../../assets/logo.png");
/// The panel's background, BGR.
const BACKGROUND: [u8; 3] = [32, 24, 24];

/// Square, RGBA.
struct Logo {
    rgba: Vec<u8>,
    side: usize,
}

/// What a panel shows and the back buffer it is made for.
#[derive(PartialEq)]
struct Wanted {
    page: Page,
    format: DXGI_FORMAT,
    screen: (u32, u32),
}

impl Wanted {
    /// Whether this is the same mod's panel for the same back buffer, whatever its text.
    fn same_place(&self, other: &Wanted) -> bool {
        self.page.0 == other.page.0 && self.format == other.format && self.screen == other.screen
    }
}

struct Panel {
    wanted: Wanted,
    /// Already in the back buffer's format.
    pixels: Vec<u8>,
    size: (u32, u32),
    /// Uploaded by the first `Present` that uses it, with the device it belongs to.
    texture: Option<(usize, ID3D11Texture2D)>,
}
// SAFETY: D3D11 resources are free-threaded.
unsafe impl Send for Panel {}

/// Starts the thread that draws the text.
pub(super) fn start() -> Result<(), String> {
    let (tx, rx) = mpsc::sync_channel(1);
    let _ = RASTER.set(tx);
    thread::Builder::new()
        .name("sea-raster".into())
        .spawn(move || raster(rx))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Copies the panel of `page` onto `back`. Until it is drawn, the frame goes without.
pub(super) unsafe fn copy(
    device: &ID3D11Device,
    back: &ID3D11Texture2D,
    desc: &D3D11_TEXTURE2D_DESC,
    page: Page,
    opacity: f32,
) -> Result<(), String> {
    // Never waits: another thread has the panels, so this frame does without.
    let Ok(mut panels) = PANELS.try_lock() else {
        return Ok(());
    };
    let wanted = Wanted {
        page,
        format: desc.Format,
        screen: (desc.Width, desc.Height),
    };
    let mut at = panels.iter().position(|p| p.wanted == wanted);
    if at.is_none() {
        // Meanwhile the old text of the same mod stays, so that a change does not flicker.
        at = panels.iter().position(|p| p.wanted.same_place(&wanted));
        // Busy with another one: asked again next frame.
        if let Some(raster) = RASTER.get() {
            let _ = raster.try_send(wanted);
        }
    }
    let Some(at) = at else {
        return Ok(());
    };
    let panel = &mut panels[at];
    let owner = device.as_raw() as usize;
    if panel
        .texture
        .as_ref()
        .is_none_or(|(made, _)| *made != owner)
    {
        // SAFETY: the caller's live device.
        panel.texture = Some((owner, unsafe { upload(device, panel)? }));
    }
    let Some((_, texture)) = &panel.texture else {
        return Ok(());
    };
    if opacity < 1.0
        && let Err(e) = unsafe { images::draw_panel(device, back, texture, panel.size) }
    {
        log(format_args!("overlay panel opacity: {e}; copied opaque"));
    } else if opacity < 1.0 {
        return Ok(());
    }
    let area = D3D11_BOX {
        left: 0,
        top: 0,
        front: 0,
        right: panel.size.0.min(desc.Width.saturating_sub(MARGIN)),
        bottom: panel.size.1.min(desc.Height.saturating_sub(MARGIN)),
        back: 1,
    };
    if area.right == 0 || area.bottom == 0 {
        return Ok(());
    }
    // SAFETY: the area lies inside both textures, which are live and of the device.
    unsafe {
        let context = device.GetImmediateContext().map_err(|e| e.to_string())?;
        context.CopySubresourceRegion(back, 0, MARGIN, MARGIN, 0, texture, 0, Some(&area));
    }
    Ok(())
}

/// The sea thread that draws the text, so that `Present` never does.
fn raster(wanted: Receiver<Wanted>) {
    let face = face();
    let logo = decode_logo();
    for wanted in wanted {
        let known = |panels: &[Panel]| panels.iter().any(|p| p.wanted == wanted);
        if PANELS.lock().is_ok_and(|panels| known(&panels)) {
            continue;
        }
        let room = (
            wanted.screen.0.saturating_sub(2 * MARGIN),
            wanted.screen.1.saturating_sub(2 * MARGIN),
        );
        if room.0 == 0 || room.1 == 0 {
            continue;
        }
        let own = is_own(&wanted.page);
        let text = if own {
            wanted.page.1.to_string()
        } else {
            hints(&format!("{}\n{}", wanted.page.0, wanted.page.1))
        };
        let logo = logo.as_ref().filter(|_| own);
        // 16 pixels up to 1080p, then in step with the height.
        let font = (wanted.screen.1 / 68).max(16);
        // SAFETY: GDI objects made and freed inside.
        let drawn = catch_unwind(AssertUnwindSafe(|| unsafe {
            rasterize(&text, room, font, face, logo)
        }));
        let Ok(Some(TextImage {
            mut pixels,
            width,
            height,
        })) = drawn
        else {
            disable("GDI cannot draw the text");
            return;
        };
        convert(&mut pixels, wanted.format.0);
        let Ok(mut panels) = PANELS.lock() else {
            return;
        };
        // The older text of the same mod goes.
        panels.retain(|p| !p.wanted.same_place(&wanted));
        if panels.len() == PANEL_LIMIT {
            panels.remove(0);
        }
        panels.push(Panel {
            wanted,
            pixels,
            size: (width, height),
            texture: None,
        });
    }
}

/// Registers the bundled font, for this process only and from memory. Consolas if that fails.
fn face() -> PCWSTR {
    let mut count = 0u32;
    // SAFETY: a whole font file that lives as long as the process, and a valid output.
    let added = unsafe {
        AddFontMemResourceEx(
            FONT.as_ptr().cast(),
            FONT.len() as u32,
            None,
            &raw mut count,
        )
    };
    let face = if added.is_invalid() || count == 0 {
        w!("Consolas")
    } else {
        w!("Cascadia Mono")
    };
    // What GDI really picks, for the log.
    // SAFETY: objects made and freed here.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let font = create_font(16, face);
        let old = SelectObject(dc, font.into());
        let mut name = [0; 64];
        GetTextFaceW(dc, Some(&mut name));
        let name = name.split(|&c| c == 0).next().unwrap_or_default();
        log(format_args!(
            "overlay font: {}",
            String::from_utf16_lossy(name)
        ));
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(font.into());
    }
    face
}

unsafe fn create_font(height: u32, face: PCWSTR) -> HFONT {
    // SAFETY: a static, terminated face name.
    unsafe {
        CreateFontW(
            -(height as i32),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            u32::from(FIXED_PITCH.0 | FF_MODERN.0),
            face,
        )
    }
}

fn decode_logo() -> Option<Logo> {
    let mut reader = png::Decoder::new(Cursor::new(LOGO)).read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut rgba).ok()?;
    let square = frame.width == frame.height
        && frame.color_type == png::ColorType::Rgba
        && frame.bit_depth == png::BitDepth::Eight;
    square.then_some(Logo {
        rgba,
        side: frame.width as usize,
    })
}

unsafe fn upload(device: &ID3D11Device, panel: &Panel) -> Result<ID3D11Texture2D, String> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: panel.size.0,
        Height: panel.size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: panel.wanted.format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: panel.pixels.as_ptr().cast(),
        SysMemPitch: panel.size.0 * 4,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `pixels` holds `height` rows of `width * 4` bytes.
    unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }
        .map_err(|e| e.to_string())?;
    Ok(texture.ok_or("no texture")?)
}

/// BGRA rows from the top.
struct TextImage {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
}

/// Around the text, inside the panel.
const PAD: i32 = 8;
const FORMAT: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(DT_NOPREFIX.0 | DT_EXPANDTABS.0);

/// Light text on a dark opaque panel, no larger than `room`. With a `logo`, a bar: the logo, then
/// the one line of text, centred on its height.
unsafe fn rasterize(
    text: &str,
    room: (u32, u32),
    font: u32,
    face: PCWSTR,
    logo: Option<&Logo>,
) -> Option<TextImage> {
    let mut text: Vec<u16> = text.encode_utf16().collect();
    let room = (room.0.min(16_384) as i32, room.1.min(16_384) as i32);
    // SAFETY: each object is checked, and deselected by deleting the DC before it is deleted.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let face = create_font(font, face);
        SelectObject(dc, face.into());
        let mut rect = RECT::default();
        DrawTextW(dc, &mut text, &mut rect, FORMAT | DT_CALCRECT);
        // The bar: 6 pixels around a logo of 24 at 1080p, in step with the font.
        let (side, gap) = match logo {
            Some(_) => (font as i32 * 3 / 2, font as i32 * 3 / 8),
            None => (0, 0),
        };
        let (width, height, left, top) = match logo {
            Some(_) => {
                let height = side + 2 * gap;
                let left = side + 2 * gap;
                (
                    left + rect.right + gap,
                    height,
                    left,
                    (height - rect.bottom) / 2,
                )
            }
            None => (rect.right + 2 * PAD, rect.bottom + 2 * PAD, PAD, PAD),
        };
        let width = width.clamp(1, room.0);
        let height = height.clamp(1, room.1);
        let inner = RECT {
            left,
            top,
            right: if logo.is_some() {
                width - gap
            } else {
                width - PAD
            },
            bottom: if logo.is_some() { height } else { height - PAD },
        };
        let mut pixels = draw_text(dc, &mut text, width, height, inner);
        if let (Some(logo), Some(pixels)) = (logo, &mut pixels) {
            let icon = shrink_over(&logo.rgba, logo.side, side as usize, BACKGROUND);
            // Clipped to the panel, which `room` may have cut.
            let shown = (width - gap).clamp(0, side) as usize * 4;
            let rows = pixels
                .chunks_exact_mut(width as usize * 4)
                .skip(gap as usize);
            for (row, from) in rows.zip(icon.chunks_exact(side as usize * 4)) {
                row[gap as usize * 4..][..shown].copy_from_slice(&from[..shown]);
            }
        }
        let _ = DeleteDC(dc);
        let _ = DeleteObject(face.into());
        Some(TextImage {
            pixels: pixels?,
            width: width as u32,
            height: height as u32,
        })
    }
}

/// Draws `text` with the font selected in `dc` into a bitmap of that size, and copies it out.
unsafe fn draw_text(
    dc: HDC,
    text: &mut [u16],
    width: i32,
    height: i32,
    mut inner: RECT,
) -> Option<Vec<u8>> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative: the first row is the top one.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: a live DC and valid outputs; `bits` holds `width * height` pixels of four bytes,
    // and lives until the bitmap is deleted, after the copy.
    unsafe {
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .ok()
            .filter(|_| !bits.is_null())?;
        let len = width as usize * height as usize * 4;
        let out = std::slice::from_raw_parts_mut(bits.cast::<u8>(), len);
        let [b, g, r] = BACKGROUND;
        out.as_chunks_mut::<4>().0.fill([b, g, r, 255]);
        let old = SelectObject(dc, bitmap.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00f0_f0f0));
        DrawTextW(dc, text, &mut inner, FORMAT);
        let _ = GdiFlush();
        let pixels = out.to_vec();
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        Some(pixels)
    }
}
