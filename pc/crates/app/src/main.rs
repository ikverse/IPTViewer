//! iptviewer.exe: opens the window and runs. The order matters (see the player's STATUS.md):
//! renderer → window → player → video attached → show → streams load later, on Play.

// no console window in the release build
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use iptviewer_app::app::{App, Inbox, Msg, Outside};
use iptviewer_app::art::{MpvGrabber, Sources};
use iptviewer_app::details::{Database, Places};
use iptviewer_app::log;
use iptviewer_app::paths::Paths;
use iptviewer_app::playback::MpvVideo;
use iptviewer_app::secrets::WindowsSecrets;
use iptviewer_player::{Player, PlayerConfig};
use slint::ComponentHandle;

/// libmpv-2.dll, compressed, packed in by build.rs (empty when the build had no DLL).
static PACKED_MPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libmpv-2.dll.deflate"));

/// The title database, packed in by build.rs (empty in a build that is not a release).
static TITLES_LIST: &str = include_str!(concat!(env!("OUT_DIR"), "/files.json"));
static TITLES_WIKIDATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wikidata.gz"));
static TITLES_TVMAZE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tvmaze.gz"));

thread_local! {
    static APP: RefCell<Option<Rc<RefCell<App>>>> = const { RefCell::new(None) };
}

/// Runs on the UI thread whenever a message is waiting.
fn drain() {
    APP.with(|a| {
        if let Some(app) = a.borrow().as_ref() {
            if let Ok(mut app) = app.try_borrow_mut() {
                app.drain();
            }
        }
    });
}

fn main() {
    if let Err(e) = run() {
        log::line(&format!("could not start: {e}"));
        eprintln!("IPTViewer could not start: {}", log::mask(&e));
        std::process::exit(1);
    }
}

/// Lets go of the app, and with it the player, when `run` ends. Left to the end of the
/// program, Windows has already stopped the player's own thread by then, and waiting for it
/// crashed the app at every close (up to 1.1.1).
struct CloseApp;

impl Drop for CloseApp {
    fn drop(&mut self) {
        let app = APP.with(|a| a.borrow_mut().take());
        drop(app);
    }
}

fn run() -> Result<(), String> {
    let _close = CloseApp;
    let paths = Paths::default_location().map_err(|e| format!("data folder: {e}"))?;
    log::init_file(paths.log());
    log::line(&format!("IPTViewer {} starting", env!("CARGO_PKG_VERSION")));
    // the exe an update replaced (src/update.rs)
    iptviewer_app::update::clean_up();

    // 0. the video player's DLL, unpacked from inside this exe the first time
    let mpv_len = env!("IPTVIEWER_MPV_LEN").parse().unwrap_or(0);
    match iptviewer_app::mpv_unpack::unpack_into(&paths.root, PACKED_MPV, env!("IPTVIEWER_MPV_KEY"), mpv_len) {
        Ok(Some(dll)) => iptviewer_player::set_unpacked_dll(dll),
        Ok(None) => {}
        Err(e) => log::line(&format!("could not unpack libmpv: {e}")),
    }

    // 1. the renderer the video underlay needs: winit + FemtoVG + OpenGL
    iptviewer_player::select_backend().map_err(|e| format!("renderer: {e}"))?;

    // 2. the window (inside App), on the saved providers
    let wake = Arc::new(|| {
        let _ = slint::invoke_from_event_loop(drain);
    });
    let (inbox, rx) = Inbox::new(wake);
    let outside = Outside { secrets: Box::new(WindowsSecrets::new()), sources: Sources::default(), matches: Default::default(), grabber: Some(Arc::new(MpvGrabber)), files: Box::new(iptviewer_app::files::WindowsDialogs), cloud: Default::default() };
    let mut app = App::new(paths, outside, inbox.clone(), rx)?;
    if !TITLES_LIST.is_empty() {
        app.set_details(Places::real(Database { list: TITLES_LIST.into(), wikidata: TITLES_WIKIDATA.into(), tvmaze: TITLES_TVMAZE.into() }));
    }
    let screens = app.screens.clone();
    // no Windows title bar: the app draws its own minimise, maximise and close
    screens.window().global::<iptviewer_ui::Vm>().set_frameless(true);
    screens.use_transform_scaling();
    screens.set_video_underlay(true);
    iptviewer_app::touch::listen(&screens);

    // 3. the player, 4. its video under the window
    let ib = inbox.clone();
    let config = PlayerConfig { volume: 80, ..PlayerConfig::default() };
    match Player::new(config, move |ev| ib.send(Msg::Player(ev))) {
        Ok(player) => {
            iptviewer_player::attach_video(screens.window(), &player).map_err(|e| format!("video: {}", log::mask(&e.0)))?;
            app.set_video(Box::new(MpvVideo(player)));
            APP.with(|a| *a.borrow_mut() = Some(Rc::new(RefCell::new(app))));
        }
        Err(e) => {
            // the screens still work; Play then shows "This stream isn't playing"
            log::line(&format!("player: {}", log::mask(&e.0)));
            APP.with(|a| *a.borrow_mut() = Some(Rc::new(RefCell::new(app))));
        }
    }

    // the clock and the daily refresh check
    let tick = slint::Timer::default();
    let ib = inbox.clone();
    tick.start(slint::TimerMode::Repeated, Duration::from_secs(30), move || ib.send(Msg::Tick));

    // 5. show; streams load when the viewer presses Play
    screens.window().window().set_size(slint::LogicalSize::new(1280.0, 720.0));
    screens.window().show().map_err(|e| format!("show: {e}"))?;
    drain(); // anything queued while starting (e.g. the first sync)
    slint::run_event_loop().map_err(|e| format!("event loop: {e}"))?;
    // Restart to update: the new exe is in this one's place now
    let restart = APP.with(|a| a.borrow().as_ref().and_then(|a| a.try_borrow().ok().and_then(|a| a.restart_wanted())));
    if let Some(exe) = restart {
        match std::process::Command::new(exe).spawn() {
            Ok(_) => log::line("closed for the update; the new version is starting"),
            Err(e) => log::line(&format!("update: could not start the new version: {e}")),
        }
        return Ok(());
    }
    log::line("closed");
    Ok(())
}
