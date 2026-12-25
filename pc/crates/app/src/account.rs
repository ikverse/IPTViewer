//! Signing in and syncing, on a background thread, and the date lines the screens show
//! about the account (Settings, the expired screen, the top bar clock).
//!
//! A job checks the account, then fetches the six lists at the same time (a slow list does
//! not hold up the others; the sync screen shows each row's real progress), then replaces
//! the stored catalogue in one step. If anything fails before that last step, the stored
//! catalogue is untouched.

use std::sync::mpsc;
use std::sync::Arc;

use iptviewer_core::labels::{self, days_from_civil, AccountOutcome};
use iptviewer_core::xtream::{parse_categories, parse_live_streams, parse_series, parse_vod_streams};
use iptviewer_core::{Catalog, CatalogueStore, Client, Credentials, Error, ProviderLists};
pub use iptviewer_ui::controller::SyncRow;

use crate::log;
use crate::paths::Paths;
use crate::secrets::Login;

pub enum Job {
    /// The login typed on the sign-in screen.
    SignIn(Login),
    /// The saved login. `quiet`: a refresh in the background (no sync screen): on opening a
    /// provider, once a day, or asked for with the refresh button.
    Refresh { login: Login, quiet: bool },
}

pub enum Report {
    /// The account check passed (sign-in: the login can now be saved).
    Accepted { expires: Option<i64> },
    /// The provider refused the login; the text is for the sign-in screen.
    Refused(String),
    /// The provider could not be reached.
    Unreachable,
    /// The answer was not the provider's (wrong address?).
    Unreadable,
    /// The account has ended (Unix seconds, when the provider says).
    Expired(Option<i64>),
    /// Sync progress: the four rows (channels, movies, series, reading names and tags).
    Progress([SyncRow; 4]),
    /// The new catalogue is stored.
    Synced(Arc<Catalog>),
    /// The lists could not be fetched or stored; the old catalogue stays.
    Failed { network: bool },
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Runs a job on its own thread; `report` is called on that thread.
pub fn start(job: Job, paths: Paths, report: Arc<dyn Fn(Report) + Send + Sync>) {
    let _ = std::thread::Builder::new().name("sync".into()).spawn(move || run(job, &paths, &*report));
}

pub fn run(job: Job, paths: &Paths, report: &(dyn Fn(Report) + Send + Sync)) {
    let (login, check) = match job {
        Job::SignIn(l) => (l, true),
        Job::Refresh { login, .. } => (login, true),
    };
    log::add_secret(&login.password);
    log::add_secret(&login.username);
    let client = Arc::new(Client::new(Credentials::new(&login.server, &login.username, &login.password)));
    if check {
        match client.account() {
            Err(Error::Parse(_)) => return report(Report::Unreadable),
            Err(e) => {
                log::line(&format!("account check: {e}"));
                return report(Report::Unreachable);
            }
            // what the answer means is the core's rule
            Ok(a) => match labels::account_outcome(&a, now_secs()) {
                AccountOutcome::Refused(text) => return report(Report::Refused(text)),
                AccountOutcome::Expired(x) => return report(Report::Expired(x)),
                AccountOutcome::Accepted { expires } => report(Report::Accepted { expires }),
            },
        }
    }
    match fetch(&client, report) {
        Ok(lists) => {
            let c = counts(&lists);
            let rows = |pct| [SyncRow::Done(c[0]), SyncRow::Done(c[1]), SyncRow::Done(c[2]), SyncRow::Reading(pct)];
            report(Report::Progress(rows(10)));
            let stored = CatalogueStore::open(&paths.catalogue()).and_then(|mut s| s.replace_all(&lists, now_secs()));
            match stored {
                Ok(mut cat) => {
                    crate::details::fill(paths, &mut cat);
                    report(Report::Progress(rows(100)));
                    log::line(&format!("sync done: {} channels, {} movies, {} series", cat.channels.len(), cat.movies.len(), cat.series.len()));
                    report(Report::Synced(Arc::new(cat)));
                }
                Err(e) => {
                    log::line(&format!("sync: storing failed: {e}"));
                    report(Report::Failed { network: false });
                }
            }
        }
        Err(e) => {
            log::line(&format!("sync: {e}"));
            report(Report::Failed { network: matches!(e, Error::Http(_)) });
        }
    }
}

fn counts(l: &ProviderLists) -> [u32; 3] {
    [l.live_streams.len() as u32, l.vod_streams.len() as u32, l.series.len() as u32]
}

/// The six list requests, in `ProviderLists` order; each row of the sync screen has two
/// (categories and streams): row = index / 2.
const LISTS: [&str; 6] = ["get_live_categories", "get_live_streams", "get_vod_categories", "get_vod_streams", "get_series_categories", "get_series"];

enum Parsed {
    Categories(Vec<iptviewer_core::xtream::Category>),
    Live(Vec<iptviewer_core::xtream::LiveStream>),
    Vod(Vec<iptviewer_core::xtream::VodStream>),
    Series(Vec<iptviewer_core::xtream::Series>),
}

enum Msg {
    /// list i: bytes received so far (sent once with 0 when the provider starts answering)
    Bytes(usize, u64),
    /// list i is read and parsed, or failed
    Done(usize, Result<Parsed, Error>),
}

/// Fetches the six lists at the same time, each on its own thread, parsing each as soon as
/// it arrives. The first failure ends the wait: the other requests run on until they end
/// (ureq's 120 s timeout) and their answers are dropped.
fn fetch(c: &Arc<Client>, report: &(dyn Fn(Report) + Send + Sync)) -> Result<ProviderLists, Error> {
    let (tx, rx) = mpsc::channel::<Msg>();
    for (i, action) in LISTS.into_iter().enumerate() {
        let (c, tx) = (c.clone(), tx.clone());
        let spawned = std::thread::Builder::new().name(format!("list-{i}")).spawn(move || {
            let text = c.list_text_progress(action, &mut |n| {
                let _ = tx.send(Msg::Bytes(i, n));
            });
            let parsed = text.and_then(|t| match i {
                1 => parse_live_streams(&t).map(Parsed::Live),
                3 => parse_vod_streams(&t).map(Parsed::Vod),
                5 => parse_series(&t).map(Parsed::Series),
                _ => parse_categories(&t).map(Parsed::Categories),
            });
            let _ = tx.send(Msg::Done(i, parsed));
        });
        if let Err(e) = spawned {
            return Err(Error::Io(format!("list thread: {e}")));
        }
    }
    drop(tx);

    // per list: None not answering yet, Some(bytes) answering; `done` once parsed
    let mut bytes: [Option<u64>; 6] = [None; 6];
    let mut done = [false; 6];
    let mut l = ProviderLists::default();
    let mut shown = [SyncRow::Waiting; 4];
    report(Report::Progress(shown));
    while done.iter().any(|d| !d) {
        let Ok(msg) = rx.recv() else {
            return Err(Error::Io("a list thread ended without an answer".into()));
        };
        match msg {
            Msg::Bytes(i, n) => bytes[i] = Some(n),
            Msg::Done(i, Err(e)) => {
                log::line(&format!("sync: {} failed", LISTS[i]));
                return Err(e);
            }
            Msg::Done(i, Ok(p)) => {
                done[i] = true;
                match p {
                    Parsed::Live(v) => l.live_streams = v,
                    Parsed::Vod(v) => l.vod_streams = v,
                    Parsed::Series(v) => l.series = v,
                    Parsed::Categories(v) => match i {
                        0 => l.live_categories = v,
                        2 => l.vod_categories = v,
                        _ => l.series_categories = v,
                    },
                }
            }
        }
        let c = counts(&l);
        let mut rows = [SyncRow::Waiting; 4];
        for r in 0..3 {
            let (a, b) = (2 * r, 2 * r + 1);
            rows[r] = if done[a] && done[b] {
                SyncRow::Done(c[r])
            } else if bytes[a].is_some() || bytes[b].is_some() {
                SyncRow::Downloading(bytes[a].unwrap_or(0) + bytes[b].unwrap_or(0))
            } else {
                SyncRow::Waiting
            };
        }
        // a report only when what the screen shows changes (MB with one decimal, rounded as
        // the screen rounds it: rounding down here left an old number standing)
        let same = |a: SyncRow, b: SyncRow| match (a, b) {
            (SyncRow::Downloading(a), SyncRow::Downloading(b)) => {
                let mb = |n: u64| format!("{:.1}", n as f64 / (1024.0 * 1024.0));
                mb(a) == mb(b)
            }
            (a, b) => a == b,
        };
        if !rows.iter().zip(&shown).all(|(a, b)| same(*a, *b)) {
            shown = rows;
            report(Report::Progress(rows));
        }
    }
    Ok(l)
}

// ------------------------------------------------------------------ dates and times

/// Seconds to add to UTC for local time, from Windows' own clock settings.
pub fn local_offset() -> i64 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
        let mut l = SYSTEMTIME::default();
        let mut u = SYSTEMTIME::default();
        // SAFETY: both fill a caller-owned struct.
        unsafe {
            GetLocalTime(&mut l);
            GetSystemTime(&mut u);
        }
        let secs = |t: &SYSTEMTIME| days_from_civil(t.wYear as i64, t.wMonth as i64, t.wDay as i64) * 86400 + t.wHour as i64 * 3600 + t.wMinute as i64 * 60;
        // whole minutes, so the two calls straddling a second do not matter
        (secs(&l) - secs(&u)) / 60 * 60
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// The date and account lines are the core's (`iptviewer_core::labels`), shared with the
/// TV and Android apps.
pub use iptviewer_core::labels::{account_line, clock_label, expired_sentence, long_date, synced_label, when, When};
