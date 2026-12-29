//! Times scrolling the Movies grid in the real app: real window, graphics card and app code,
//! with 4,000 made-up movies from a provider on 127.0.0.1. The window sits far outside every
//! monitor and never takes the focus; nothing plays.
//!
//!     cargo run --release -p iptviewer --example scroll
//!
//! With `-- --no-pictures` no poster can be had, so every tile stays a coloured one.
//!
//! With `-- --live` it scrolls Live TV › All with 1,300 made-up channels instead, then goes
//! down it with the Down key.
//!
//! With `-- --picture <file.png>` it only saves a picture of the first screen.
//!
//! Three passes over the same 60 rows: down (posters arrive), up, and down again. The last
//! two only show posters already seen. "work" is one step's own time: the wheel turn, building
//! rows and drawing, up to the picture being handed over (not the wait for the monitor).

#[path = "../tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use iptviewer_app::app::{App, Inbox, Msg, Outside};
use iptviewer_app::paths::Paths;
use iptviewer_app::playback::MpvVideo;
use iptviewer_player::{Player, PlayerConfig};
use iptviewer_ui::{Api, Vm};
use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalPosition, RenderingState};

const ROWS: f32 = 60.0;
const PITCH: f32 = 388.5;
/// one step, in stage units
const STEP: f32 = 60.0;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// This process's private memory, in MB.
fn memory() -> u64 {
    let ask = format!("(Get-Process -Id {}).PrivateMemorySize64", std::process::id());
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ask]).output();
    out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok()).unwrap_or(0) / 1_048_576
}

/// Only the worst of a step's parts matter: its 95% and worst times.
fn part(name: &str, v: &mut [f64]) {
    v.sort_by(f64::total_cmp);
    if let Some(last) = v.len().checked_sub(1) {
        println!("    {name:<10} middle {:.2} ms, 95% {:.2}, worst {:.2}, all {:.0} ({} times)", v[last / 2], v[last * 95 / 100], v[last], v.iter().sum::<f64>(), v.len());
    }
}

fn report(name: &str, work: &mut [f64]) {
    work.sort_by(f64::total_cmp);
    let n = work.len();
    let at = |q: f64| work[((n - 1) as f64 * q) as usize];
    let late = |ms: f64| work.iter().filter(|w| **w > ms).count();
    println!(
        "{name:<22} {n} frames  work: middle {:.1} ms, 95% {:.1}, 99% {:.1}, worst {:.1}  | over 8.3 ms: {}, over 16.7 ms: {}  | memory {} MB",
        at(0.5), at(0.95), at(0.99), at(1.0), late(8.3), late(16.7), memory()
    );
}

#[derive(Default)]
struct Run {
    stage: usize,
    left: usize,
    started: Option<Instant>,
    drawn: bool,
    work: Vec<f64>,
    /// the parts of `work`: messages (arrived posters), the wheel turn, drawing
    drain: Vec<f64>,
    turn: Vec<f64>,
    draw: Vec<f64>,
    draw_from: Option<Instant>,
    wait_until: Option<Instant>,
}

fn main() {
    let server = Server::start();
    let live = std::env::args().any(|a| a == "--live");
    let bare = std::env::args().any(|a| a == "--no-pictures");
    server.set(|p| (p.many, p.no_pictures, p.channels) = (4000, bare, if live { 1300 } else { 0 }));
    iptviewer_player::backend_selector()
        .with_winit_window_attributes_hook(|a| {
            use slint::winit_030::winit;
            #[cfg(windows)]
            use winit::platform::windows::WindowAttributesExtWindows;
            let a = a.with_active(false).with_position(winit::dpi::PhysicalPosition::new(-30000, -30000));
            #[cfg(windows)]
            let a = a.with_skip_taskbar(true);
            a
        })
        .select()
        .unwrap();
    let dir = std::env::temp_dir().join(format!("iptviewer-scroll-{}", std::process::id()));
    let (inbox, rx) = Inbox::new(Arc::new(|| {
        // handled by the timer below, before each step
    }));
    let outside = Outside { secrets: Box::new(TestSecrets::default()), sources: T::no_sources(), matches: matches_sources(), grabber: None, files: Box::new(FakeFiles::default()), cloud: cloud_endpoints() };
    let mut app = App::new(Paths::at(dir.clone()).unwrap(), outside, inbox.clone(), rx).unwrap();
    app.screens.window().global::<Vm>().set_frameless(true);
    app.screens.use_transform_scaling();
    app.screens.set_video_underlay(true);
    let run = Rc::new(RefCell::new(Run::default()));
    let ib = inbox.clone();
    let player = Player::new(PlayerConfig::default(), move |e| ib.send(Msg::Player(e))).expect("libmpv");
    let r = run.clone();
    iptviewer_player::attach_video_with_hook(app.screens.window(), &player, move |f| {
        if matches!(f.state, RenderingState::BeforeRendering) {
            r.borrow_mut().draw_from = Some(Instant::now());
        }
        if matches!(f.state, RenderingState::AfterRendering) {
            let mut r = r.borrow_mut();
            if let Some(t) = r.draw_from.take() {
                r.draw.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            if let Some(t) = r.started.take() {
                r.work.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            r.drawn = true;
        }
    })
    .unwrap();
    app.set_video(Box::new(MpvVideo(player)));
    let win = app.screens.window().clone_strong();
    win.window().set_size(slint::PhysicalSize::new(3440, 1440));
    win.window().show().unwrap();
    let api = win.global::<Api>();
    api.set_login_name("Home".into());
    api.set_login_address(server.address().into());
    api.set_login_username(USER.into());
    api.set_login_password(PASS.into());
    app.screens.act("signin");
    APP.with(|a| *a.borrow_mut() = Some(app));

    let steps = (ROWS * PITCH / STEP) as usize;
    let began = Instant::now();
    let timer = slint::Timer::default();
    let r = run.clone();
    let again = run.clone();
    let mut picture = std::env::args().skip_while(|a| a != "--picture").nth(1);
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(1), move || {
        let t = Instant::now();
        with(|a| a.drain());
        let mut r = r.borrow_mut();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        if ms > 0.05 {
            r.drain.push(ms);
        }
        assert!(began.elapsed() < Duration::from_secs(75), "timed out at stage {}", r.stage);
        if r.wait_until.is_some_and(|t| Instant::now() < t) {
            return;
        }
        match r.stage {
            0 => {
                if with(|a| a.screen()).as_deref() != Some("home") {
                    return;
                }
                let at = win.window().position();
                assert!(at.x < -20000, "the window must stay off every monitor, it is at {at:?}");
                println!("window {:?} at {at:?}, scale {}", win.window().size(), win.window().scale_factor());
                let t = Instant::now();
                if live {
                    with(|a| a.screens.act("go:live"));
                    with(|a| a.screens.act("lcat:All"));
                } else {
                    with(|a| a.screens.act("go:movies"));
                }
                println!("opened in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
                r.stage = 1;
                r.left = steps;
                r.wait_until = Some(Instant::now() + Duration::from_secs(3));
                r.work.clear();
            }
            1 if picture.is_some() => {
                let Some(file) = picture.take() else { return };
                drop(r); // the drawing hook needs it
                let shot = win.window().take_snapshot().unwrap();
                image::RgbaImage::from_raw(shot.width(), shot.height(), shot.as_bytes().to_vec()).unwrap().save(&file).unwrap();
                println!("saved {file}");
                let _ = slint::quit_event_loop();
            }
            1..=4 if r.stage < 4 || live => {
                if !r.drawn {
                    win.window().request_redraw();
                    return;
                }
                if r.left == 0 {
                    let name = ["", if live { "down" } else { "down, posters arriving" }, "back up", "down again", "Down key"][r.stage];
                    report(name, &mut std::mem::take(&mut r.work));
                    part("messages", &mut std::mem::take(&mut r.drain));
                    part("turn", &mut std::mem::take(&mut r.turn));
                    part("draw", &mut std::mem::take(&mut r.draw));
                    r.stage += 1;
                    r.left = if r.stage == 4 { 200 } else { steps };
                    r.wait_until = Some(Instant::now() + Duration::from_secs(2));
                    return;
                }
                r.left -= 1;
                let key = r.stage == 4;
                let dir = if r.stage == 2 { 1.0 } else { -1.0 };
                r.drawn = false;
                let t = Instant::now();
                r.started = Some(t);
                drop(r);
                let s = win.window().size().to_logical(win.window().scale_factor());
                let k = (s.width / 1440.0).min(s.height / 1080.0);
                if key {
                    let text: slint::SharedString = slint::platform::Key::DownArrow.into();
                    win.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                    win.window().dispatch_event(WindowEvent::KeyReleased { text });
                } else {
                    let x = if live { 800.0 * k } else { s.width / 2.0 };
                    win.window().dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(x, s.height * 0.7), delta_x: 0.0, delta_y: dir * STEP * k });
                }
                again.borrow_mut().turn.push(t.elapsed().as_secs_f64() * 1000.0);
                win.window().request_redraw();
            }
            _ => {
                let _ = slint::quit_event_loop();
            }
        }
    });
    slint::run_event_loop().unwrap();
    APP.with(|a| a.borrow_mut().take());
    let _ = std::fs::remove_dir_all(dir);
}
