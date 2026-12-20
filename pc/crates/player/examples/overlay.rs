//! Proves the layering: a Slint window plays a video with a Slint text label and a button
//! drawn over it.
//!
//! Test stream (public, used by HLS players for testing): Mux's "Big Buck Bunny" HLS
//! stream, https://test-streams.mux.dev/x36xhzz/x36xhzz.m3u8 . Pass another URL as the
//! first argument to try something else.
//!
//! Normal run (shows a window):
//!     cargo run --example overlay
//! Proof run (no sound; writes proof/composited.png and proof/frame.png, prints
//! measurements, exits 0 on success):
//!     cargo run --example overlay -- --proof
//! WARNING: in proof mode the window is *asked* to be hidden (winit attribute), but Slint's
//! `show()` makes it visible anyway: checked with Win32 IsWindowVisible = true during a run.
//! So `--proof` alone DOES put a window on screen for a few seconds. `--offscreen` places it
//! far outside every monitor, without a taskbar button and without taking focus; that mode
//! has not been run yet (see STATUS.md).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use iptviewer_player::glow::{self, HasContext};
use iptviewer_player::{
    attach_video_with_hook, backend_selector, mask_urls, FrameInfo, Player, PlayerConfig, PlayerEvent,
};
use slint::RenderingState;

const DEFAULT_URL: &str = "https://test-streams.mux.dev/x36xhzz/x36xhzz.m3u8";

slint::slint! {
    #[edition = "1.19"]
    import { Button } from "std-widgets.slint";
    export component Overlay inherits Window {
        in property <string> status: "Loading…";
        callback toggle();
        width: 960px;
        height: 540px;
        title: "IPTViewer player overlay test";
        // Coral label at top left (#FF5A3C, the brand colour), drawn by Slint over the video.
        label := Rectangle {
            x: 24px; y: 24px; width: 420px; height: 64px;
            background: #FF5A3C;
            border-radius: 12px;
            Text {
                text: "Slint text over mpv video";
                color: #F4F2EE;
                font-size: 26px;
                font-weight: 800;
                vertical-alignment: center;
                horizontal-alignment: center;
            }
        }
        Text {
            x: 24px; y: 100px;
            text: root.status;
            color: #F4F2EE;
            font-size: 18px;
        }
        Button {
            x: parent.width - self.width - 24px;
            y: parent.height - self.height - 24px;
            text: "Pause / Play";
            clicked => { root.toggle(); }
        }
    }
}

#[derive(Default)]
struct Proof {
    done: bool,
    report: Vec<String>,
    ok: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let proof_mode = args.iter().any(|a| a == "--proof");
    let offscreen = args.iter().any(|a| a == "--offscreen");
    let url = args.iter().find(|a| !a.starts_with("--")).cloned().unwrap_or_else(|| DEFAULT_URL.to_string());
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("proof");
    let started = Instant::now();
    let log = move |s: &str| println!("[{:6.2}s] {s}", started.elapsed().as_secs_f64());

    let mut selector = backend_selector();
    if proof_mode {
        selector = selector.with_winit_window_attributes_hook(move |a| {
            use slint::winit_030::winit;
            #[cfg(windows)]
            use winit::platform::windows::WindowAttributesExtWindows;
            let a = a.with_active(false);
            #[cfg(windows)]
            let a = a.with_skip_taskbar(true);
            if offscreen {
                a.with_position(winit::dpi::PhysicalPosition::new(-30000, -30000))
            } else {
                a.with_visible(false)
            }
        });
    }
    selector.select().expect("select Slint backend winit + femtovg (OpenGL)");

    let ui = Overlay::new().expect("create window");
    let mut cfg = PlayerConfig::default();
    if proof_mode {
        // No sound during automated checks.
        cfg.extra_options.push(("ao".into(), "null".into()));
    }
    let (player, events) = Player::with_channel(cfg).expect("create player");
    let player = Rc::new(player);
    log(&format!(
        "libmpv loaded from {} (client API {}.{})",
        player.library_path().display(),
        player.api_version().0,
        player.api_version().1
    ));

    {
        let p = player.clone();
        ui.on_toggle(move || {
            let _ = if p.is_paused() { p.play() } else { p.pause() };
        });
    }

    let proof = Rc::new(RefCell::new(Proof::default()));
    let frames_after_setup = Rc::new(RefCell::new(0u64));
    {
        let player = player.clone();
        let url = url.clone();
        let proof = proof.clone();
        let out_dir = out_dir.clone();
        let frames = frames_after_setup.clone();
        attach_video_with_hook(&ui, &player.clone(), move |f: &FrameInfo| match f.state {
            RenderingState::RenderingSetup => {
                log(&format!("rendering set up; loading {}", mask_urls(&url, &[])));
                if let Err(e) = player.load(&url, 0.0) {
                    log(&format!("load failed: {e}"));
                }
            }
            RenderingState::AfterRendering => {
                *frames.borrow_mut() += 1;
                let mut p = proof.borrow_mut();
                if proof_mode && !p.done && f.video_drawn && player.position() > 3.0 {
                    p.done = true;
                    let gl = f.gl.expect("gl");
                    match capture(gl, f, &out_dir.join("composited.png")) {
                        Ok(lines) => {
                            p.report.extend(lines);
                            p.ok = true;
                        }
                        Err(e) => p.report.push(format!("capture failed: {e}")),
                    }
                    let _ = player.save_frame(out_dir.join("frame.png"));
                }
            }
            _ => {}
        })
        .expect("attach video");
    }

    // Events arrive on the player's thread; read them on the UI thread with a timer.
    let timer = slint::Timer::default();
    {
        let weak = ui.as_weak();
        let proof = proof.clone();
        let frames = frames_after_setup.clone();
        timer.start(slint::TimerMode::Repeated, Duration::from_millis(50), move || {
            for ev in events.try_iter() {
                match &ev {
                    PlayerEvent::Position(p) => {
                        if let Some(ui) = weak.upgrade() {
                            ui.set_status(format!("{p:.1} s").into());
                        }
                        if (p.fract() < 0.26) && (*p as u64) % 2 == 0 {
                            log(&format!("{ev:?}  (Slint frames so far: {})", frames.borrow()));
                        }
                    }
                    PlayerEvent::FrameSaved(r) => {
                        log(&format!("{ev:?}"));
                        let mut pr = proof.borrow_mut();
                        match r {
                            Ok(path) => pr.report.push(format!("save_frame wrote {}", path.display())),
                            Err(e) => {
                                pr.report.push(format!("save_frame failed: {e}"));
                                pr.ok = false;
                            }
                        }
                        if proof_mode {
                            let _ = slint::quit_event_loop();
                        }
                    }
                    other => log(&format!("{other:?}")),
                }
            }
            if proof_mode && started.elapsed() > Duration::from_secs(60) {
                log("timed out after 60 s");
                let _ = slint::quit_event_loop();
            }
        });
    }

    if proof_mode {
        std::fs::create_dir_all(&out_dir).expect("create proof dir");
    }
    ui.show().expect("show window");
    slint::run_event_loop_until_quit().expect("event loop");
    let _ = ui.hide();

    let p = proof.borrow();
    if proof_mode {
        log(&format!("Slint frames rendered: {}", frames_after_setup.borrow()));
        for l in &p.report {
            println!("PROOF: {l}");
        }
        println!("PROOF RESULT: {}", if p.ok { "captured" } else { "FAILED" });
        drop(p);
        drop(ui); // window teardown frees the render context first
        drop(player);
        std::process::exit(if proof.borrow().ok { 0 } else { 1 });
    }
}

/// Reads back the finished frame (video + Slint items) before it is presented, saves it as
/// PNG and returns measurements of the video area and the Slint label.
fn capture(gl: &glow::Context, f: &FrameInfo, path: &std::path::Path) -> Result<Vec<String>, String> {
    let (w, h) = (f.width as usize, f.height as usize);
    if w == 0 || h == 0 {
        return Err("zero-sized framebuffer".into());
    }
    let mut buf = vec![0u8; w * h * 4];
    unsafe {
        gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        gl.read_pixels(0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut buf)));
        let err = gl.get_error();
        if err != glow::NO_ERROR {
            return Err(format!("glReadPixels error 0x{err:x}"));
        }
    }
    // GL rows are bottom-up when reading the default framebuffer.
    let bottom_up = f.fbo == 0;
    let mut img = vec![0u8; w * h * 4];
    for y in 0..h {
        let src = if bottom_up { h - 1 - y } else { y };
        img[y * w * 4..(y + 1) * w * 4].copy_from_slice(&buf[src * w * 4..(src + 1) * w * 4]);
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(&img)).map_err(|e| e.to_string())?;

    let px = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        (img[i], img[i + 1], img[i + 2])
    };
    // Video area: the middle of the window, away from the label and the button.
    let (mut sum, mut n, mut distinct) = (0u64, 0u64, std::collections::HashSet::new());
    for y in (h * 35 / 100..h * 75 / 100).step_by(4) {
        for x in (w * 20 / 100..w * 80 / 100).step_by(4) {
            let (r, g, b) = px(x, y);
            sum += r as u64 + g as u64 + b as u64;
            n += 1;
            distinct.insert((r >> 3, g >> 3, b >> 3));
        }
    }
    // Inside the coral label (scale = physical / logical width 960).
    let scale = w as f64 / 960.0;
    let (lx, ly) = ((30.0 * scale) as usize, (30.0 * scale) as usize);
    let label = px(lx, ly);
    Ok(vec![
        format!("framebuffer {w}x{h}, Slint target fbo {}", f.fbo),
        format!("wrote {}", path.display()),
        format!(
            "video area: mean brightness {:.1} of 255, {} distinct colours (black/blank would be ~0 and 1)",
            sum as f64 / (n as f64 * 3.0),
            distinct.len()
        ),
        format!("pixel inside Slint label at ({lx},{ly}) = #{:02X}{:02X}{:02X} (expected near #FF5A3C)", label.0, label.1, label.2),
    ])
}
