//! Draws the images and the open page onto the back buffer in `Present`: hooks the swap chain's
//! vtable and, for each frame, calls `images` and `panel`. Also compiled into `examples/overlay.rs`,
//! so it uses nothing of the crate but its parent module.

pub use super::Page;
use super::{Turn, convert, cycle, flip, images, or_own, panel, step, visible};
use sea_script::Sprite;
use std::{
    cell::Cell,
    ffi::c_void,
    fs::File,
    io::Write,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};
use windows::{
    Win32::{
        Foundation::{GetLastError, HMODULE, HWND, SetLastError},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
        System::Memory::{PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS, VirtualProtect},
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPED},
    },
    core::{HRESULT, Interface, w},
};

type Source = Box<dyn Fn(usize) -> Option<Page> + Send + Sync>;

/// The overlay appearance from `[sea.overlay]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// 0 to 1, for the text panel and images.
    pub opacity: f32,
    /// Draw images at all.
    pub image_enable: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            image_enable: true,
        }
    }
}

/// The images scripts have set. `list` must not wait: it is called while the game presents.
pub struct Sprites {
    pub any: Arc<AtomicBool>,
    pub list: Box<dyn Fn() -> Arc<[Sprite]> + Send + Sync>,
}

type Present = unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT;
type Present1 =
    unsafe extern "system" fn(*mut c_void, u32, u32, *const DXGI_PRESENT_PARAMETERS) -> HRESULT;

// Vtable slots: IUnknown (3), IDXGIObject (4) and IDXGIDeviceSubObject (1) come first.
const PRESENT_SLOT: usize = 8;
const PRESENT1_SLOT: usize = 22;

static PRESENT: AtomicUsize = AtomicUsize::new(0);
static PRESENT1: AtomicUsize = AtomicUsize::new(0);
/// 0 is closed, `n + 1` is page `n`.
static OPEN: AtomicUsize = AtomicUsize::new(0);
/// The page that was open last, to open it again.
static LAST: AtomicUsize = AtomicUsize::new(1);
/// Sea's own bar while nothing is open: from the start of the game until the title screen accepts input.
static BADGE: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);
/// A back buffer that cannot be drawn on was logged.
static SKIPPED: AtomicBool = AtomicBool::new(false);
static NO_IMAGES: AtomicBool = AtomicBool::new(false);
static STATE: OnceLock<State> = OnceLock::new();

struct State {
    log: File,
    pages: Source,
    sprites: Sprites,
    options: Options,
}

/// A key of the overlay was pressed while there are `pages` pages.
pub fn turn(turn: Turn, pages: usize) {
    if STATE.get().is_some() && !FAILED.load(Ordering::Relaxed) {
        // Only the key thread writes it, apart from `disable`.
        let open = OPEN.load(Ordering::Relaxed);
        let next = match turn {
            Turn::Toggle => flip(open, LAST.load(Ordering::Relaxed), pages),
            Turn::Cycle => cycle(open, pages),
            Turn::Previous => step(open, pages, false),
            Turn::Next => step(open, pages, true),
        };
        if next != 0 {
            LAST.store(next, Ordering::Relaxed);
        }
        OPEN.store(next, Ordering::Relaxed);
    }
}

/// The state poll can still hide the badge at kickoff if the title hook is unavailable.
#[allow(dead_code)] // not in examples/overlay.rs
pub fn set_badge(on: bool) {
    BADGE.store(on, Ordering::Relaxed);
}

pub fn badge() -> bool {
    BADGE.load(Ordering::Relaxed)
}

/// 0 while closed, else one more than the index of the open page.
pub fn open_page() -> usize {
    OPEN.load(Ordering::Relaxed)
}

/// Hooks `Present`. `source` must not wait: it is called while the game presents.
pub fn install(
    file: File,
    source: impl Fn(usize) -> Option<Page> + Send + Sync + 'static,
    sprites: Sprites,
    options: Options,
) -> Result<(), String> {
    STATE
        .set(State {
            log: file,
            pages: Box::new(source),
            sprites,
            options,
        })
        .map_err(|_| "already installed")?;
    if let Err(e) = images::compile(options.opacity) {
        NO_IMAGES.store(true, Ordering::Relaxed);
        log(format_args!("overlay images disabled: {e}"));
    }
    if let Err(e) = panel::start() {
        disable(&e);
        return Err(e);
    }
    // SAFETY: a window and a swap chain of our own, only to find the vtable.
    let result =
        catch_unwind(|| unsafe { hook() }).unwrap_or_else(|_| Err("panic during install".into()));
    if let Err(e) = &result {
        disable(e);
    }
    result
}

pub(super) fn log(line: std::fmt::Arguments) {
    if let Some(state) = STATE.get() {
        let _ = (&state.log).write_all(format!("{line}\n").as_bytes());
    }
}

/// Closes the overlay for good.
pub(super) fn disable(reason: &str) {
    if !FAILED.swap(true, Ordering::Relaxed) {
        OPEN.store(0, Ordering::Relaxed);
        log(format_args!("overlay disabled: {reason}"));
    }
}

unsafe fn hook() -> Result<(), String> {
    let error = |e: windows::core::Error| e.to_string();
    // SAFETY: a built-in window class, never shown, destroyed below.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("sea"),
            WS_OVERLAPPED,
            0,
            0,
            8,
            8,
            None,
            None,
            None,
            None,
        )
    }
    .map_err(error)?;
    let desc = swap_chain_desc(window);
    let mut chain = None;
    // Asked for, though unused: without it the call only answers S_FALSE and creates nothing.
    let mut device = None;
    // SAFETY: valid description and output pointer.
    let result = unsafe {
        D3D11CreateDeviceAndSwapChain(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            None,
            D3D11_SDK_VERSION,
            Some(&desc),
            Some(&mut chain),
            Some(&mut device),
            None,
            None,
        )
    }
    .map_err(error)
    .and_then(|()| {
        let chain = chain.ok_or("no swap chain")?;
        // SAFETY: the vtable of a live swap chain; it belongs to DXGI and outlives the object.
        unsafe {
            swap(&chain, PRESENT_SLOT, present as Present as usize, &PRESENT)?;
            if let Ok(chain) = chain.cast::<IDXGISwapChain1>() {
                swap(
                    &chain,
                    PRESENT1_SLOT,
                    present1 as Present1 as usize,
                    &PRESENT1,
                )?;
            }
        }
        Ok(())
    });
    // SAFETY: our window.
    let _ = unsafe { DestroyWindow(window) };
    result
}

/// The smallest swap chain that will do.
fn swap_chain_desc(window: HWND) -> DXGI_SWAP_CHAIN_DESC {
    DXGI_SWAP_CHAIN_DESC {
        BufferDesc: DXGI_MODE_DESC {
            Width: 8,
            Height: 8,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            ..Default::default()
        },
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 1,
        OutputWindow: window,
        Windowed: true.into(),
        ..Default::default()
    }
}

/// Puts `detour` in a vtable slot, publishing the original first.
pub unsafe fn swap(
    object: &impl Interface,
    index: usize,
    detour: usize,
    original: &AtomicUsize,
) -> Result<(), String> {
    // SAFETY: a COM object starts with its vtable pointer, and the interface has this slot.
    let slot = unsafe { (*object.as_raw().cast::<*mut usize>()).add(index) };
    let mut old = PAGE_PROTECTION_FLAGS::default();
    // Execute stays on: the page may also hold code that other threads are running.
    // SAFETY: one pointer of a mapped vtable.
    unsafe { VirtualProtect(slot.cast(), 8, PAGE_EXECUTE_READWRITE, &mut old) }
        .map_err(|e| e.to_string())?;
    // SAFETY: aligned, writable now, and read by the game as one pointer.
    let atomic = unsafe { AtomicUsize::from_ptr(slot) };
    original.store(atomic.load(Ordering::Acquire), Ordering::Release);
    atomic.store(detour, Ordering::Release);
    let mut ignored = PAGE_PROTECTION_FLAGS::default();
    // SAFETY: restores what was there.
    unsafe { VirtualProtect(slot.cast(), 8, old, &mut ignored) }.map_err(|e| e.to_string())
}

thread_local!(static DEPTH: Cell<u32> = const { Cell::new(0) });

/// Held across the original call: some implementations of `Present` call `Present1`.
struct Frame;

impl Drop for Frame {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get() - 1);
    }
}

/// Whether this frame has anything to draw, or textures to drop.
fn has_work(open: usize) -> bool {
    let options = STATE.get().map(|state| state.options).unwrap_or_default();
    let images_on = !NO_IMAGES.load(Ordering::Relaxed);
    open != 0
        || badge()
        || images_on
            && (images::held()
                || options.image_enable
                    && STATE
                        .get()
                        .is_some_and(|state| state.sprites.any.load(Ordering::Acquire)))
}

unsafe fn frame(chain: *mut c_void, flags: u32, open: usize) -> Frame {
    let depth = DEPTH.get();
    DEPTH.set(depth + 1);
    if depth == 0 && flags & DXGI_PRESENT_TEST.0 == 0 && !FAILED.load(Ordering::Relaxed) {
        // SAFETY: thread-local, restored on this thread.
        let error = unsafe { GetLastError() };
        // SAFETY: `chain` is the swap chain the game is presenting.
        match catch_unwind(AssertUnwindSafe(|| unsafe { paint(chain, open) })) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => disable(&e),
            Err(_) => disable("panic"),
        }
        // SAFETY: same thread.
        unsafe { SetLastError(error) };
    }
    Frame
}

unsafe extern "system" fn present(chain: *mut c_void, sync: u32, flags: u32) -> HRESULT {
    // SAFETY: published before the slot pointed here.
    let original: Present = unsafe { std::mem::transmute(PRESENT.load(Ordering::Acquire)) };
    let open = OPEN.load(Ordering::Relaxed);
    // SAFETY: the game's own arguments.
    unsafe {
        if !has_work(open) {
            return original(chain, sync, flags);
        }
        let _frame = frame(chain, flags, open);
        original(chain, sync, flags)
    }
}

unsafe extern "system" fn present1(
    chain: *mut c_void,
    sync: u32,
    flags: u32,
    parameters: *const DXGI_PRESENT_PARAMETERS,
) -> HRESULT {
    // SAFETY: published before the slot pointed here.
    let original: Present1 = unsafe { std::mem::transmute(PRESENT1.load(Ordering::Acquire)) };
    let open = OPEN.load(Ordering::Relaxed);
    // SAFETY: the game's own arguments.
    unsafe {
        if !has_work(open) {
            return original(chain, sync, flags, parameters);
        }
        let _frame = frame(chain, flags, open);
        original(chain, sync, flags, parameters)
    }
}

/// Draws the images, then copies the open page on top. References to the back buffer end here, or
/// `ResizeBuffers` fails.
unsafe fn paint(chain: *mut c_void, open: usize) -> Result<(), String> {
    let error = |e: windows::core::Error| e.to_string();
    let Some(state) = STATE.get() else {
        return Ok(());
    };
    let page = open
        .checked_sub(1)
        .and_then(|index| or_own(index, (state.pages)(index)))
        .or_else(|| (open == 0 && badge()).then(|| or_own(0, None))?);
    let images_on = !NO_IMAGES.load(Ordering::Relaxed);
    let listed = (images_on && state.options.image_enable).then(|| (state.sprites.list)());
    let images = listed.as_ref().map(|all| visible(all, page.as_ref()));
    if page.is_none()
        && images.as_ref().is_none_or(|i| i.is_empty())
        && (!images_on || !images::held())
    {
        return Ok(());
    }
    // SAFETY: the caller passes the swap chain being presented; not released here.
    let chain = unsafe { IDXGISwapChain::from_raw_borrowed(&chain) }.ok_or("no swap chain")?;
    // SAFETY: plain COM calls on live objects with valid output pointers.
    unsafe {
        let back: ID3D11Texture2D = chain.GetBuffer(0).map_err(error)?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        back.GetDesc(&mut desc);
        if desc.SampleDesc.Count != 1 || !convert(&mut [], desc.Format.0) {
            if !SKIPPED.swap(true, Ordering::Relaxed) {
                log(format_args!(
                    "overlay not drawn: back buffer format {} with {} samples",
                    desc.Format.0, desc.SampleDesc.Count
                ));
            }
            return Ok(());
        }
        let device = back.GetDevice().map_err(error)?;
        // A failure costs the images only.
        if let Some(images) = images {
            if let Err(e) = images::draw(&device, &back, &desc, &images) {
                NO_IMAGES.store(true, Ordering::Relaxed);
                images::discard();
                log(format_args!("overlay images disabled: {e}"));
            }
        } else if images_on && images::held() {
            // Images were turned off: drop their textures.
            if let Err(e) = images::draw(&device, &back, &desc, &[]) {
                NO_IMAGES.store(true, Ordering::Relaxed);
                images::discard();
                log(format_args!("overlay images disabled: {e}"));
            }
        }
        if let Some(page) = page {
            panel::copy(&device, &back, &desc, page, state.options.opacity)?;
        }
    }
    Ok(())
}
