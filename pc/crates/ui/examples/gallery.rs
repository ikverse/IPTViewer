//! The screens in a normal window on the sample data, for trying them by hand: arrows,
//! Enter, Esc or Backspace, the mouse, and the player keys. It uses what the joined app
//! uses: winit + FemtoVG + OpenGL (as `iptviewer_player::select_backend()` does), with the
//! stage scaled by transform-scale.
//!
//!     cargo run --example gallery [screen] [--video-underlay]
//!
//! `screen`: home (default), live, movies, series, search, settings, mylist, login,
//! sync, expired, or `player`, which opens a live channel.
//!
//! `--video-underlay`: before Slint draws each frame, the GL framebuffer is filled with a
//! colour that changes every frame, standing in for mpv's picture. With the underlay on, the
//! player's video area must show that colour through.

use iptviewer_ui::Screens;
use slint::{ComponentHandle, GraphicsAPI, RenderingState};
use std::ffi::{c_void, CStr};

type ClearColor = unsafe extern "system" fn(f32, f32, f32, f32);
type Clear = unsafe extern "system" fn(u32);
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

fn main() -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("femtovg".into()).require_opengl().select()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let underlay = args.iter().any(|a| a == "--video-underlay");
    let screen = args.iter().find(|a| !a.starts_with("--")).cloned();

    let screens = Screens::new()?;
    screens.use_transform_scaling();
    match screen.as_deref() {
        Some("player") => {
            let st = screens.with(|c| c.cat.stations[0].id.clone());
            screens.act(&format!("play:{st}"));
        }
        Some(s) => screens.with(|c| c.go(s, None, false)),
        None => {}
    }
    if underlay {
        screens.set_video_underlay(true);
        let mut gl: Option<(ClearColor, Clear)> = None;
        let mut frame = 0u32;
        let w = screens.window().as_weak();
        screens
            .window()
            .window()
            .set_rendering_notifier(move |state, api| match (state, api) {
                (RenderingState::RenderingSetup, GraphicsAPI::NativeOpenGL { get_proc_address }) => {
                    let get = |name: &CStr| get_proc_address(name) as *const c_void;
                    let (cc, c) = (get(c"glClearColor"), get(c"glClear"));
                    if !cc.is_null() && !c.is_null() {
                        // SAFETY: the addresses come from the window's own GL context for these
                        // two functions, whose signatures are fixed by the OpenGL spec.
                        gl = Some(unsafe { (std::mem::transmute::<*const c_void, ClearColor>(cc), std::mem::transmute::<*const c_void, Clear>(c)) });
                    }
                }
                (RenderingState::BeforeRendering, _) => {
                    if let Some((clear_color, clear)) = gl {
                        frame = frame.wrapping_add(1);
                        let t = (frame % 240) as f32 / 240.0;
                        // SAFETY: called by Slint with the window's GL context current.
                        unsafe {
                            clear_color(0.1 + 0.6 * t, 0.2, 0.7 - 0.6 * t, 1.0);
                            clear(GL_COLOR_BUFFER_BIT);
                        }
                        if let Some(w) = w.upgrade() {
                            w.window().request_redraw(); // keep the pattern moving
                        }
                    }
                }
                _ => {}
            })
            .map_err(|e| slint::PlatformError::Other(format!("rendering notifier: {e}")))?;
    }
    screens.window().window().set_size(slint::LogicalSize::new(1280.0, 720.0));
    screens.window().run()
}
