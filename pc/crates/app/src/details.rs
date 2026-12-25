//! Missing years, countries, languages and genres, looked up by name on Wikidata, and IMDb's
//! ratings, on one background thread. The rules (what to ask, which title is meant, what is
//! filled in) are the core's (`iptviewer_core::details`); this part fetches and keeps.
//!
//! - What was found is kept in the provider's folder (`details.json`), saved after every
//!   question, so a lookup goes on where it stopped. [`fill`] puts it into a catalogue as it
//!   is loaded or refreshed: the screens never change while they are being used.
//! - 100 titles a question, one question at a time, 5 seconds apart. Nothing is asked while a
//!   video plays; after a failure or "too many requests" it waits 10 minutes or longer.
//! - IMDb's ratings file is read as it arrives and never kept, once every title was asked
//!   about and then once a week.

use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use iptviewer_core::art::USER_AGENT;
use iptviewer_core::details::{Book, ENDPOINT};
use iptviewer_core::ratings::{Rating, RatingsReader, RATINGS_URL};
use iptviewer_core::Catalog;

use crate::account::now_secs;
use crate::log;
use crate::paths::Paths;

/// Where the details come from, and how patiently (tests: a made-up server, no waiting).
#[derive(Clone, Debug)]
pub struct Places {
    pub wikidata: String,
    pub ratings: String,
    /// between two questions
    pub pause: Duration,
    /// after a failure
    pub retry: Duration,
}

impl Default for Places {
    fn default() -> Places {
        Places { wikidata: ENDPOINT.into(), ratings: RATINGS_URL.into(), pause: Duration::from_secs(5), retry: Duration::from_secs(600) }
    }
}

/// Fills a catalogue in with what is known about its titles.
pub fn fill(paths: &Paths, cat: &mut Catalog) {
    if let Ok(t) = std::fs::read_to_string(paths.details()) {
        Book::from_text(&t).fill(cat);
    }
}

#[derive(Default)]
struct State {
    /// the open provider's saved lookups and catalogue
    open: Option<(PathBuf, Arc<Catalog>)>,
    /// goes up when another provider or catalogue is opened: work for the one before stops
    no: u64,
    playing: bool,
    stop: bool,
}

struct Shared {
    st: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn st(&self) -> MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits `time`, and while a video plays. False when this work is no longer wanted.
    fn wait(&self, no: u64, time: Duration) -> bool {
        let end = Instant::now() + time;
        let mut st = self.st();
        loop {
            if st.stop || st.no != no {
                return false;
            }
            let left = end.saturating_duration_since(Instant::now());
            st = if st.playing {
                self.changed.wait(st).unwrap_or_else(|e| e.into_inner())
            } else if left.is_zero() {
                return true;
            } else {
                self.changed.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0
            };
        }
    }

    /// Whether a download should go on.
    fn go_on(&self, no: u64) -> bool {
        let st = self.st();
        !st.stop && !st.playing && st.no == no
    }

    /// Saves the lookups, unless another provider was opened meanwhile (this one may be
    /// removed: nothing is written into its folder any more).
    fn save(&self, no: u64, file: &PathBuf, book: &Book) -> bool {
        let text = book.to_text();
        let st = self.st();
        if st.stop || st.no != no {
            return false;
        }
        let tmp = file.with_extension("tmp");
        if let Err(e) = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, file)) {
            log::line(&format!("details: could not be saved: {e}"));
        }
        true
    }
}

pub struct Details {
    sh: Arc<Shared>,
}

impl Details {
    /// `None`: nothing is looked up (builds that are not releases).
    pub fn new(places: Option<Places>) -> Details {
        let sh = Arc::new(Shared { st: Mutex::default(), changed: Condvar::new() });
        if let Some(p) = places {
            let s = sh.clone();
            let _ = std::thread::Builder::new().name("details".into()).spawn(move || work(&s, &p));
        }
        Details { sh }
    }

    /// The provider and catalogue open now; `None` when there is none.
    pub fn open(&self, now: Option<(&Paths, Arc<Catalog>)>) {
        let mut st = self.sh.st();
        st.no += 1;
        st.open = now.map(|(p, c)| (p.details(), c));
        self.sh.changed.notify_all();
    }

    pub fn set_playing(&self, on: bool) {
        self.sh.st().playing = on;
        self.sh.changed.notify_all();
    }
}

impl Drop for Details {
    fn drop(&mut self) {
        self.sh.st().stop = true;
        self.sh.changed.notify_all();
    }
}

fn work(sh: &Shared, places: &Places) {
    let agent = agent();
    let mut done = 0;
    loop {
        let (no, file, cat) = {
            let mut st = sh.st();
            loop {
                if st.stop {
                    return;
                }
                if st.no != done {
                    done = st.no;
                    if let Some((f, c)) = st.open.clone() {
                        break (st.no, f, c);
                    }
                }
                st = sh.changed.wait(st).unwrap_or_else(|e| e.into_inner());
            }
        };
        look_up(sh, places, &agent, no, &file, &cat);
    }
}

/// Asks about every title not asked about yet, then reads the ratings when they are due.
fn look_up(sh: &Shared, places: &Places, agent: &ureq::Agent, no: u64, file: &PathBuf, cat: &Catalog) {
    let mut book = std::fs::read_to_string(file).map(|t| Book::from_text(&t)).unwrap_or_default();
    let mut asked = false;
    let mut pause = places.pause;
    while sh.wait(no, pause) {
        let Some(q) = book.next(cat, now_secs()) else { break };
        pause = match ask(agent, &places.wikidata, &q.query) {
            Ok(answer) if book.read(&q, &answer, now_secs()) => {
                asked = true;
                if !sh.save(no, file, &book) {
                    return;
                }
                places.pause
            }
            Ok(_) => {
                log::line("details: Wikidata's answer could not be read");
                places.retry
            }
            Err((why, wait)) => {
                log::line(&format!("details: Wikidata: {why}"));
                places.retry.max(wait)
            }
        };
    }
    if asked {
        let (all, found) = book.counts();
        log::line(&format!("details: {found} of {all} titles found"));
    }
    while sh.wait(no, places.pause) {
        let Some(wanted) = book.ratings_wanted(now_secs()) else { return };
        match ratings(sh, agent, &places.ratings, no, wanted) {
            Ok(Some(r)) => {
                book.take_ratings(&r, now_secs());
                sh.save(no, file, &book);
                log::line(&format!("details: {} IMDb ratings read", r.len()));
                return;
            }
            Ok(None) => {} // a video started: again after it
            Err(e) => {
                log::line(&format!("details: IMDb's ratings: {e}"));
                if !sh.wait(no, places.retry) {
                    return;
                }
            }
        }
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).http_status_as_error(false).tls_config(tls).user_agent(USER_AGENT).build().into()
}

/// Sends one question. A failure says how long the service asks to be left alone.
fn ask(agent: &ureq::Agent, url: &str, query: &str) -> Result<String, (String, Duration)> {
    let none = Duration::ZERO;
    let mut r = agent.post(url).header("Accept", "application/sparql-results+json").send_form([("query", query)]).map_err(|e| (e.to_string(), none))?;
    let status = r.status().as_u16();
    if status != 200 {
        let wait = r.headers().get("Retry-After").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        return Err((format!("status {status}"), Duration::from_secs(wait)));
    }
    r.body_mut().read_to_string().map_err(|e| (e.to_string(), none))
}

/// The wanted ratings from IMDb's file, read as it arrives. `None`: a video started.
fn ratings(sh: &Shared, agent: &ureq::Agent, url: &str, no: u64, wanted: Vec<u32>) -> Result<Option<Vec<(u32, Rating)>>, String> {
    let mut reader = RatingsReader::new(wanted);
    let mut r = agent.get(url).call().map_err(|e| e.to_string())?;
    if r.status().as_u16() != 200 {
        return Err(format!("status {}", r.status().as_u16()));
    }
    let mut body = r.body_mut().as_reader();
    let mut buf = vec![0u8; 65536];
    loop {
        if !sh.go_on(no) {
            return Ok(None);
        }
        match body.read(&mut buf).map_err(|e| e.to_string())? {
            0 => return reader.finish().map(Some).map_err(|e| e.to_string()),
            n => reader.feed(&buf[..n]).map_err(|e| e.to_string())?,
        }
    }
}
