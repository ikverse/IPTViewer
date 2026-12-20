//! The `Player`: one mpv instance, controlled with asynchronous commands, with its state
//! cached from observed properties so reading it never blocks.
//!
//! Threading rules (from libmpv's render.h): the thread that draws the video (Slint's UI
//! thread) must not make blocking libmpv calls. So every control method here uses
//! `mpv_command_async`, which libmpv documents as safe from the render thread, and the
//! getters read a cache filled by the player's own event thread. All methods may be
//! called from any thread.

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::events::{readable_error, EndReason, PlayerEvent, Track, TrackKind};
use crate::redact::{mask_urls, secrets_of};
use crate::ffi::{self, MpvLib};

/// Error from creating or controlling the player.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerError(pub String);

impl std::fmt::Display for PlayerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for PlayerError {}

/// Settings fixed when the player is created.
#[derive(Debug, Clone)]
pub struct PlayerConfig {
    /// HTTP User-Agent. Some IPTV providers reject the default one.
    pub user_agent: Option<String>,
    /// mpv `hwdec` value. `auto-copy` decodes on the GPU and copies frames back, which is
    /// what works with the OpenGL render API on Windows without ANGLE.
    pub hwdec: String,
    /// Forward buffer limit, in MiB.
    pub cache_forward_mib: u32,
    /// Backward (already played) buffer limit, in MiB, so short seeks back need no refetch.
    pub cache_back_mib: u32,
    /// Seconds of stream to read ahead.
    pub readahead_secs: u32,
    /// Give up on a silent connection after this many seconds.
    pub network_timeout_secs: u32,
    /// Volume at start, 0..=100.
    pub volume: u32,
    /// Extra `mpv` options, applied last (for experiments; normally empty).
    pub extra_options: Vec<(String, String)>,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        PlayerConfig {
            user_agent: None,
            hwdec: "auto-copy".into(),
            cache_forward_mib: 150,
            cache_back_mib: 50,
            readahead_secs: 30,
            network_timeout_secs: 15,
            volume: 100,
            extra_options: Vec::new(),
        }
    }
}

/// The full list of mpv options set before `mpv_initialize`, in order.
pub(crate) fn mpv_options(cfg: &PlayerConfig) -> Vec<(String, String)> {
    let mut o: Vec<(String, String)> = vec![
        // Video is drawn by us through the render API, never in a window of mpv's own.
        ("vo".into(), "libmpv".into()),
        // Stay alive with nothing loaded, and do not quit or hold the last frame at the end.
        ("idle".into(), "yes".into()),
        ("keep-open".into(), "no".into()),
        // Never read the user's mpv.conf, scripts or key bindings; the app owns all input.
        ("config".into(), "no".into()),
        ("load-scripts".into(), "no".into()),
        // load-scripts covers user scripts only; mpv's built-in ones are switched off here.
        ("ytdl".into(), "no".into()),
        ("load-stats-overlay".into(), "no".into()),
        ("load-console".into(), "no".into()),
        ("load-osd-console".into(), "no".into()),
        ("load-select".into(), "no".into()),
        ("load-positioning".into(), "no".into()),
        ("load-commands".into(), "no".into()),
        ("load-context-menu".into(), "no".into()),
        ("load-auto-profiles".into(), "no".into()),
        ("media-controls".into(), "no".into()),
        ("input-default-bindings".into(), "no".into()),
        ("input-vo-keyboard".into(), "no".into()),
        ("osc".into(), "no".into()),
        ("osd-level".into(), "0".into()),
        ("terminal".into(), "no".into()),
        ("hwdec".into(), cfg.hwdec.clone()),
        // Network: HLS (m3u8) movies and MPEG-TS live channels over HTTP.
        ("cache".into(), "yes".into()),
        ("demuxer-max-bytes".into(), format!("{}MiB", cfg.cache_forward_mib)),
        ("demuxer-max-back-bytes".into(), format!("{}MiB", cfg.cache_back_mib)),
        ("demuxer-readahead-secs".into(), cfg.readahead_secs.to_string()),
        ("network-timeout".into(), cfg.network_timeout_secs.to_string()),
        // Use FFmpeg's HTTP client, not mpv's libcurl stream: the curl stream retries only
        // seekable streams, so endless live MPEG-TS channels would never reconnect.
        ("curl-enabled".into(), "no".into()),
        // FFmpeg HTTP options: reconnect when the provider drops the connection, also for
        // endless (live) streams and on network errors, waiting at most 5 s between tries.
        (
            "stream-lavf-o".into(),
            "reconnect=1,reconnect_streamed=1,reconnect_on_network_error=1,reconnect_delay_max=5".into(),
        ),
        ("volume".into(), cfg.volume.min(100).to_string()),
        ("volume-max".into(), "100".into()),
        // Pick a sensible audio/subtitle language by default; the user can switch.
        ("alang".into(), "ara,ar,eng,en".into()),
        ("slang".into(), "ara,ar,eng,en".into()),
        ("screenshot-format".into(), "jpg".into()),
        ("screenshot-jpeg-quality".into(), "85".into()),
    ];
    if let Some(ua) = cfg.user_agent.as_ref().filter(|s| !s.is_empty()) {
        o.push(("user-agent".into(), ua.clone()));
    }
    o.extend(cfg.extra_options.iter().cloned());
    o
}

/// The mpv core: the loaded library and one handle. Destroyed when the last owner drops it
/// (the `Player`, its event thread, and the video renderer each hold one).
pub(crate) struct Core {
    pub lib: MpvLib,
    pub handle: *mut ffi::mpv_handle,
}

// libmpv's client API is thread-safe; the handle may be used from any thread.
unsafe impl Send for Core {}
unsafe impl Sync for Core {}

impl Drop for Core {
    fn drop(&mut self) {
        unsafe { (self.lib.terminate_destroy)(self.handle) }
    }
}

impl Core {
    pub(crate) fn command_async(&self, id: u64, args: &[&str]) -> Result<(), PlayerError> {
        let owned: Vec<CString> = args
            .iter()
            .map(|a| CString::new(*a).map_err(|_| PlayerError("an argument contains a NUL byte".to_string())))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        let rc = unsafe { (self.lib.command_async)(self.handle, id, ptrs.as_mut_ptr()) };
        if rc < 0 {
            return Err(PlayerError(format!("{} failed: {}", args.first().unwrap_or(&""), self.lib.error_text(rc))));
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
struct State {
    position: f64,
    duration: Option<f64>,
    paused: bool,
    volume: f64,
    muted: bool,
    tracks: Vec<Track>,
}

type Handler = Box<dyn FnMut(PlayerEvent) + Send + 'static>;

/// One video player. Create it once and reuse it for every stream.
pub struct Player {
    core: Arc<Core>,
    state: Arc<Mutex<State>>,
    pending_frames: Arc<Mutex<HashMap<u64, PathBuf>>>,
    /// Parts of the current stream address that must never appear in text (in memory only).
    secrets: Arc<Mutex<Vec<String>>>,
    next_id: AtomicU64,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

// Observed property ids.
const P_TIME: u64 = 1;
const P_DURATION: u64 = 2;
const P_PAUSE: u64 = 3;
const P_TRACKS: u64 = 4;
const P_CACHE_WAIT: u64 = 5;
const P_VOLUME: u64 = 6;
const P_MUTE: u64 = 7;

/// Reply ids below this are plain commands; `save_frame` uses ids from here up.
const FRAME_ID_BASE: u64 = 1 << 32;

impl Player {
    /// Creates the player. `on_event` is called on the player's own event thread; to touch
    /// Slint from it, use `slint::invoke_from_event_loop` or `Weak::upgrade_in_event_loop`.
    pub fn new(config: PlayerConfig, on_event: impl FnMut(PlayerEvent) + Send + 'static) -> Result<Player, PlayerError> {
        let lib = MpvLib::load().map_err(PlayerError)?;
        let handle = unsafe { (lib.create)() };
        if handle.is_null() {
            return Err(PlayerError("mpv_create failed".into()));
        }
        let core = Arc::new(Core { lib, handle });

        for (k, v) in mpv_options(&config) {
            let (ck, cv) = (CString::new(k.as_str()).unwrap(), CString::new(v.as_str()).unwrap());
            let rc = unsafe { (core.lib.set_option_string)(handle, ck.as_ptr(), cv.as_ptr()) };
            if rc < 0 {
                return Err(PlayerError(mask_urls(&format!("mpv option {k}={v}: {}", core.lib.error_text(rc)), &[])));
            }
        }
        let rc = unsafe { (core.lib.initialize)(handle) };
        if rc < 0 {
            return Err(PlayerError(format!("mpv_initialize: {}", core.lib.error_text(rc))));
        }
        let observe = |id: u64, name: &str, fmt: i32| {
            let c = CString::new(name).unwrap();
            unsafe { (core.lib.observe_property)(handle, id, c.as_ptr(), fmt) };
        };
        observe(P_TIME, "time-pos", ffi::MPV_FORMAT_DOUBLE);
        observe(P_DURATION, "duration", ffi::MPV_FORMAT_DOUBLE);
        observe(P_PAUSE, "pause", ffi::MPV_FORMAT_FLAG);
        observe(P_TRACKS, "track-list", ffi::MPV_FORMAT_NODE);
        observe(P_CACHE_WAIT, "paused-for-cache", ffi::MPV_FORMAT_FLAG);
        observe(P_VOLUME, "volume", ffi::MPV_FORMAT_DOUBLE);
        observe(P_MUTE, "mute", ffi::MPV_FORMAT_FLAG);
        let lvl = CString::new("error").unwrap();
        unsafe { (core.lib.request_log_messages)(handle, lvl.as_ptr()) };

        let state = Arc::new(Mutex::new(State { volume: config.volume as f64, ..Default::default() }));
        let pending_frames = Arc::new(Mutex::new(HashMap::new()));
        let secrets: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (core, state, pending, stop, sec) =
                (core.clone(), state.clone(), pending_frames.clone(), stop.clone(), secrets.clone());
            let handler: Handler = Box::new(on_event);
            std::thread::Builder::new()
                .name("mpv-events".into())
                .spawn(move || event_loop(core, state, pending, stop, sec, handler))
                .map_err(|e| PlayerError(e.to_string()))?
        };
        Ok(Player { core, state, pending_frames, secrets, next_id: AtomicU64::new(1), stop, thread: Some(thread) })
    }

    /// Like [`Player::new`], but events arrive on a channel instead of a callback.
    pub fn with_channel(config: PlayerConfig) -> Result<(Player, mpsc::Receiver<PlayerEvent>), PlayerError> {
        let (tx, rx) = mpsc::channel();
        let p = Player::new(config, move |e| {
            let _ = tx.send(e);
        })?;
        Ok((p, rx))
    }

    pub(crate) fn core(&self) -> Arc<Core> {
        self.core.clone()
    }

    /// Path of the libmpv DLL that was loaded.
    pub fn library_path(&self) -> &Path {
        &self.core.lib.path
    }

    /// libmpv client API version as (major, minor).
    pub fn api_version(&self) -> (u32, u32) {
        let v = unsafe { (self.core.lib.client_api_version)() } as u32;
        (v >> 16, v & 0xffff)
    }

    fn cmd(&self, args: &[&str]) -> Result<(), PlayerError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.core.command_async(id, args)
    }

    /// Opens `url` and starts playing at `start_seconds` (0 = from the beginning).
    pub fn load(&self, url: &str, start_seconds: f64) -> Result<(), PlayerError> {
        // Remember what must be hidden before mpv can print anything about this address.
        *self.secrets.lock().unwrap() = secrets_of(url);
        self.cmd(&["set", "start", &start_value(start_seconds)])?;
        self.cmd(&["set", "pause", "no"])?;
        self.cmd(&["loadfile", url, "replace"])
    }

    pub fn play(&self) -> Result<(), PlayerError> {
        self.cmd(&["set", "pause", "no"])
    }

    pub fn pause(&self) -> Result<(), PlayerError> {
        self.cmd(&["set", "pause", "yes"])
    }

    /// Jumps to `seconds` from the start.
    pub fn seek_to(&self, seconds: f64) -> Result<(), PlayerError> {
        let a = seek_args(seconds, false);
        self.cmd(&[a[0].as_str(), a[1].as_str(), a[2].as_str()])
    }

    /// Moves by `delta` seconds (negative = back).
    pub fn seek_by(&self, delta: f64) -> Result<(), PlayerError> {
        let a = seek_args(delta, true);
        self.cmd(&[a[0].as_str(), a[1].as_str(), a[2].as_str()])
    }

    /// Stops and unloads the stream. Sends `Ended(Stopped)`.
    pub fn stop(&self) -> Result<(), PlayerError> {
        self.cmd(&["stop"])
    }

    /// Volume 0..=100.
    pub fn set_volume(&self, volume: u32) -> Result<(), PlayerError> {
        self.cmd(&["set", "volume", &volume.min(100).to_string()])
    }

    pub fn set_mute(&self, mute: bool) -> Result<(), PlayerError> {
        self.cmd(&["set", "mute", if mute { "yes" } else { "no" }])
    }

    /// Selects an audio track by id, or none.
    pub fn select_audio(&self, id: Option<i64>) -> Result<(), PlayerError> {
        self.cmd(&["set", "aid", &track_value(id)])
    }

    /// Selects a subtitle track by id, or `None` to turn subtitles off.
    pub fn select_subtitle(&self, id: Option<i64>) -> Result<(), PlayerError> {
        self.cmd(&["set", "sid", &track_value(id)])
    }

    /// Saves a still of the current video frame (no subtitles, no overlay) to `path`.
    /// The format follows the extension (`.jpg`, `.png`, `.webp`). The result arrives as
    /// `PlayerEvent::FrameSaved`. Call it *before* `stop`, and wait for the event.
    pub fn save_frame(&self, path: impl AsRef<Path>) -> Result<(), PlayerError> {
        let path = path.as_ref().to_path_buf();
        let id = FRAME_ID_BASE + self.next_id.fetch_add(1, Ordering::Relaxed);
        self.pending_frames.lock().unwrap().insert(id, path.clone());
        let p = path.to_string_lossy().into_owned();
        let r = self.core.command_async(id, &["screenshot-to-file", &p, "video"]);
        if r.is_err() {
            self.pending_frames.lock().unwrap().remove(&id);
        }
        r
    }

    /// Current position in seconds (cached; never blocks).
    pub fn position(&self) -> f64 {
        self.state.lock().unwrap().position
    }

    /// Length in seconds, if known.
    pub fn duration(&self) -> Option<f64> {
        self.state.lock().unwrap().duration
    }

    pub fn is_paused(&self) -> bool {
        self.state.lock().unwrap().paused
    }

    pub fn volume(&self) -> f64 {
        self.state.lock().unwrap().volume
    }

    pub fn is_muted(&self) -> bool {
        self.state.lock().unwrap().muted
    }

    pub fn audio_tracks(&self) -> Vec<Track> {
        self.tracks_of(TrackKind::Audio)
    }

    pub fn subtitle_tracks(&self) -> Vec<Track> {
        self.tracks_of(TrackKind::Subtitle)
    }

    fn tracks_of(&self, kind: TrackKind) -> Vec<Track> {
        self.state.lock().unwrap().tracks.iter().filter(|t| t.kind == kind).cloned().collect()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        unsafe { (self.core.lib.wakeup)(self.core.handle) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // The core itself is destroyed when the renderer (if any) has also let go of it,
        // so the render context is always freed first, as libmpv requires.
    }
}

pub(crate) fn start_value(start_seconds: f64) -> String {
    if start_seconds.is_finite() && start_seconds > 0.0 {
        format!("{start_seconds:.3}")
    } else {
        "none".into()
    }
}

pub(crate) fn seek_args(value: f64, relative: bool) -> [String; 3] {
    let v = if value.is_finite() { value } else { 0.0 };
    let v = if relative { v } else { v.max(0.0) };
    ["seek".into(), format!("{v:.3}"), if relative { "relative" } else { "absolute" }.into()]
}

pub(crate) fn track_value(id: Option<i64>) -> String {
    match id {
        Some(i) if i > 0 => i.to_string(),
        _ => "no".into(),
    }
}

/// A Rust copy of an `mpv_node`, so track parsing can be tested without libmpv.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    None,
    Str(String),
    Flag(bool),
    Int(i64),
    Double(f64),
    Array(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn str(&self, key: &str) -> Option<String> {
        match self.get(key) {
            Some(Node::Str(s)) => Some(s.clone()),
            _ => None,
        }
    }
    fn flag(&self, key: &str) -> bool {
        matches!(self.get(key), Some(Node::Flag(true)))
    }
    fn int(&self, key: &str) -> Option<i64> {
        match self.get(key) {
            Some(Node::Int(i)) => Some(*i),
            Some(Node::Double(d)) => Some(*d as i64),
            _ => None,
        }
    }

    /// Copies an mpv node tree. Safety: `n` must be a valid node owned by mpv.
    pub(crate) unsafe fn from_mpv(n: &ffi::mpv_node) -> Node {
        let cstr = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
        match n.format {
            ffi::MPV_FORMAT_STRING | ffi::MPV_FORMAT_OSD_STRING => Node::Str(cstr(n.u.string)),
            ffi::MPV_FORMAT_FLAG => Node::Flag(n.u.flag != 0),
            ffi::MPV_FORMAT_INT64 => Node::Int(n.u.int64),
            ffi::MPV_FORMAT_DOUBLE => Node::Double(n.u.double_),
            ffi::MPV_FORMAT_NODE_ARRAY | ffi::MPV_FORMAT_NODE_MAP => {
                let list = n.u.list;
                if list.is_null() {
                    return Node::None;
                }
                let l = &*list;
                let count = l.num.max(0) as usize;
                let values = if count == 0 { &[][..] } else { std::slice::from_raw_parts(l.values, count) };
                if n.format == ffi::MPV_FORMAT_NODE_ARRAY {
                    Node::Array(values.iter().map(|v| Node::from_mpv(v)).collect())
                } else {
                    let keys = if count == 0 { &[][..] } else { std::slice::from_raw_parts(l.keys, count) };
                    Node::Map(keys.iter().zip(values).map(|(k, v)| (cstr(*k), Node::from_mpv(v))).collect())
                }
            }
            _ => Node::None,
        }
    }
}

/// Reads mpv's `track-list` property into tracks.
pub(crate) fn parse_tracks(node: &Node) -> Vec<Track> {
    let Node::Array(items) = node else { return Vec::new() };
    items
        .iter()
        .filter_map(|t| {
            let kind = match t.str("type")?.as_str() {
                "video" => TrackKind::Video,
                "audio" => TrackKind::Audio,
                "sub" => TrackKind::Subtitle,
                _ => return None,
            };
            Some(Track {
                id: t.int("id")?,
                kind,
                title: t.str("title"),
                lang: t.str("lang"),
                codec: t.str("codec"),
                selected: t.flag("selected"),
                default: t.flag("default"),
                external: t.flag("external"),
            })
        })
        .collect()
}

fn event_loop(
    core: Arc<Core>,
    state: Arc<Mutex<State>>,
    pending: Arc<Mutex<HashMap<u64, PathBuf>>>,
    stop: Arc<AtomicBool>,
    secrets: Arc<Mutex<Vec<String>>>,
    mut emit: Handler,
) {
    // Every text taken from mpv is masked before it leaves the crate.
    let mask = |t: &str| mask_urls(t, &secrets.lock().unwrap());
    let lib = &core.lib;
    let mut last_tick = Instant::now() - Duration::from_secs(1);
    let mut force_tick = true;
    let mut last_error_log: Option<String> = None;
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let ev = unsafe { &*(lib.wait_event)(core.handle, 0.5) };
        match ev.event_id {
            ffi::MPV_EVENT_NONE => continue,
            ffi::MPV_EVENT_SHUTDOWN => break,
            ffi::MPV_EVENT_START_FILE => {
                last_error_log = None;
                let mut s = state.lock().unwrap();
                s.position = 0.0;
                s.duration = None;
                force_tick = true;
            }
            ffi::MPV_EVENT_FILE_LOADED => emit(PlayerEvent::Loaded),
            ffi::MPV_EVENT_PLAYBACK_RESTART => force_tick = true,
            ffi::MPV_EVENT_LOG_MESSAGE => {
                let m = unsafe { &*(ev.data as *const ffi::mpv_event_log_message) };
                let text = unsafe { CStr::from_ptr(m.text) }.to_string_lossy().trim().to_string();
                let prefix = unsafe { CStr::from_ptr(m.prefix) }.to_string_lossy().into_owned();
                if !text.is_empty() {
                    last_error_log = Some(mask(&format!("{prefix}: {text}")));
                }
            }
            ffi::MPV_EVENT_END_FILE => {
                let e = unsafe { &*(ev.data as *const ffi::mpv_event_end_file) };
                let reason = match e.reason {
                    ffi::MPV_END_FILE_REASON_EOF => EndReason::Finished,
                    ffi::MPV_END_FILE_REASON_ERROR => {
                        EndReason::Error(mask(&readable_error(e.error, &lib.error_text(e.error), last_error_log.as_deref())))
                    }
                    ffi::MPV_END_FILE_REASON_REDIRECT => continue,
                    _ => EndReason::Stopped,
                };
                emit(PlayerEvent::Ended(reason));
            }
            ffi::MPV_EVENT_COMMAND_REPLY => {
                let id = ev.reply_userdata;
                if id >= FRAME_ID_BASE {
                    if let Some(path) = pending.lock().unwrap().remove(&id) {
                        let r = if ev.error < 0 { Err(mask(&lib.error_text(ev.error))) } else { Ok(path) };
                        emit(PlayerEvent::FrameSaved(r));
                    }
                } else if ev.error < 0 {
                    emit(PlayerEvent::Error(mask(&format!("Command failed: {}", lib.error_text(ev.error)))));
                }
            }
            ffi::MPV_EVENT_PROPERTY_CHANGE => {
                let p = unsafe { &*(ev.data as *const ffi::mpv_event_property) };
                let has = p.format != ffi::MPV_FORMAT_NONE && !p.data.is_null();
                let f64v = || unsafe { *(p.data as *const f64) };
                let flagv = || unsafe { *(p.data as *const i32) != 0 };
                match ev.reply_userdata {
                    P_TIME if has => {
                        let pos = f64v();
                        state.lock().unwrap().position = pos;
                        if force_tick || last_tick.elapsed() >= Duration::from_millis(250) {
                            force_tick = false;
                            last_tick = Instant::now();
                            emit(PlayerEvent::Position(pos));
                        }
                    }
                    P_DURATION => {
                        let d = if has { Some(f64v()) } else { None };
                        let changed = {
                            let mut s = state.lock().unwrap();
                            let c = s.duration != d;
                            s.duration = d;
                            c
                        };
                        if let (true, Some(d)) = (changed, d) {
                            emit(PlayerEvent::Duration(d));
                        }
                    }
                    P_PAUSE if has => {
                        let v = flagv();
                        state.lock().unwrap().paused = v;
                        emit(PlayerEvent::Paused(v));
                    }
                    P_CACHE_WAIT if has => emit(PlayerEvent::Buffering(flagv())),
                    P_VOLUME if has => state.lock().unwrap().volume = f64v(),
                    P_MUTE if has => state.lock().unwrap().muted = flagv(),
                    P_TRACKS => {
                        let tracks = if has && p.format == ffi::MPV_FORMAT_NODE {
                            parse_tracks(&unsafe { Node::from_mpv(&*(p.data as *const ffi::mpv_node)) })
                        } else {
                            Vec::new()
                        };
                        state.lock().unwrap().tracks = tracks.clone();
                        emit(PlayerEvent::TracksChanged(tracks));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // Pending frame requests will never be answered now.
    pending.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt<'a>(o: &'a [(String, String)], k: &str) -> Option<&'a str> {
        o.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn options_for_iptv() {
        let o = mpv_options(&PlayerConfig::default());
        assert_eq!(opt(&o, "vo"), Some("libmpv"));
        assert_eq!(opt(&o, "config"), Some("no"));
        assert_eq!(opt(&o, "hwdec"), Some("auto-copy"));
        assert_eq!(opt(&o, "demuxer-max-bytes"), Some("150MiB"));
        assert_eq!(opt(&o, "network-timeout"), Some("15"));
        assert!(opt(&o, "stream-lavf-o").unwrap().contains("reconnect_streamed=1"));
        assert_eq!(opt(&o, "curl-enabled"), Some("no"));
        assert_eq!(opt(&o, "ytdl"), Some("no"));
        assert_eq!(opt(&o, "media-controls"), Some("no"));
        assert_eq!(opt(&o, "user-agent"), None);
        // vo must come first so no window of mpv's own can ever be created.
        assert_eq!(o[0].0, "vo");

        let cfg = PlayerConfig { user_agent: Some("X/1".into()), volume: 250, ..Default::default() };
        let o = mpv_options(&cfg);
        assert_eq!(opt(&o, "user-agent"), Some("X/1"));
        assert_eq!(opt(&o, "volume"), Some("100"));
    }

    #[test]
    fn command_values() {
        assert_eq!(start_value(0.0), "none");
        assert_eq!(start_value(-3.0), "none");
        assert_eq!(start_value(f64::NAN), "none");
        assert_eq!(start_value(754.5), "754.500");
        assert_eq!(seek_args(-10.0, true), ["seek".to_string(), "-10.000".into(), "relative".into()]);
        assert_eq!(seek_args(-10.0, false), ["seek".to_string(), "0.000".into(), "absolute".into()]);
        assert_eq!(seek_args(90.25, false)[1], "90.250");
        assert_eq!(track_value(Some(2)), "2");
        assert_eq!(track_value(None), "no");
        assert_eq!(track_value(Some(0)), "no");
    }

    #[test]
    fn tracks_from_node() {
        let m = |pairs: Vec<(&str, Node)>| Node::Map(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
        let list = Node::Array(vec![
            m(vec![("id", Node::Int(1)), ("type", Node::Str("video".into())), ("selected", Node::Flag(true))]),
            m(vec![
                ("id", Node::Int(1)),
                ("type", Node::Str("audio".into())),
                ("lang", Node::Str("ara".into())),
                ("codec", Node::Str("aac".into())),
                ("selected", Node::Flag(true)),
                ("default", Node::Flag(true)),
            ]),
            m(vec![("id", Node::Int(2)), ("type", Node::Str("audio".into())), ("title", Node::Str("Commentary".into()))]),
            m(vec![("id", Node::Int(1)), ("type", Node::Str("sub".into())), ("external", Node::Flag(true))]),
            m(vec![("type", Node::Str("audio".into()))]), // no id: skipped
            m(vec![("id", Node::Int(9)), ("type", Node::Str("attachment".into()))]), // unknown: skipped
        ]);
        let t = parse_tracks(&list);
        assert_eq!(t.len(), 4);
        assert_eq!(t[1].kind, TrackKind::Audio);
        assert_eq!(t[1].lang.as_deref(), Some("ara"));
        assert!(t[1].selected && t[1].default);
        assert_eq!(t[2].title.as_deref(), Some("Commentary"));
        assert!(!t[2].selected);
        assert_eq!(t[3].kind, TrackKind::Subtitle);
        assert!(t[3].external);
        assert!(parse_tracks(&Node::None).is_empty());
    }
}
