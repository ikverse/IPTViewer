//! Posters for movies and series the provider sends none for (or whose poster cannot be
//! downloaded). From free services that need no key or account, in this order:
//!
//! 1. Series: TVmaze (api.tvmaze.com), searched by title. Its pictures are CC BY-SA:
//!    Settings › About credits it.
//! 2. Movies and series: Wikipedia, the picture at the top of the title's article. Arabic
//!    titles ask Arabic Wikipedia first, then English; other titles English only.
//! 3. A frame of the stream itself, about a tenth of the way in, taken by a second, hidden
//!    player (no window, no sound).
//!
//! Only the title is sent, nothing else. One title at a time, on one background thread,
//! newest request first, so what is on screen now comes first; at least half a second
//! between two calls to a service; "too many requests" waits and asks again. Nothing runs
//! while something is playing. What is found is kept in the provider's `art` folder; titles
//! for which nothing was found are remembered there too.
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::log;
use crate::paths::Paths;
use crate::posters::{decode, Pic};
use iptviewer_core::art as rules;

/// The services' addresses, the User-Agent and the matching rules live in the core, shared
/// with the TV.
pub use iptviewer_core::art::{simple, Sources, USER_AGENT};

const ART_MAX: (u32, u32) = (480, 720);
const BYTES_MAX: u64 = 16 * 1024 * 1024;

/// Takes one frame of a stream into a picture file.
pub trait Grabber: Send + Sync {
    /// Writes a picture of `url` to `out`. Gives up when `cancel` turns true.
    fn grab(&self, url: &str, out: &Path, cancel: &AtomicBool) -> Result<(), String>;
}

/// The stream to take a frame from; worked out on the art thread (a series asks the
/// provider for its episodes first). `None`: no frame for this title.
pub type StreamOf = Box<dyn FnOnce() -> Option<String> + Send>;

pub struct ArtJob {
    /// the screens' poster slot
    pub slot: usize,
    /// stable name for the cache: "movie:<merge key>" or "series:<merge key>"
    pub key: String,
    pub series: bool,
    pub title: String,
    pub year: Option<i32>,
    pub stream: Option<StreamOf>,
}

pub enum Found {
    Pic(Pic),
    /// nothing to be had (remembered)
    Nothing,
    /// playback started before this title was done: ask again later
    Later,
}

struct State {
    jobs: Vec<ArtJob>,
    paths: Option<Paths>,
    misses: HashSet<String>,
}

struct Shared {
    st: Mutex<State>,
    ready: Condvar,
    stop: AtomicBool,
    playing: AtomicBool,
    generation: AtomicU64,
}

pub struct Art {
    sh: Arc<Shared>,
}

/// Called on the art thread: (generation, slot, result).
pub type ArtDone = Arc<dyn Fn(u64, usize, Found) + Send + Sync>;

impl Art {
    pub fn new(sources: Sources, grabber: Option<Arc<dyn Grabber>>, done: ArtDone) -> Art {
        let sh = Arc::new(Shared {
            st: Mutex::new(State { jobs: vec![], paths: None, misses: HashSet::new() }),
            ready: Condvar::new(),
            stop: AtomicBool::new(false),
            playing: AtomicBool::new(false),
            generation: AtomicU64::new(1),
        });
        let s2 = sh.clone();
        let _ = std::thread::Builder::new().name("art".into()).spawn(move || work(&s2, &sources, grabber.as_deref(), &*done));
        Art { sh }
    }

    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.sh.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new provider (or catalogue): forget waiting requests. Returns the new generation,
    /// which every result carries.
    pub fn reset(&self, paths: Option<Paths>) -> u64 {
        let g = self.sh.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let mut st = self.st();
        st.jobs.clear();
        if let Some(p) = &paths {
            // version 3 looks in new places: what the earlier versions found nothing for is
            // tried once more
            let _ = std::fs::remove_file(p.art().join("misses.txt"));
        }
        st.misses = paths.as_ref().map(|p| read_misses(&p.art_misses())).unwrap_or_default();
        st.paths = paths;
        g
    }

    /// Playing: nothing is looked up (and a frame being taken stops).
    pub fn set_playing(&self, on: bool) {
        self.sh.playing.store(on, Ordering::SeqCst);
        if !on {
            self.sh.ready.notify_all();
        }
    }

    pub fn ask(&self, job: ArtJob) {
        self.st().jobs.push(job);
        self.sh.ready.notify_one();
    }
}

impl Drop for Art {
    fn drop(&mut self) {
        self.sh.stop.store(true, Ordering::SeqCst);
        self.sh.playing.store(true, Ordering::SeqCst); // stops a frame being taken
        self.sh.ready.notify_all();
    }
}

fn read_misses(file: &Path) -> HashSet<String> {
    std::fs::read_to_string(file).map(|t| t.lines().map(|l| l.to_string()).filter(|l| !l.is_empty()).collect()).unwrap_or_default()
}

fn work(sh: &Shared, src: &Sources, grabber: Option<&dyn Grabber>, done: &(dyn Fn(u64, usize, Found) + Send + Sync)) {
    let net = Net::new(src);
    loop {
        let (mut job, paths, g_no) = {
            let mut st = sh.st.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if sh.stop.load(Ordering::SeqCst) {
                    return;
                }
                if !sh.playing.load(Ordering::SeqCst) && st.paths.is_some() {
                    if let Some(j) = st.jobs.pop() {
                        break (j, st.paths.clone().unwrap(), sh.generation.load(Ordering::SeqCst));
                    }
                }
                st = sh.ready.wait_timeout(st, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
            }
        };
        let file = paths.art_of(&job.key);
        if let Some(p) = std::fs::read(&file).ok().and_then(|b| decode(&b, ART_MAX)) {
            done(g_no, job.slot, Found::Pic(p.with_tile()));
            continue;
        }
        if sh.st.lock().unwrap_or_else(|e| e.into_inner()).misses.contains(&job.key) {
            done(g_no, job.slot, Found::Nothing);
            continue;
        }
        // 1. TVmaze (series), 2. Wikipedia
        let mut pic = None;
        if job.series {
            pic = net.tvmaze_poster(&job.title, job.year, &sh.playing);
        }
        if pic.is_none() {
            pic = net.wiki_poster(&job.title, job.series, job.year, &sh.playing);
        }
        if let Some((bytes, p)) = pic {
            keep(&file, &bytes);
            done(g_no, job.slot, Found::Pic(p.with_tile()));
            continue;
        }
        if sh.playing.load(Ordering::SeqCst) {
            done(g_no, job.slot, Found::Later); // cut short by playback: not a miss
            continue;
        }
        // 3. a frame of the stream
        let mut later = false;
        if let (Some(g), Some(stream)) = (grabber, job.stream.take()) {
            if !sh.playing.load(Ordering::SeqCst) {
                if let Some(url) = stream() {
                    let tmp = file.with_extension("grab.jpg");
                    let r = g.grab(&url, &tmp, &sh.playing);
                    drop(url);
                    match r {
                        Ok(()) => {
                            let bytes = std::fs::read(&tmp).unwrap_or_default();
                            let _ = std::fs::remove_file(&tmp);
                            if let Some(p) = decode(&bytes, ART_MAX) {
                                keep(&file, &bytes);
                                done(g_no, job.slot, Found::Pic(p.with_tile()));
                                continue;
                            }
                        }
                        Err(e) => {
                            let _ = std::fs::remove_file(&tmp);
                            if sh.playing.load(Ordering::SeqCst) || sh.stop.load(Ordering::SeqCst) {
                                later = true;
                            } else {
                                log::line(&format!("poster frame: {}", log::mask(&e)));
                            }
                        }
                    }
                }
            } else {
                later = true;
            }
        }
        if later || sh.generation.load(Ordering::SeqCst) != g_no {
            done(g_no, job.slot, Found::Later);
            continue;
        }
        // nothing: remember it, so it is not looked up again
        let mut st = sh.st.lock().unwrap_or_else(|e| e.into_inner());
        if st.misses.insert(job.key.clone()) {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(paths.art_misses()) {
                let _ = writeln!(f, "{}", job.key);
            }
        }
        drop(st);
        done(g_no, job.slot, Found::Nothing);
    }
}

fn keep(file: &PathBuf, bytes: &[u8]) {
    let tmp = file.with_extension("part");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, file);
    }
}

/// The calls to the services: one at a time, at least half a second apart for each service.
struct Net<'a> {
    agent: ureq::Agent,
    src: &'a Sources,
    last: std::cell::RefCell<std::collections::HashMap<String, Instant>>,
}

impl<'a> Net<'a> {
    fn new(src: &'a Sources) -> Net<'a> {
        let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .tls_config(tls)
            .user_agent(USER_AGENT)
            // a new connection for each call, as TVmaze asks
            .max_idle_connections(0)
            .build()
            .into();
        Net { agent, src, last: Default::default() }
    }

    fn space(&self, service: &str) {
        let gap = Duration::from_millis(500);
        let mut m = self.last.borrow_mut();
        if let Some(t) = m.get(service) {
            let since = t.elapsed();
            if since < gap {
                std::thread::sleep(gap - since);
            }
        }
        m.insert(service.to_string(), Instant::now());
    }

    /// A GET; waits and asks again when the service says "too many requests" (429).
    fn get(&self, service: &str, url: &str, stop: &AtomicBool) -> Option<Vec<u8>> {
        for _ in 0..3 {
            if stop.load(Ordering::SeqCst) {
                return None;
            }
            self.space(service);
            let mut resp = match self.agent.get(url).call() {
                Ok(r) => r,
                Err(e) => {
                    log::line(&format!("posters: {}", log::mask(&e.to_string())));
                    return None;
                }
            };
            let status = resp.status().as_u16();
            if status == 429 {
                let wait = resp.headers().get("Retry-After").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(2).clamp(1, 10);
                std::thread::sleep(Duration::from_secs(wait));
                continue;
            }
            if !(200..300).contains(&status) {
                return None;
            }
            return resp.body_mut().with_config().limit(BYTES_MAX).read_to_vec().ok();
        }
        None
    }

    fn json(&self, service: &str, url: &str, stop: &AtomicBool) -> Option<Value> {
        serde_json::from_slice(&self.get(service, url, stop)?).ok()
    }

    /// A picture, only from the services' own picture addresses.
    fn picture(&self, url: &str, stop: &AtomicBool) -> Option<(Vec<u8>, Pic)> {
        let from = rules::picture_allowed(self.src, url)?;
        let bytes = self.get(from, url, stop)?;
        let p = decode(&bytes, ART_MAX)?;
        Some((bytes, p))
    }

    /// TVmaze: of the shows its search finds for the title (best first), the first whose
    /// name is the title and, when the year is known, that started within a year of it.
    fn tvmaze_poster(&self, title: &str, year: Option<i32>, stop: &AtomicBool) -> Option<(Vec<u8>, Pic)> {
        let base = &self.src.tvmaze;
        let found = self.json(base, &rules::tvmaze_url(base, title), stop)?;
        rules::tvmaze_pick(&found, title, year).iter().find_map(|u| self.picture(u, stop))
    }

    /// Wikipedia: Arabic titles ask Arabic Wikipedia first, then English; others English.
    fn wiki_poster(&self, title: &str, series: bool, year: Option<i32>, stop: &AtomicBool) -> Option<(Vec<u8>, Pic)> {
        rules::wiki_sites(self.src, title).into_iter().find_map(|base| self.wiki_one(base, title, series, year, stop))
    }

    /// The picture at the top of the article about this title: of the first five search
    /// hits, the first whose name is the title (a "(film)", "(TV series)", "(2026 film)" or
    /// "(مسلسل)" after it is fine), that is a film or a series by its short description or
    /// those brackets (an article with neither is taken on its name), and that gives no
    /// other year when the year is known.
    fn wiki_one(&self, base: &str, title: &str, series: bool, year: Option<i32>, stop: &AtomicBool) -> Option<(Vec<u8>, Pic)> {
        let found = self.json(base, &rules::wiki_url(base, title), stop)?;
        rules::wiki_pick(&found, title, series, year).iter().find_map(|u| self.picture(u, stop))
    }
}

/// The real frame taker: a second libmpv player with no window (`vo=null`) and no sound.
pub struct MpvGrabber;

impl Grabber for MpvGrabber {
    fn grab(&self, url: &str, out: &Path, cancel: &AtomicBool) -> Result<(), String> {
        use iptviewer_player::{Player, PlayerConfig, PlayerEvent};
        let opts = [("vo", "null"), ("ao", "null"), ("aid", "no"), ("sid", "no"), ("mute", "yes")];
        let config = PlayerConfig { volume: 0, hwdec: "no".into(), extra_options: opts.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..PlayerConfig::default() };
        let (p, rx) = Player::with_channel(config).map_err(|e| e.0)?;
        p.load(url, 0.0).map_err(|e| e.0)?;
        let started = Instant::now();
        let end = started + Duration::from_secs(40);
        let mut target: Option<f64> = None;
        let mut asked = false;
        let r = loop {
            if cancel.load(Ordering::SeqCst) {
                break Err("stopped: playback started".into());
            }
            if Instant::now() > end {
                break Err("no picture in time".into());
            }
            // no length after a few seconds (a live stream): take what is there
            if target.is_none() && started.elapsed() > Duration::from_secs(8) {
                target = Some(p.position());
            }
            let Ok(ev) = rx.recv_timeout(Duration::from_millis(200)) else {
                if let Some(t) = target {
                    if !asked && p.position() >= t - 0.5 && p.position() > 0.0 {
                        asked = true;
                        p.save_frame(out).map_err(|e| e.0)?;
                    }
                }
                continue;
            };
            match ev {
                PlayerEvent::Duration(d) if target.is_none() && d > 1.0 => {
                    let t = (d * 0.1).min(d - 1.0).max(0.0);
                    target = Some(t);
                    let _ = p.seek_to(t);
                }
                PlayerEvent::Position(x) => {
                    if let Some(t) = target {
                        if !asked && x >= t - 0.5 {
                            asked = true;
                            p.save_frame(out).map_err(|e| e.0)?;
                        }
                    }
                }
                PlayerEvent::FrameSaved(r) => break r.map(|_| ()),
                PlayerEvent::Ended(iptviewer_player::EndReason::Error(e)) => break Err(e),
                PlayerEvent::Ended(_) if !asked => break Err("the stream ended".into()),
                _ => {}
            }
        };
        let _ = p.stop();
        r
    }
}
