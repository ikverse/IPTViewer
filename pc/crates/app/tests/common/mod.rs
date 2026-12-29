//! Test helpers: a made-up Xtream provider on 127.0.0.1, a fake player, and the app on
//! the screens' headless window (no window on screen, no sound).
//! Every name, title and password here is invented for these tests.

#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iptviewer_app::app::{App, Inbox, Outside};
use iptviewer_app::art::{Grabber, Sources};
use iptviewer_app::paths::Paths;
use iptviewer_app::playback::Video;
use iptviewer_app::secrets::{provider_entry, Login, Secrets};
use iptviewer_ui::headless::Stage;

pub const USER: &str = "demo-viewer";
pub const PASS: &str = "S3cret-Pass-4417";
/// a made-up key as version 2 kept it (deleted at start now)
pub const TMDB_KEY: &str = "made-up-tmdb-key-5521";

// ------------------------------------------------------------------ the fake provider

pub struct Provider {
    pub password: String,
    pub status: String,
    pub exp: i64,
    /// answer get_vod_streams with an error (a failed sync)
    pub fail_vod: bool,
    /// add an SD copy of Paper Lantern (stream 204), for the player's Quality
    pub two_copies: bool,
    /// holds back the two series lists (get_series_categories, get_series): 0 answer,
    /// 1 do not answer yet, 2 answer get_series_categories and send get_series's first
    /// SERIES_PART bytes, then hold the rest until it is 0 again
    pub series_gate: u8,
    /// add the movie Brand New Day (stream 205), added after the title database was made
    pub new_movie: bool,
    /// a new movie, series and channel at the start of their lists: every place in them moves
    pub front: bool,
    /// add a "BEIN SPORT 1 HD" channel (stream 14), for Live TV › Matches
    pub bein: bool,
    /// instead of the usual movies, this many made-up ones, each with its own large poster
    /// (examples/scroll.rs)
    pub many: usize,
    /// instead of the usual channels, this many made-up ones (examples/scroll.rs `--live`)
    pub channels: usize,
    /// their posters cannot be had: the coloured tiles stay
    pub no_pictures: bool,
    /// every request line received
    pub requests: Vec<String>,
}

/// How much of a held get_series answer is sent (blank space before the list: 0.3 MB).
pub const SERIES_PART: usize = 300_000;

pub struct Server {
    pub port: u16,
    pub state: Arc<Mutex<Provider>>,
}

impl Server {
    pub fn start() -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(Provider { password: PASS.into(), status: "Active".into(), exp: 1_893_456_000, fail_vod: false, two_copies: false, new_movie: false, front: false, series_gate: 0, bein: false, many: 0, channels: 0, no_pictures: false, requests: vec![] }));
        let st = state.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let st = st.clone();
                std::thread::spawn(move || serve(s, &st, port));
            }
        });
        Server { port, state }
    }
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
    pub fn set(&self, f: impl FnOnce(&mut Provider)) {
        f(&mut self.state.lock().unwrap());
    }
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn serve(s: TcpStream, st: &Mutex<Provider>, port: u16) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut first = String::new();
    if r.read_line(&mut first).is_err() {
        return;
    }
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
    }
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    st.lock().unwrap().requests.push(path.clone());
    let gate = || st.lock().unwrap().series_gate;
    let series_list = path.ends_with("action=get_series");
    let gated = (series_list || path.ends_with("action=get_series_categories")) && gate() != 0;
    while gated && gate() == 1 {
        std::thread::sleep(Duration::from_millis(5));
    }
    let (status, ctype, body): (&str, &str, Vec<u8>) = if path.starts_with("/img/") && st.lock().unwrap().no_pictures {
        ("404 Not Found", "text/plain", b"no".to_vec())
    } else if path.starts_with("/img/") {
        let many = st.lock().unwrap().many > 0;
        if many { ("200 OK", "image/jpeg", big_poster(&path)) } else { ("200 OK", "image/png", png()) }
    } else if let Some(q) = path.strip_prefix("/player_api.php?") {
        let params: Vec<(String, String)> = q.split('&').filter_map(|kv| kv.split_once('=').map(|(k, v)| (decode(k), decode(v)))).collect();
        let get = |k: &str| params.iter().find(|p| p.0 == k).map(|p| p.1.clone()).unwrap_or_default();
        let p = st.lock().unwrap();
        let ok = get("username") == USER && get("password") == p.password;
        let action = get("action");
        if !ok {
            ("200 OK", "application/json", br#"{"user_info":{"auth":0}}"#.to_vec())
        } else if action.is_empty() {
            let body = format!(
                r#"{{"user_info":{{"username":"{USER}","password":"{}","auth":1,"status":"{}","exp_date":"{}","max_connections":"1","active_cons":"0","allowed_output_formats":["m3u8","ts"]}},"server_info":{{"url":"127.0.0.1","port":"{port}","server_protocol":"http","timezone":"UTC"}}}}"#,
                p.password, p.status, p.exp
            );
            ("200 OK", "application/json", body.into_bytes())
        } else if action == "get_vod_streams" && p.fail_vod {
            ("500 Internal Server Error", "text/plain", b"broken".to_vec())
        } else {
            let mut body = list(&action, &get("series_id"), port);
            if gated && series_list {
                body = " ".repeat(SERIES_PART) + &body;
            }
            if action == "get_vod_streams" && p.many > 0 {
                let one = |n: usize| format!(r#"{{"num":{n},"name":"Made Up Film {n}","stream_id":{},"category_id":"20","stream_icon":"http://127.0.0.1:{port}/img/{n}.jpg","container_extension":"mp4"}}"#, 1000 + n);
                body = format!("[{}]", (1..=p.many).map(one).collect::<Vec<_>>().join(","));
            }
            if p.front {
                let first = match action.as_str() {
                    "get_live_streams" => r#"{"num":9,"name":"BRAND NEW CHANNEL HD","stream_id":19,"category_id":"1"},"#,
                    "get_vod_streams" => r#"{"num":9,"name":"Early Bird","stream_id":209,"category_id":"20","container_extension":"mp4"},"#,
                    "get_series" => r#"{"num":9,"name":"Morning Tide","series_id":509,"category_id":"30"},"#,
                    _ => "",
                };
                body = body.replacen('[', &format!("[{first}"), 1);
            }
            if action == "get_live_streams" && p.channels > 0 {
                let one = |n: usize| format!(r#"{{"num":{n},"name":"MADE UP CHANNEL {n}","stream_id":{},"category_id":"1"}}"#, 5000 + n);
                body = format!("[{}]", (1..=p.channels).map(one).collect::<Vec<_>>().join(","));
            }
            if action == "get_live_streams" && p.bein {
                body = body.trim_end().trim_end_matches(']').to_string() + r#",{"num":4,"name":"BEIN SPORT 1 HD","stream_id":14,"category_id":"1"}]"#;
            }
            if action == "get_vod_streams" && p.two_copies {
                body = body.trim_end().trim_end_matches(']').to_string() + r#",{"num":4,"name":"Paper Lantern SD","stream_id":204,"category_id":"20","container_extension":"mkv"}]"#;
            }
            if action == "get_vod_streams" && p.new_movie {
                body = body.trim_end().trim_end_matches(']').to_string() + r#",{"num":5,"name":"Brand New Day","stream_id":205,"category_id":"21","added":"1798300000","container_extension":"mkv"}]"#;
            }
            ("200 OK", "application/json", body.into_bytes())
        }
    } else {
        ("404 Not Found", "text/plain", b"no".to_vec())
    };
    let mut w = s;
    let _ = write!(w, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let mut body = &body[..];
    if gated && series_list && gate() == 2 {
        let _ = w.write_all(&body[..SERIES_PART]);
        let _ = w.flush();
        body = &body[SERIES_PART..];
        while gate() == 2 {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let _ = w.write_all(body);
}

fn list(action: &str, series_id: &str, port: u16) -> String {
    let img = |n: u32| format!("http://127.0.0.1:{port}/img/{n}.png");
    match action {
        "get_live_categories" => r#"[{"category_id":"1","category_name":"DEMO CHANNELS"},{"category_id":"2","category_name":"PRETEND NEWS"}]"#.into(),
        "get_live_streams" => r#"[
            {"num":1,"name":"DEMO ONE HD","stream_id":11,"category_id":"1"},
            {"num":2,"name":"DEMO ONE SD","stream_id":12,"category_id":"1"},
            {"num":3,"name":"PRETEND NEWS 24","stream_id":13,"category_id":"2"}]"#
            .into(),
        "get_vod_categories" => r#"[{"category_id":"20","category_name":"DEMO MOVIES 2026"},{"category_id":"21","category_name":"PRETEND CLASSICS"}]"#.into(),
        "get_vod_streams" => format!(
            r#"[{{"num":1,"name":"Paper Lantern HD","stream_id":201,"category_id":"20","stream_icon":"{}","container_extension":"mp4"}},
            {{"num":2,"name":"Glass Orchard","stream_id":202,"category_id":"20","container_extension":"mkv"}},
            {{"num":3,"name":"[SD] Silent Dunes","stream_id":203,"category_id":"21","container_extension":"mp4"}}]"#,
            img(1)
        ),
        "get_series_categories" => r#"[{"category_id":"30","category_name":"DEMO SERIES"}]"#.into(),
        "get_series" => format!(r#"[{{"num":1,"name":"Quiet Harbour","series_id":501,"cover":"{}","category_id":"30"}}]"#, img(2)),
        "get_series_info" if series_id == "501" => r#"{
            "seasons":[{"season_number":1,"name":"Season 1","episode_count":2},{"season_number":2,"name":"Season 2","episode_count":1}],
            "info":{"name":"Quiet Harbour"},
            "episodes":{
              "1":[{"id":"9101","episode_num":1,"title":"Quiet Harbour S01E01","container_extension":"mp4","season":1,"info":{"duration":"00:25:00"}},
                   {"id":"9102","episode_num":2,"title":"Quiet Harbour S01E02 - The Pier","container_extension":"mp4","season":1,"info":{"duration":"00:26:00"}}],
              "2":[{"id":"9201","episode_num":1,"title":"Quiet Harbour S02E01","container_extension":"mkv","season":2}]}}"#
            .into(),
        _ => "[]".into(),
    }
}

/// A 600x900 JPEG, as large as real providers' posters; the address picks its colours.
fn big_poster(path: &str) -> Vec<u8> {
    let seed = path.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let img = image::RgbImage::from_fn(600, 900, |x, y| {
        let v = (x / 40 * 37 + y / 40 * 91 + seed) % 200;
        image::Rgb([v as u8, ((v + x / 4) % 255) as u8, ((seed >> 8) % 200) as u8])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

fn png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(20, 30, image::Rgba([200, 90, 60, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

// ------------------------------------------------------------------ the fake player

#[derive(Clone, Default)]
pub struct FakeVideo {
    pub calls: Arc<Mutex<Vec<String>>>,
    /// make `load` fail with this text (it may hold the address, as mpv's errors can)
    pub fail_load: Arc<Mutex<Option<String>>>,
}

impl FakeVideo {
    fn rec(&self, s: String) -> Result<(), String> {
        self.calls.lock().unwrap().push(s);
        Ok(())
    }
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    pub fn loads(&self) -> Vec<(String, f64)> {
        self.calls().iter().filter_map(|c| c.strip_prefix("load ")).map(|c| {
            let (u, s) = c.rsplit_once(' ').unwrap();
            (u.to_string(), s.parse().unwrap())
        }).collect()
    }
}

impl Video for FakeVideo {
    fn load(&self, url: &str, start: f64) -> Result<(), String> {
        self.rec(format!("load {url} {start}"))?;
        match self.fail_load.lock().unwrap().clone() {
            Some(t) => Err(t.replace("{url}", url)),
            None => Ok(()),
        }
    }
    fn play(&self) -> Result<(), String> {
        self.rec("play".into())
    }
    fn pause(&self) -> Result<(), String> {
        self.rec("pause".into())
    }
    fn seek_to(&self, s: f64) -> Result<(), String> {
        self.rec(format!("seek {s}"))
    }
    fn stop(&self) -> Result<(), String> {
        self.rec("stop".into())
    }
    fn set_volume(&self, v: u32) -> Result<(), String> {
        self.rec(format!("volume {v}"))
    }
    fn set_mute(&self, on: bool) -> Result<(), String> {
        self.rec(format!("mute {on}"))
    }
    fn select_audio(&self, id: Option<i64>) -> Result<(), String> {
        self.rec(format!("audio {id:?}"))
    }
    fn select_subtitle(&self, id: Option<i64>) -> Result<(), String> {
        self.rec(format!("subs {id:?}"))
    }
    fn save_frame(&self, p: &Path) -> Result<(), String> {
        self.rec(format!("frame {}", p.display()))
    }
}

// ------------------------------------------------------------------ the credential store

#[derive(Clone, Default)]
pub struct TestSecrets(pub Rc<RefCell<HashMap<String, Login>>>);

impl TestSecrets {
    pub fn get(&self, entry: &str) -> Option<Login> {
        self.0.borrow().get(entry).cloned()
    }
    pub fn provider(&self, id: &str) -> Option<Login> {
        self.get(&provider_entry(id))
    }
    pub fn entries(&self) -> Vec<String> {
        let mut v: Vec<String> = self.0.borrow().keys().cloned().collect();
        v.sort();
        v
    }
    pub fn put(&self, entry: &str, l: Login) {
        self.0.borrow_mut().insert(entry.to_string(), l);
    }
}

impl Secrets for TestSecrets {
    fn save(&self, entry: &str, l: &Login) -> Result<(), String> {
        self.put(entry, l.clone());
        Ok(())
    }
    fn load(&self, entry: &str) -> Option<Login> {
        self.get(entry)
    }
    fn delete(&self, entry: &str) -> Result<(), String> {
        self.0.borrow_mut().remove(entry);
        Ok(())
    }
}

// ------------------------------------------------------------------ the frame taker

/// Stands in for the hidden second player: writes a small picture, or fails.
#[derive(Clone, Default)]
pub struct FakeGrabber {
    /// every stream asked for (they hold the password: never printed)
    pub asked: Arc<Mutex<Vec<String>>>,
    pub fail: Arc<Mutex<bool>>,
}

impl Grabber for FakeGrabber {
    fn grab(&self, url: &str, out: &Path, _cancel: &std::sync::atomic::AtomicBool) -> Result<(), String> {
        self.asked.lock().unwrap().push(url.to_string());
        if *self.fail.lock().unwrap() {
            return Err("no picture".into());
        }
        std::fs::write(out, png()).map_err(|e| e.to_string())
    }
}

// ------------------------------------------------------------------ made-up poster services

/// A made-up TVmaze (`/tvmaze/...`), Arabic and English Wikipedia (`/ar/w/api.php`,
/// `/en/w/api.php`) and their pictures (`/pics/...`), on one port. Every name is invented.
#[derive(Default)]
pub struct PostersState {
    /// (path, User-Agent) of every request
    pub requests: Vec<(String, String)>,
    /// TVmaze's shows: (name, premiered "YYYY-MM-DD")
    pub shows: Vec<(String, String)>,
    /// Wikipedia articles: (site "ar" | "en", title, short description); each has a picture
    pub pages: Vec<(String, String, String)>,
    /// answer the next n requests with 429 first
    pub busy: u32,
}

pub struct FakePosters {
    pub port: u16,
    pub state: Arc<Mutex<PostersState>>,
}

impl FakePosters {
    pub fn start() -> FakePosters {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let state: Arc<Mutex<PostersState>> = Arc::default();
        let st = state.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let st = st.clone();
                std::thread::spawn(move || serve_posters(s, &st));
            }
        });
        FakePosters { port, state }
    }
    pub fn show(&self, name: &str, premiered: &str) {
        self.state.lock().unwrap().shows.push((name.into(), premiered.into()));
    }
    pub fn page(&self, site: &str, title: &str, description: &str) {
        self.state.lock().unwrap().pages.push((site.into(), title.into(), description.into()));
    }
    pub fn sources(&self) -> Sources {
        let b = format!("http://127.0.0.1:{}", self.port);
        Sources { tvmaze: format!("{b}/tvmaze"), wiki_ar: format!("{b}/ar"), wiki_en: format!("{b}/en"), pictures: vec![format!("{b}/pics/")] }
    }
    pub fn requests(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().requests.clone()
    }
}

/// The value of `key` in a request path's query, decoded.
pub fn query_value(path: &str, key: &str) -> Option<String> {
    let q = path.split_once('?')?.1;
    q.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| decode(v)))
}

fn serve_posters(s: TcpStream, st: &Mutex<PostersState>) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut first = String::new();
    if r.read_line(&mut first).is_err() {
        return;
    }
    let mut agent = String::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("user-agent") {
                agent = v.trim().to_string();
            }
        }
    }
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    let port = s.local_addr().unwrap().port();
    let mut g = st.lock().unwrap();
    g.requests.push((path.clone(), agent));
    let pic = |name: &str| format!("http://127.0.0.1:{port}/pics/{name}.png");
    let (status, ctype, body): (&str, &str, Vec<u8>) = if g.busy > 0 {
        g.busy -= 1;
        ("429 Too Many Requests", "application/json", b"{}".to_vec())
    } else if path.starts_with("/pics/") {
        ("200 OK", "image/png", png())
    } else if path.starts_with("/tvmaze/search/shows?") {
        let q = query_value(&path, "q").unwrap_or_default().to_lowercase();
        let hits: Vec<String> = g
            .shows
            .iter()
            .enumerate()
            .filter(|(_, (n, _))| n.to_lowercase().contains(&q) || q.contains(&n.to_lowercase()))
            .map(|(i, (n, p))| format!(r#"{{"score":0.9,"show":{{"id":{i},"name":"{n}","premiered":"{p}","image":{{"medium":"{}","original":"{}"}}}}}}"#, pic(&format!("tv{i}m")), pic(&format!("tv{i}"))))
            .collect();
        ("200 OK", "application/json", format!("[{}]", hits.join(",")).into_bytes())
    } else if let Some(site) = ["ar", "en"].into_iter().find(|s| path.starts_with(&format!("/{s}/w/api.php?"))) {
        let q = query_value(&path, "gsrsearch").unwrap_or_default().to_lowercase();
        let hits: Vec<String> = g
            .pages
            .iter()
            .filter(|(s, t, _)| s == site && t.to_lowercase().contains(&q))
            .enumerate()
            .map(|(i, (_, t, d))| format!(r#"{{"pageid":{},"ns":0,"title":"{t}","index":{},"description":"{d}","thumbnail":{{"source":"{}","width":333,"height":500}}}}"#, 1000 + i, i + 1, pic(&format!("{site}{i}"))))
            .collect();
        let body = if hits.is_empty() { r#"{"batchcomplete":true}"#.to_string() } else { format!(r#"{{"batchcomplete":true,"query":{{"pages":[{}]}}}}"#, hits.join(",")) };
        ("200 OK", "application/json", body.into_bytes())
    } else {
        ("404 Not Found", "text/plain", b"no".to_vec())
    };
    drop(g);
    let mut w = s;
    let _ = write!(w, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nRetry-After: 1\r\nConnection: close\r\n\r\n", body.len());
    let _ = w.write_all(&body);
}

// ------------------------------------------------------------------ the app, headless

pub struct T {
    pub stage: Stage,
    pub app: App,
    pub video: FakeVideo,
    pub secrets: TestSecrets,
    pub grabber: FakeGrabber,
    /// the save and open dialogs' answers (no dialog opens in tests)
    pub files: FakeFiles,
    /// the data folder
    pub paths: Paths,
}

/// Answers the Export and Import dialogs with a path set by the test (None: cancelled).
#[derive(Clone, Default)]
pub struct FakeFiles {
    pub save_to: Rc<RefCell<Option<PathBuf>>>,
    pub open_from: Rc<RefCell<Option<PathBuf>>>,
    /// the names the save dialog suggested
    pub suggested: Rc<RefCell<Vec<String>>>,
}

impl iptviewer_app::files::FilePicker for FakeFiles {
    fn save(&self, _owner: isize, suggested: &str) -> Option<PathBuf> {
        self.suggested.borrow_mut().push(suggested.to_string());
        self.save_to.borrow().clone()
    }
    fn open(&self, _owner: isize) -> Option<PathBuf> {
        self.open_from.borrow().clone()
    }
}

/// A fresh data folder under target/tmp.
pub fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(option_env!("CARGO_TARGET_TMPDIR").unwrap_or(".")).join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

impl T {
    pub fn new(name: &str, secrets: TestSecrets) -> T {
        Self::at(folder(name), secrets)
    }

    pub fn at(dir: PathBuf, secrets: TestSecrets) -> T {
        Self::with(dir, secrets, Self::no_sources(), FakeGrabber::default())
    }

    /// Poster services at an address nobody answers: tests never reach the real ones.
    pub fn no_sources() -> Sources {
        let b = "http://127.0.0.1:9".to_string();
        Sources { tvmaze: b.clone(), wiki_ar: b.clone(), wiki_en: b.clone(), pictures: vec![format!("{b}/")] }
    }

    pub fn with(dir: PathBuf, secrets: TestSecrets, sources: Sources, grabber: FakeGrabber) -> T {
        iptviewer_app::log::start_capture();
        let stage = Stage::install(960, 540);
        let paths = Paths::at(dir).unwrap();
        let (inbox, rx) = Inbox::new(Arc::new(|| {}));
        let files = FakeFiles::default();
        let outside = Outside { secrets: Box::new(secrets.clone()), sources, matches: matches_sources(), grabber: Some(Arc::new(grabber.clone())), files: Box::new(files.clone()), cloud: cloud_endpoints() };
        let mut app = App::new(paths.clone(), outside, inbox, rx).unwrap();
        let video = FakeVideo::default();
        app.set_video(Box::new(video.clone()));
        use slint::ComponentHandle;
        app.screens.window().show().unwrap();
        stage.fit();
        T { stage, app, video, secrets, grabber, files, paths }
    }

    /// The open provider's folder.
    pub fn pp(&self) -> Paths {
        self.paths.provider(&self.app.current().expect("a provider is open")).unwrap()
    }

    /// Handle messages and draw until `done` holds (or fail after 20 s).
    pub fn until(&mut self, what: &str, mut done: impl FnMut(&mut T) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.app.drain();
            self.stage.settle();
            if done(self) {
                return;
            }
            assert!(Instant::now() < end, "timed out waiting for: {what} (screen {})", self.app.screen());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Handle what is waiting for a short while (for things that should not happen).
    pub fn idle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.app.drain();
            self.stage.settle();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn act(&mut self, a: &str) {
        self.app.screens.act(a);
        self.app.drain();
        self.stage.settle();
    }

    pub fn vm(&self) -> iptviewer_ui::Vm<'_> {
        use slint::ComponentHandle;
        self.app.screens.window().global::<iptviewer_ui::Vm>()
    }

    /// Type the login into the sign-in screen and press Sign in (the provider's name: "Home").
    pub fn sign_in(&mut self, server: &str, user: &str, pass: &str) {
        self.sign_in_as("Home", server, user, pass);
    }

    pub fn sign_in_as(&mut self, name: &str, server: &str, user: &str, pass: &str) {
        use slint::ComponentHandle;
        let api = self.app.screens.window().global::<iptviewer_ui::Api>();
        api.set_login_name(name.into());
        api.set_login_address(server.into());
        api.set_login_username(user.into());
        api.set_login_password(pass.into());
        self.act("signin");
    }

    pub fn movie_id(&self, title: &str) -> String {
        self.app.screens.with(|c| c.cat.movies.iter().find(|m| m.title.contains(title)).map(|m| m.id.clone()).expect("movie"))
    }
    pub fn series_id(&self, title: &str) -> String {
        self.app.screens.with(|c| c.cat.series.iter().find(|m| m.title.contains(title)).map(|m| m.id.clone()).expect("series"))
    }
}

/// Every text the viewer can see or that is logged, to check for secrets.
pub fn visible_texts(t: &T) -> Vec<String> {
    let vm = t.vm();
    let p = vm.get_player();
    let mut v = vec![vm.get_login_error().to_string(), vm.get_toast().to_string(), vm.get_expired_meta().to_string(), p.error_meta.to_string(), p.error_why.to_string(), p.title.to_string(), p.kicker.to_string()];
    v.extend(iptviewer_app::log::captured());
    if let Ok(s) = std::fs::read_to_string(t.paths.log()) {
        v.push(s);
    }
    v
}

/// No password, username or stream path in any of `texts`.
pub fn assert_clean(texts: &[String]) {
    for t in texts {
        for bad in [PASS, USER, "/live/", "/movie/", "/series/", "S3cret", TMDB_KEY] {
            assert!(!t.contains(bad), "{bad:?} appears in: {t}");
        }
    }
}

// ------------------------------------------------------------------ the fake match services

thread_local! {
    /// the match services the next app made on this thread asks (none answer by default)
    pub static MATCHES_AT: RefCell<Option<iptviewer_core::matches::Sources>> = const { RefCell::new(None) };
}

thread_local! {
    /// the account services the next app made on this thread asks (none answer by default:
    /// tests never reach the real Firebase project)
    pub static CLOUD_AT: RefCell<Option<iptviewer_core::cloud::Endpoints>> = const { RefCell::new(None) };
}

pub fn cloud_endpoints() -> iptviewer_core::cloud::Endpoints {
    CLOUD_AT.with(|m| m.borrow().clone()).unwrap_or_else(|| iptviewer_core::cloud::Endpoints::at("http://127.0.0.1:9"))
}

pub fn matches_sources() -> iptviewer_core::matches::Sources {
    MATCHES_AT.with(|m| m.borrow().clone()).unwrap_or_else(|| {
        let b = "http://127.0.0.1:9".to_string();
        iptviewer_core::matches::Sources { bein: b.clone(), espn: b.clone(), espn_img: b.clone(), tsdb: b }
    })
}

/// beIN's schedule (one live match on beIN SPORTS 1, started 30 minutes ago, made up for
/// the clock now) and ESPN's scoreboard with one logo, on 127.0.0.1.
pub struct FakeMatches {
    pub port: u16,
    /// every request path
    pub requests: Arc<Mutex<Vec<String>>>,
}

impl FakeMatches {
    pub fn start() -> FakeMatches {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let requests: Arc<Mutex<Vec<String>>> = Arc::default();
        let rq = requests.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let rq = rq.clone();
                std::thread::spawn(move || serve_matches(s, &rq, port));
            }
        });
        FakeMatches { port, requests }
    }
    pub fn sources(&self) -> iptviewer_core::matches::Sources {
        let b = format!("http://127.0.0.1:{}", self.port);
        iptviewer_core::matches::Sources { bein: b.clone(), espn: b.clone(), espn_img: b.clone(), tsdb: b }
    }
    /// Apps made on this thread from now on ask this server.
    pub fn use_here(&self) {
        let s = self.sources();
        MATCHES_AT.with(|m| *m.borrow_mut() = Some(s));
    }
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn serve_matches(s: TcpStream, rq: &Mutex<Vec<String>>, port: u16) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut first = String::new();
    if r.read_line(&mut first).is_err() {
        return;
    }
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
    }
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    rq.lock().unwrap().push(path.clone());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let (status, ctype, body): (&str, &str, Vec<u8>) = if path.starts_with("/api/opta/tv-channel") {
        ("200 OK", "application/json", br#"{"rows":[{"id":"C1","name":"beIN SPORTS 1"},{"id":"C2","name":"beIN SPORTS 2"}]}"#.to_vec())
    } else if path.starts_with("/api/opta/tv-event") {
        let row = format!(
            r#"{{"rows":[{{"title":"Arsenal vs Chelsea - English Premier League 2026/2027 - Week 17","startDate":"{}","endDate":"{}","live":true,"category":"English Premier League","data":{{"ChannelName":"beIN SPORTS 1"}}}}]}}"#,
            iptviewer_core::matches::iso(now - 1800),
            iptviewer_core::matches::iso(now + 5400)
        );
        ("200 OK", "application/json", row.into_bytes())
    } else if path.contains("/scoreboard?") {
        let body = format!(r#"{{"events":[{{"competitions":[{{"competitors":[{{"team":{{"displayName":"Arsenal","logo":"http://127.0.0.1:{port}/i/teamlogos/soccer/500/359.png"}}}}]}}]}}]}}"#);
        ("200 OK", "application/json", body.into_bytes())
    } else if path.starts_with("/combiner/i?img=/i/teamlogos/") {
        ("200 OK", "image/png", png())
    } else {
        ("404 Not Found", "application/json", b"{}".to_vec())
    };
    let mut s = s;
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(&body);
}

// ------------------------------------------------------------------ the fake detail services

/// Wikidata, TVmaze and IMDb's ratings file, on 127.0.0.1 (the title database is packed).
#[derive(Default)]
pub struct DetailsState {
    /// answer nothing yet
    pub hold: bool,
    /// every request received: "sparql", "search/shows?q=…", "ratings.tsv.gz"
    pub asked: Vec<String>,
    /// the text of every question to Wikidata
    pub questions: Vec<String>,
}

pub struct FakeDetails {
    pub port: u16,
    pub state: Arc<Mutex<DetailsState>>,
}

impl FakeDetails {
    pub fn start() -> FakeDetails {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let state: Arc<Mutex<DetailsState>> = Arc::default();
        let st = state.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let st = st.clone();
                std::thread::spawn(move || serve_details(s, &st));
            }
        });
        FakeDetails { port, state }
    }
    /// A database about the made-up titles and this server, without the waiting times.
    pub fn places(&self) -> iptviewer_app::details::Places {
        let b = format!("http://127.0.0.1:{}", self.port);
        let wikidata = details_file(&[
            ("Paper Lantern", false, 11, 2026, "Japan", "Japanese", "Drama"),
            // two films of one name: the ratings tell which is meant
            ("Silent Dunes", false, 12, 1971, "Italy", "Italian", "Western"),
            ("Silent Dunes", false, 13, 1994, "France", "French", "Comedy"),
            // the provider's film of this name is a newer one
            ("Brand New Day", false, 15, 1950, "Italy", "Italian", "War"),
        ]);
        let tvmaze = details_file(&[("Quiet Harbour", true, 14, 2019, "Spain", "Spanish", "Drama")]);
        let sum = |f: &[u8]| iptviewer_core::files::Sum::of(f).text();
        let list = format!(r#"{{"wikidata":{{"sum":"{}","made":"2026-12-25"}},"tvmaze":{{"sum":"{}","made":"2026-12-25"}}}}"#, sum(&wikidata), sum(&tvmaze));
        let database = iptviewer_app::details::Database { list: list.into(), wikidata: wikidata.into(), tvmaze: tvmaze.into() };
        iptviewer_app::details::Places { database, ratings: format!("{b}/ratings.tsv.gz"), services: Some(b), retry: Duration::from_millis(300) }
    }
    pub fn asked(&self, what: &str) -> usize {
        self.state.lock().unwrap().asked.iter().filter(|a| *a == what).count()
    }
}

fn gz(text: &str) -> Vec<u8> {
    let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
    z.write_all(text.as_bytes()).unwrap();
    z.finish().unwrap()
}

/// A details file of made-up titles: (name, series, number and IMDb number, year, country, language, genre).
fn details_file(titles: &[(&str, bool, u32, i32, &str, &str, &str)]) -> Vec<u8> {
    use iptviewer_core::files::{end_line, line_of, HEAD};
    let mut lines = vec![HEAD.to_string()];
    for (name, series, n, year, country, language, genre) in titles {
        let one = |s: &str| vec![s.to_string()];
        let f = iptviewer_core::details::Found { item: *n, imdb: *n, series: *series, year: *year, countries: one(country), languages: one(language), genres: one(genre), ..Default::default() };
        lines.push(line_of(&f, &one(name)).unwrap());
    }
    lines.push(end_line(titles.len()));
    gz(&(lines.join("\n") + "\n"))
}

fn serve_details(s: TcpStream, st: &Mutex<DetailsState>) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut first = String::new();
    if r.read_line(&mut first).is_err() {
        return;
    }
    let mut long = 0;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
        if let Some(n) = h.to_lowercase().strip_prefix("content-length:") {
            long = n.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; long];
    std::io::Read::read_exact(&mut r, &mut body).unwrap();
    let what = first.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/').to_string();
    let mut g = st.lock().unwrap();
    g.asked.push(what.clone());
    if what == "sparql" {
        g.questions.push(decode(&String::from_utf8_lossy(&body)));
    }
    while g.hold {
        drop(g);
        std::thread::sleep(Duration::from_millis(5));
        g = st.lock().unwrap();
    }
    let row = |f: &str, p: &str, vs: &str| format!(r#"{{"f":{{"value":"http://www.wikidata.org/entity/{f}"}},"p":{{"value":"{p}"}},"vs":{{"value":"{vs}"}}}}"#);
    let (status, answer): (&str, Vec<u8>) = match what.as_str() {
        "sparql" => {
            let rows = [
                row("Q16", "name", "Brand New Day"), row("Q16", "imdb", "tt0000016"), row("Q16", "year", "2026"), row("Q16", "kind", "Q1"), row("Q16", "country", "Q2"), row("Q16", "genre", "Q3"),
                row("Q1", "label", "film"), row("Q2", "label", "Egypt"), row("Q3", "label", "comedy film"),
            ];
            ("200 OK", format!(r#"{{"results":{{"bindings":[{}]}}}}"#, rows.join(",")).into_bytes())
        }
        "ratings.tsv.gz" => ("200 OK", gz("tconst\taverageRating\tnumVotes\ntt0000011\t7.5\t1200\ntt0000012\t6.1\t300\ntt0000013\t8.2\t50000\ntt0000015\t6.0\t40\ntt0000016\t7.1\t30000\n")),
        _ => ("404 Not Found", vec![]),
    };
    drop(g);
    let mut w = s;
    let _ = write!(w, "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", answer.len());
    let _ = w.write_all(&answer);
}
