//! IPTViewer Installer for Windows: puts IPTViewer on an LG TV (webOS).
//!
//! The screens are in ui/installer.slint; the work (finding the TV, its key, SSH, the install,
//! the developer-mode time) is in installer/core/src/lg.rs. Every slow step runs on its own
//! thread and reports back to the window. Each TV's key is kept, unlocked, in
//! %APPDATA%\IPTViewer Installer\lg. The passphrase typed here is used once to unlock that key
//! and is not kept.

// no console window in the release build
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use iptviewer_installer_core::lg::{self, APP_ID, Error, Keys, Kind, Tv as LgTv};
use slint::{ComponentHandle, ModelRc, VecModel, Weak};

slint::include_modules!();

/// The TV app (lg/dist/IPTViewer-LG.ipk at build time).
static IPK: &[u8] = include_bytes!(env!("IPTVIEWER_IPK"));

const WELCOME: i32 = 0;
const DEVMODE: i32 = 1;
const FIND: i32 = 2;
const PASSPHRASE: i32 = 3;
const INSTALLING: i32 = 4;
const DONE: i32 = 5;
const PROBLEM: i32 = 6;
/// A TV this PC already has the key of.
const KNOWN: i32 = 7;

const LG_DEVELOPER_SITE: &str = "https://webostv.developer.lge.com/";

/// What "Try again" repeats.
#[derive(Clone, Copy, PartialEq)]
enum Again {
    Connect,
    Passphrase,
    Install,
    RemoveAndInstall,
    Launch,
    Extend,
}

#[derive(Default)]
struct State {
    tv_ip: String,
    tv_name: String,
    /// The TVs of the last search: (address, name).
    found: Vec<(String, String)>,
    again: Option<Again>,
    /// The screen a problem with opening the app or extending goes back to.
    came_from: i32,
}

#[derive(Clone)]
struct Ctx {
    ui: Weak<AppWindow>,
    st: Arc<Mutex<State>>,
    keys: Arc<Keys>,
}

impl Ctx {
    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `f` on the window's thread.
    fn ui(&self, f: impl FnOnce(&AppWindow) + Send + 'static) {
        self.ui.upgrade_in_event_loop(move |w| f(&w)).ok();
    }

    fn screen(&self, n: i32) {
        self.ui(move |w| w.set_screen(n));
    }

    /// The TV being worked on, with its saved key.
    fn tv(&self) -> LgTv {
        let ip = self.st().tv_ip.clone();
        LgTv::new(&ip, self.keys.path(&ip))
    }

    fn problem(&self, err: &Error, again: Again) {
        self.st().again = Some(again);
        let (title, text, can_remove) = explain(err);
        let detail = err.detail.clone();
        let back = match again {
            Again::Launch | Again::Extend => "Back",
            _ => "Pick another TV",
        };
        self.ui(move |w| {
            w.set_connecting(false);
            w.set_passphrase_busy(false);
            w.set_extending(false);
            w.set_problem_title(title.into());
            w.set_problem_text(text.into());
            w.set_problem_detail(detail.into());
            w.set_problem_can_remove(can_remove);
            w.set_problem_back_label(back.into());
            w.set_screen(PROBLEM);
        });
    }
}

/// Plain words for each kind of problem: (title, what to do, offer to remove the old copy).
fn explain(err: &Error) -> (String, String, bool) {
    match err.kind {
        Kind::TvNotReachable => (
            "The TV did not answer".into(),
            "Check that the TV is on and on the same Wi-Fi as this PC, then try again.".into(),
            false,
        ),
        Kind::DevModeOff => (
            "Developer Mode is off on the TV".into(),
            "Check that the TV is on and on the same Wi-Fi as this PC. Then open the Developer Mode app on the TV and switch \
             Dev Mode Status on (the TV restarts). If it was on before, its time ran out: sign in again in that app, switch it \
             on, and install IPTViewer again."
                .into(),
            false,
        ),
        Kind::KeyServerOff => (
            "The TV's Key Server is off".into(),
            "On the TV, open the Developer Mode app and switch Key Server on. Leave that app open, then try again.".into(),
            false,
        ),
        Kind::WrongPassphrase => (
            "That passphrase did not unlock the TV's key".into(),
            "Look at the Developer Mode app on the TV again and type all 6 characters of its Passphrase as shown: capital \
             letters matter."
                .into(),
            false,
        ),
        Kind::KeyRefused => (
            "The TV did not accept this PC's key".into(),
            "Developer Mode was set up again on the TV, which makes a new key. Open the Developer Mode app on the TV, switch \
             Key Server on, then try again and type the Passphrase it shows."
                .into(),
            false,
        ),
        Kind::KeyFileUnsafe => (
            "Windows will not use the saved key".into(),
            "Windows' ssh refuses a key file that other users of this PC can read. Delete the folder \
             %APPDATA%\\IPTViewer Installer\\lg, try again and type the TV's Passphrase once more. If it keeps happening, your \
             AppData folder is shared with other users of this PC: stop sharing it."
                .into(),
            false,
        ),
        Kind::NoSsh => (
            "Windows' OpenSSH Client is missing".into(),
            "The installer talks to the TV with Windows' own ssh. Add it: open Windows Settings, search for \"Optional \
             features\", choose to add a feature, pick OpenSSH Client and install it. Then try again."
                .into(),
            false,
        ),
        Kind::NoSpace => (
            "The TV has no room for the app".into(),
            "Remove an app or two from the TV, then try again.".into(),
            false,
        ),
        Kind::InstallRefused => (
            "The TV did not install the app".into(),
            "Restart the TV and try again. If IPTViewer is already on it from an earlier install, removing the old one \
             often helps (that clears its saved sign-in and watch positions)."
                .into(),
            true,
        ),
        Kind::LaunchRefused => (
            "The TV did not open IPTViewer".into(),
            "Open it with the remote: it is among the TV's apps.".into(),
            false,
        ),
        Kind::SessionRefused => (
            "Developer mode was not extended".into(),
            "LG did not accept this TV's developer-mode session. On the TV, open the Developer Mode app and press EXTEND \
             there. If its time has run out, sign in again in that app and switch Dev Mode Status on."
                .into(),
            false,
        ),
        Kind::Network => (
            "No connection to LG".into(),
            "Extending developer mode asks LG's site, which needs the internet. Check this PC's connection and try again.".into(),
            false,
        ),
        Kind::BadFile => (
            "A saved file is damaged".into(),
            "Try again. If it keeps happening, delete the folder %APPDATA%\\IPTViewer Installer\\lg and type the TV's \
             Passphrase again."
                .into(),
            false,
        ),
        Kind::Other => ("Something went wrong".into(), "Try again.".into(), false),
    }
}

fn keys_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("IPTViewer Installer").join("lg")
}

/// "about 49 hours", "about 41 days".
fn time_left(secs: u64) -> String {
    let hours = secs / 3600;
    match hours {
        0 => "less than an hour".into(),
        1 => "about 1 hour".into(),
        2..=71 => format!("about {hours} hours"),
        _ => format!("about {} days", hours / 24),
    }
}

fn session_line(left: Option<u64>, extended: bool) -> String {
    match (left, extended) {
        (Some(s), false) => format!("Developer mode on this TV runs for {} more.", time_left(s)),
        (Some(s), true) => format!("Extended: developer mode on this TV now runs for {} more.", time_left(s)),
        (None, true) => "Extended: developer mode on this TV has its full time again.".into(),
        (None, false) => String::new(),
    }
}

fn status_of(t: &lg::TvInfo, has_key: bool) -> (String, bool) {
    if !t.developer_mode {
        ("Developer mode is off".into(), false)
    } else if has_key || t.key_server {
        ("Ready".into(), true)
    } else {
        ("Key Server is off".into(), false)
    }
}

fn search(ctx: &Ctx) {
    ctx.ui(|w| {
        w.set_searching(true);
        w.set_search_progress(0.0);
        w.set_tvs(ModelRc::new(VecModel::from(Vec::<Tv>::new())));
    });
    let c = ctx.clone();
    std::thread::spawn(move || {
        let ui = c.ui.clone();
        let found = lg::discover(move |n, total| {
            if n % 8 == 0 || n == total {
                let p = n as f32 / total.max(1) as f32;
                ui.upgrade_in_event_loop(move |w| w.set_search_progress(p)).ok();
            }
        });
        c.st().found = found.iter().map(|t| (t.ip.clone(), t.name.clone())).collect();
        let rows: Vec<(String, String, String, String, bool)> = found
            .iter()
            .map(|t| {
                let (status, ready) = status_of(t, c.keys.has(&t.ip));
                (t.name.clone(), t.model.clone(), t.ip.clone(), status, ready)
            })
            .collect();
        c.ui(move |w| {
            let tvs: Vec<Tv> = rows
                .into_iter()
                .map(|(name, model, ip, status, ready)| Tv { name: name.into(), model: model.into(), ip: ip.into(), status: status.into(), ready })
                .collect();
            w.set_tvs(ModelRc::new(VecModel::from(tvs)));
            w.set_searching(false);
        });
    });
}

/// Checks the TV, then goes to the passphrase, or straight on when this PC has its key.
fn connect(ctx: &Ctx, ip: String) {
    let ip = ip.trim().to_string();
    if ip.is_empty() {
        return;
    }
    ctx.ui(|w| w.set_connecting(true));
    let c = ctx.clone();
    std::thread::spawn(move || {
        let name = {
            let mut st = c.st();
            let name = st.found.iter().find(|(i, n)| *i == ip && !n.is_empty()).map(|(_, n)| n.clone()).unwrap_or_else(|| format!("the TV at {ip}"));
            st.tv_ip = ip.clone();
            st.tv_name = name.clone();
            name
        };
        c.ui(move |w| w.set_tv_name(name.into()));

        let info = lg::probe(&ip);
        if !info.developer_mode {
            return c.problem(&Error::new(Kind::DevModeOff, format!("nothing answers on {ip} port {}", lg::SSH_PORT)), Again::Connect);
        }
        let mut renewed = false;
        if c.keys.has(&ip) {
            match c.tv().check() {
                Ok(()) => {
                    c.ui(|w| {
                        w.set_connecting(false);
                        w.set_session_line("".into());
                        w.set_extending(false);
                        w.set_screen(KNOWN);
                    });
                    return read_session(&c);
                }
                // the TV made a new key since: forget the old one and ask for the new passphrase
                Err(e) if matches!(e.kind, Kind::KeyRefused | Kind::BadFile) => {
                    c.keys.forget(&ip);
                    renewed = true;
                }
                Err(e) => return c.problem(&e, Again::Connect),
            }
        }
        if !info.key_server {
            let kind = if renewed { Kind::KeyRefused } else { Kind::KeyServerOff };
            return c.problem(&Error::new(kind, format!("nothing answers on {ip} port {}", lg::KEY_PORT)), Again::Connect);
        }
        c.ui(move |w| {
            w.set_connecting(false);
            w.set_key_renewed(renewed);
            w.set_passphrase("".into());
            w.set_passphrase_wrong(false);
            w.set_passphrase_busy(false);
            w.set_screen(PASSPHRASE);
        });
    });
}

/// Gets the TV's key with the typed passphrase, then installs.
fn use_passphrase(ctx: &Ctx, passphrase: String) {
    let passphrase = passphrase.trim().to_string();
    if passphrase.is_empty() {
        return;
    }
    ctx.ui(|w| {
        w.set_passphrase_wrong(false);
        w.set_passphrase_busy(true);
    });
    let c = ctx.clone();
    std::thread::spawn(move || {
        let ip = c.st().tv_ip.clone();
        let fetched = c.keys.fetch(&ip, &passphrase);
        drop(passphrase);
        match fetched {
            Ok(_) => {}
            Err(e) if e.kind == Kind::WrongPassphrase => {
                return c.ui(|w| {
                    w.set_passphrase_busy(false);
                    w.set_passphrase_wrong(true);
                });
            }
            Err(e) => return c.problem(&e, Again::Passphrase),
        }
        if let Err(e) = c.tv().check() {
            if e.kind == Kind::KeyRefused {
                c.keys.forget(&ip);
            }
            return c.problem(&e, Again::Passphrase);
        }
        c.ui(|w| {
            w.set_passphrase("".into());
            w.set_passphrase_busy(false);
        });
        install(&c, false);
    });
}

fn open_browser(url: &str) {
    std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn().ok();
}

fn progress(ctx: &Ctx, value: f32, text: String) {
    ctx.ui(move |w| {
        w.set_progress(value);
        w.set_progress_text(text.into());
    });
}

/// Sends the app to the TV and installs it. Called on a worker thread.
fn install(ctx: &Ctx, remove_first: bool) {
    let again = if remove_first { Again::RemoveAndInstall } else { Again::Install };
    ctx.ui(|w| {
        w.set_progress(0.0);
        w.set_progress_text("Connecting to the TV".into());
        w.set_screen(INSTALLING);
    });
    let tv = ctx.tv();
    if remove_first {
        progress(ctx, 0.04, "Removing the old IPTViewer".into());
        if let Err(e) = tv.remove(APP_ID) {
            return ctx.problem(&e, again);
        }
    }
    let c = ctx.clone();
    let mut last = -1i32;
    let result = tv.install(APP_ID, IPK, move |step| {
        let (value, text, key) = match step {
            lg::Step::Sending(f) => (0.08 + 0.62 * f, format!("Sending the app to the TV ({}%)", (f * 100.0) as i32), (f * 100.0) as i32),
            lg::Step::Installing => (0.8, "The TV is installing it".to_string(), 1000),
        };
        if key != last {
            last = key;
            progress(&c, value, text);
        }
    });
    match result {
        Ok(()) => {
            ctx.ui(|w| {
                w.set_progress(1.0);
                w.set_session_line("".into());
                w.set_extending(false);
                w.set_screen(DONE);
            });
            read_session(ctx);
        }
        Err(e) => ctx.problem(&e, again),
    }
}

/// Reads how long developer mode still runs and shows it. Quiet when it cannot be read (no
/// internet, or LG's site does not say): the line just stays empty.
fn read_session(ctx: &Ctx) {
    let c = ctx.clone();
    std::thread::spawn(move || {
        let tv = c.tv();
        let Ok(Some(left)) = tv.session_token().and_then(|t| lg::session_left(&t)) else { return };
        let ip = tv.ip.clone();
        let line = session_line(Some(left), false);
        // not over a newer line, and not for another TV picked meanwhile
        if c.st().tv_ip == ip {
            c.ui(move |w| {
                if w.get_session_line().is_empty() {
                    w.set_session_line(line.into());
                }
            });
        }
    });
}

/// Asks LG to give the TV's developer mode its full time again.
fn extend(ctx: &Ctx, came_from: i32) {
    ctx.st().came_from = came_from;
    ctx.ui(|w| w.set_extending(true));
    let c = ctx.clone();
    std::thread::spawn(move || {
        match c.tv().session_token().and_then(|t| lg::extend_session(&t)) {
            Ok(left) => {
                let line = session_line(left, true);
                c.ui(move |w| {
                    w.set_session_line(line.into());
                    w.set_extending(false);
                });
            }
            Err(e) => c.problem(&e, Again::Extend),
        }
    });
}

fn launch(ctx: &Ctx) {
    ctx.st().came_from = DONE;
    let c = ctx.clone();
    std::thread::spawn(move || {
        if let Err(e) = c.tv().launch(APP_ID) {
            c.problem(&e, Again::Launch);
        }
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let w = AppWindow::new()?;
    w.set_version(format!("IPTViewer Installer for LG TV {}", env!("CARGO_PKG_VERSION")).into());
    let ctx = Ctx { ui: w.as_weak(), st: Arc::new(Mutex::new(State::default())), keys: Arc::new(Keys::new(keys_dir())) };

    let c = ctx.clone();
    w.on_begin(move || c.screen(DEVMODE));
    w.on_open_lg_site(|| open_browser(LG_DEVELOPER_SITE));
    let c = ctx.clone();
    w.on_devmode_done(move || {
        c.screen(FIND);
        search(&c);
    });
    let c = ctx.clone();
    w.on_search(move || search(&c));
    let c = ctx.clone();
    w.on_pick(move |ip| connect(&c, ip.to_string()));
    let c = ctx.clone();
    let weak = w.as_weak();
    w.on_connect_typed(move || {
        if let Some(w) = weak.upgrade() {
            connect(&c, w.get_typed_ip().to_string());
        }
    });
    let c = ctx.clone();
    let weak = w.as_weak();
    w.on_use_passphrase(move || {
        if let Some(w) = weak.upgrade() {
            if !w.get_passphrase_busy() {
                use_passphrase(&c, w.get_passphrase().to_string());
            }
        }
    });
    let c = ctx.clone();
    w.on_install(move || {
        let c2 = c.clone();
        std::thread::spawn(move || install(&c2, false));
    });
    let c = ctx.clone();
    let weak = w.as_weak();
    w.on_extend(move || {
        if let Some(w) = weak.upgrade() {
            extend(&c, w.get_screen());
        }
    });
    let c = ctx.clone();
    w.on_open_app(move || launch(&c));
    let c = ctx.clone();
    w.on_another_tv(move || {
        c.screen(FIND);
        search(&c);
    });
    let c = ctx.clone();
    w.on_remove_old(move || {
        let c2 = c.clone();
        std::thread::spawn(move || install(&c2, true));
    });
    let c = ctx.clone();
    w.on_retry(move || {
        let (again, came_from) = {
            let st = c.st();
            (st.again, st.came_from)
        };
        match again {
            Some(Again::Connect) | None => {
                let ip = c.st().tv_ip.clone();
                c.screen(FIND);
                connect(&c, ip);
            }
            // back through the connection check: it leads to the passphrase again, or past it
            // when the key was saved after all
            Some(Again::Passphrase) => {
                let ip = c.st().tv_ip.clone();
                c.screen(FIND);
                connect(&c, ip);
            }
            Some(Again::Install) => {
                let c2 = c.clone();
                std::thread::spawn(move || install(&c2, false));
            }
            Some(Again::RemoveAndInstall) => {
                let c2 = c.clone();
                std::thread::spawn(move || install(&c2, true));
            }
            Some(Again::Launch) => {
                c.screen(DONE);
                launch(&c);
            }
            Some(Again::Extend) => {
                let back_to = if came_from == KNOWN { KNOWN } else { DONE };
                c.screen(back_to);
                extend(&c, back_to);
            }
        }
    });
    let c = ctx.clone();
    let weak = w.as_weak();
    w.on_back(move || {
        let Some(w) = weak.upgrade() else { return };
        let (again, came_from) = {
            let st = c.st();
            (st.again, st.came_from)
        };
        match w.get_screen() {
            DEVMODE => w.set_screen(WELCOME),
            FIND => w.set_screen(DEVMODE),
            PASSPHRASE => {
                w.set_passphrase("".into());
                w.set_screen(FIND);
            }
            PROBLEM if matches!(again, Some(Again::Launch | Again::Extend)) => w.set_screen(if came_from == KNOWN { KNOWN } else { DONE }),
            PROBLEM => {
                w.set_screen(FIND);
                search(&c);
            }
            _ => w.set_screen(WELCOME),
        }
    });

    w.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_the_time_left() {
        assert_eq!(time_left(20 * 60), "less than an hour");
        assert_eq!(time_left(3600 + 5), "about 1 hour");
        assert_eq!(time_left(49 * 3600 + 59 * 60), "about 49 hours");
        assert_eq!(time_left(999 * 3600), "about 41 days");
        assert_eq!(session_line(None, false), "");
        assert_eq!(session_line(Some(49 * 3600), false), "Developer mode on this TV runs for about 49 hours more.");
        assert!(session_line(Some(999 * 3600), true).starts_with("Extended: "));
    }

    #[test]
    fn row_status() {
        let tv = |developer_mode, key_server| lg::TvInfo { ip: "192.168.1.50".into(), name: "LG TV".into(), model: String::new(), developer_mode, key_server };
        assert_eq!(status_of(&tv(false, false), true), ("Developer mode is off".into(), false));
        assert_eq!(status_of(&tv(true, false), false), ("Key Server is off".into(), false));
        assert_eq!(status_of(&tv(true, false), true), ("Ready".into(), true));
        assert_eq!(status_of(&tv(true, true), false), ("Ready".into(), true));
    }

    #[test]
    fn carries_the_app() {
        // an .ipk is an `ar` archive
        assert!(IPK.starts_with(b"!<arch>\n"));
        assert!(IPK.len() > 100_000);
    }
}
