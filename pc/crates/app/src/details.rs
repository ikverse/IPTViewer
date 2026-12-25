//! Missing years, countries, languages and genres, and IMDb's ratings, on one background
//! thread. The rules (which title a name means, what is filled in, when to look and what to
//! ask) are the core's (`iptviewer_core::files`); this part reads, downloads and keeps.
//!
//! - The title database (every movie and series Wikidata and TVmaze know when the version was
//!   made) is packed inside iptviewer.exe. Titles are looked up in it here.
//! - Only about titles the provider added after it was made are Wikidata and TVmaze asked, by
//!   name, a few questions a day.
//! - `details\` in the data folder holds, once for all providers, what was found
//!   (`store.json`) and IMDb's ratings file, which every device downloads from IMDb itself.
//! - [`fill`] puts what is known into a catalogue as it is loaded or refreshed. What is found
//!   while the app is open is handed to it ([`Got`]), and the open screen takes it in place.
//! - Nothing is downloaded or asked while a video plays. After a failure it is tried again by
//!   itself, first after 10 minutes, then less and less often.

use std::borrow::Cow;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use iptviewer_core::art::USER_AGENT;
use iptviewer_core::files::{status_lines, Doing, Job, Question, Source, Store};
use iptviewer_core::ratings::RATINGS_URL;
use iptviewer_core::Catalog;

use crate::account::now_secs;
use crate::log;
use crate::paths::Paths;

/// IMDb's file on disk is read again, not downloaded again, for this long.
const RATINGS_KEPT: Duration = Duration::from_secs(3 * 86_400);
/// How often an open app looks whether something is due.
const LOOK_AGAIN: Duration = Duration::from_secs(3600);
const RETRY_MOST: Duration = Duration::from_secs(6 * 3600);

/// The title database as it is packed: `files.json` and the two files.
#[derive(Clone, Debug)]
pub struct Database {
    pub list: Cow<'static, str>,
    pub wikidata: Cow<'static, [u8]>,
    pub tvmaze: Cow<'static, [u8]>,
}

/// Where titles are looked up, and how patiently (tests: made-up ones, no waiting).
#[derive(Clone, Debug)]
pub struct Places {
    pub database: Database,
    pub ratings: String,
    /// a server that answers in place of Wikidata's and TVmaze's
    pub services: Option<String>,
    /// after the first failure
    pub retry: Duration,
}

impl Places {
    pub fn real(database: Database) -> Places {
        Places { database, ratings: RATINGS_URL.into(), services: None, retry: Duration::from_secs(600) }
    }
}

/// News for the app.
pub struct Got {
    /// the catalogue it is about: dropped when another is open by now
    pub base: Arc<Catalog>,
    /// the same catalogue with more filled in
    pub cat: Option<Arc<Catalog>>,
    /// Settings › About: the words for the details and for the ratings
    pub lines: (String, String),
}

fn load(dir: &Path) -> Store {
    std::fs::read_to_string(dir.join("store.json")).map(|t| Store::from_text(&t)).unwrap_or_default()
}

/// Fills a catalogue in with what is known about its titles.
pub fn fill(paths: &Paths, cat: &mut Catalog) {
    load(&paths.details()).fill(cat);
}

#[derive(Default)]
struct State {
    /// the folder everything is kept in, and the open catalogue
    open: Option<(PathBuf, Arc<Catalog>)>,
    /// goes up when another provider or catalogue is opened: work for the one before stops
    no: u64,
    playing: bool,
    stop: bool,
}

struct Shared {
    st: Mutex<State>,
    changed: Condvar,
    send: Box<dyn Fn(Got) + Send + Sync>,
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
}

pub struct Details {
    sh: Arc<Shared>,
}

impl Details {
    /// `None`: nothing is looked up (builds without the title database).
    pub fn new(places: Option<Places>, send: impl Fn(Got) + Send + Sync + 'static) -> Details {
        let sh = Arc::new(Shared { st: Mutex::default(), changed: Condvar::new(), send: Box::new(send) });
        if let Some(p) = places {
            let s = sh.clone();
            let _ = std::thread::Builder::new().name("details".into()).spawn(move || work(&s, &p));
        }
        Details { sh }
    }

    /// The catalogue open now; `None` when there is none.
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
        let (no, dir, cat) = {
            let mut st = sh.st();
            loop {
                if st.stop {
                    return;
                }
                if st.no != done {
                    done = st.no;
                    if let Some((d, c)) = st.open.clone() {
                        break (st.no, d, c);
                    }
                }
                st = sh.changed.wait(st).unwrap_or_else(|e| e.into_inner());
            }
        };
        attend(sh, places, &agent, no, &dir, cat);
    }
}

/// Looks after one open catalogue until another is opened.
fn attend(sh: &Shared, places: &Places, agent: &ureq::Agent, no: u64, dir: &Path, mut cat: Arc<Catalog>) {
    // downloaded copies of the database, from before it was packed
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if name.ends_with(".gz") && (name.starts_with("wikidata-") || name.starts_with("tvmaze-")) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let mut store = load(dir);
    let mut retry = places.retry;
    // the catalogue may have been read before the last lookup was saved
    let mut fresh = store.unfilled(&cat);
    let mut doing = Doing::Nothing;
    loop {
        let lines = status_lines(&store.counts(&cat), doing);
        let filled = std::mem::take(&mut fresh).then(|| {
            let mut c = (*cat).clone();
            store.fill(&mut c);
            Arc::new(c)
        });
        (sh.send)(Got { base: cat.clone(), cat: filled.clone(), lines });
        cat = filled.unwrap_or(cat);
        let pause = match doing {
            Doing::Failed => {
                let p = retry;
                retry = (retry * 2).min(RETRY_MOST);
                p
            }
            _ => Duration::ZERO,
        };
        if !sh.wait(no, pause) {
            return;
        }
        while !store.due(&cat, &places.database.list, now_secs(), false) {
            if !sh.wait(no, LOOK_AGAIN) {
                return;
            }
        }
        if doing != Doing::Reading {
            doing = Doing::Reading;
            (sh.send)(Got { base: cat.clone(), cat: None, lines: status_lines(&store.counts(&cat), doing) });
        }
        match look_up(sh, places, agent, no, dir, &cat, &mut store) {
            Ok(Some(changed)) => {
                fresh = changed;
                doing = Doing::Nothing;
                retry = places.retry;
            }
            Ok(None) => {} // a video started, or another provider was opened
            Err(e) => {
                log::line(&format!("details: {e}"));
                doing = Doing::Failed;
            }
        }
    }
}

/// Reads what is due. `None`: it had to stop; true: something new is known.
fn look_up(sh: &Shared, places: &Places, agent: &ureq::Agent, no: u64, dir: &Path, cat: &Catalog, store: &mut Store) -> Result<Option<bool>, String> {
    let began = Instant::now();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut job = store.begin(cat, &places.database.list, now_secs(), false).map_err(|e| e.to_string())?;
    for s in job.files().to_vec() {
        let file = match s {
            Source::Wikidata => &places.database.wikidata,
            Source::TvMaze => &places.database.tvmaze,
        };
        read(&mut job, s.name(), store, &mut &file[..]).map_err(|e| format!("{}: {e}", s.name()))?;
    }
    let mut asked = 0;
    while let Some(q) = job.question() {
        if !sh.wait(no, if places.services.is_some() { Duration::ZERO } else { Duration::from_secs(q.pause as u64) }) {
            return Ok(None);
        }
        let answer = ask(agent, places, &q);
        if let Err(e) = &answer {
            log::line(&format!("details: {e}"));
        }
        job.answer(answer.ok().as_deref());
        asked += 1;
    }
    if job.wants_ratings() {
        let file = dir.join("ratings.gz");
        let kept = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t < RATINGS_KEPT);
        let got = if kept { Ok(true) } else { download(sh, agent, no, &places.ratings, &file) };
        // the details are taken in without them
        let open = || std::fs::File::open(&file).map_err(|e| e.to_string());
        match got.and_then(|got| if got { read(&mut job, "ratings", store, &mut open()?).map(|_| true) } else { Ok(false) }) {
            Ok(true) => {}
            Ok(false) => return Ok(None),
            Err(e) => {
                let _ = std::fs::remove_file(&file);
                log::line(&format!("details: IMDb's ratings: {e}"));
            }
        }
    }
    let changed = store.finish(job, now_secs()).map_err(|e| e.to_string())?;
    let file = dir.join("store.json");
    let tmp = file.with_extension("tmp");
    if let Err(e) = std::fs::write(&tmp, store.to_text()).and_then(|_| std::fs::rename(&tmp, &file)) {
        log::line(&format!("details: could not be saved: {e}"));
    }
    let c = store.counts(cat);
    log::line(&format!("details: {} of {} titles found, {} rated, {asked} questions, in {:.1} s", c.found, c.titles, c.rated, began.elapsed().as_secs_f32()));
    Ok(Some(changed))
}

fn read(job: &mut Job, what: &str, store: &Store, f: &mut dyn Read) -> Result<(), String> {
    let text = |e: iptviewer_core::Error| e.to_string();
    job.open(what, store).map_err(text)?;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        match f.read(&mut buf).map_err(|e| e.to_string())? {
            0 => return job.close().map_err(text),
            n => job.feed(&buf[..n]).map_err(text)?,
        }
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        // a slow line may need long for IMDb's file
        .timeout_global(Some(Duration::from_secs(1800)))
        .http_status_as_error(false)
        .tls_config(tls)
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// Sends a question and gives the answer's text.
fn ask(agent: &ureq::Agent, places: &Places, q: &Question) -> Result<String, String> {
    let service = if q.query.is_some() { "Wikidata" } else { "TVmaze" };
    let url = match &places.services {
        Some(to) => format!("{to}/{}", q.url.splitn(4, '/').nth(3).unwrap_or("")),
        None => q.url.clone(),
    };
    // (an address may hold a title's name: it is not put in the log)
    let r = match &q.query {
        Some(query) => agent.post(&url).header("Accept", "application/sparql-results+json").send_form([("query", query)]),
        None => agent.get(&url).call(),
    };
    let mut r = r.map_err(|_| format!("{service} could not be reached"))?;
    match r.status().as_u16() {
        200 => r.body_mut().read_to_string().map_err(|_| format!("{service}'s answer could not be read")),
        s => Err(format!("{service}: status {s}")),
    }
}

fn get(agent: &ureq::Agent, url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    let r = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    match r.status().as_u16() {
        200 => Ok(r),
        s => Err(format!("{url}: status {s}")),
    }
}

/// Downloads to `file`, which is there only once it is whole. False: it had to stop.
fn download(sh: &Shared, agent: &ureq::Agent, no: u64, url: &str, file: &Path) -> Result<bool, String> {
    let mut r = get(agent, url)?;
    let tmp = file.with_extension("part");
    let mut out = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut body = r.body_mut().as_reader();
    let mut buf = vec![0u8; 65536];
    loop {
        if !sh.go_on(no) {
            drop(out);
            let _ = std::fs::remove_file(&tmp);
            return Ok(false);
        }
        match body.read(&mut buf).map_err(|e| format!("{url}: {e}"))? {
            0 => break,
            n => out.write_all(&buf[..n]).map_err(|e| e.to_string())?,
        }
    }
    drop(out);
    std::fs::rename(&tmp, file).map_err(|e| e.to_string())?;
    Ok(true)
}
