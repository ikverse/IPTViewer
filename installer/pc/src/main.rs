//! IPTViewer Installer for Windows: puts IPTViewer on a Samsung TV.
//!
//! The screens are in ui/installer.slint; the work (TV connection, Samsung certificate, signing)
//! is in installer/core. Every slow step runs on its own thread and reports back to the window.
//! The Samsung certificate is kept in %APPDATA%\IPTViewer Installer\certificate.

// no console window in the release build
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use iptviewer_installer_core::cert::Store;
use iptviewer_installer_core::sdb::Sdb;
use iptviewer_installer_core::signin::SignIn;
use iptviewer_installer_core::{APP_ID, Error, Kind, PACKAGE_ID, sign, tv};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel, Weak};

slint::include_modules!();

/// The TV app, unsigned (samsung/dist/IPTViewer-unsigned.wgt at build time).
static WGT: &[u8] = include_bytes!(env!("IPTVIEWER_WGT"));

const WELCOME: i32 = 0;
const DEVMODE: i32 = 1;
const FIND: i32 = 2;
const SIGNIN: i32 = 3;
const INSTALLING: i32 = 4;
const DONE: i32 = 5;
const PROBLEM: i32 = 6;

/// What "Try again" repeats.
#[derive(Clone, Copy, PartialEq)]
enum Again {
    Connect,
    SignIn,
    Install,
    RemoveAndInstall,
    Launch,
}

#[derive(Default)]
struct State {
    my_ip: String,
    tv_ip: String,
    tv_name: String,
    duid: String,
    again: Option<Again>,
    cancel: Arc<AtomicBool>,
}

#[derive(Clone)]
struct Ctx {
    ui: Weak<AppWindow>,
    st: Arc<Mutex<State>>,
    store: Arc<Store>,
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

    fn problem(&self, err: &Error, again: Again) {
        let my_ip = self.st().my_ip.clone();
        self.st().again = Some(again);
        let (title, text, can_remove) = explain(err, &my_ip);
        let detail = err.detail.clone();
        let back = match again {
            Again::Launch => "Back",
            _ => "Pick another TV",
        };
        self.ui(move |w| {
            w.set_connecting(false);
            w.set_signin_waiting(false);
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
fn explain(err: &Error, my_ip: &str) -> (String, String, bool) {
    let ip = if my_ip.is_empty() { "this PC's address" } else { my_ip };
    match err.kind {
        Kind::TvNotReachable => (
            "The TV did not answer".into(),
            "Check that the TV is on and on the same Wi-Fi as this PC, then try again.".into(),
            false,
        ),
        Kind::TvRefused => (
            "The TV did not let this PC in".into(),
            format!(
                "On the TV, developer mode must be On with Host PC IP set to {ip}, and the TV must be restarted after that \
                 (hold the power button until the Samsung logo shows). Then try again."
            ),
            false,
        ),
        Kind::OtherCopyInstalled => (
            "An older IPTViewer is in the way".into(),
            "The IPTViewer on this TV was installed with another certificate, so the TV will not update it. Remove it and \
             install this one. Removing it clears its saved provider sign-in and watch positions: export your settings in \
             IPTViewer first if you want to keep them."
                .into(),
            true,
        ),
        Kind::CertificateRefused => (
            "The TV refused the certificate".into(),
            "If IPTViewer is already on this TV from an earlier install (for example from Tizen Studio), remove the old one \
             and install again. That clears its saved sign-in and watch positions. Otherwise restart the TV and try again."
                .into(),
            true,
        ),
        Kind::InstallRefused => (
            "The TV did not install the app".into(),
            "Restart the TV and try again. If IPTViewer is already on it from an earlier install, removing the old one \
             often helps (that clears its saved sign-in and watch positions)."
                .into(),
            true,
        ),
        Kind::CertificateNotYetValid => (
            "The new certificate is not active yet".into(),
            "Samsung's certificate starts a moment after it is made. Wait a minute and try again. If this keeps happening, \
             check that this PC's clock is right."
                .into(),
            false,
        ),
        Kind::SignInCancelled => (
            "Samsung sign-in did not finish".into(),
            "Sign in to Samsung again. Samsung's permission only lasts a short time.".into(),
            false,
        ),
        Kind::Samsung => (
            "Samsung's certificate service said no".into(),
            "Try again in a minute. If it keeps happening, Samsung may have changed its service: look for a newer \
             IPTViewer Installer."
                .into(),
            false,
        ),
        Kind::Network => ("No connection to Samsung".into(), "Check this PC's internet connection and try again.".into(), false),
        Kind::BadFile => (
            "A saved file is damaged".into(),
            "Try again. If it keeps happening, delete the folder %APPDATA%\\IPTViewer Installer and sign in to Samsung again.".into(),
            false,
        ),
        Kind::Other => ("Something went wrong".into(), "Try again.".into(), false),
    }
}

fn certificate_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("IPTViewer Installer").join("certificate")
}

/// "15 Dec 2027" from seconds since 1970.
fn date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

fn status_of(t: &tv::TvInfo, my_ip: &str) -> (String, bool) {
    if t.ready_for(my_ip) {
        ("Ready".into(), true)
    } else if !t.developer_mode {
        ("Developer mode is off".into(), false)
    } else if t.developer_ip.is_empty() {
        ("Developer mode has no Host PC IP".into(), false)
    } else {
        (format!("Developer mode is set to {}, not this PC", t.developer_ip), false)
    }
}

fn search(ctx: &Ctx) {
    let my_ip = tv::local_ip().map(|i| i.to_string()).unwrap_or_default();
    ctx.st().my_ip = my_ip.clone();
    ctx.ui(|w| {
        w.set_searching(true);
        w.set_search_progress(0.0);
        w.set_tvs(ModelRc::new(VecModel::from(Vec::<Tv>::new())));
    });
    let c = ctx.clone();
    std::thread::spawn(move || {
        let ui = c.ui.clone();
        let found = tv::discover(move |n, total| {
            if n % 8 == 0 || n == total {
                let p = n as f32 / total.max(1) as f32;
                ui.upgrade_in_event_loop(move |w| w.set_search_progress(p)).ok();
            }
        });
        let rows: Vec<(String, String, String, String, bool)> = found
            .iter()
            .map(|t| {
                let (status, ready) = status_of(t, &my_ip);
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

/// Connects to the TV, reads its ID, and goes to sign-in or straight to the install.
fn connect(ctx: &Ctx, ip: String) {
    let ip = ip.trim().to_string();
    if ip.is_empty() {
        return;
    }
    ctx.ui(|w| w.set_connecting(true));
    let c = ctx.clone();
    std::thread::spawn(move || {
        let info = tv::info(&ip);
        let result = Sdb::connect(&ip).and_then(|mut s| tv::duid(&mut s));
        let duid = match result {
            Ok(d) => d,
            Err(mut e) => {
                let my_ip = c.st().my_ip.clone();
                if let Some(t) = &info {
                    if !t.developer_mode {
                        e = Error::new(Kind::TvRefused, format!("{}: developer mode is off", t.name));
                    } else if !my_ip.is_empty() && !t.developer_ip.is_empty() && t.developer_ip != my_ip {
                        e = Error::new(Kind::TvRefused, format!("{}: Host PC IP is {}, this PC is {my_ip}", t.name, t.developer_ip));
                    }
                }
                c.st().tv_ip = ip.clone();
                c.problem(&e, Again::Connect);
                return;
            }
        };
        let name = info.map(|t| t.name).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("the TV at {ip}"));
        {
            let mut st = c.st();
            st.tv_ip = ip.clone();
            st.tv_name = name.clone();
            st.duid = duid.clone();
        }
        let cert = c.store.load();
        let ready = cert.as_ref().is_some_and(|k| k.covers(&duid) && !k.expired());
        let adding = cert.is_some_and(|k| !k.expired()) && c.store.has_author();
        c.ui(move |w| {
            w.set_connecting(false);
            w.set_tv_name(name.into());
            w.set_adding_tv(adding);
        });
        if ready {
            install(&c, false);
        } else {
            c.ui(|w| {
                w.set_signin_waiting(false);
                w.set_signin_step(SharedString::new());
                w.set_screen(SIGNIN);
            });
        }
    });
}

fn open_browser(url: &str) {
    std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn().ok();
}

/// Samsung sign-in, then the certificate, then the install.
fn signin(ctx: &Ctx) {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut st = ctx.st();
        st.cancel.store(true, Ordering::Relaxed); // stop an earlier attempt
        st.cancel = cancel.clone();
    }
    ctx.ui(|w| {
        w.set_signin_step(SharedString::new());
        w.set_signin_waiting(true);
    });
    let c = ctx.clone();
    std::thread::spawn(move || {
        // an earlier attempt may still hold the port for a moment
        let mut started = SignIn::start();
        for _ in 0..10 {
            if started.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
            started = SignIn::start();
        }
        let sign_in = match started {
            Ok(s) => s,
            Err(e) => return c.problem(&e, Again::SignIn),
        };
        open_browser(&sign_in.url());
        let account = match sign_in.wait(&cancel, Duration::from_secs(15 * 60)) {
            Ok(a) => a,
            Err(e) if cancel.load(Ordering::Relaxed) => {
                let _ = e;
                c.ui(|w| w.set_signin_waiting(false));
                return;
            }
            Err(e) => return c.problem(&e, Again::SignIn),
        };
        let duid = c.st().duid.clone();
        let ui = c.ui.clone();
        let issued = c.store.issue(&account, &[duid], move |step| {
            let s = SharedString::from(format!("{step}…"));
            ui.upgrade_in_event_loop(move |w| w.set_signin_step(s)).ok();
        });
        match issued {
            Ok(_) => install(&c, false),
            Err(e) => c.problem(&e, Again::SignIn),
        }
    });
}

fn progress(ctx: &Ctx, value: f32, text: String) {
    ctx.ui(move |w| {
        w.set_progress(value);
        w.set_progress_text(text.into());
    });
}

/// Signs the app with the saved certificate and installs it. Called on a worker thread.
fn install(ctx: &Ctx, remove_first: bool) {
    let again = if remove_first { Again::RemoveAndInstall } else { Again::Install };
    ctx.ui(|w| {
        w.set_progress(0.0);
        w.set_progress_text("Getting ready".into());
        w.set_screen(INSTALLING);
    });
    let Some(cert) = ctx.store.load() else {
        // no certificate (or it was deleted): sign in first
        ctx.ui(|w| {
            w.set_adding_tv(false);
            w.set_signin_waiting(false);
            w.set_screen(SIGNIN);
        });
        return;
    };
    // a brand-new certificate may start a little after this PC's clock: wait for it
    for left in (0..=120).rev() {
        match cert.check_times() {
            Ok(()) => break,
            Err(e) if e.kind == Kind::CertificateNotYetValid && left > 0 => {
                progress(ctx, 0.02, format!("Waiting for the new certificate to start ({left} s)"));
                std::thread::sleep(Duration::from_secs(1));
            }
            Err(e) => return ctx.problem(&e, again),
        }
    }

    progress(ctx, 0.04, "Signing the app with your certificate".into());
    let (author, distributor) = cert.signers();
    let signed = match sign::sign_package(WGT, &author, &distributor) {
        Ok(s) => s,
        Err(e) => return ctx.problem(&e, again),
    };

    let ip = ctx.st().tv_ip.clone();
    progress(ctx, 0.08, "Connecting to the TV".into());
    let mut sdb = match Sdb::connect(&ip) {
        Ok(s) => s,
        Err(e) => return ctx.problem(&e, again),
    };
    if remove_first {
        progress(ctx, 0.08, "Removing the old IPTViewer".into());
        if let Err(e) = tv::uninstall(&mut sdb, PACKAGE_ID) {
            return ctx.problem(&e, again);
        }
        // a fresh connection for the install
        sdb = match Sdb::connect(&ip) {
            Ok(s) => s,
            Err(e) => return ctx.problem(&e, again),
        };
    }
    let c = ctx.clone();
    let mut last = -1i32;
    let result = tv::install(&mut sdb, PACKAGE_ID, &signed, move |step| {
        let (value, text, key) = match step {
            tv::Step::Sending(f) => (0.1 + 0.5 * f, format!("Sending the app to the TV ({}%)", (f * 100.0) as i32), (f * 100.0) as i32),
            tv::Step::Installing(p) => (0.6 + 0.4 * p as f32 / 100.0, format!("The TV is installing it ({p}%)"), 100 + p as i32),
        };
        if key != last {
            last = key;
            progress(&c, value, text);
        }
    });
    match result {
        Ok(()) => {
            let n = cert.duids.len();
            let line = format!(
                "Your Samsung certificate covers {n} TV{} and works until {}. It is kept on this PC.",
                if n == 1 { "" } else { "s" },
                date(cert.expires)
            );
            ctx.ui(move |w| {
                w.set_progress(1.0);
                w.set_certificate_line(line.into());
                w.set_screen(DONE);
            });
        }
        Err(e) => ctx.problem(&e, again),
    }
}

fn launch(ctx: &Ctx) {
    let c = ctx.clone();
    std::thread::spawn(move || {
        let ip = c.st().tv_ip.clone();
        if let Err(e) = Sdb::connect(&ip).and_then(|mut s| tv::launch(&mut s, APP_ID)) {
            c.problem(&e, Again::Launch);
        }
    });
}

fn main() -> Result<(), slint::PlatformError> {

    let w = AppWindow::new()?;
    w.set_version(format!("IPTViewer Installer {}", env!("CARGO_PKG_VERSION")).into());
    let ctx = Ctx { ui: w.as_weak(), st: Arc::new(Mutex::new(State::default())), store: Arc::new(Store::new(certificate_dir())) };

    let c = ctx.clone();
    w.on_begin(move || {
        let ip = tv::local_ip().map(|i| i.to_string()).unwrap_or_default();
        c.st().my_ip = ip.clone();
        c.ui(move |w| {
            w.set_my_ip(ip.into());
            w.set_screen(DEVMODE);
        });
    });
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
    w.on_signin(move || signin(&c));
    let c = ctx.clone();
    w.on_cancel_signin(move || {
        c.st().cancel.store(true, Ordering::Relaxed);
        c.ui(|w| w.set_signin_waiting(false));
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
        let again = c.st().again;
        match again {
            Some(Again::Connect) | None => {
                let ip = c.st().tv_ip.clone();
                c.screen(FIND);
                connect(&c, ip);
            }
            Some(Again::SignIn) => {
                c.ui(|w| {
                    w.set_signin_waiting(false);
                    w.set_screen(SIGNIN);
                });
            }
            Some(Again::Install) => {
                let c2 = c.clone();
                std::thread::spawn(move || install(&c2, false));
            }
            Some(Again::RemoveAndInstall) => {
                let c2 = c.clone();
                std::thread::spawn(move || install(&c2, true));
            }
            Some(Again::Launch) => launch(&c),
        }
    });
    let c = ctx.clone();
    let weak = w.as_weak();
    w.on_back(move || {
        let Some(w) = weak.upgrade() else { return };
        match w.get_screen() {
            DEVMODE => w.set_screen(WELCOME),
            FIND => w.set_screen(DEVMODE),
            SIGNIN => {
                c.st().cancel.store(true, Ordering::Relaxed);
                w.set_screen(FIND);
            }
            PROBLEM if c.st().again == Some(Again::Launch) => w.set_screen(DONE),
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
    fn dates() {
        assert_eq!(date(0), "1 Jan 1970");
        assert_eq!(date(1_829_088_000), "18 Dec 2027");
    }

    #[test]
    fn carries_the_app() {
        // the embedded app file opens and has its config
        assert!(sign::read_package(WGT).is_ok());
    }
}
