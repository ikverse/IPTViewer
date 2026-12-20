//! Pictures on background threads: posters are downloaded once, kept in the poster folder,
//! and shrunk to tile size; left-off pictures are read from the frame folder. The newest
//! request is served first, so what is on screen now comes before what scrolled away.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::paths::Paths;

/// Largest poster kept in memory: the Home banner is the biggest use.
const POSTER_MAX: (u32, u32) = (480, 720);
const STILL_MAX: (u32, u32) = (640, 360);
const POSTER_BYTES_MAX: u64 = 16 * 1024 * 1024;

pub enum Fetch {
    /// slot in the screens' poster list, address
    Poster(usize, String),
    /// position key, left-off picture file
    Still(String, PathBuf),
}

/// A decoded picture (RGBA, 8 bits per channel); plain data so it can cross threads.
pub struct Pic {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Pic {
    pub fn to_image(&self) -> slint::Image {
        slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&self.rgba, self.width, self.height))
    }
}

pub enum Done {
    Poster(usize, Option<Pic>),
    Still(String, Option<Pic>),
}

struct Queue {
    jobs: Mutex<Vec<Fetch>>,
    ready: Condvar,
    stop: AtomicBool,
}

pub struct Loader {
    q: Arc<Queue>,
    /// the open provider's folder (its poster cache)
    paths: Arc<Mutex<Paths>>,
}

impl Loader {
    /// `threads` workers; `done` is called on a worker thread for every finished request.
    pub fn new(paths: Paths, threads: usize, done: Arc<dyn Fn(Done) + Send + Sync>) -> Loader {
        let q = Arc::new(Queue { jobs: Mutex::new(Vec::new()), ready: Condvar::new(), stop: AtomicBool::new(false) });
        let agent = agent();
        let paths = Arc::new(Mutex::new(paths));
        for n in 0..threads.max(1) {
            let (q, paths, done, agent) = (q.clone(), paths.clone(), done.clone(), agent.clone());
            let _ = std::thread::Builder::new().name(format!("pictures-{n}")).spawn(move || work(&q, &paths, &agent, &*done));
        }
        Loader { q, paths }
    }

    /// Another provider is open: its poster cache from now on.
    pub fn set_paths(&self, p: Paths) {
        self.clear();
        *self.paths.lock().unwrap_or_else(|e| e.into_inner()) = p;
    }

    pub fn ask(&self, f: Fetch) {
        self.q.jobs.lock().unwrap_or_else(|e| e.into_inner()).push(f);
        self.q.ready.notify_one();
    }

    /// Forget requests not started yet (a new catalogue replaces the poster list).
    pub fn clear(&self) {
        self.q.jobs.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.q.stop.store(true, Ordering::SeqCst);
        self.q.ready.notify_all();
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).tls_config(tls).user_agent("IPTViewer").build().into()
}

fn work(q: &Queue, paths: &Mutex<Paths>, agent: &ureq::Agent, done: &(dyn Fn(Done) + Send + Sync)) {
    loop {
        let job = {
            let mut jobs = q.jobs.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if q.stop.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(j) = jobs.pop() {
                    break j;
                }
                jobs = q.ready.wait(jobs).unwrap_or_else(|e| e.into_inner());
            }
        };
        match job {
            Fetch::Poster(i, url) => {
                let p = paths.lock().unwrap_or_else(|e| e.into_inner()).clone();
                done(Done::Poster(i, poster(&p, agent, &url)))
            }
            Fetch::Still(key, file) => done(Done::Still(key, std::fs::read(&file).ok().and_then(|b| decode(&b, STILL_MAX)))),
        }
    }
}

/// The cached copy, else a download (kept for next time). `None` when it cannot be had.
fn poster(paths: &Paths, agent: &ureq::Agent, url: &str) -> Option<Pic> {
    let file = paths.poster_of(url);
    if let Ok(bytes) = std::fs::read(&file) {
        if let Some(p) = decode(&bytes, POSTER_MAX) {
            return Some(p);
        }
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }
    let bytes = agent.get(url).call().ok()?.body_mut().with_config().limit(POSTER_BYTES_MAX).read_to_vec().ok()?;
    let pic = decode(&bytes, POSTER_MAX)?;
    let tmp = file.with_extension("part");
    if std::fs::write(&tmp, &bytes).is_ok() {
        let _ = std::fs::rename(&tmp, &file);
    }
    Some(pic)
}

/// Decodes and shrinks to fit `max`, keeping the proportions.
pub fn decode(bytes: &[u8], max: (u32, u32)) -> Option<Pic> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > max.0 || img.height() > max.1 { img.resize(max.0, max.1, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    Some(Pic { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() })
}
