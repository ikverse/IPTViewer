//! Drawing the player's video as the background of a Slint window.
//!
//! How it works: Slint's FemtoVG renderer draws with OpenGL. Its rendering notifier calls
//! us with the window's GL context current. In `RenderingSetup` we create an
//! `mpv_render_context` on that context; in `BeforeRendering` mpv draws the current video
//! frame into the window's framebuffer, and Slint then draws all its items on top of it.
//! When mpv has a new frame, its update callback asks Slint (through the event loop) to
//! redraw the window.

use std::ffi::{c_char, c_void, CStr};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use glow::HasContext;
use slint::{ComponentHandle, GraphicsAPI, RenderingState};

use crate::ffi;
use crate::player::{Core, Player, PlayerError};
use crate::redact::mask_urls;

/// Selects the Slint backend and renderer the video underlay needs: winit with FemtoVG on
/// desktop OpenGL. Call once, before creating any Slint component.
pub fn select_backend() -> Result<(), slint::PlatformError> {
    backend_selector().select()
}

/// The selector used by [`select_backend`], for callers that need to add more settings
/// (the example adds a hidden-window hook) before calling `.select()`.
pub fn backend_selector() -> slint::BackendSelector {
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("femtovg".into()).require_opengl()
}

/// Information passed to an optional hook after each step of rendering.
pub struct FrameInfo<'a> {
    pub state: RenderingState,
    /// The window's GL context (current while the hook runs). `None` before setup.
    pub gl: Option<&'a glow::Context>,
    /// Framebuffer size in physical pixels.
    pub width: u32,
    pub height: u32,
    /// The framebuffer Slint renders into (0 = the window's default framebuffer).
    pub fbo: u32,
    /// True once mpv has drawn at least one real video frame.
    pub video_drawn: bool,
}

type Hook = Box<dyn FnMut(&FrameInfo)>;

/// Shows `player`'s video under every item of `component`'s window.
///
/// Must be called on the UI thread after [`select_backend`] and before the window is
/// shown. Load streams only after the window has been shown (the render context is created
/// when Slint sets up its GL context; streams loaded earlier play without picture).
pub fn attach_video<C: ComponentHandle + 'static>(component: &C, player: &Player) -> Result<(), PlayerError> {
    attach_video_with_hook(component, player, |_| {})
}

/// Like [`attach_video`], with a hook called after each rendering step (used by the
/// example to read the finished frame back for its proof image).
pub fn attach_video_with_hook<C: ComponentHandle + 'static>(
    component: &C,
    player: &Player,
    hook: impl FnMut(&FrameInfo) + 'static,
) -> Result<(), PlayerError> {
    let weak = component.as_weak();
    let mut r = Renderer { core: player.core(), weak: weak.clone(), gl: None, mpv: None, video_drawn: false };
    let mut hook: Hook = Box::new(hook);
    component
        .window()
        .set_rendering_notifier(move |state, api| {
            let (w, h) = weak
                .upgrade()
                .map(|c| {
                    let s = c.window().size();
                    (s.width, s.height)
                })
                .unwrap_or((0, 0));
            let mut fbo = 0;
            match state {
                RenderingState::RenderingSetup => r.setup(api),
                RenderingState::BeforeRendering => fbo = r.draw(w, h),
                RenderingState::RenderingTeardown => {
                    hook(&FrameInfo { state, gl: r.gl.as_ref(), width: w, height: h, fbo, video_drawn: r.video_drawn });
                    r.teardown();
                    return;
                }
                _ => {
                    if let Some(gl) = r.gl.as_ref() {
                        fbo = unsafe { gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) } as u32;
                    }
                }
            }
            hook(&FrameInfo { state, gl: r.gl.as_ref(), width: w, height: h, fbo, video_drawn: r.video_drawn });
        })
        .map_err(|e| PlayerError(format!("Slint rendering notifier: {e:?}")))
}

/// State shared with mpv's update callback (called on an mpv thread).
struct UpdateCtx {
    pending: AtomicBool,
    redraw: Box<dyn Fn() + Send + Sync>,
}

struct MpvRender {
    ctx: *mut ffi::mpv_render_context,
    update: *mut UpdateCtx,
}

struct Renderer<C: ComponentHandle + 'static> {
    core: Arc<Core>,
    weak: slint::Weak<C>,
    gl: Option<glow::Context>,
    mpv: Option<MpvRender>,
    video_drawn: bool,
}

/// Loader handed to mpv: forwards to Slint's `get_proc_address`. It is only valid during
/// `mpv_render_context_create`, which is the only time mpv resolves GL functions for the
/// OpenGL backend without hardware-decoding interop (we use `hwdec=auto-copy`).
unsafe extern "C" fn get_proc(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if ctx.is_null() || name.is_null() {
        return std::ptr::null_mut();
    }
    let f = &*(ctx as *const &dyn Fn(&CStr) -> *const c_void);
    f(CStr::from_ptr(name)) as *mut c_void
}

unsafe extern "C" fn on_update(ctx: *mut c_void) {
    // Must not call into mpv here. Coalesce: one redraw request until the next draw.
    let u = &*(ctx as *const UpdateCtx);
    if !u.pending.swap(true, Ordering::AcqRel) {
        (u.redraw)();
    }
}

impl<C: ComponentHandle + 'static> Renderer<C> {
    fn setup(&mut self, api: &GraphicsAPI) {
        let GraphicsAPI::NativeOpenGL { get_proc_address } = api else {
            eprintln!("iptviewer-player: Slint is not rendering with native OpenGL; video cannot be shown");
            return;
        };
        let gl = unsafe { glow::Context::from_loader_function_cstr(|s| get_proc_address(s)) };
        self.gl = Some(gl);

        let loader: &dyn Fn(&CStr) -> *const c_void = *get_proc_address;
        let mut init = ffi::mpv_opengl_init_params {
            get_proc_address: Some(get_proc),
            get_proc_address_ctx: &loader as *const _ as *mut c_void,
        };
        let mut advanced: i32 = 1;
        let mut params = [
            ffi::mpv_render_param { type_: ffi::MPV_RENDER_PARAM_API_TYPE, data: ffi::MPV_RENDER_API_TYPE_OPENGL.as_ptr() as *mut c_void },
            ffi::mpv_render_param { type_: ffi::MPV_RENDER_PARAM_OPENGL_INIT_PARAMS, data: &mut init as *mut _ as *mut c_void },
            ffi::mpv_render_param { type_: ffi::MPV_RENDER_PARAM_ADVANCED_CONTROL, data: &mut advanced as *mut _ as *mut c_void },
            ffi::mpv_render_param { type_: ffi::MPV_RENDER_PARAM_INVALID, data: std::ptr::null_mut() },
        ];
        let mut ctx: *mut ffi::mpv_render_context = std::ptr::null_mut();
        let rc = unsafe { (self.core.lib.render_context_create)(&mut ctx, self.core.handle, params.as_mut_ptr()) };
        if rc < 0 || ctx.is_null() {
            eprintln!("iptviewer-player: mpv_render_context_create failed: {}", mask_urls(&self.core.lib.error_text(rc), &[]));
            return;
        }
        let weak = self.weak.clone();
        let update = Box::into_raw(Box::new(UpdateCtx {
            pending: AtomicBool::new(false),
            redraw: Box::new(move || {
                let _ = weak.upgrade_in_event_loop(|c| c.window().request_redraw());
            }),
        }));
        unsafe { (self.core.lib.render_context_set_update_callback)(ctx, Some(on_update), update as *mut c_void) };
        self.mpv = Some(MpvRender { ctx, update });
    }

    /// Draws the current video frame; returns the framebuffer it drew into.
    fn draw(&mut self, w: u32, h: u32) -> u32 {
        let (Some(gl), Some(m)) = (self.gl.as_ref(), self.mpv.as_ref()) else { return 0 };
        unsafe { (*m.update).pending.store(false, Ordering::Release) };
        let flags = unsafe { (self.core.lib.render_context_update)(m.ctx) };
        if flags & ffi::MPV_RENDER_UPDATE_FRAME != 0 {
            self.video_drawn = true;
        }
        if w == 0 || h == 0 {
            return 0;
        }
        unsafe {
            let saved = GlState::save(gl);
            let mut fbo = ffi::mpv_opengl_fbo { fbo: saved.draw_fbo, w: w as i32, h: h as i32, internal_format: 0 };
            // The default framebuffer is bottom-up; mpv needs to flip for it.
            let mut flip: i32 = if saved.draw_fbo == 0 { 1 } else { 0 };
            let mut block: i32 = 0; // never stall the UI thread waiting for display time
            let mut params = [
                ffi::mpv_render_param { type_: ffi::MPV_RENDER_PARAM_OPENGL_FBO, data: &mut fbo as *mut _ as *mut c_void },
                ffi::mpv_render_param { type_: ffi::MPV_RENDER_PARAM_FLIP_Y, data: &mut flip as *mut _ as *mut c_void },
                ffi::mpv_render_param { type_: ffi::MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME, data: &mut block as *mut _ as *mut c_void },
                ffi::mpv_render_param { type_: ffi::MPV_RENDER_PARAM_INVALID, data: std::ptr::null_mut() },
            ];
            let rc = (self.core.lib.render_context_render)(m.ctx, params.as_mut_ptr());
            if rc < 0 {
                eprintln!("iptviewer-player: mpv_render_context_render: {}", mask_urls(&self.core.lib.error_text(rc), &[]));
            }
            saved.restore(gl);
            saved.draw_fbo as u32
        }
    }

    fn teardown(&mut self) {
        if let Some(m) = self.mpv.take() {
            unsafe {
                // Order matters: free the render context (GL current), then the callback data.
                (self.core.lib.render_context_free)(m.ctx);
                drop(Box::from_raw(m.update));
            }
        }
        self.gl = None;
    }
}

impl<C: ComponentHandle + 'static> Drop for Renderer<C> {
    fn drop(&mut self) {
        // Normally RenderingTeardown has already run. If not, freeing here without the GL
        // context current is still better than leaking a render context past the core.
        self.teardown();
    }
}

/// GL state Slint's renderer may rely on, saved around mpv's drawing. mpv documents that it
/// leaves GL in default state except viewport, scissor box, blend function, clear colour.
struct GlState {
    draw_fbo: i32,
    read_fbo: i32,
    viewport: [i32; 4],
    scissor: [i32; 4],
    clear: [f32; 4],
    blend_src_rgb: i32,
    blend_dst_rgb: i32,
    blend_src_a: i32,
    blend_dst_a: i32,
    enabled: [(u32, bool); 5],
    program: i32,
    array_buffer: i32,
    vertex_array: i32,
    active_texture: i32,
    texture_2d: i32,
    unpack_alignment: i32,
}

impl GlState {
    unsafe fn save(gl: &glow::Context) -> GlState {
        let mut viewport = [0; 4];
        gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
        let mut scissor = [0; 4];
        gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor);
        let mut clear = [0.0; 4];
        gl.get_parameter_f32_slice(glow::COLOR_CLEAR_VALUE, &mut clear);
        let caps = [glow::BLEND, glow::SCISSOR_TEST, glow::DEPTH_TEST, glow::STENCIL_TEST, glow::CULL_FACE];
        GlState {
            draw_fbo: gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING),
            read_fbo: gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING),
            viewport,
            scissor,
            clear,
            blend_src_rgb: gl.get_parameter_i32(glow::BLEND_SRC_RGB),
            blend_dst_rgb: gl.get_parameter_i32(glow::BLEND_DST_RGB),
            blend_src_a: gl.get_parameter_i32(glow::BLEND_SRC_ALPHA),
            blend_dst_a: gl.get_parameter_i32(glow::BLEND_DST_ALPHA),
            enabled: caps.map(|c| (c, gl.is_enabled(c))),
            program: gl.get_parameter_i32(glow::CURRENT_PROGRAM),
            array_buffer: gl.get_parameter_i32(glow::ARRAY_BUFFER_BINDING),
            vertex_array: gl.get_parameter_i32(glow::VERTEX_ARRAY_BINDING),
            active_texture: gl.get_parameter_i32(glow::ACTIVE_TEXTURE),
            texture_2d: gl.get_parameter_i32(glow::TEXTURE_BINDING_2D),
            unpack_alignment: gl.get_parameter_i32(glow::UNPACK_ALIGNMENT),
        }
    }

    unsafe fn restore(&self, gl: &glow::Context) {
        let nz = |v: i32| NonZeroU32::new(v as u32);
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, nz(self.draw_fbo).map(glow::NativeFramebuffer));
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, nz(self.read_fbo).map(glow::NativeFramebuffer));
        gl.viewport(self.viewport[0], self.viewport[1], self.viewport[2], self.viewport[3]);
        gl.scissor(self.scissor[0], self.scissor[1], self.scissor[2], self.scissor[3]);
        gl.clear_color(self.clear[0], self.clear[1], self.clear[2], self.clear[3]);
        gl.blend_func_separate(
            self.blend_src_rgb as u32,
            self.blend_dst_rgb as u32,
            self.blend_src_a as u32,
            self.blend_dst_a as u32,
        );
        for (cap, on) in self.enabled {
            if on {
                gl.enable(cap)
            } else {
                gl.disable(cap)
            }
        }
        gl.use_program(nz(self.program).map(glow::NativeProgram));
        gl.bind_buffer(glow::ARRAY_BUFFER, nz(self.array_buffer).map(glow::NativeBuffer));
        gl.bind_vertex_array(nz(self.vertex_array).map(glow::NativeVertexArray));
        gl.active_texture(self.active_texture as u32);
        gl.bind_texture(glow::TEXTURE_2D, nz(self.texture_2d).map(glow::NativeTexture));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, self.unpack_alignment);
    }
}
