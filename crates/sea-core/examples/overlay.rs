//! Checks the overlay hook without the game: a D3D11 window, the same hook code, one resize, the
//! back buffer read back. Also images with alpha, the pipeline state around them, `waveOut` and
//! XInput. Writes `overlay.bmp`, `own.bmp` and `overlay.log` next to the exe.

#[cfg(windows)]
#[path = "../src/overlay/mod.rs"]
#[allow(dead_code)]
mod overlay;

#[cfg(windows)]
#[path = "../src/hlsl.rs"]
#[allow(dead_code)]
mod hlsl;

#[cfg(windows)]
#[path = "../src/pad.rs"]
#[allow(dead_code)]
mod pad;

#[cfg(windows)]
#[path = "../src/sound.rs"]
mod sound;

fn main() {
    #[cfg(windows)]
    if let Err(e) = app::run() {
        app::say(&format!("FAIL {e}"));
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod app {
    use super::{overlay::present, pad, sound};
    use sea_script::{Bitmap, Host, Sprite};
    use std::{
        ffi::c_void,
        fs,
        io::Write,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, AtomicUsize, Ordering},
            mpsc,
        },
        thread,
        time::{Duration, Instant},
    };
    use windows::{
        Win32::{
            Foundation::{HMODULE, RECT},
            Graphics::{
                Direct3D::{D3D_DRIVER_TYPE_HARDWARE, Fxc::D3DCompile},
                Direct3D11::*,
                Dxgi::{Common::*, *},
            },
            UI::WindowsAndMessaging::*,
        },
        core::{HRESULT, Interface, PCSTR, s, w},
    };

    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn folder() -> std::path::PathBuf {
        std::env::current_exe().unwrap().parent().unwrap().into()
    }

    pub fn say(line: &str) {
        println!("{line}");
        let file = fs::File::options()
            .create(true)
            .append(true)
            .open(folder().join("overlay.log"));
        if let Ok(mut file) = file {
            let _ = writeln!(file, "{line}");
        }
    }

    fn check(ok: bool, what: &str) -> Result<()> {
        if !ok {
            return Err(what.into());
        }
        say(&format!("ok {what}"));
        Ok(())
    }

    /// RGBA rows, width, height.
    type Shot = (Vec<u8>, u32, u32);
    type Present = unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT;
    type Present1 =
        unsafe extern "system" fn(*mut c_void, u32, u32, *const DXGI_PRESENT_PARAMETERS) -> HRESULT;
    static PRESENT: AtomicUsize = AtomicUsize::new(0);
    static PRESENT1: AtomicUsize = AtomicUsize::new(0);
    static WATCHED: AtomicUsize = AtomicUsize::new(0);
    /// No mod has a page: the overlay shows Sea's own.
    static NO_PAGES: AtomicBool = AtomicBool::new(false);
    static SHOT: Mutex<Option<Shot>> = Mutex::new(None);
    static SPRITES: Mutex<Vec<Sprite>> = Mutex::new(Vec::new());
    /// Whether the "game" state was ever found changed at present.
    static CHANGED: AtomicBool = AtomicBool::new(false);
    /// What the "game" binds before presenting, as addresses, in `bound`'s order.
    static BOUND: Mutex<[usize; 11]> = Mutex::new([0; 11]);
    const NAMES: [&str; 11] = [
        "sampler",
        "shader resource",
        "vertex shader",
        "pixel shader",
        "blend state",
        "rasterizer state",
        "depth state",
        // Slots the images never set: a restore must not clear them either.
        "vertex constant buffer",
        "pixel constant buffer",
        "vertex buffer",
        "index buffer",
    ];
    const SCISSOR: RECT = RECT {
        left: 3,
        top: 4,
        right: 50,
        bottom: 60,
    };
    const VIEWPORT: D3D11_VIEWPORT = D3D11_VIEWPORT {
        TopLeftX: 1.0,
        TopLeftY: 2.0,
        Width: 30.0,
        Height: 40.0,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    };
    const FACTOR: [f32; 4] = [0.25, 0.5, 0.75, 1.0];

    fn address<T: Interface>(object: &Option<T>) -> usize {
        object.as_ref().map_or(0, |o| o.as_raw() as usize)
    }

    unsafe fn bound(context: &ID3D11DeviceContext) -> [usize; 11] {
        unsafe {
            let (mut sampler, mut view) = ([None], [None]);
            context.PSGetSamplers(0, Some(&mut sampler));
            context.PSGetShaderResources(0, Some(&mut view));
            let (mut vertex, mut pixel) = (None, None);
            context.VSGetShader(&mut vertex, None, None);
            context.PSGetShader(&mut pixel, None, None);
            let (mut blend, mut depth) = (None, None);
            context.OMGetBlendState(Some(&mut blend), None, None);
            context.OMGetDepthStencilState(Some(&mut depth), None);
            let (mut vs_constant, mut ps_constant) = ([None], [None]);
            context.VSGetConstantBuffers(0, Some(&mut vs_constant));
            context.PSGetConstantBuffers(5, Some(&mut ps_constant));
            let mut vertices = None;
            context.IAGetVertexBuffers(0, 1, Some(&mut vertices), None, None);
            let mut indices = None;
            context.IAGetIndexBuffer(Some(&mut indices), None, None);
            [
                address(&sampler[0]),
                address(&view[0]),
                address(&vertex),
                address(&pixel),
                address(&blend),
                address(&context.RSGetState().ok()),
                address(&depth),
                address(&vs_constant[0]),
                address(&ps_constant[0]),
                address(&vertices),
                address(&indices),
            ]
        }
    }

    /// What `frame` set must still be there after the overlay drew.
    unsafe fn untouched(context: &ID3D11DeviceContext) {
        unsafe {
            let mut count = 1;
            let mut viewport = D3D11_VIEWPORT::default();
            context.RSGetViewports(&mut count, Some(&mut viewport));
            let mut rects = 1;
            let mut scissor = RECT::default();
            context.RSGetScissorRects(&mut rects, Some(&mut scissor));
            let (mut factor, mut mask) = ([0.0; 4], 0);
            context.OMGetBlendState(None, Some(&mut factor), Some(&mut mask));
            let mut target = [None];
            context.OMGetRenderTargets(Some(&mut target), None);
            let now = bound(context);
            let wanted = *BOUND.lock().unwrap();
            let checks = [
                ("viewport", count == 1 && viewport == VIEWPORT),
                ("scissor", rects == 1 && scissor == SCISSOR),
                ("blend factor", factor == FACTOR && mask == 0x1234_5678),
                ("render target", target[0].is_some()),
                (
                    "topology",
                    context.IAGetPrimitiveTopology()
                        == windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_LINELIST,
                ),
            ];
            let slots = NAMES.iter().zip(now).zip(wanted);
            let changed = slots
                .filter(|((_, now), wanted)| now != wanted)
                .map(|((name, _), _)| *name)
                .chain(checks.iter().filter(|c| !c.1).map(|c| c.0));
            for what in changed {
                if !CHANGED.swap(true, Ordering::Relaxed) {
                    say(&format!("changed: {what}"));
                }
            }
        }
    }

    /// The "game" state. Without `shaders` the shader and resource slots stay empty.
    unsafe fn bind(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        view: ID3D11RenderTargetView,
        shaders: bool,
    ) -> Result<()> {
        unsafe {
            context.ClearState();
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_POINT,
                AddressU: D3D11_TEXTURE_ADDRESS_WRAP,
                AddressV: D3D11_TEXTURE_ADDRESS_WRAP,
                AddressW: D3D11_TEXTURE_ADDRESS_WRAP,
                ..Default::default()
            };
            let mut sampler = None;
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
            let mut desc = D3D11_BLEND_DESC::default();
            desc.RenderTarget[0].RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_RED.0 as u8;
            let mut blend = None;
            device.CreateBlendState(&desc, Some(&mut blend))?;
            let desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_WIREFRAME,
                CullMode: D3D11_CULL_FRONT,
                ScissorEnable: true.into(),
                ..Default::default()
            };
            let mut raster = None;
            device.CreateRasterizerState(&desc, Some(&mut raster))?;
            let desc = D3D11_DEPTH_STENCIL_DESC {
                DepthFunc: D3D11_COMPARISON_NEVER,
                ..Default::default()
            };
            let mut depth = None;
            device.CreateDepthStencilState(&desc, Some(&mut depth))?;
            context.OMSetRenderTargets(Some(&[Some(view)]), None);
            context.OMSetBlendState(blend.as_ref(), Some(&FACTOR), 0x1234_5678);
            context.OMSetDepthStencilState(depth.as_ref(), 0);
            context.RSSetState(raster.as_ref());
            context.RSSetViewports(Some(&[VIEWPORT]));
            context.RSSetScissorRects(Some(&[SCISSOR]));
            context.PSSetSamplers(0, Some(&[sampler]));
            context.IASetPrimitiveTopology(
                windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_LINELIST,
            );
            if shaders {
                let (mut vertex, mut pixel) = (None, None);
                let code = compile(s!("vs"), s!("vs_4_0"))?;
                device.CreateVertexShader(&code, None, Some(&mut vertex))?;
                let code = compile(s!("ps"), s!("ps_4_0"))?;
                device.CreatePixelShader(&code, None, Some(&mut pixel))?;
                context.VSSetShader(vertex.as_ref(), None);
                context.PSSetShader(pixel.as_ref(), None);
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: 1,
                    Height: 1,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..Default::default()
                };
                let (mut texture, mut resource) = (None, None);
                device.CreateTexture2D(&desc, None, Some(&mut texture))?;
                let texture = texture.ok_or("no texture")?;
                device.CreateShaderResourceView(&texture, None, Some(&mut resource))?;
                context.PSSetShaderResources(0, Some(&[resource]));
            }
            let buffer = |flags: D3D11_BIND_FLAG| -> Result<Option<ID3D11Buffer>> {
                let desc = D3D11_BUFFER_DESC {
                    ByteWidth: 64,
                    BindFlags: flags.0 as u32,
                    ..Default::default()
                };
                let mut buffer = None;
                device.CreateBuffer(&desc, None, Some(&mut buffer))?;
                Ok(buffer)
            };
            let constants = buffer(D3D11_BIND_CONSTANT_BUFFER)?;
            context.VSSetConstantBuffers(0, Some(std::slice::from_ref(&constants)));
            context.PSSetConstantBuffers(5, Some(&[constants]));
            let vertices = buffer(D3D11_BIND_VERTEX_BUFFER)?;
            context.IASetVertexBuffers(0, 1, Some(&vertices), Some(&16), Some(&0));
            let indices = buffer(D3D11_BIND_INDEX_BUFFER)?;
            context.IASetIndexBuffer(indices.as_ref(), DXGI_FORMAT_R16_UINT, 0);
            *BOUND.lock().unwrap() = bound(context);
            Ok(())
        }
    }

    fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
        const HLSL: &str =
            "float4 vs() : SV_Position { return 0; } float4 ps() : SV_Target { return 1; }";
        let mut code = None;
        // SAFETY: the source and its length, constant strings and one output.
        unsafe {
            D3DCompile(
                HLSL.as_ptr().cast(),
                HLSL.len(),
                None,
                None,
                None,
                entry,
                target,
                0,
                0,
                &mut code,
                None,
            )?;
            let code = code.ok_or("no shader")?;
            let bytes = code.GetBufferPointer().cast();
            Ok(std::slice::from_raw_parts(bytes, code.GetBufferSize()).to_vec())
        }
    }

    fn shot() -> Result<Shot> {
        Ok(SHOT.lock().unwrap().clone().ok_or("nothing captured")?)
    }

    // Hooked before the overlay, so these run after it has drawn and before the real present:
    // D3DMetal does not keep the back buffer afterwards.
    unsafe extern "system" fn present(chain: *mut c_void, sync: u32, flags: u32) -> HRESULT {
        unsafe {
            capture(chain);
            let original: Present = std::mem::transmute(PRESENT.load(Ordering::Acquire));
            original(chain, sync, flags)
        }
    }

    unsafe extern "system" fn present1(
        chain: *mut c_void,
        sync: u32,
        flags: u32,
        parameters: *const DXGI_PRESENT_PARAMETERS,
    ) -> HRESULT {
        unsafe {
            capture(chain);
            let original: Present1 = std::mem::transmute(PRESENT1.load(Ordering::Acquire));
            original(chain, sync, flags, parameters)
        }
    }

    unsafe fn capture(chain: *mut c_void) {
        if chain as usize != WATCHED.load(Ordering::Relaxed) {
            return;
        }
        let read = || -> Result<Shot> {
            unsafe {
                let chain = IDXGISwapChain::from_raw_borrowed(&chain).ok_or("no chain")?;
                let back: ID3D11Texture2D = chain.GetBuffer(0)?;
                let device = back.GetDevice()?;
                let context = device.GetImmediateContext()?;
                untouched(&context);
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                back.GetDesc(&mut desc);
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                desc.MiscFlags = 0;
                let mut staging = None;
                device.CreateTexture2D(&desc, None, Some(&mut staging))?;
                let staging = staging.ok_or("no staging texture")?;
                context.CopyResource(&staging, &back);
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                let mut pixels = Vec::new();
                for row in 0..desc.Height {
                    let start = map.pData.cast::<u8>().add((row * map.RowPitch) as usize);
                    pixels.extend_from_slice(std::slice::from_raw_parts(
                        start,
                        desc.Width as usize * 4,
                    ));
                }
                context.Unmap(&staging, 0);
                Ok((pixels, desc.Width, desc.Height))
            }
        };
        match read() {
            Ok(shot) => *SHOT.lock().unwrap() = Some(shot),
            Err(e) => say(&format!("capture: {e}")),
        }
    }

    struct Window {
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        chain: IDXGISwapChain1,
    }

    /// Created through the factory, unlike the hook's throwaway chain: both must share a vtable.
    fn window(effect: DXGI_SWAP_EFFECT, samples: u32) -> Result<Window> {
        unsafe {
            let handle = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("sea overlay test"),
                WS_OVERLAPPEDWINDOW,
                40,
                40,
                660,
                400,
                None,
                None,
                None,
                None,
            )?;
            let _ = ShowWindow(handle, SW_SHOWNOACTIVATE);
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.ok_or("no device")?;
            let factory: IDXGIFactory2 = CreateDXGIFactory1()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 640,
                Height: 360,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: samples,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: if effect == DXGI_SWAP_EFFECT_FLIP_DISCARD {
                    2
                } else {
                    1
                },
                SwapEffect: effect,
                ..Default::default()
            };
            let chain = factory.CreateSwapChainForHwnd(&device, handle, &desc, None, None)?;
            Ok(Window {
                device,
                context: context.ok_or("no context")?,
                chain,
            })
        }
    }

    impl Window {
        /// Clears to blue and presents. No reference to the back buffer is kept.
        fn frame(&self, present1: bool) -> Result<()> {
            unsafe {
                let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
                let mut view = None;
                self.device
                    .CreateRenderTargetView(&back, None, Some(&mut view))?;
                let view = view.ok_or("no view")?;
                self.context
                    .ClearRenderTargetView(&view, &[0.0, 0.0, 1.0, 1.0]);
                bind(&self.device, &self.context, view, present1)?;
                if present1 {
                    let parameters = DXGI_PRESENT_PARAMETERS::default();
                    self.chain.Present1(1, DXGI_PRESENT(0), &parameters).ok()?;
                } else {
                    self.chain.Present(1, DXGI_PRESENT(0)).ok()?;
                }
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            Ok(())
        }

        /// Presents until the captured frame is as wanted; text is rasterised on another thread.
        fn until(&self, present1: bool, done: impl Fn() -> Result<bool>) -> Result<bool> {
            for _ in 0..100 {
                self.frame(present1)?;
                if done()? {
                    return Ok(true);
                }
                thread::sleep(Duration::from_millis(10));
            }
            Ok(false)
        }

        /// Whether the panel's corner and a pixel far from it are as expected.
        fn shows_panel(&self) -> Result<bool> {
            let (pixels, width, height) = shot()?;
            let at = |x: u32, y: u32| &pixels[((y * width + x) * 4) as usize..][..3];
            if at(width - 2, height - 2) != [0, 0, 255] {
                return Err("the clear colour is gone".into());
            }
            Ok(at(9, 9) == [24, 24, 32])
        }

        /// Whether anything but background is where Sea's own page has its logo.
        fn shows_logo(&self) -> Result<bool> {
            let (pixels, width, _) = shot()?;
            let at = |x: u32, y: u32| &pixels[((y * width + x) * 4) as usize..][..3];
            Ok((14..38).any(|y| (14..38).any(|x| at(x, y) != [24, 24, 32])))
        }

        /// The colour at a fraction of the screen, plus pixels.
        fn pixel(&self, x: f32, y: f32, dx: i32) -> Result<[u8; 3]> {
            let (pixels, width, height) = shot()?;
            let x = (x * width as f32) as i32 + dx;
            let y = (y * height as f32) as u32 + 20;
            let at = ((y * width + x as u32) * 4) as usize;
            Ok([pixels[at], pixels[at + 1], pixels[at + 2]])
        }

        /// Half-transparent red over blue, then an opaque green half next to a clear half.
        fn shows_images(&self) -> Result<bool> {
            let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2);
            let (_, width, _) = shot()?;
            let half = (0.4 * width as f32) as i32 / 2;
            Ok(near(self.pixel(0.6, 0.5, 20)?, [128, 0, 127])
                && near(self.pixel(0.1, 0.5, 30)?, [0, 255, 0])
                && near(self.pixel(0.1, 0.5, 2 * half - 30)?, [0, 0, 255]))
        }

        fn save(&self, name: &str) -> Result<()> {
            let (pixels, width, height) = shot()?;
            let size = 54 + pixels.len() as u32;
            let mut out = b"BM".to_vec();
            for v in [size, 0, 54, 40, width, height.wrapping_neg()] {
                out.extend(v.to_le_bytes());
            }
            out.extend([1, 0, 32, 0]);
            out.extend([0; 24]);
            for p in pixels.as_chunks::<4>().0 {
                out.extend([p[2], p[1], p[0], 255]);
            }
            fs::write(folder().join(name), out)?;
            Ok(())
        }
    }

    pub fn run() -> Result<()> {
        let _ = fs::remove_file(folder().join("overlay.log"));
        // Never outlive a hang.
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(30));
            say("FAIL timeout");
            std::process::exit(2);
        });
        let log = fs::File::options()
            .create(true)
            .append(true)
            .open(folder().join("overlay.log"))?;
        let pages: [present::Page; 2] = [
            (
                Arc::from("example"),
                Arc::from("overlay test\nF6 pressed 3 times\n\ttab, é, & and 日本"),
            ),
            (Arc::from("add-on/second"), Arc::from("page two")),
        ];
        let main = window(DXGI_SWAP_EFFECT_SEQUENTIAL, 1)?;
        WATCHED.store(main.chain.as_raw() as usize, Ordering::Relaxed);
        // SAFETY: Present and Present1 of a live swap chain.
        unsafe {
            present::swap(&main.chain, 8, present as Present as usize, &PRESENT)?;
            present::swap(&main.chain, 22, present1 as Present1 as usize, &PRESENT1)?;
        }
        let any = Arc::new(AtomicBool::new(false));
        let sprites = present::Sprites {
            any: any.clone(),
            list: Box::new(|| SPRITES.lock().unwrap().as_slice().into()),
        };
        let source = move |index| {
            let mods = !NO_PAGES.load(Ordering::Relaxed);
            mods.then(|| pages.get(index).cloned()).flatten()
        };
        present::install(log, source, sprites, present::Options::default())?;
        say("ok hook installed");

        main.frame(false)?;
        check(!main.shows_panel()?, "closed: nothing drawn")?;

        let sprite = |width: u32, rgba: &[u8], x: f32, y: f32, size: f32| Sprite {
            bitmap: Arc::new(Bitmap {
                width,
                height: 1,
                rgba: rgba.to_vec(),
            }),
            x,
            y,
            width: Some(size),
            page: None,
        };
        *SPRITES.lock().unwrap() = vec![
            sprite(1, &[255, 0, 0, 128], 0.6, 0.5, 0.2),
            sprite(2, &[0, 255, 0, 255, 255, 0, 0, 0], 0.1, 0.5, 0.4),
            // Under the text panel.
            sprite(1, &[255, 255, 0, 255], 0.0, 0.0, 0.1),
        ];
        any.store(true, Ordering::Release);
        main.frame(false)?;
        check(main.shows_images()?, "closed panel: images with alpha")?;
        check(
            main.pixel(0.0, 0.0, 9)? == [255, 255, 0],
            "image at the corner",
        )?;
        main.save("images.bmp")?;
        main.frame(true)?;
        check(main.shows_images()?, "images through Present1")?;
        present::turn(crate::overlay::Turn::Cycle, 2);
        check(
            main.until(false, || main.shows_panel())?,
            "Present draws page 1",
        )?;
        main.save("overlay.bmp")?;
        check(main.shows_images()?, "images stay with the panel open")?;
        present::turn(crate::overlay::Turn::Cycle, 2);
        let first = shot()?.0;
        // Another text, so other pixels, and the panel never disappears on the way.
        let changed = || Ok(main.shows_panel()? && shot()?.0 != first);
        check(main.until(true, changed)?, "Present1 draws page 2")?;
        main.save("overlay2.bmp")?;

        unsafe {
            main.context.ClearState();
            main.chain
                .ResizeBuffers(0, 800, 450, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
        }
        say("ok ResizeBuffers with the overlay open");
        check(
            main.until(false, || main.shows_panel())?,
            "drawn after the resize",
        )?;
        check(main.shows_images()?, "images after the resize")?;

        let flip = window(DXGI_SWAP_EFFECT_FLIP_DISCARD, 1)?;
        for _ in 0..10 {
            flip.frame(false)?;
            main.frame(false)?;
        }
        check(main.shows_panel()?, "second (flip) swap chain presents too")?;
        match window(DXGI_SWAP_EFFECT_DISCARD, 4) {
            Ok(msaa) => {
                msaa.frame(false)?;
                // SAFETY: plain COM calls on a live chain.
                let samples = unsafe {
                    let back: ID3D11Texture2D = msaa.chain.GetBuffer(0)?;
                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                    back.GetDesc(&mut desc);
                    desc.SampleDesc.Count
                };
                say(&format!(
                    "ok MSAA chain presented, back buffer samples: {samples}"
                ));
            }
            Err(e) => say(&format!("skipped MSAA: {e}")),
        }
        present::turn(crate::overlay::Turn::Cycle, 2);
        main.frame(false)?;
        check(!main.shows_panel()?, "closed again")?;
        any.store(false, Ordering::Release);
        SPRITES.lock().unwrap().clear();
        main.frame(false)?;
        check(!main.shows_images()?, "removed images are gone")?;
        NO_PAGES.store(true, Ordering::Relaxed);
        present::turn(crate::overlay::Turn::Cycle, 0);
        check(
            main.until(false, || Ok(main.shows_panel()? && main.shows_logo()?))?,
            "Sea's own page",
        )?;
        main.save("own.bmp")?;
        present::turn(crate::overlay::Turn::Cycle, 0);
        main.frame(false)?;
        check(!main.shows_panel()?, "own page closed")?;
        main.frame(false)?;
        check(
            !CHANGED.load(Ordering::Relaxed),
            "the pipeline state is as before at every present",
        )?;
        controller()?;
        sounds()?;
        say("PASS");
        Ok(())
    }

    fn controller() -> Result<()> {
        let mut pads = pad::Pads::load()?;
        let start = Instant::now();
        let held = pads.poll();
        say(&format!(
            "ok XInput loaded, first poll {:?}, held {held:?}",
            start.elapsed()
        ));
        Ok(())
    }

    /// A silent quarter second of WAV and a muted, fading MP3 through a script, `waveOut` and back.
    fn sounds() -> Result<()> {
        let folder = folder().join("mod");
        fs::create_dir_all(folder.join("content"))?;
        let mut wav = b"RIFF".to_vec();
        wav.extend(4036u32.to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(8000u32.to_le_bytes());
        wav.extend(16000u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend(4000u32.to_le_bytes());
        wav.resize(wav.len() + 4000, 0);
        fs::write(folder.join("content/a.wav"), wav)?;
        let mp3 = include_bytes!("../../sea-script/tests/tone.mp3");
        fs::write(folder.join("content/a.mp3"), mp3)?;
        fs::write(
            folder.join("main.luau"),
            "return {init = function(ctx) ctx.sound('content/a.wav') \
             ctx.sound('content/a.mp3', {volume = 0})(0.1) end}",
        )?;
        let mods = vec![("sound".into(), folder.clone())];
        let host = Host::start(mods, &[], &folder.join("data"), say)?.ok_or("no host")?;
        let queued = host.take_sounds().ok_or("no sounds")?;
        let (tx, rx) = mpsc::channel();
        let player = thread::spawn(move || sound::run(rx, say));
        let mut voices = Vec::new();
        for voice in queued.try_iter() {
            voices.push(Arc::downgrade(&voice));
            tx.send(voice)?;
        }
        check(voices.len() == 2, "two sounds queued")?;
        let start = Instant::now();
        while voices.iter().any(|v| v.strong_count() != 0) {
            if start.elapsed() > Duration::from_secs(20) {
                return Err("the sounds never finished".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
        say(&format!("ok sounds finished after {:?}", start.elapsed()));
        drop(tx);
        player.join().map_err(|_| "player panicked")?;
        Ok(())
    }
}
