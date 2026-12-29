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

/// Slots and position keys are places in the catalogue: each request carries the number of the
/// catalogue it was made for, so a picture that arrives after another took its place is known.
pub enum Fetch {
    /// slot in the screens' poster list, address
    Poster(u64, usize, String),
    /// position key, left-off picture file
    Still(u64, String, PathBuf),
}

type Pixels = slint::SharedPixelBuffer<slint::Rgba8Pixel>;

/// A decoded picture (RGBA, 8 bits per channel). The pixels are already in the form the
/// screens share, made on the picture threads, so handing them over copies nothing
/// (2026-12-28: copying them held up scrolling).
pub struct Pic {
    pixels: Pixels,
    /// a poster's copy for the poster tiles: 2:3, tile size, its corners already round
    /// (`with_tile`)
    pub tile: Option<Box<Pic>>,
}

/// The poster tiles' copy: 320x480 at most, the tile's 10px corner on its 199px width.
const TILE_MAX: (u32, u32) = (320, 480);

impl Pic {
    fn of(img: &image::RgbaImage) -> Pic {
        Pic { pixels: Pixels::clone_from_slice(img.as_raw(), img.width(), img.height()), tile: None }
    }

    pub fn to_image(&self) -> slint::Image {
        slint::Image::from_rgba8(self.pixels.clone())
    }

    /// The tile copy as a picture, when there is one.
    pub fn tile_image(&self) -> Option<slint::Image> {
        self.tile.as_ref().map(|t| t.to_image())
    }

    /// Adds the poster tiles' copy (2026-12-21): cut to 2:3 from the middle, as the tile's
    /// cover fit does, shrunk to tile size, with the tile's round corners in its
    /// transparency. A tile then needs no rounded clip, which made Slint draw every tile
    /// off-screen first on each frame and scrolling stutter.
    pub fn with_tile(mut self) -> Pic {
        self.tile = rounded_tile(&self).map(Box::new);
        self
    }
}

fn rounded_tile(p: &Pic) -> Option<Pic> {
    let (width, height) = (p.pixels.width(), p.pixels.height());
    let img = image::RgbaImage::from_raw(width, height, p.pixels.as_bytes().to_vec())?;
    // the middle 2:3 of it
    let (w, h) = (width as f32, height as f32);
    let (cw, ch) = if w / h > 2.0 / 3.0 { (h * 2.0 / 3.0, h) } else { (w, w * 3.0 / 2.0) };
    let (cw, ch) = ((cw.round() as u32).clamp(1, width), (ch.round() as u32).clamp(1, height));
    let cut = image::imageops::crop_imm(&img, (width - cw) / 2, (height - ch) / 2, cw, ch).to_image();
    let mut t = if cw > TILE_MAX.0 { image::imageops::resize(&cut, TILE_MAX.0, TILE_MAX.1, image::imageops::FilterType::Triangle) } else { cut };
    let r = t.width() as f32 * 10.0 / 199.0;
    round_corners(&mut t, r);
    Some(Pic::of(&t))
}

/// Makes the corners outside a circle of `r` transparent, with a soft edge one pixel wide.
fn round_corners(img: &mut image::RgbaImage, r: f32) {
    let (w, h) = (img.width(), img.height());
    let n = (r.ceil() as u32).min(w / 2).min(h / 2);
    for y in 0..n {
        for x in 0..n {
            // distance of the pixel's centre from the corner circle's centre
            let (dx, dy) = (r - (x as f32 + 0.5), r - (y as f32 + 0.5));
            let cover = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            if cover >= 1.0 {
                continue;
            }
            for (px, py) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                let a = &mut img.get_pixel_mut(px, py).0[3];
                *a = (*a as f32 * cover).round() as u8;
            }
        }
    }
}

pub enum Done {
    Poster(u64, usize, Option<Pic>),
    Still(u64, String, Option<Pic>),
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
            Fetch::Poster(no, i, url) => {
                let p = paths.lock().unwrap_or_else(|e| e.into_inner()).clone();
                done(Done::Poster(no, i, poster(&p, agent, &url).map(Pic::with_tile)))
            }
            Fetch::Still(no, key, file) => done(Done::Still(no, key, std::fs::read(&file).ok().and_then(|b| decode(&b, STILL_MAX)))),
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
    Some(Pic::of(&img.to_rgba8()))
}
