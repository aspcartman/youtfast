//! mpv's picture under wgpu on Metal.
//!
//! libmpv only renders with OpenGL (or into CPU memory). Here mpv gets a CGL
//! context of its own, on the UI thread, and renders into a framebuffer whose
//! texture is an IOSurface. Metal wraps the same IOSurface as a texture that
//! egui shows as an image, so a frame reaches the screen without a copy.
//! Hardware decoding keeps working: mpv hands VideoToolbox frames to its
//! context the way it does in eframe's.

use std::ffi::{CStr, c_char, c_void};
use std::sync::Arc;

use eframe::egui_wgpu::RenderState;
use eframe::glow::{self, HasContext};
use eframe::wgpu;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_io_surface::{
    IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceHeight, kIOSurfacePixelFormat,
    kIOSurfaceWidth,
};
use objc2_metal::{MTLDevice, MTLPixelFormat, MTLTextureDescriptor, MTLTextureType, MTLTextureUsage};

use super::{GetProcAddress, Gpu, Inner, NativeDisplay, Target};

type CGLContextObj = *mut c_void;
type CGLPixelFormatObj = *mut c_void;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(
        attribs: *const i32,
        pix: *mut CGLPixelFormatObj,
        npix: *mut i32,
    ) -> i32;
    fn CGLDestroyPixelFormat(pix: CGLPixelFormatObj) -> i32;
    fn CGLCreateContext(pix: CGLPixelFormatObj, share: CGLContextObj, ctx: *mut CGLContextObj)
    -> i32;
    fn CGLDestroyContext(ctx: CGLContextObj) -> i32;
    fn CGLSetCurrentContext(ctx: CGLContextObj) -> i32;
    fn CGLGetCurrentContext() -> CGLContextObj;
    fn CGLTexImageIOSurface2D(
        ctx: CGLContextObj,
        target: u32,
        internal_format: u32,
        width: i32,
        height: i32,
        format: u32,
        kind: u32,
        surface: *const IOSurfaceRef,
        plane: u32,
    ) -> i32;
}

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

// CGL pixel format attributes: a 3.2 core profile, hardware only, any GPU.
const CGL_PFA_OPENGL_PROFILE: i32 = 99;
const CGL_OGLP_VERSION_3_2_CORE: i32 = 0x3200;
const CGL_PFA_ACCELERATED: i32 = 73;
const CGL_PFA_ALLOW_OFFLINE_RENDERERS: i32 = 96;
const RTLD_LAZY: i32 = 0x1;
// GL enums glow has no name for on every target.
const GL_UNSIGNED_INT_8_8_8_8_REV: u32 = 0x8367;
/// 'BGRA', the IOSurface pixel format Metal reads as `BGRA8Unorm`.
const PIXEL_FORMAT_BGRA: i32 = 0x4247_5241;

/// mpv's CGL context and the egui texture its picture is shown through.
pub(super) struct Bridge {
    context: CGLContextObj,
    gl: glow::Context,
    get_proc_address: GetProcAddress,
    texture: Option<egui::TextureId>,
}

/// The IOSurface behind a [`Target`], and Metal's view of it.
pub(super) struct Shared {
    _surface: CFRetained<IOSurfaceRef>,
    view: wgpu::TextureView,
    /// The egui texture shows this view already.
    registered: bool,
}

impl Bridge {
    /// Makes a core-profile CGL context and loads its functions.
    unsafe fn new() -> Result<Self, String> {
        let attribs = [
            CGL_PFA_OPENGL_PROFILE,
            CGL_OGLP_VERSION_3_2_CORE,
            CGL_PFA_ACCELERATED,
            CGL_PFA_ALLOW_OFFLINE_RENDERERS,
            0,
        ];
        // SAFETY: plain CGL and dl calls with valid out-pointers.
        unsafe {
            let mut pixel_format = std::ptr::null_mut();
            let mut count = 0;
            if CGLChoosePixelFormat(attribs.as_ptr(), &mut pixel_format, &mut count) != 0
                || pixel_format.is_null()
            {
                return Err("no OpenGL pixel format".into());
            }
            let mut context = std::ptr::null_mut();
            let error = CGLCreateContext(pixel_format, std::ptr::null_mut(), &mut context);
            CGLDestroyPixelFormat(pixel_format);
            if error != 0 || context.is_null() {
                return Err(format!("no OpenGL context ({error})"));
            }
            let library = dlopen(
                c"/System/Library/Frameworks/OpenGL.framework/OpenGL".as_ptr(),
                RTLD_LAZY,
            );
            if library.is_null() {
                CGLDestroyContext(context);
                return Err("OpenGL.framework did not load".into());
            }
            // The handle stays loaded for the process; an address is Send.
            let library = library as usize;
            let get_proc_address: GetProcAddress = Arc::new(move |name: &CStr| {
                dlsym(library as *mut c_void, name.as_ptr()) as *const c_void
            });
            // glow reads GL_VERSION as it loads: the context must be current.
            let previous = CGLGetCurrentContext();
            CGLSetCurrentContext(context);
            let gl = glow::Context::from_loader_function_cstr(|name| get_proc_address(name));
            CGLSetCurrentContext(previous);
            Ok(Self {
                context,
                gl,
                get_proc_address,
                texture: None,
            })
        }
    }

    /// Makes mpv's context current and returns the one it replaced.
    unsafe fn enter(&self) -> CGLContextObj {
        // SAFETY: the context is alive until `destroy_metal`.
        unsafe {
            let previous = CGLGetCurrentContext();
            CGLSetCurrentContext(self.context);
            previous
        }
    }
}

/// A `width`×`height` framebuffer whose colour texture is a new IOSurface,
/// and that IOSurface as a wgpu texture on `state`'s Metal device.
unsafe fn new_target(
    gl: &glow::Context,
    context: CGLContextObj,
    state: &RenderState,
    width: i32,
    height: i32,
) -> Result<Target, String> {
    let surface = {
        let keys: [&CFString; 4] = unsafe {
            [
                kIOSurfaceWidth,
                kIOSurfaceHeight,
                kIOSurfaceBytesPerElement,
                kIOSurfacePixelFormat,
            ]
        };
        let values = [
            CFNumber::new_i32(width),
            CFNumber::new_i32(height),
            CFNumber::new_i32(4),
            CFNumber::new_i32(PIXEL_FORMAT_BGRA),
        ];
        let values: Vec<&CFNumber> = values.iter().map(|value| &**value).collect();
        let properties = CFDictionary::from_slices(&keys, &values);
        // SAFETY: the dictionary holds the keys IOSurfaceCreate reads.
        unsafe { IOSurfaceRef::new(properties.as_opaque()) }.ok_or("no IOSurface")?
    };

    // Metal's view first: nothing GL needs deleting if it fails.
    let view = {
        // SAFETY: the device is only read for its raw handle.
        let device = unsafe { state.device.as_hal::<wgpu::hal::api::Metal>() }
            .ok_or("the wgpu device is not Metal")?;
        // SAFETY: a plain descriptor for a 2D texture.
        let descriptor = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm,
                width as usize,
                height as usize,
                false,
            )
        };
        descriptor.setUsage(MTLTextureUsage::ShaderRead);
        let raw = device
            .raw_device()
            .newTextureWithDescriptor_iosurface_plane(&descriptor, &surface, 0)
            .ok_or("Metal could not wrap the IOSurface")?;
        let extent = wgpu::Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        };
        // SAFETY: `raw` is a 2D BGRA8Unorm texture of `extent`, one layer
        // and one mip level, made on the device wgpu uses.
        let texture = unsafe {
            let hal = wgpu::hal::metal::Device::texture_from_raw(
                raw,
                wgpu::TextureFormat::Bgra8Unorm,
                MTLTextureType::Type2D,
                1,
                1,
                wgpu::hal::CopyExtent {
                    width: extent.width,
                    height: extent.height,
                    depth: 1,
                },
                None,
            );
            state.device.create_texture_from_hal::<wgpu::hal::api::Metal>(
                hal,
                &wgpu::TextureDescriptor {
                    label: Some("mpv picture"),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::TextureUses::RESOURCE,
            )
        };
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    };

    // SAFETY: GL calls with mpv's context current.
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_RECTANGLE, Some(texture));
        let error = CGLTexImageIOSurface2D(
            context,
            glow::TEXTURE_RECTANGLE,
            glow::RGBA,
            width,
            height,
            glow::BGRA,
            GL_UNSIGNED_INT_8_8_8_8_REV,
            &*surface,
            0,
        );
        gl.bind_texture(glow::TEXTURE_RECTANGLE, None);
        if error != 0 {
            gl.delete_texture(texture);
            return Err(format!("could not bind the IOSurface ({error})"));
        }
        let framebuffer = match gl.create_framebuffer() {
            Ok(framebuffer) => framebuffer,
            Err(error) => {
                gl.delete_texture(texture);
                return Err(error);
            }
        };
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_RECTANGLE,
            Some(texture),
            0,
        );
        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        let target = Target {
            framebuffer,
            texture,
            width,
            height,
            shared: Some(Shared {
                _surface: surface,
                view,
                registered: false,
            }),
        };
        if status != glow::FRAMEBUFFER_COMPLETE {
            target.delete(gl);
            return Err(format!("framebuffer incomplete (0x{status:x})"));
        }
        Ok(target)
    }
}

impl Inner {
    /// Has mpv render into the IOSurface when a frame is due and shows it in
    /// `rect` as an egui image.
    pub(super) fn paint_metal(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let Gpu::Metal(state) = self.gpu.clone() else {
            return;
        };
        let scale = ui.ctx().pixels_per_point();
        let width = (rect.width() * scale).round() as i32;
        let height = (rect.height() * scale).round() as i32;
        if width <= 0 || height <= 0 || self.failed {
            return;
        }
        let mut bridge = match self.bridge.take() {
            Some(bridge) => bridge,
            // SAFETY: plain CGL setup.
            None => match unsafe { Bridge::new() } {
                Ok(bridge) => bridge,
                Err(error) => {
                    log::error!("could not start the video renderer: {error}");
                    self.failed = true;
                    return;
                }
            },
        };
        // SAFETY: mpv's context is current from `enter` until it is put back.
        let shown = unsafe {
            let previous = bridge.enter();
            let context = bridge.context;
            let shown = self.update(
                &bridge.gl,
                &bridge.get_proc_address,
                NativeDisplay::None,
                width,
                height,
                |gl, width, height| new_target(gl, context, &state, width, height),
            );
            // Metal reads the IOSurface once GL's commands are submitted.
            bridge.gl.flush();
            CGLSetCurrentContext(previous);
            shown.is_some()
        };
        if shown && let Some(shared) = self.target.as_mut().and_then(|t| t.shared.as_mut()) {
            if !shared.registered {
                let mut renderer = state.renderer.write();
                match bridge.texture {
                    Some(id) => renderer.update_egui_texture_from_wgpu_texture(
                        &state.device,
                        &shared.view,
                        wgpu::FilterMode::Linear,
                        id,
                    ),
                    None => {
                        bridge.texture = Some(renderer.register_native_texture(
                            &state.device,
                            &shared.view,
                            wgpu::FilterMode::Linear,
                        ));
                    }
                }
                shared.registered = true;
            }
            if let Some(id) = bridge.texture {
                // mpv renders flipped for GL's bottom-up rows (the blit path
                // wants that); Metal reads the IOSurface top-down, so the
                // picture is drawn with its V coordinate reversed.
                let uv = egui::Rect {
                    min: egui::pos2(0.0, 1.0),
                    max: egui::pos2(1.0, 0.0),
                };
                ui.painter().image(id, rect, uv, egui::Color32::WHITE);
            }
        }
        self.bridge = Some(bridge);
    }

    /// [`Inner::release`] in mpv's own context; the egui texture goes with
    /// the framebuffer.
    pub(super) fn release_metal(&mut self) {
        let Some(mut bridge) = self.bridge.take() else {
            self.pending_renderer_release = false;
            return;
        };
        // SAFETY: mpv's context is current around the release.
        unsafe {
            let previous = bridge.enter();
            self.release(&bridge.gl);
            CGLSetCurrentContext(previous);
        }
        if self.target.is_none()
            && let (Gpu::Metal(state), Some(id)) = (&self.gpu, bridge.texture.take())
        {
            state.renderer.write().free_texture(&id);
        }
        self.bridge = Some(bridge);
    }

    /// Frees the renderer, the framebuffer and mpv's context.
    pub(super) fn destroy_metal(&mut self) {
        let Some(mut bridge) = self.bridge.take() else {
            return;
        };
        // SAFETY: mpv's context is current while its objects are freed, then
        // destroyed once nothing uses it.
        unsafe {
            let previous = bridge.enter();
            if let Some(render) = self.render.take() {
                render.free();
            }
            if let Some(target) = self.target.take() {
                target.delete(&bridge.gl);
            }
            CGLSetCurrentContext(previous);
            CGLDestroyContext(bridge.context);
        }
        if let (Gpu::Metal(state), Some(id)) = (&self.gpu, bridge.texture.take()) {
            state.renderer.write().free_texture(&id);
        }
    }
}
