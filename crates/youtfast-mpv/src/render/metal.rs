//! mpv's picture under wgpu on Metal.
//!
//! libmpv only renders with OpenGL (or into CPU memory). Here mpv gets a CGL
//! context of its own, on the UI thread, and renders into a GL framebuffer of
//! ours. Each new frame is copied on the GPU into the next of a few
//! IOSurfaces behind a GL fence, and that surface is shown once a later
//! frame finds the fence signalled; Metal wraps each IOSurface as a texture
//! egui shows as an image. Metal therefore only ever samples a surface GL has
//! finished with, while GL writes one Metal is no longer reading, and the UI
//! thread never waits for the GPU (`glFinish` cost it milliseconds). Drawing
//! straight into one shared surface let Metal catch mpv mid-render and flash
//! a blank frame. Hardware decoding keeps working: mpv hands VideoToolbox
//! frames to its context the way it does in eframe's.

use std::ffi::{CStr, c_char, c_int, c_void};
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

use super::gl::Target;
use super::{GetProcAddress, Inner, Phase, new_picture};
use crate::ffi;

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
/// How many surfaces take turns. wgpu keeps up to two frames in flight, so
/// the one GL writes next is never one Metal may still be reading.
const RING: usize = 3;

/// mpv's CGL context and the surfaces its picture is shown through.
pub(super) struct Bridge {
    context: CGLContextObj,
    gl: glow::Context,
    get_proc_address: GetProcAddress,
    ring: Vec<Surface>,
    /// The surface egui shows.
    front: usize,
    /// Whether the front surface holds a picture yet.
    front_ready: bool,
    /// The fence after the copy into the surface after `front`, which
    /// becomes the front once it signals.
    pending: Option<glow::NativeFence>,
    /// How many times mpv rendered into the target, and the count when a
    /// surface was last copied: whether the ring is behind.
    renders: u64,
    copied: u64,
}

/// Whether the surface was shown in `pass` or the one before it in the same
/// viewport. Nothing here runs after layout as egui_glow's callbacks do, so a
/// hidden destination cannot know yet whether a visible one follows it.
pub(super) fn recent(shown: Option<(egui::ViewportId, u64)>, pass: (egui::ViewportId, u64)) -> bool {
    shown.is_some_and(|(viewport, nr)| viewport == pass.0 && pass.1 <= nr + 1)
}

/// An IOSurface, the GL framebuffer drawing into it, and its egui texture.
struct Surface {
    _surface: CFRetained<IOSurfaceRef>,
    framebuffer: glow::NativeFramebuffer,
    texture: glow::NativeTexture,
    id: egui::TextureId,
    width: i32,
    height: i32,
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
                ring: Vec::new(),
                front: 0,
                front_ready: false,
                pending: None,
                renders: 0,
                copied: 0,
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

    /// Deletes the surfaces' GL objects and frees their egui textures. mpv's
    /// context current.
    unsafe fn drop_ring(&mut self, state: &RenderState) {
        if let Some(fence) = self.pending.take() {
            // SAFETY: the caller has the context current.
            unsafe { self.gl.delete_sync(fence) };
        }
        self.front_ready = false;
        let mut renderer = state.renderer.write();
        for surface in self.ring.drain(..) {
            // SAFETY: the caller has the context current.
            unsafe {
                self.gl.delete_framebuffer(surface.framebuffer);
                self.gl.delete_texture(surface.texture);
            }
            renderer.free_texture(&surface.id);
        }
    }
}

/// A `width`×`height` IOSurface with a GL framebuffer drawing into it and an
/// egui texture showing it through `state`'s Metal device.
unsafe fn new_surface(
    gl: &glow::Context,
    context: CGLContextObj,
    state: &RenderState,
    width: i32,
    height: i32,
) -> Result<Surface, String> {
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
        if status != glow::FRAMEBUFFER_COMPLETE {
            gl.delete_framebuffer(framebuffer);
            gl.delete_texture(texture);
            return Err(format!("framebuffer incomplete (0x{status:x})"));
        }
        let id = state.renderer.write().register_native_texture(
            &state.device,
            &view,
            wgpu::FilterMode::Linear,
        );
        Ok(Surface {
            _surface: surface,
            framebuffer,
            texture,
            id,
            width,
            height,
        })
    }
}

impl Inner {
    /// mpv's context, made on first use; its lookup becomes the one the
    /// render context is created with.
    fn take_bridge(&mut self) -> Option<Bridge> {
        if let Some(bridge) = self.bridge.take() {
            return Some(bridge);
        }
        if self.failed {
            return None;
        }
        // SAFETY: plain CGL setup.
        match unsafe { Bridge::new() } {
            Ok(bridge) => {
                self.get_proc_address = Arc::clone(&bridge.get_proc_address);
                Some(bridge)
            }
            Err(error) => {
                log::error!("could not start the video renderer: {error}");
                self.failed = true;
                None
            }
        }
    }

    /// Creates the render context without drawing video.
    pub(super) fn prepare_metal(&mut self) {
        let Some(bridge) = self.take_bridge() else {
            return;
        };
        // SAFETY: mpv's context is current around the creation.
        unsafe {
            let previous = bridge.enter();
            self.ensure_renderer();
            CGLSetCurrentContext(previous);
        }
        self.bridge = Some(bridge);
    }

    /// Has mpv render when a frame is due, copies a new frame into the next
    /// surface, and shows the front surface in `rect` as an egui image. A
    /// hidden surface (`!visible`) only consumes due frames, unless it was
    /// `shown_recently`: another destination is then drawing it.
    pub(super) fn paint_metal(
        &mut self,
        ui: &egui::Ui,
        rect: egui::Rect,
        visible: bool,
        shown_recently: bool,
    ) {
        if !visible && shown_recently {
            return;
        }
        let Some(state) = self.metal.clone() else {
            return;
        };
        let scale = ui.ctx().pixels_per_point();
        let width = (rect.width() * scale).round() as i32;
        let height = (rect.height() * scale).round() as i32;
        if visible && (width <= 0 || height <= 0) {
            return;
        }
        let Some(mut bridge) = self.take_bridge() else {
            return;
        };
        self.pending_renderer_release = false;
        // SAFETY: mpv's context is current from `enter` until it is put back.
        let shown = unsafe {
            let previous = bridge.enter();
            self.ensure_renderer();
            let shown = if self.failed {
                false
            } else if visible {
                self.render_metal(&mut bridge, &state, width, height)
            } else {
                self.skip_metal();
                false
            };
            CGLSetCurrentContext(previous);
            shown
        };
        if bridge.pending.is_some() {
            // Look at the fence again next frame, even if no video frame comes.
            ui.ctx().request_repaint();
        }
        if shown {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            let id = bridge.ring[bridge.front].id;
            ui.painter().image(id, rect, uv, egui::Color32::WHITE);
        }
        self.bridge = Some(bridge);
    }

    /// The hidden surface: consumes mpv's due frame without drawing it. The
    /// target and the ring stay, so the picture is there on return. mpv's
    /// context current.
    unsafe fn skip_metal(&mut self) {
        let Some(render) = self.render.as_ref() else {
            return;
        };
        // SAFETY: the caller has mpv's context current.
        unsafe {
            let frame_due =
                ffi::mpv_render_context_update(render.ptr) & ffi::MPV_RENDER_UPDATE_FRAME != 0;
            if self.frame.allowed() && frame_due {
                let first = self.frame.phase == Phase::Loaded
                    && render
                        .next_frame_info()
                        .is_none_or(|frame| new_picture(frame.flags));
                match render.skip_render(false) {
                    Ok(()) => self.frame.skipped(first),
                    Err(error) => log::warn!("mpv could not skip a frame: {error}"),
                }
            }
        }
    }

    /// Brings the `width`x`height` target up to date, as `Inner::draw` does
    /// for the offscreen blit, and copies it to the ring. Returns whether the
    /// front surface holds a picture to show. mpv's context current.
    unsafe fn render_metal(
        &mut self,
        bridge: &mut Bridge,
        state: &RenderState,
        width: i32,
        height: i32,
    ) -> bool {
        // SAFETY: the caller has mpv's context current.
        unsafe {
            if self.frame.discard_target()
                && let Some(old) = self.target.take()
            {
                old.delete(&bridge.gl);
            }
            let Some(render) = self.render.as_ref() else {
                return false;
            };
            let frame_due =
                ffi::mpv_render_context_update(render.ptr) & ffi::MPV_RENDER_UPDATE_FRAME != 0;
            if !self.frame.allowed() {
                // No framebuffer while the extractor is resolving the stream.
                return false;
            }
            let resized = self
                .target
                .as_ref()
                .is_none_or(|target| target.width != width || target.height != height);
            if resized {
                if let Some(old) = self.target.take() {
                    old.delete(&bridge.gl);
                }
                match Target::new(&bridge.gl, width, height) {
                    Ok(target) => self.target = Some(target),
                    Err(error) => {
                        log::error!("could not make the video framebuffer: {error}");
                        return false;
                    }
                }
            }
            let Some(target) = self.target.as_ref() else {
                return false;
            };
            if frame_due || resized || self.frame.phase == Phase::NeedsRedraw {
                let next = render.next_frame_info();
                if frame_due && next.is_none() && !self.frame_info_missing {
                    self.frame_info_missing = true;
                    log::warn!("mpv did not report the next frame; using its update flag instead");
                }
                let destination = ffi::mpv_opengl_fbo {
                    fbo: target.framebuffer.0.get() as c_int,
                    w: target.width,
                    h: target.height,
                    internal_format: glow::RGBA8 as c_int,
                };
                // Never timed: this is the UI thread, and sleeping until the
                // frame's display time stalled every egui frame while a video
                // played. egui shows the frame on its next present anyway.
                match render.render(destination, false) {
                    Ok(()) => {
                        bridge.renders += 1;
                        self.frame
                            .rendered(next.map_or(frame_due, |frame| new_picture(frame.flags)));
                    }
                    Err(error) => {
                        log::warn!("mpv could not draw a frame: {error}");
                        if resized {
                            // Nothing drew into the new target.
                            return false;
                        }
                    }
                }
            }
            // A target that holds the previous video, or a new one with no
            // frame yet, is not shown: the black backing egui drew stays.
            self.frame.visible() && copy_to_ring(bridge, target, state, resized)
        }
    }

    /// Deletes the framebuffer and the surfaces of a player resting in the
    /// warm pool; mpv keeps its frame for the redraw on return.
    pub(super) fn release_target_metal(&mut self) {
        let (Some(mut bridge), Some(state)) = (self.bridge.take(), self.metal.clone()) else {
            return;
        };
        // SAFETY: mpv's context is current around the deletion.
        unsafe {
            let previous = bridge.enter();
            if let Some(old) = self.target.take() {
                old.delete(&bridge.gl);
                self.frame.target_released();
            }
            bridge.drop_ring(&state);
            CGLSetCurrentContext(previous);
        }
        self.bridge = Some(bridge);
    }

    /// [`Inner::release`] in mpv's own context; the surfaces go with the
    /// framebuffer.
    pub(super) fn release_metal(&mut self) {
        let Some(mut bridge) = self.bridge.take() else {
            self.pending_renderer_release = false;
            return;
        };
        // SAFETY: mpv's context is current around the release.
        unsafe {
            let previous = bridge.enter();
            self.release(&bridge.gl);
            if self.target.is_none()
                && let Some(state) = &self.metal
            {
                bridge.drop_ring(state);
            }
            CGLSetCurrentContext(previous);
        }
        self.bridge = Some(bridge);
    }

    /// Frees the renderer, the framebuffer, the surfaces and mpv's context.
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
            if let Some(state) = &self.metal {
                bridge.drop_ring(state);
            }
            CGLSetCurrentContext(previous);
            CGLDestroyContext(bridge.context);
        }
    }
}

/// Makes the last copied surface the front once its fence signals, then
/// copies a frame mpv rendered into `target` since the last copy into the
/// surface after the front behind a new fence; resizes the ring with the
/// target. `fresh` (a new target) forgets the ring's old picture. Returns
/// whether the front surface holds a picture. mpv's context current.
unsafe fn copy_to_ring(
    bridge: &mut Bridge,
    target: &Target,
    state: &RenderState,
    fresh: bool,
) -> bool {
    let (width, height) = (target.width, target.height);
    if fresh {
        // A new target (a new video or size): what the ring holds, shown
        // or in flight, is the old picture.
        if let Some(fence) = bridge.pending.take() {
            // SAFETY: the caller has mpv's context current.
            unsafe { bridge.gl.delete_sync(fence) };
        }
        bridge.front_ready = false;
    }
    // SAFETY: the caller has mpv's context current.
    unsafe {
        if bridge
            .ring
            .first()
            .is_some_and(|surface| surface.width != width || surface.height != height)
        {
            bridge.drop_ring(state);
        }
        if bridge.ring.is_empty() {
            for _ in 0..RING {
                match new_surface(&bridge.gl, bridge.context, state, width, height) {
                    Ok(surface) => bridge.ring.push(surface),
                    Err(error) => {
                        log::error!("could not share the video with Metal: {error}");
                        bridge.drop_ring(state);
                        return false;
                    }
                }
            }
            // A new ring holds nothing: copy whatever the target has.
            bridge.copied = bridge.renders.wrapping_sub(1);
        }
        // Promote the copied surface once GL is done with it; never wait.
        if let Some(fence) = bridge.pending {
            let status = bridge.gl.client_wait_sync(fence, 0, 0);
            if status == glow::ALREADY_SIGNALED || status == glow::CONDITION_SATISFIED {
                bridge.gl.delete_sync(fence);
                bridge.pending = None;
                bridge.front = (bridge.front + 1) % RING;
                bridge.front_ready = true;
            }
        }
        if bridge.copied != bridge.renders {
            // A copy still in flight is overwritten: GL orders the two,
            // and Metal never reads a surface that is not the front.
            let next = (bridge.front + 1) % RING;
            let gl = &bridge.gl;
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(target.framebuffer));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(bridge.ring[next].framebuffer));
            gl.disable(glow::SCISSOR_TEST);
            // mpv renders bottom-up for the GL blit path; Metal reads the
            // surface top-down, so the copy turns it over.
            gl.blit_framebuffer(
                0,
                0,
                width,
                height,
                0,
                height,
                width,
                0,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            // Metal may sample the surface only once GL is done with it:
            // the fence says when, and the flush makes it signal.
            if let Some(old) = bridge.pending.take() {
                gl.delete_sync(old);
            }
            match gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0) {
                Ok(fence) => {
                    gl.flush();
                    bridge.pending = Some(fence);
                }
                Err(error) => {
                    // No fence: wait for GL here, as before.
                    log::warn!("could not fence the video copy: {error}");
                    gl.finish();
                    bridge.front = next;
                    bridge.front_ready = true;
                }
            }
            bridge.copied = bridge.renders;
        }
    }
    bridge.front_ready
}
