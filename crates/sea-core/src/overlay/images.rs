//! `ctx.overlay.image`: a textured, alpha-blended quad per image. Recorded on a deferred context
//! and run with `RestoreContextState`, so D3D11 itself puts the game's pipeline state back.

use sea_script::{Bitmap, Sprite};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use windows::{
    Win32::Graphics::{
        Direct3D::{Fxc::D3DCompile, ID3DBlob, *},
        Direct3D11::*,
        Dxgi::Common::*,
    },
    core::{Interface, PCSTR, s},
};

/// The whole viewport is the image: its rectangle needs no vertex or constant buffer.
const HLSL: &str = "
struct V { float4 p : SV_Position; float2 t : TEXCOORD; };
V vs(uint i : SV_VertexID) {
    V o;
    o.t = float2(i & 1, i >> 1);
    o.p = float4(o.t * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}
Texture2D image : register(t0);
SamplerState linear_clamp : register(s0);
float4 ps(V v) : SV_Target {
    float4 c = image.Sample(linear_clamp, v.t);
    return float4(c.rgb, c.a * OPACITY);
}
";

struct Shaders {
    vertex: Vec<u8>,
    pixel: Vec<u8>,
}

/// The compiled bytecode.
static CODE: OnceLock<Shaders> = OnceLock::new();
static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
/// Whether textures are kept for images that may be gone.
static HELD: AtomicBool = AtomicBool::new(false);

pub(super) fn held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// Compiles the shaders, with the overlay opacity built into the pixel shader. Not on a render
/// thread.
pub(super) fn compile(opacity: f32) -> Result<(), String> {
    let source = HLSL.replace("OPACITY", &format!("{opacity:.6}f"));
    let shader = |entry: PCSTR, target: PCSTR| -> Result<Vec<u8>, String> {
        let mut code: Option<ID3DBlob> = None;
        // SAFETY: the source and its length, constant strings and one output.
        unsafe {
            D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                None,
                None,
                None,
                entry,
                target,
                0,
                0,
                &mut code,
                None,
            )
        }
        .map_err(|e| format!("shader: {e}"))?;
        let code = code.ok_or("no shader")?;
        // SAFETY: the blob's own buffer, copied before it is released.
        Ok(unsafe {
            std::slice::from_raw_parts(code.GetBufferPointer().cast(), code.GetBufferSize())
        }
        .to_vec())
    };
    let code = Shaders {
        vertex: shader(s!("vs"), s!("vs_4_0"))?,
        pixel: shader(s!("ps"), s!("ps_4_0"))?,
    };
    let _ = CODE.set(code);
    Ok(())
}

struct Texture {
    /// Held, so that its address stays its own.
    bitmap: Arc<Bitmap>,
    srgb: bool,
    view: ID3D11ShaderResourceView,
}

/// What one device needs.
struct Gpu {
    device: ID3D11Device,
    deferred: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    blend: ID3D11BlendState,
    sampler: ID3D11SamplerState,
    textures: Vec<Texture>,
}
// SAFETY: D3D11 devices and resources are free-threaded; the context is used under the lock.
unsafe impl Send for Gpu {}

impl Gpu {
    unsafe fn new(device: &ID3D11Device) -> windows::core::Result<Self> {
        let code = CODE.get().ok_or_else(windows::core::Error::empty)?;
        let (mut deferred, mut vertex, mut pixel, mut blend, mut sampler) = Default::default();
        let mut blending = D3D11_BLEND_DESC::default();
        blending.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_SRC_ALPHA,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            // The back buffer keeps its alpha.
            SrcBlendAlpha: D3D11_BLEND_ZERO,
            DestBlendAlpha: D3D11_BLEND_ONE,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let sampling = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        // SAFETY: valid descriptions, bytecode of our own and output pointers.
        unsafe {
            // Fails on a single-threaded device.
            device.CreateDeferredContext(0, Some(&mut deferred))?;
            device.CreateVertexShader(&code.vertex, None, Some(&mut vertex))?;
            device.CreatePixelShader(&code.pixel, None, Some(&mut pixel))?;
            device.CreateBlendState(&blending, Some(&mut blend))?;
            device.CreateSamplerState(&sampling, Some(&mut sampler))?;
        }
        let missing = windows::core::Error::empty;
        Ok(Self {
            device: device.clone(),
            deferred: deferred.ok_or_else(missing)?,
            vertex: vertex.ok_or_else(missing)?,
            pixel: pixel.ok_or_else(missing)?,
            blend: blend.ok_or_else(missing)?,
            sampler: sampler.ok_or_else(missing)?,
            textures: Vec::new(),
        })
    }

    unsafe fn upload(
        &self,
        bitmap: &Bitmap,
        srgb: bool,
    ) -> windows::core::Result<ID3D11ShaderResourceView> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: bitmap.width,
            Height: bitmap.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: if srgb {
                DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
            } else {
                DXGI_FORMAT_R8G8B8A8_UNORM
            },
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: bitmap.rgba.as_ptr().cast(),
            SysMemPitch: bitmap.width * 4,
            SysMemSlicePitch: 0,
        };
        let (mut texture, mut view) = (None, None);
        // SAFETY: the decoder made `rgba` of `height` rows of `width * 4` bytes.
        unsafe {
            self.device
                .CreateTexture2D(&desc, Some(&data), Some(&mut texture))?;
            let texture = texture.ok_or_else(windows::core::Error::empty)?;
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))?;
        }
        view.ok_or_else(windows::core::Error::empty)
    }
}

/// After a failed [`draw`]: the half-recorded context still refers to the back buffer, and
/// `ResizeBuffers` would fail.
pub(super) fn discard() {
    if let Ok(mut gpu) = GPU.try_lock() {
        *gpu = None;
    }
}

/// Draws the images onto `back`, in order, and drops the textures of those that are gone.
pub(super) unsafe fn draw(
    device: &ID3D11Device,
    back: &ID3D11Texture2D,
    desc: &D3D11_TEXTURE2D_DESC,
    sprites: &[Sprite],
) -> Result<(), String> {
    // Never waits: another thread is drawing, so this frame does without.
    let Ok(mut gpu) = GPU.try_lock() else {
        return Ok(());
    };
    if sprites.is_empty() {
        if let Some(gpu) = gpu.as_mut() {
            gpu.textures.clear();
        }
        HELD.store(false, Ordering::Relaxed);
        return Ok(());
    }
    // shortcut: one device; two swap chains on different devices would rebuild this every frame.
    if gpu
        .as_ref()
        .is_none_or(|gpu| gpu.device.as_raw() != device.as_raw())
    {
        *gpu = None;
        // SAFETY: a live device.
        *gpu = Some(unsafe { Gpu::new(device) }.map_err(|e| e.to_string())?);
    }
    let gpu = gpu.as_mut().ok_or("no device")?;
    // sRGB targets (29, 91, 93) encode on write, so the sampler has to decode.
    let srgb = matches!(desc.Format.0, 29 | 91 | 93);
    gpu.textures
        .retain(|t| t.srgb == srgb && sprites.iter().any(|s| Arc::ptr_eq(&s.bitmap, &t.bitmap)));
    HELD.store(true, Ordering::Relaxed);
    // SAFETY: live objects of one device.
    unsafe {
        let list = gpu.record(back, desc, sprites, srgb)?;
        gpu.replay(&list)
    }
}

/// Draws an already uploaded panel texture at the top left with the overlay opacity.
pub(super) unsafe fn draw_panel(
    device: &ID3D11Device,
    back: &ID3D11Texture2D,
    texture: &ID3D11Texture2D,
    size: (u32, u32),
) -> Result<(), String> {
    if CODE.get().is_none() {
        return Err("shader not compiled".into());
    }
    let Ok(mut gpu) = GPU.try_lock() else {
        return Ok(());
    };
    if gpu
        .as_ref()
        .is_none_or(|gpu| gpu.device.as_raw() != device.as_raw())
    {
        *gpu = None;
        // SAFETY: a live device.
        *gpu = Some(unsafe { Gpu::new(device) }.map_err(|e| e.to_string())?);
    }
    let gpu = gpu.as_mut().ok_or("no device")?;
    let mut view = None;
    // SAFETY: the panel texture is live and was made with a shader resource bind flag.
    unsafe { device.CreateShaderResourceView(texture, None, Some(&mut view)) }
        .map_err(|e| e.to_string())?;
    let view = view.ok_or("no panel view")?;
    // SAFETY: live objects of one device.
    unsafe {
        let list = gpu.record_panel(back, &view, size)?;
        gpu.replay(&list)
    }
}

impl Gpu {
    unsafe fn record_panel(
        &self,
        back: &ID3D11Texture2D,
        view: &ID3D11ShaderResourceView,
        size: (u32, u32),
    ) -> Result<ID3D11CommandList, String> {
        let error = |e: windows::core::Error| e.to_string();
        // SAFETY: plain COM calls on live objects of one device.
        unsafe {
            let mut target = None;
            self.device
                .CreateRenderTargetView(back, None, Some(&mut target))
                .map_err(error)?;
            let context = &self.deferred;
            context.OMSetRenderTargets(Some(&[target]), None);
            context.OMSetBlendState(&self.blend, None, u32::MAX);
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.vertex, None);
            context.PSSetShader(&self.pixel, None);
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: super::MARGIN as f32,
                TopLeftY: super::MARGIN as f32,
                Width: size.0 as f32,
                Height: size.1 as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            context.PSSetShaderResources(0, Some(&[Some(view.clone())]));
            context.Draw(4, 0);
            let mut list = None;
            self.deferred
                .FinishCommandList(false, Some(&mut list))
                .map_err(error)?;
            list.ok_or_else(|| "no command list".into())
        }
    }

    /// Records the draws of `sprites` on the deferred context.
    unsafe fn record(
        &mut self,
        back: &ID3D11Texture2D,
        desc: &D3D11_TEXTURE2D_DESC,
        sprites: &[Sprite],
        srgb: bool,
    ) -> Result<ID3D11CommandList, String> {
        let error = |e: windows::core::Error| e.to_string();
        let screen = (desc.Width as f32, desc.Height as f32);
        // SAFETY: plain COM calls on live objects of one device.
        unsafe {
            let mut target = None;
            self.device
                .CreateRenderTargetView(back, None, Some(&mut target))
                .map_err(error)?;
            let context = &self.deferred;
            context.OMSetRenderTargets(Some(&[target]), None);
            context.OMSetBlendState(&self.blend, None, u32::MAX);
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.vertex, None);
            context.PSSetShader(&self.pixel, None);
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            for sprite in sprites {
                let view = self.view(&sprite.bitmap, srgb).map_err(error)?;
                let context = &self.deferred;
                context.RSSetViewports(Some(&[viewport(sprite, screen)]));
                context.PSSetShaderResources(0, Some(&[Some(view)]));
                context.Draw(4, 0);
            }
            let mut list = None;
            // `false`: the deferred context is left empty, with no reference to the back buffer.
            self.deferred
                .FinishCommandList(false, Some(&mut list))
                .map_err(error)?;
            Ok(list.ok_or("no command list")?)
        }
    }

    /// Runs `list` on the game's context and leaves its state as it was.
    unsafe fn replay(&self, list: &ID3D11CommandList) -> Result<(), String> {
        // SAFETY: plain COM calls on live objects of one device.
        unsafe {
            let immediate = self
                .device
                .GetImmediateContext()
                .map_err(|e| e.to_string())?;
            // `true`: the game's state is as before afterwards. D3DMetal leaves the pixel shader's
            // first resource as the list had it, so that one is put back by hand.
            let mut resource = [None];
            immediate.PSGetShaderResources(0, Some(&mut resource));
            immediate.ExecuteCommandList(list, true);
            immediate.PSSetShaderResources(0, Some(&resource));
        }
        Ok(())
    }

    /// The texture of `bitmap`, uploaded the first time.
    unsafe fn view(
        &mut self,
        bitmap: &Arc<Bitmap>,
        srgb: bool,
    ) -> windows::core::Result<ID3D11ShaderResourceView> {
        if let Some(texture) = self
            .textures
            .iter()
            .find(|t| Arc::ptr_eq(&t.bitmap, bitmap))
        {
            return Ok(texture.view.clone());
        }
        // SAFETY: the caller's live device.
        let view = unsafe { self.upload(bitmap, srgb)? };
        self.textures.push(Texture {
            bitmap: bitmap.clone(),
            srgb,
            view: view.clone(),
        });
        Ok(view)
    }
}

/// Where on the screen `sprite` goes: its place and width are fractions of the screen.
fn viewport(sprite: &Sprite, screen: (f32, f32)) -> D3D11_VIEWPORT {
    let (w, h) = (sprite.bitmap.width as f32, sprite.bitmap.height as f32);
    let width = sprite.width.map_or(w, |width| width * screen.0);
    // A very tall image at full width would leave D3D11's viewport range.
    let width = width.min(16_384.0 * w / h);
    D3D11_VIEWPORT {
        TopLeftX: sprite.x * screen.0,
        TopLeftY: sprite.y * screen.1,
        Width: width,
        Height: width * h / w,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    }
}
