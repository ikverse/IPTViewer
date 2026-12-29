//! The screens' behaviour on sample data: a port of the state machine in
//! mockup/src/big-screen.js (S, P, F, M; act(), go(), back(), render(), the player,
//! the key handler). It fills the view models in `Vm` and tells the app what happened
//! through `Events`.

use crate::focus::{act_of, scope_of, Dir, Registry};
use crate::library::{pkey, Library, Marks, Store};
use crate::sample::{fmt, Catalogue, Kind, Station, Title, NOW};
use crate::sample::facet_of;
use iptviewer_core::rules;
use slint::Image;
use crate::search;
use crate::{
    AppWindow, CatVM, ChanRowVM, DetailVM, EpisodeVM, Events, HeroVM, KeyHelpVM, KeyRowVM, KeyVM, Nav, PBtnVM,
    PlayerVM, ProviderVM, PosterRowVM, PosterVM, PreviewVM, QualVM, ResVM, RowVM, SCatVM, SRowVM, STileVM, SyncRowVM, TabVM, Vm, WideVM, Api, T,
    MCardVM, MChanVM, MRowVM,
};
use iptviewer_core::matches;
use slint::{Color, ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::Duration;

// PBtnVM.icon numbers (Icons.of in player.slint)
pub const ICON_NONE: i32 = 0;
pub const ICON_PLAY: i32 = 2;
pub const ICON_PAUSE: i32 = 3;
pub const ICON_PREV: i32 = 10;
pub const ICON_NEXT: i32 = 11;
pub const ICON_STAR: i32 = 12;
pub const ICON_STAR_ON: i32 = 13;
pub const ICON_GEAR: i32 = 14;
pub const ICON_REWIND: i32 = 15;
pub const ICON_FORWARD: i32 = 16;
pub const ICON_LIST: i32 = 17;
pub const ICON_LAYERS: i32 = 18;
pub const ICON_REWIND10: i32 = 19;
pub const ICON_FORWARD10: i32 = 20;

/// One row of the sync screen (Channels, Movies, Series, Reading names and tags).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncRow {
    /// its lists are not answering yet
    Waiting,
    /// bytes received so far (a row's two lists, categories and streams, summed)
    Downloading(u64),
    /// its lists are read: the count (0 shows "Done")
    Done(u32),
    /// Reading names and tags: percent done
    Reading(u32),
}

impl SyncRow {
    /// (count text, bar percent, done)
    fn view(self) -> (String, f32, bool) {
        match self {
            SyncRow::Waiting => ("Waiting".into(), 0.0, false),
            SyncRow::Downloading(b) => (format!("Downloading · {:.1} MB", b as f64 / (1024.0 * 1024.0)), 0.0, false),
            SyncRow::Done(0) => ("Done".into(), 100.0, true),
            SyncRow::Done(n) => (n.to_string(), 100.0, true),
            SyncRow::Reading(p) => (format!("{}%", p.min(100)), p.min(100) as f32, false),
        }
    }
}

const SYNC_LABELS: [&str; 4] = ["Channels", "Movies", "Series", "Reading names and tags"];

const BARE: [&str; 5] = ["login", "account", "sync", "expired", "providers"];
const TOP_FIDS: [&str; 7] = ["top/go:search", "top/go:home", "top/go:live", "top/go:movies", "top/go:series", "top/refresh", "top/menu"];
/// The toast after a refresh asked for with the top bar's button.
pub const MSG_REFRESHED: &str = "Catalogue updated";
const LOGIN_FIDS: [&str; 6] = ["login/lg-name", "login/lg-url", "login/lg-user", "login/lg-pass", "login/pwshow", "login/signin"];
/// The IPTViewer account screen (not in the mockup, 2026-12-19).
const ACCOUNT_FIDS: [&str; 6] = ["account/ac-email", "account/ac-pass", "account/acsignin", "account/accreate", "account/back", "account/acforgot"];
const EXPIRED_FIDS: [&str; 2] = ["expired/go:sync", "expired/go:login"];
/// The player's time bar, which takes the focus (Up from the buttons) and the mouse.
pub const SEEK_FID: &str = "player/pl:seekbar";
/// Settings: its categories, in order (id, title; the id names the icon too).
const SETTINGS_CATS: [(&str, &str); 8] = [
    ("account", "Account"),
    ("provider", "Provider"),
    ("display", "Display"),
    ("live", "Live TV"),
    ("playback", "Playback"),
    ("library", "Library"),
    ("shortcuts", "Shortcuts"),
    ("about", "About"),
];

/// The line under "This stream isn’t playing": the provider is blamed only when no reason is known.
fn error_meta(title: &str, why: &str) -> String {
    if why.is_empty() { format!("{title} · the provider did not answer.") } else { title.to_string() }
}

/// 17208 -> "17,208"
fn thousands(n: usize) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The player's Settings button, at the right end of the controls.
pub const SETTINGS_FID: &str = "player/pl:panel:settings";
/// The player's mute button and volume bar, just before Settings (2026-12-18).
pub const MUTE_FID: &str = "player/pl:mute";
pub const VOL_FID: &str = "player/pl:volbar";
/// The player's Skip intro / Skip outro / Next episode button.
pub const SKIP_FID: &str = "player/pl:skip";

pub const SUGGEST: [&str; 8] = ["arena 1", "ramadan 2026", "arabic comedy movies", "sam holloway", "مسلسلات تركي", "english horror 2026", "nile channels", "ARENA SPORT 1 FHD"];
const KB_EN: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
const KB_AR: &str = "ابتثجحخدذرزسشصضطظعغفقكلمنهويءةىأ1234";

/// How many titles a catalogue row on Home holds (it scrolls sideways to them).
pub const HOME_ROW_MAX: usize = 60;
/// How many movies the Home banner turns through, and how long each one shows.
pub const HERO_MAX: usize = 5;
pub const HERO_TURN_MS: u64 = 8000;

/// Something that happened outside the controller, handled when it is free.
#[derive(Clone, Debug)]
pub enum Ev {
    Activate(String),
    Hover(String),
    Wheel(String, f32),
    /// a sideways row's chevron: one visible page left (-1) or right (1)
    Page(String, i32),
    PointerMoved,
    /// the player: a click on the video itself (not its bars or buttons)
    VideoClick,
    /// touch: a tap on the video at this stage x (a second one soon after jumps 10 seconds),
    /// and the wait for that second one ending
    VideoTap(f32),
    VideoTapAlone,
    /// touch: a swipe on live TV, up (true, the next channel) or down
    Zap(bool),
    /// the player: a press on the top bar or the bottom panel
    ControlsPressed,
    /// the window changed size (the stage may be wider now)
    Resized,
    FocusResolved(String),
    ToastOff,
    Wake,
    PlayTick,
    SyncTick,
    SyncDone,
    /// the sample data's stand-in refresh ended
    RefreshDone,
    /// the refresh button's tick or warning sign has shown long enough
    RefreshRest,
    /// the Home banner's timer: show the next movie
    HeroTick,
    /// a round button on an enlarged tile (mouse only): "heart" with a title id, or "cross"
    /// with a position key
    TileButton(String, String),
}

/// What the screens ask of the app. The hook is called while the controller is busy, so the
/// app must not call back into the screens from inside it: it queues the work instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hook {
    /// a poster picture (index into `Catalogue::posters`) is shown but not loaded
    Poster(usize),
    /// a left-off picture for a position key ("m3", "s1:2:5") is shown but not set
    Still(String),
    /// the sync screen opened (the first sync after sign in, or Try again)
    SyncScreen,
    /// the top bar's refresh button, or Settings › Refresh catalogue now: refresh the
    /// catalogue in the background (answered with `refresh_started` and `refresh_ended`)
    Refresh,
    /// the Providers screen opened (from Switch provider, Back, or Sign out)
    ProvidersScreen,
    /// Live TV › Matches is drawn with this competition filter: look up the team logos its
    /// cards still lack (PC addition, 2026-12-18)
    MatchesShown(String),
    /// a team logo (its address) is on a card but not loaded
    TeamLogo(String),
    /// Matches › Try again
    MatchesRetry,
}

/// Where Live TV › Matches gets its cards: the app's saved schedule, linked to the open
/// provider's channels, for a competition filter ("All" for every one).
pub type MatchesSource = Rc<dyn Fn(&str) -> matches::View>;

/// One row of the Providers screen, as the app describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProviderRow {
    pub id: String,
    pub name: String,
    /// "Active until 1 January 2030", "Active, no end date", "Expired", "Can't be reached",
    /// "Checking…", "Signed out"
    pub status: String,
    /// 0 neutral (checking), 1 fine, 2 a problem
    pub tone: i32,
    /// "Last synced today at 21:04", or ""
    pub synced: String,
}

/// Lines the screens show that only the app knows. `None` keeps the sample text.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Settings › Provider › Account, e.g. "Active until 14 June 2027"
    pub account: Option<String>,
    /// Settings › Provider › Last synced
    pub last_synced: Option<String>,
    /// Settings › About › Version
    pub version: Option<String>,
    /// Settings › About › Movie and series details, and IMDb ratings (not in the mockup,
    /// 2026-12-25): "14,720 of 23,566 titles"; None: the rows are not shown
    pub details_line: Option<(String, String)>,
    /// The account-expired screen's sentence
    pub expired: Option<String>,
    /// "Try a search" suggestions
    pub suggestions: Option<Vec<String>>,
    /// Settings › Account: the email of the IPTViewer account signed in for sync (None: off)
    pub sync_email: Option<String>,
    /// Settings › Account: "Last synced today at 21:04", "Syncing…", "Couldn't sync"
    pub sync_line: Option<String>,
    /// Settings › About › Check for updates (not in the mockup, 2026-12-21): "Checking…",
    /// "Up to date", "Downloading 1.1.0…", "Couldn't check"; None: the row is not shown
    pub update_line: Option<String>,
    /// a downloaded update waits for a restart: its version (the Home notice, and the row
    /// becomes "Restart to update")
    pub update_ready: Option<String>,
    /// a newer version this exe's folder cannot take: its version ("Get version 1.1.0")
    pub update_manual: Option<String>,
}

/// Search results the app found for `q`, as title and channel ids, best first.
#[derive(Clone, Debug, Default)]
pub struct Hits {
    pub q: String,
    pub tags: Vec<String>,
    pub channels: Vec<String>,
    pub movies: Vec<String>,
    pub series: Vec<String>,
}

pub(crate) struct Shared {
    pub ctrl: RefCell<Controller>,
    pub queue: RefCell<std::collections::VecDeque<Ev>>,
    pub reg: Rc<RefCell<Registry>>,
    /// the finger on the screen and what glides (src/touch.rs)
    pub touch: RefCell<crate::touch::Touch>,
    /// touch asks which scrolling area is under a point: `Nav.wheel` notes it here
    pub probe: RefCell<Option<Vec<String>>>,
    /// a finger holds the player's time or volume bar
    pub bar: Cell<bool>,
    /// where the last tap was (stage x)
    pub tap_x: Cell<f32>,
}

impl Shared {
    pub fn new(ctrl: Controller, reg: Rc<RefCell<Registry>>) -> Shared {
        Shared { ctrl: RefCell::new(ctrl), queue: Default::default(), reg, touch: Default::default(), probe: Default::default(), bar: Default::default(), tap_x: Default::default() }
    }

    pub fn post(&self, ev: Ev) {
        self.queue.borrow_mut().push_back(ev);
        self.pump();
    }

    /// Handle queued events while the controller is free.
    pub fn pump(&self) {
        loop {
            let Ok(mut c) = self.ctrl.try_borrow_mut() else { return };
            let ev = self.queue.borrow_mut().pop_front();
            let Some(ev) = ev else { return };
            c.handle(ev);
        }
    }
}

/// What a refreshed catalogue keeps from the one it replaces: a title's or channel's id and a
/// poster's slot are places in the provider's lists, which move when it adds or removes some.
pub struct Moved {
    /// an id in the catalogue before -> its id now (None: gone)
    pub id: Box<dyn Fn(&str) -> Option<String>>,
    /// (poster slot now, the slot before that holds the same picture)
    pub slots: Vec<(usize, usize)>,
}

impl Moved {
    /// "detail:m12", "play:s1:2:5", "playq:st4:1": the same act on the same title.
    fn act(&self, act: &str) -> Option<String> {
        let Some((verb, rest)) = act.split_once(':') else { return Some(act.to_string()) };
        if !matches!(verb, "detail" | "play" | "mylist" | "fav" | "pv" | "playq") {
            return Some(act.to_string());
        }
        self.key(rest).map(|k| format!("{verb}:{k}"))
    }
    /// "m12", "s1:2:5": the same position key.
    fn key(&self, key: &str) -> Option<String> {
        let (id, tail) = key.split_at(key.find(':').unwrap_or(key.len()));
        (self.id)(id).map(|n| format!("{n}{tail}"))
    }
    /// "home/detail:m12#r2"
    fn fid(&self, fid: &str) -> Option<String> {
        let (scope, rest) = fid.split_once('/')?;
        let (act, n) = rest.split_at(rest.find('#').unwrap_or(rest.len()));
        self.act(act).map(|a| format!("{scope}/{a}{n}"))
    }
}

struct Hist {
    screen: String,
    param: Option<String>,
    focus: Option<String>,
    season: u32,
    /// the screen's scroll places when it was left (zone id, offset), put back by Back
    offsets: Vec<(String, f32)>,
}

pub struct Player {
    pub id: String,
    pub se: u32,
    pub ep: u32,
    pub panel: Option<String>,
    /// Audio and subtitles was opened from the Settings panel: Back goes back to it
    pub from_settings: bool,
    pub paused: bool,
    pub audio: String,
    pub subs: String,
    pub quality: Option<String>,
    pub pos: i64,
    pub len: i64,
    pub vol: i32,
    pub muted: bool,
    /// goes up by one at each play or pause: the sign in the middle shows for a moment
    pub flash: i32,
    pub ui: bool,
    /// the keys work the video (seek, volume) rather than move between the controls: set by
    /// a click on the video, cleared by a click on the controls or Enter
    pub video_mode: bool,
    pub mark_start: Option<i64>,
    pub offer: String,
    pub error: bool,
    /// why the stream failed, in the player's plain words ("" when not known)
    pub error_why: String,
    return_to: Option<String>,
    /// the choices in the Audio and subtitles panel (the app sets the real tracks)
    pub audio_opts: Vec<String>,
    pub subs_opts: Vec<String>,
    /// position last saved (real player: saved every 5 seconds of playing)
    saved_pos: i64,
}

struct FilterOpen {
    key: String,
    facet: String,
}

struct SkipOffer {
    intro: bool,
    label: &'static str,
    to: i64,
    last: bool,
}

/// fids handed out while building view models: what exists on screen now.
#[derive(Default)]
struct Alive(HashMap<String, HashSet<String>>);

impl Alive {
    fn id(&mut self, scope: &str, act: &str, n: &str) -> SharedString {
        let fid = if n.is_empty() { format!("{scope}/{act}") } else { format!("{scope}/{act}#{n}") };
        self.0.entry(scope.to_string()).or_default().insert(fid.clone());
        fid.into()
    }
    fn add(&mut self, fid: &str) {
        self.0.entry(scope_of(fid).to_string()).or_default().insert(fid.to_string());
    }
}

fn col(c: u32) -> Color {
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// The coloured poster tile as a picture: the colour, the circle and the ellipse that `Art`
/// draws (base.slint), cut to the tile's 10px corners on its 199px width.
fn blank_tile(c: u32) -> Image {
    const W: u32 = 266; // the tile's size at 1440p
    const H: u32 = W * 3 / 2;
    let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(W, H);
    let (w, h) = (W as f32, H as f32);
    // how much of a pixel is inside, from its distance to the edge (positive inside)
    let cover = |d: f32| (d + 0.5).clamp(0.0, 1.0);
    let r = w * 10.0 / 199.0;
    for (n, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((n as u32 % W) as f32 + 0.5, (n as u32 / W) as f32 + 0.5);
        let circle = cover(w * 0.35 - (x - w * 0.85).hypot(y - (w * 0.35 - h * 0.3)));
        // the ellipse (`Art`'s Path keeps its proportions, so it is 1.05 wide, not 1.2);
        // its edge distance: its equation over its slope
        let (ex, ey, rx, ry) = (x - w * 0.5, y - h * 1.1, w * 0.525, h * 0.35);
        let f = (ex / rx).powi(2) + (ey / ry).powi(2) - 1.0;
        let slope = 2.0 * (ex / (rx * rx)).hypot(ey / (ry * ry));
        let ellipse = cover(-f / slope.max(1e-6));
        let (dx, dy) = ((r - x.min(w - x)).max(0.0), (r - y.min(h - y)).max(0.0));
        let corner = if dx > 0.0 && dy > 0.0 { cover(r - dx.hypot(dy)) } else { 1.0 };
        let part = |shift: u32| {
            let v = ((c >> shift) & 255) as f32;
            let v = v + (255.0 - v) * 0.08 * circle;
            (v * (1.0 - 0.22 * ellipse)).round() as u8
        };
        *px = slint::Rgba8Pixel { r: part(16), g: part(8), b: part(0), a: (corner * 255.0).round() as u8 };
    }
    Image::from_rgba8(buf)
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

/// Moves a list that holds the rows `was` (first, end) to the rows `to`, keeping the ones in
/// both and making the others with `make`. False when they share none: all are new.
fn slide<R: Clone + 'static>(cur: &ModelRc<R>, was: (usize, usize), to: (usize, usize), mut make: impl FnMut(usize, usize) -> Vec<R>) -> bool {
    use slint::Model;
    let ((ca, cb), (a, b)) = (was, to);
    let Some(vec) = cur.as_any().downcast_ref::<VecModel<R>>().filter(|v| a < cb && ca < b && v.row_count() == cb - ca) else { return false };
    // the end first, so the indexes at the start stay right
    for _ in b..cb {
        vec.remove(vec.row_count() - 1);
    }
    if b > cb {
        for row in make(cb, b) {
            vec.push(row);
        }
    }
    for _ in ca..a {
        vec.remove(0);
    }
    if a < ca {
        for (k, row) in make(a, ca).into_iter().enumerate() {
            vec.insert(k, row);
        }
    }
    true
}

fn ss(s: impl AsRef<str>) -> SharedString {
    SharedString::from(s.as_ref())
}

fn caption(it: &Title) -> String {
    let g = it.t.get("Genre").first().or(it.t.get("Language").first());
    [it.t.get("Year").first(), g].into_iter().flatten().cloned().collect::<Vec<_>>().join(" · ")
}

fn meta_line(it: &Title) -> String {
    let q = it.t.get("Quality").join(" / ");
    [it.t.get("Year").first().cloned(), (!q.is_empty()).then_some(q)].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn tag_line(it: &Title) -> String {
    ["Language", "Country", "Genre", "Collection", "Actor", "Audio"].iter().flat_map(|f| it.t.get(f).iter().cloned()).collect::<Vec<_>>().join(" · ")
}

fn versions(st: &Station) -> String {
    rules::versions_line(&st.variants)
}

/// The Live TV preview's picture and quality buttons.
fn is_preview_fid(fid: &str) -> bool {
    scope_of(fid) == "live" && (act_of(fid).starts_with("pv:") || act_of(fid).starts_with("playq:"))
}

/// Width of a line of Manrope SemiBold at `px` (advances per 2000 units of the bundled
/// font at weight 600), to wrap the quality buttons; unknown letters count as wide.
fn text_w(s: &str, px: f32) -> f32 {
    const ADV: &[(char, u16)] = &[
        (' ', 400), ('0', 1284), ('1', 844), ('2', 1174), ('3', 1144), ('4', 1205), ('5', 1167), ('6', 1243), ('7', 1046), ('8', 1203), ('9', 1243),
        ('A', 1317), ('B', 1250), ('C', 1461), ('D', 1381), ('E', 1160), ('F', 1033), ('G', 1446), ('H', 1419), ('I', 529), ('J', 977), ('K', 1259),
        ('L', 1051), ('M', 1701), ('N', 1413), ('O', 1481), ('P', 1254), ('Q', 1481), ('R', 1301), ('S', 1287), ('T', 1207), ('U', 1428), ('V', 1257),
        ('W', 1925), ('X', 1278), ('Y', 1186), ('Z', 1294), ('a', 1139), ('b', 1216), ('c', 1137), ('d', 1217), ('e', 1193), ('f', 741), ('g', 1216),
        ('h', 1230), ('i', 529), ('j', 551), ('k', 1048), ('l', 529), ('m', 1764), ('n', 1230), ('o', 1219), ('p', 1216), ('q', 1217), ('r', 773),
        ('s', 1072), ('t', 845), ('u', 1230), ('v', 1076), ('w', 1581), ('x', 1090), ('y', 1097), ('z', 1065), ('+', 1147), ('-', 840), ('.', 573),
        ('(', 888), (')', 888), ('/', 835),
    ];
    let units: u32 = s.chars().map(|c| ADV.iter().find(|(k, _)| *k == c).map(|x| x.1).unwrap_or(1500) as u32).sum();
    units as f32 / 2000.0 * px
}

pub struct Controller {
    w: slint::Weak<AppWindow>,
    me: Weak<Shared>,
    reg: Rc<RefCell<Registry>>,
    pub cat: Catalogue,
    pub lib: Box<dyn Store>,
    /// true when the app drives the screens (real catalogue, player and sync)
    pub real: bool,
    pub hook: Option<std::rc::Rc<dyn Fn(Hook)>>,
    pub facts: Facts,
    /// minutes since midnight (the sample's 21:04 until the app sets the real time)
    pub now_min: i32,
    hits: Option<Hits>,
    sync_state: [SyncRow; 4],
    /// left-off pictures by position key, and when each was last shown (`tile_clock`)
    stills: HashMap<String, (Image, std::cell::Cell<u64>)>,
    /// Home's poster rows, by their place in `Vm.rows` (None for the other rows): the row's
    /// name and its titles' (id, fid). Posters are asked for only once a tile has been in view.
    home_lazy: RefCell<Vec<Option<(String, Vec<(String, SharedString)>)>>>,
    /// how many tiles of each Home row (by name) have been in view so far
    row_seen: RefCell<HashMap<String, usize>>,
    /// Movies/Series: the whole filtered list (indices into movies or series) and the rows of
    /// it that are built now (first, end): only the rows near the view exist (version 3)
    lib_list: RefCell<Vec<usize>>,
    lib_win: std::cell::Cell<(usize, usize)>,
    /// Live TV: the same (indices into the channels, and the rows built now)
    live_list: RefCell<Vec<usize>>,
    live_win: std::cell::Cell<(usize, usize)>,
    /// poster columns, wide columns and the stage width (whole pixels) last drawn with
    cols_drawn: (usize, usize, i32),
    /// the filters offered for each list ("movies", "series", "live"), and the values with
    /// counts of one filter under the other filters chosen: worked out once per catalogue
    /// (and per filter choice), not each time a value row opens
    facets_cache: RefCell<HashMap<String, Vec<&'static str>>>,
    values_cache: RefCell<HashMap<String, Vec<(String, usize)>>>,
    waiting: Option<Waiting>,
    pub screen: String,
    param: Option<String>,
    hist: Vec<Hist>,
    live_cat: String,
    filters: HashMap<String, Vec<(String, String)>>,
    season: u32,
    pub q: String,
    kb: String,
    confirm: Option<String>,
    /// Settings: the category whose panel is open (SETTINGS_CATS)
    settings_cat: &'static str,
    /// Settings › Import: a file was chosen; what it will add (a second press imports)
    import_offer: Option<String>,
    /// the saved providers (the Providers screen)
    pub providers: Vec<ProviderRow>,
    /// Providers › Edit: the provider the sign-in form edits, and whether the provider is
    /// checking a changed login now
    edit_for: Option<String>,
    edit_busy: bool,
    /// the account screen waits for the account service's answer
    account_busy: bool,
    /// "Remove from Continue watching?" is open: (position key, the title's name, the tile
    /// to go back to)
    forget: Option<(String, String, String)>,
    pub offline: bool,
    pub p: Option<Player>,
    f: Option<FilterOpen>,
    pub menu: bool,
    pub focused: String,
    /// the channel the Live TV preview shows (it stays while its picture or quality
    /// buttons have the focus, and when the screen is drawn again)
    preview_id: Option<String>,
    /// the last input was a key (true) or the mouse (false): the preview's hint
    keys_mode: bool,
    /// the last input was a finger on a touch screen (2026-12-29)
    pub touch: bool,
    /// a finger rests on the Home banner: it does not turn
    pub(crate) banner_held: bool,
    /// running after a tap on the video, for the second tap of a double tap
    tap_timer: Timer,
    auto_screen: Option<String>,
    auto_player: Option<String>,
    auto_panel: Option<String>,
    auto_fpanel: Option<String>,
    pass_shown: bool,
    pub toast: String,
    /// the sample sync's step and percent (pictures and tests, which have no provider)
    sync_step: (usize, u32),
    toast_timer: Timer,
    wake_timer: Timer,
    /// running for a double click's time after a click on the video: a second click then is
    /// the rest of a double click and is ignored
    click_guard: Timer,
    play_timer: Timer,
    sync_timer: Timer,
    /// the refresh button: 0 resting, 1 refreshing, 2 done, 3 failed
    pub refresh: i32,
    refresh_timer: Timer,
    /// the Home banner: the movies it turns through (ids) and the one shown
    hero_ids: Vec<String>,
    hero_ix: usize,
    hero_timer: Timer,
    /// the poster tiles' copies, round corners included, by poster slot (2026-12-21)
    tiles: RefCell<HashMap<usize, (Image, u64)>>,
    /// goes up with every use of a tile copy: the second number in `tiles`, so the ones not
    /// used for longest are freed first (2026-12-28)
    tile_clock: Cell<u64>,
    /// the coloured poster tiles, by colour
    blanks: RefCell<HashMap<u32, Image>>,
    /// posters asked for at full size (banner, title page, search): only these keep it
    full_wanted: RefCell<HashSet<usize>>,
    /// titles drawn without their picture so far: (id, poster slot)
    no_pic: RefCell<HashMap<String, usize>>,
    /// Live TV › Matches: where the cards come from (the sample's when None and not real),
    /// the competition filter, each card's channels (station ids) by card id, team logos by
    /// address, and the live count last drawn (the clock redraws when it changes)
    pub matches_src: Option<MatchesSource>,
    m_filter: String,
    m_cards: HashMap<String, Vec<String>>,
    team_logos: HashMap<String, Image>,
    m_drawn: (usize, i32),
}

/// What was looked up about the titles, in the catalogue's order.
type Looked = Vec<(crate::sample::Tags, Option<iptviewer_core::ratings::Rating>)>;

/// Details that arrived while a list was open. The badges show at once; the rest, which could
/// move or add tiles, waits until the screen is left or a filter is opened.
struct Waiting {
    screen: String,
    param: Option<String>,
    movies: Looked,
    series: Looked,
}

impl Controller {
    pub(crate) fn new(w: &AppWindow, me: Weak<Shared>, reg: Rc<RefCell<Registry>>, cat: Catalogue) -> Self {
        let mut lib = Library::default();
        lib.seed(&cat);
        Self::new_with(w, me, reg, cat, Box::new(lib), false)
    }

    pub(crate) fn new_with(w: &AppWindow, me: Weak<Shared>, reg: Rc<RefCell<Registry>>, cat: Catalogue, lib: Box<dyn Store>, real: bool) -> Self {
        Controller {
            w: w.as_weak(),
            me,
            reg,
            cat,
            lib,
            real,
            hook: None,
            facts: Facts::default(),
            now_min: NOW,
            hits: None,
            sync_state: [SyncRow::Waiting; 4],
            stills: HashMap::new(),
            home_lazy: RefCell::new(vec![]),
            row_seen: RefCell::new(HashMap::new()),
            lib_list: RefCell::new(vec![]),
            lib_win: std::cell::Cell::new((0, 0)),
            live_list: RefCell::new(vec![]),
            live_win: std::cell::Cell::new((0, 0)),
            cols_drawn: (8, 5, 1920),
            facets_cache: RefCell::new(HashMap::new()),
            values_cache: RefCell::new(HashMap::new()),
            waiting: None,
            screen: "home".into(),
            param: None,
            hist: vec![],
            live_cat: "Favourites".into(),
            filters: HashMap::new(),
            season: 1,
            q: String::new(),
            kb: "en".into(),
            confirm: None,
            import_offer: None,
            providers: vec![],
            settings_cat: SETTINGS_CATS[0].0,
            edit_for: None,
            edit_busy: false,
            account_busy: false,
            forget: None,
            offline: false,
            p: None,
            f: None,
            menu: false,
            focused: String::new(),
            preview_id: None,
            keys_mode: true,
            touch: false,
            banner_held: false,
            tap_timer: Timer::default(),
            auto_screen: None,
            auto_player: None,
            auto_panel: None,
            auto_fpanel: None,
            pass_shown: false,
            toast: String::new(),
            sync_step: (0, 0),
            toast_timer: Timer::default(),
            wake_timer: Timer::default(),
            click_guard: Timer::default(),
            play_timer: Timer::default(),
            sync_timer: Timer::default(),
            refresh: 0,
            refresh_timer: Timer::default(),
            hero_ids: vec![],
            hero_ix: 0,
            matches_src: None,
            m_filter: "All".into(),
            m_cards: HashMap::new(),
            team_logos: HashMap::new(),
            m_drawn: (0, -1),
            hero_timer: Timer::default(),
            tiles: RefCell::new(HashMap::new()),
            tile_clock: Cell::new(0),
            blanks: RefCell::new(HashMap::new()),
            full_wanted: RefCell::new(HashSet::new()),
            no_pic: RefCell::new(HashMap::new()),
        }
    }

    fn ui(&self) -> AppWindow {
        self.w.upgrade().expect("window gone")
    }

    fn post_later(&self, ms: u64, timer: &Timer, ev: fn() -> Ev, mode: TimerMode) {
        let me = self.me.clone();
        timer.start(mode, Duration::from_millis(ms), move || {
            if let Some(s) = me.upgrade() {
                s.post(ev());
            }
        });
    }

    // ------------------------------------------------------------------ stage width

    /// The stage's width in design pixels; 1920 until the window has its size (the stage is
    /// never narrower than 1440 once it has).
    fn stage_w(&self) -> f32 {
        let w = self.ui().get_stage_w();
        if w < 1439.0 { 1920.0 } else { w }
    }

    /// How many 1920-sized poster tiles (199px, gap 24) fit across the stage: 8 at 16:9,
    /// 5 at the narrowest stage (1440).
    pub fn poster_cols(&self) -> usize {
        let w = self.stage_w();
        (((w - 160.0 + 24.0) / (199.0 + 24.0)) + 0.001).floor().max(1.0) as usize
    }
    /// The same for wide tiles and channel cards (332.8px, gap 24): 5 at 16:9, 3 at 1440.
    pub fn wide_cols(&self) -> usize {
        let w = self.stage_w();
        (((w - 160.0 + 24.0) / (332.8 + 24.0)) + 0.001).floor().max(1.0) as usize
    }

    // ------------------------------------------------------------------ lookups
    pub fn find(&self, id: &str) -> Option<&Title> {
        if id.starts_with('m') { self.cat.movies.iter().find(|x| x.id == id) } else { self.cat.series.iter().find(|x| x.id == id) }
    }
    fn station(&self, id: &str) -> Option<&Station> {
        self.cat.stations.iter().find(|x| x.id == id)
    }
    fn stations_in(&self, cat: &str) -> Vec<&Station> {
        self.cat.stations.iter().filter(|s| cat == "All" || (cat == "Favourites" && s.fav) || s.cat == cat).collect()
    }
    /// The poster tiles' copy of a poster, when it is loaded.
    fn tile_copy(&self, i: usize) -> Option<Image> {
        let mut tiles = self.tiles.borrow_mut();
        let (img, used) = tiles.get_mut(&i)?;
        self.tile_clock.set(self.tile_clock.get() + 1);
        *used = self.tile_clock.get();
        Some(img.clone())
    }

    /// A poster tile's picture and whether its corners are round already: the tiles' copy,
    /// else the full poster. Not loaded: the title waits for it, and the app is asked for it
    /// when `ask` is set.
    fn tile_pic(&self, it: &Title, ask: bool) -> (Option<Image>, bool) {
        let Some(i) = it.poster else { return (None, false) };
        if let Some(t) = self.tile_copy(i) {
            return (Some(t), true);
        }
        match self.cat.posters.get(i) {
            None => return (None, false),
            Some(img) if img.size().width > 0 => return (Some(img.clone()), false),
            Some(_) => {}
        }
        self.no_pic.borrow_mut().insert(it.id.clone(), i);
        if let Some(h) = self.hook.as_ref().filter(|_| ask) {
            h(Hook::Poster(i));
        }
        (None, false)
    }

    /// Frees the tile copies not used for longest once there are more than TILES_MAX: they
    /// come from the poster folder again when needed. Home and My list keep all of theirs
    /// (they are drawn whole, so a freed one would be asked for at once).
    fn free_tiles(&self) {
        let mut tiles = self.tiles.borrow_mut();
        if tiles.len() <= Self::TILES_MAX || matches!(self.screen.as_str(), "home" | "mylist") {
            return;
        }
        let mut used: Vec<u64> = tiles.values().map(|t| t.1).collect();
        used.sort_unstable();
        let from = used[used.len() - Self::TILES_KEPT];
        tiles.retain(|_, t| t.1 >= from);
    }

    /// Going to another screen frees the full posters (1.4 MB each at most) once there are
    /// more than FULL_MAX: the new screen asks for the ones it shows.
    fn free_full(&mut self) {
        let mut full = self.full_wanted.borrow_mut();
        if full.len() > Self::FULL_MAX && !self.tiles.borrow().is_empty() {
            for i in full.drain() {
                self.cat.posters[i] = Image::default();
            }
        }
    }

    /// A tile copy takes 0.6 MB at most.
    const TILES_MAX: usize = 500;
    const TILES_KEPT: usize = 400;
    const FULL_MAX: usize = 60;
    /// Left-off pictures kept when the screen changes (0.9 MB each at most).
    const STILLS_KEPT: usize = 100;

    /// Going to another screen frees the left-off pictures not shown for longest: the app is
    /// asked for them again when they show.
    fn free_stills(&mut self) {
        if self.stills.len() <= Self::STILLS_KEPT {
            return;
        }
        let mut used: Vec<u64> = self.stills.values().map(|s| s.1.get()).collect();
        used.sort_unstable();
        let from = used[used.len() - Self::STILLS_KEPT];
        self.stills.retain(|_, s| s.1.get() >= from);
    }

    /// A poster picture when it is loaded; otherwise asks the app for it.
    fn poster_img(&self, i: Option<usize>) -> Option<Image> {
        let i = i?;
        let img = self.cat.posters.get(i)?;
        self.full_wanted.borrow_mut().insert(i);
        if img.size().width == 0 {
            if let Some(h) = &self.hook {
                h(Hook::Poster(i));
            }
            return None;
        }
        Some(img.clone())
    }

    /// The left-off picture for a position key, else the poster.
    fn still_img(&self, key: &str, it: &Title) -> Option<Image> {
        if let Some((img, used)) = self.stills.get(key) {
            self.tile_clock.set(self.tile_clock.get() + 1);
            used.set(self.tile_clock.get());
            return Some(img.clone());
        }
        if let Some(h) = &self.hook {
            h(Hook::Still(key.to_string()));
        }
        let pic = self.poster_img(it.poster);
        if let (None, Some(i)) = (&pic, it.poster) {
            self.no_pic.borrow_mut().insert(it.id.clone(), i);
        }
        pic
    }

    fn episodes_in(it: &Title, se: u32) -> u32 {
        if se == 0 { 0 } else { it.seasons.get(se as usize - 1).copied().unwrap_or(0) }
    }

    /// The last episode of the last season (and every movie).
    fn is_last(it: &Title, se: u32, ep: u32) -> bool {
        it.kind == Kind::Movie || (ep >= Self::episodes_in(it, se) && se as usize >= it.seasons.len())
    }
    fn filter_of(&self, key: &str) -> Vec<(String, String)> {
        self.filters.get(key).cloned().unwrap_or_default()
    }
    fn get_filter(&self, key: &str, facet: &str) -> Option<String> {
        self.filters.get(key).and_then(|f| f.iter().find(|x| x.0 == facet).map(|x| x.1.clone()))
    }

    /// facetValues(): values of one filter with counts, among the items the other filters leave
    fn facet_values(&self, key: &str, facet: &str, base: Option<Vec<&crate::sample::Tags>>) -> Vec<(String, usize)> {
        let rest: Vec<(String, String)> = self.filter_of(key).into_iter().filter(|x| x.0 != facet).collect();
        // the whole list's values (not a part of it, as the Live TV panel's category) are kept
        let ck = base.is_none().then(|| format!("{key}\u{1}{facet}\u{1}{}", rest.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\u{1}")));
        if let Some(v) = ck.as_ref().and_then(|k| self.values_cache.borrow().get(k).cloned()) {
            return v;
        }
        let out = self.count_values(facet, &rest, base.unwrap_or_else(|| self.pool_tags(key)));
        if let Some(k) = ck {
            self.values_cache.borrow_mut().insert(k, out.clone());
        }
        out
    }
    fn count_values(&self, facet: &str, rest: &[(String, String)], pool: Vec<&crate::sample::Tags>) -> Vec<(String, usize)> {
        // the core's rule: Other last, years newest first, qualities best first
        let rest: Vec<(iptviewer_core::Facet, String)> = rest.iter().map(|(k, v)| (facet_of(k), v.clone())).collect();
        rules::filter_values(pool, facet_of(facet), &rest)
    }
    fn pool_tags(&self, key: &str) -> Vec<&crate::sample::Tags> {
        match key {
            "movies" => self.cat.movies.iter().map(|m| &m.t).collect(),
            "series" => self.cat.series.iter().map(|m| &m.t).collect(),
            _ => self.cat.stations.iter().map(|m| &m.t).collect(),
        }
    }
    fn usable_facets(&self, key: &str) -> Vec<&'static str> {
        if let Some(v) = self.facets_cache.borrow().get(key) {
            return v.clone();
        }
        let v = self.find_usable_facets(key);
        self.facets_cache.borrow_mut().insert(key.to_string(), v.clone());
        v
    }
    fn find_usable_facets(&self, key: &str) -> Vec<&'static str> {
        // the core's rule: two or more choices, "Other" counting as one
        rules::usable_filters(self.pool_tags(key)).into_iter().map(|f| f.name()).collect()
    }
    fn matches(t: &crate::sample::Tags, f: &[(String, String)]) -> bool {
        f.iter().all(|(k, v)| t.has(k, v))
    }

    fn skip_offer(&self, p: &Player) -> Option<SkipOffer> {
        let it = self.find(&p.id)?;
        let m: Marks = self.lib.marks_of(&it.id);
        if let (Some(is), Some(ie)) = (m.is, m.ie) {
            if p.pos >= is && p.pos < ie {
                return Some(SkipOffer { intro: true, label: "Skip intro", to: ie, last: false });
            }
        }
        if let Some(oe) = m.oe {
            if p.pos >= p.len - oe && p.pos < p.len {
                let last = Self::is_last(it, p.se, p.ep);
                return Some(SkipOffer { intro: false, label: if last { "Skip credits" } else { "Next episode" }, to: 0, last });
            }
        }
        None
    }

    // ------------------------------------------------------------------ focus
    /// The layers that can take focus now (scopeEl() in the mockup).
    pub fn scopes(&self) -> Vec<&'static str> {
        if self.menu {
            return vec!["menu"];
        }
        if self.forget.is_some() {
            return vec!["dialog"];
        }
        if self.f.as_ref().is_some_and(|f| f.key == "live") {
            return vec!["fpanel"];
        }
        if let Some(p) = &self.p {
            return if p.panel.is_some() { vec!["ppanel"] } else { vec!["player"] };
        }
        let s = self.screen_scope();
        if BARE.contains(&self.screen.as_str()) { vec![s] } else { vec!["top", s] }
    }
    fn screen_scope(&self) -> &'static str {
        match self.screen.as_str() {
            "home" => "home",
            "live" => "live",
            "movies" | "series" | "mylist" => "lib",
            "detail" => "detail",
            "search" => "search",
            "settings" => "settings",
            "login" => "login",
            "sync" => "sync",
            "providers" => "providers",
            "account" => "account",
            _ => "expired",
        }
    }

    fn set_focus(&mut self, fid: &str) {
        self.list_reach(act_of(fid));
        let placed = scope_of(fid) == "live" && self.live_row_of(act_of(fid)).is_some();
        self.focused = fid.to_string();
        let ui = self.ui();
        ui.global::<Nav>().set_focused(ss(fid));
        let changed = {
            let mut r = self.reg.borrow_mut();
            if r.contains(&[scope_of(fid)], fid) {
                r.pending_scroll = None;
                !placed && r.scroll_into_view(fid, fid.ends_with("#hero"))
            } else if placed {
                r.pending_scroll = None;
                false
            } else {
                // not drawn yet: scroll once it reports where it is
                r.pending_scroll = Some(fid.to_string());
                false
            }
        };
        if changed {
            self.scrolled();
        }
        self.on_focus(fid);
    }

    /// The scroll offsets changed: redraw, and the top bar turns solid once Home scrolls.
    fn scrolled(&self) {
        let ui = self.ui();
        let nav = ui.global::<Nav>();
        nav.set_scroll_rev(nav.get_scroll_rev() + 1);
        nav.set_easing(SharedString::new());
        self.home_rows_scrolled();
        self.lib_scrolled();
        self.live_scrolled();
        let off = self.reg.borrow().offset("home/main");
        ui.global::<Vm>().set_top_solid(self.screen == "home" && off > 8.0);
    }

    /// focusin side effects: the Live TV preview.
    fn on_focus(&mut self, fid: &str) {
        let a = act_of(fid).to_string();
        if scope_of(fid) == "live" && a.starts_with("play:") {
            self.update_preview(&a[5..]);
        } else if scope_of(fid) == "live" {
            self.preview_hint();
        } else if let Some(c) = a.strip_prefix("scat:") {
            // the keys open each category they reach; the mouse opens one with a click
            if self.keys_mode {
                self.open_settings_cat(c);
            }
        }
    }

    /// Settings: open a category's panel, from its top. False when it was open already.
    fn open_settings_cat(&mut self, id: &str) -> bool {
        let Some((c, _)) = SETTINGS_CATS.iter().find(|c| c.0 == id) else { return false };
        if self.screen != "settings" || self.settings_cat == *c {
            return false;
        }
        self.settings_cat = c;
        self.confirm = None;
        self.import_offer = None;
        self.render_screen(true);
        true
    }

    /// Settings: from the categories into the open panel, onto its first setting.
    fn enter_settings_panel(&mut self) {
        use slint::Model;
        let ui_ = self.ui();
        let first = ui_.global::<Vm>().get_settings_rows().iter().find(|r| !r.fid.is_empty()).map(|r| r.fid.to_string());
        if let Some(f) = first {
            self.set_focus(&f);
        }
    }

    fn in_settings_panel(&self) -> bool {
        self.screen == "settings" && self.p.is_none() && !self.menu && scope_of(&self.focused) == "settings" && !act_of(&self.focused).starts_with("scat:")
    }

    /// The arrows on Settings: Right goes from a category into its panel, Left back to it;
    /// Up and Down never cross between the two. True when the key was used here.
    fn settings_key(&mut self, d: Dir) -> bool {
        if self.screen != "settings" || self.p.is_some() || self.menu || scope_of(&self.focused) != "settings" || !self.alive_focus() {
            return false;
        }
        let in_panel = self.in_settings_panel();
        match d {
            Dir::Right if !in_panel => self.enter_settings_panel(),
            Dir::Left if in_panel => {
                self.focus_act(Some(&format!("scat:{}", self.settings_cat)));
            }
            Dir::Up | Dir::Down => {
                let best = self.reg.borrow().best_in_direction(&self.scopes(), &self.focused, d);
                return best.is_some_and(|b| scope_of(&b) == "settings" && act_of(&b).starts_with("scat:") == in_panel);
            }
            _ => {}
        }
        true
    }

    fn blur(&mut self) {
        self.focused.clear();
        self.ui().global::<Nav>().set_focused(SharedString::new());
    }

    fn focus_act(&mut self, a: Option<&str>) -> bool {
        let Some(a) = a else { return false };
        self.list_reach(a);
        let scopes = self.scopes();
        let found = self.reg.borrow().find_act(&scopes, a);
        if let Some(f) = found {
            self.set_focus(&f);
            return true;
        }
        // drawn on the next frame: look again when the controls report
        let fid = self.reg.borrow().alive_act(&scopes, a);
        if let Some(f) = fid {
            self.set_focus(&f);
            return true;
        }
        false
    }

    /// focus_act without scrolling (Back, with the scroll places put back as they were).
    fn focus_act_still(&mut self, a: Option<&str>) -> bool {
        let Some(a) = a else { return false };
        let scopes = self.scopes();
        let found = {
            let r = self.reg.borrow();
            r.find_act(&scopes, a).or_else(|| r.alive_act(&scopes, a))
        };
        // a channel scrolled away from: its row is built when a key needs it
        let found = found.or_else(|| self.live_row_of(a).map(|_| format!("live/{a}")));
        let Some(f) = found else { return false };
        self.focused = f.clone();
        self.ui().global::<Nav>().set_focused(ss(&f));
        self.reg.borrow_mut().pending_scroll = None;
        self.on_focus(&f);
        true
    }

    pub fn focus_default(&mut self) {
        let auto = if self.menu {
            Some("menu/go:mylist".to_string())
        } else if self.forget.is_some() {
            Some("dialog/forgetno".to_string())
        } else if self.f.as_ref().is_some_and(|f| f.key == "live") {
            self.auto_fpanel.clone()
        } else if let Some(p) = &self.p {
            if p.panel.is_some() { self.auto_panel.clone() } else { self.auto_player.clone() }
        } else {
            self.auto_screen.clone()
        };
        let pick = auto.or_else(|| {
            let scopes = self.scopes();
            let r = self.reg.borrow();
            let list = r.focusables(&scopes);
            let s = self.screen_scope();
            list.iter().find(|i| scope_of(&i.fid) == s).or(list.first()).map(|i| i.fid.clone())
        });
        match pick {
            Some(f) => self.set_focus(&f),
            None => self.blur(),
        }
    }

    pub fn move_focus(&mut self, dir: Dir) {
        let scopes = self.scopes();
        let has = self.reg.borrow().contains(&scopes, &self.focused);
        if !has {
            return self.focus_default();
        }
        let best = self.reg.borrow().best_in_direction(&scopes, &self.focused, dir);
        if let Some(b) = best {
            self.set_focus(&b);
        }
    }

    // ------------------------------------------------------------------ events
    pub fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::Activate(fid) => {
                // a click focuses the control too (the browser does)
                if !fid.is_empty() {
                    if !self.reg.borrow().contains(&self.scopes(), &fid) {
                        return;
                    }
                    // a click on one of the player's controls puts the keys on the controls
                    if let Some(p) = &mut self.p {
                        p.video_mode = false;
                    }
                    self.focused = fid.clone();
                    self.ui().global::<Nav>().set_focused(ss(&fid));
                    self.act(act_of(&fid).to_string());
                }
            }
            Ev::Hover(fid) => {
                if self.keys_mode {
                    self.keys_mode = false;
                    self.preview_hint();
                }
                if fid != self.focused && self.reg.borrow().contains(&self.scopes(), &fid) {
                    // mouseover focuses without scrolling (preventScroll)
                    self.focused = fid.clone();
                    self.ui().global::<Nav>().set_focused(ss(&fid));
                    self.on_focus(&fid);
                }
                if self.p.is_some() {
                    self.wake(false);
                }
            }
            Ev::Wheel(zid, d) => {
                if self.reg.borrow_mut().wheel(&zid, d) {
                    self.scrolled();
                }
            }
            // the banner's hover arrows (one movie back or on) and its dots (that movie)
            Ev::Page(zid, dir) if zid == "home/hero" => self.hero_step(dir),
            Ev::Page(zid, i) if zid == "home/hero-dot" => {
                self.hero_turn(i.max(0) as usize);
                self.restart_hero_timer();
            }
            Ev::Page(zid, dir) => {
                // one visible page: the row's width less its two fades
                let w = self.reg.borrow().zones.get(&zid).map(|z| z.w).unwrap_or(0.0);
                let step = (w - 2.0 * 80.0).max(80.0);
                if self.reg.borrow_mut().wheel(&zid, -(dir as f32) * step) {
                    self.scrolled();
                    self.ui().global::<Nav>().set_easing(ss(&zid));
                }
            }
            Ev::PointerMoved => {
                if self.p.is_some() {
                    self.wake(false);
                }
            }
            Ev::VideoClick => self.video_click(),
            Ev::VideoTap(x) => self.video_tap(x),
            Ev::VideoTapAlone => self.toggle_controls(),
            Ev::Zap(next) => self.player_act(if next { "next" } else { "prev" }),
            Ev::ControlsPressed => {
                if let Some(p) = &mut self.p {
                    p.video_mode = false;
                    self.wake(false);
                }
            }
            Ev::Resized => {
                self.live_scrolled();
                let ui = self.ui();
                let max = ui.window().is_maximized() || ui.window().is_fullscreen();
                ui.global::<Vm>().set_window_maximized(max);
                let cols = (self.poster_cols(), self.wide_cols(), self.stage_w().round() as i32);
                if cols != self.cols_drawn {
                    let tiles = (cols.0, cols.1) != (self.cols_drawn.0, self.cols_drawn.1);
                    self.cols_drawn = cols;
                    if tiles && matches!(self.screen.as_str(), "home" | "movies" | "series" | "mylist") {
                        self.render_screen(false);
                    }
                    // the quality buttons wrap to the preview's new width
                    if self.screen == "live" {
                        if let Some(id) = self.preview_id.clone() {
                            self.update_preview(&id);
                        }
                    }
                }
            }
            Ev::FocusResolved(fid) => {
                if self.focused == fid {
                    let changed = self.reg.borrow_mut().scroll_into_view(&fid, fid.ends_with("#hero"));
                    if changed {
                        self.scrolled();
                    }
                }
            }
            Ev::ToastOff => self.ui().global::<Vm>().set_toast_show(false),
            Ev::Wake => self.hide_controls(),
            Ev::PlayTick => self.play_tick(),
            Ev::SyncTick => self.sync_tick(),
            Ev::HeroTick => {
                // never under the user: not while the banner is highlighted, nor on another
                // screen, in the player, the profile menu or a filter panel
                if self.screen == "home" && self.p.is_none() && !self.menu && self.f.is_none() && !self.banner_held && (self.touch || !self.focused.ends_with("#hero")) {
                    self.hero_turn(self.hero_ix + 1);
                }
            }
            Ev::SyncDone => {
                if self.screen == "sync" {
                    self.go("home", None, false);
                }
            }
            Ev::RefreshDone => self.refresh_ended(true, Some(MSG_REFRESHED)),
            Ev::RefreshRest => {
                if self.refresh != 1 {
                    self.set_refresh(0);
                }
            }
            Ev::TileButton(kind, arg) => {
                // only on the screen itself (not under a menu, panel, dialog or the player)
                if self.menu || self.f.is_some() || self.forget.is_some() || self.p.is_some() || arg.is_empty() {
                    return;
                }
                if kind == "heart" && Self::kind_of(&arg) == Kind::Live {
                    self.act(format!("fav:{arg}"));
                } else if kind == "heart" {
                    self.act(format!("mylist:{arg}"));
                } else if kind == "cross" {
                    self.open_forget(&arg);
                }
            }
        }
    }

    /// Continue watching (and Continue watching live TV) › the cross: asks first, with
    /// Cancel focused.
    fn open_forget(&mut self, key: &str) {
        let id = key.split(':').next().unwrap_or("");
        let live = Self::kind_of(id) == Kind::Live;
        let title = if live {
            let Some(st) = self.station(id) else { return };
            st.name.clone()
        } else {
            let Some(it) = self.find(id) else { return };
            it.title.clone()
        };
        self.forget = Some((key.to_string(), title.clone(), self.focused.clone()));
        let mut al = Alive::default();
        al.add("dialog/forgetyes");
        al.add("dialog/forgetno");
        self.reg.borrow_mut().set_alive("dialog", al.0.remove("dialog").unwrap_or_default());
        let ui_ = self.ui();
        let vm = ui_.global::<Vm>();
        vm.set_forget_title(ss(title));
        vm.set_forget_question(ss(if live { "Remove from Continue watching live TV?" } else { "Remove from Continue watching?" }));
        vm.set_forget_show(true);
        self.focus_default();
    }

    /// Closes the dialog; `remove`: forget the saved position first.
    fn close_forget(&mut self, remove: bool) {
        let Some((key, _, back)) = self.forget.take() else { return };
        self.ui().global::<Vm>().set_forget_show(false);
        if remove && Self::kind_of(&key) == Kind::Live {
            self.lib.forget_channel(&key);
            self.rerender_screen();
            self.toast("Removed from Continue watching live TV");
        } else if remove {
            self.lib.forget(&key);
            self.rerender_screen();
            self.toast("Removed from Continue watching");
        }
        if !(self.reg.borrow().is_alive(&back) && { self.set_focus(&back); true }) {
            self.focus_default();
        }
    }

    /// Settings › Import: the chosen file would add `what`; the next press on Import imports it.
    pub fn import_ready(&mut self, what: &str) {
        self.import_offer = Some(what.to_string());
        if self.screen == "settings" {
            self.rerender_screen();
        }
    }

    /// The library changed outside the screens (an import): draw the screen again.
    pub fn library_changed(&mut self) {
        self.redraw_after_data();
    }

    fn set_refresh(&mut self, state: i32) {
        self.refresh = state;
        self.ui().global::<Vm>().set_refresh_state(state);
    }

    /// A background refresh of the catalogue began: the refresh button's arrows turn.
    pub fn refresh_started(&mut self) {
        self.refresh_timer.stop();
        self.set_refresh(1);
    }

    /// It ended: a tick or a warning sign for a moment, with `say` as a toast (none for a
    /// refresh the app began itself).
    pub fn refresh_ended(&mut self, ok: bool, say: Option<&str>) {
        self.set_refresh(if ok { 2 } else { 3 });
        if let Some(msg) = say {
            self.toast(msg);
        }
        self.post_later(3000, &self.refresh_timer, || Ev::RefreshRest, TimerMode::SingleShot);
    }

    /// The refresh was dropped (another provider was opened, signed out): the arrows rest.
    pub fn refresh_dropped(&mut self) {
        if self.refresh == 1 {
            self.set_refresh(0);
        }
    }

    pub fn toast(&mut self, msg: &str) {
        self.toast = msg.to_string();
        let ui_ = self.ui();
        let vm = ui_.global::<Vm>();
        vm.set_toast(ss(msg));
        vm.set_toast_show(true);
        self.post_later(1800, &self.toast_timer, || Ev::ToastOff, TimerMode::SingleShot);
    }

    // ------------------------------------------------------------------ keys
    /// The keydown handler. Returns true when the key was used.
    pub fn key(&mut self, text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool, repeat: bool) -> bool {
        use slint::platform::Key;
        let k = |key: Key| -> String { SharedString::from(key).to_string() };
        self.set_touch(false);
        if text == k(Key::Escape) && self.leave_full_screen() {
            return true;
        }
        if self.p.is_some() && self.player_key(text, ctrl || alt || meta) {
            return true;
        }
        let dir = if text == k(Key::LeftArrow) {
            Some(Dir::Left)
        } else if text == k(Key::RightArrow) {
            Some(Dir::Right)
        } else if text == k(Key::UpArrow) {
            Some(Dir::Up)
        } else if text == k(Key::DownArrow) {
            Some(Dir::Down)
        } else {
            None
        };
        if !self.keys_mode {
            self.keys_mode = true;
            self.preview_hint();
        }
        // the highlighted channel was scrolled far away with the wheel: go on from it
        if (dir.is_some() || text == k(Key::Return) || text == " ") && scope_of(&self.focused) == "live" && !self.alive_focus() {
            let a = act_of(&self.focused).to_string();
            self.list_reach(&a);
        }
        if let Some(d) = dir {
            if self.live_panel_key(d) || self.settings_key(d) {
                return true;
            }
            // the banner turns from its ends: Left on Play, Right on Add to my list
            if self.screen == "home" && self.p.is_none() && !self.menu && self.hero_ids.len() > 1 && self.focused.ends_with("#hero") {
                let a = act_of(&self.focused);
                if d == Dir::Left && a.starts_with("play:") {
                    self.hero_step(-1);
                    return true;
                }
                if d == Dir::Right && a.starts_with("mylist:") {
                    self.hero_step(1);
                    return true;
                }
            }
            self.move_focus(d);
            return true;
        }
        if text == k(Key::Escape) {
            self.back();
            return true;
        }
        let typing = self.screen == "search" && self.p.is_none() && !self.menu;
        if text == k(Key::Backspace) {
            if typing && !self.q.is_empty() {
                self.act("key:del".into());
            } else if typing && repeat {
                // Backspace held down: it only clears the text, the repeats never leave Search
            } else {
                self.back();
            }
            return true;
        }
        // Paste into the search box: Ctrl+V (the control code, the Latin letter or the Arabic
        // letter on the same key) and Shift+Insert. One line, no control characters.
        let paste = (ctrl && !alt && matches!(text, "v" | "V" | "\u{16}" | "ر")) || (shift && text == k(Key::Insert));
        if typing && paste {
            if let Some(t) = self.clipboard_text() {
                let line: String = t.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect();
                if !line.is_empty() {
                    self.q.push_str(&line);
                    self.update_results();
                }
            }
            return true;
        }
        let printable = text.chars().count() == 1 && !text.chars().next().unwrap().is_control() && !(0xF700..=0xF8FF).contains(&(text.chars().next().unwrap() as u32));
        if typing && printable && !ctrl && !meta && !alt {
            self.q.push_str(text);
            self.update_results();
            return true;
        }
        if text == "/" && self.p.is_none() {
            self.act("go:search".into());
            return true;
        }
        if text == k(Key::Return) || text == " " {
            let scopes = self.scopes();
            if !self.reg.borrow().contains(&scopes, &self.focused) && !self.alive_focus() {
                self.focus_default();
            } else {
                // Enter (and Space) press the focused button
                let a = act_of(&self.focused).to_string();
                self.act(a);
            }
            return true;
        }
        false
    }

    /// The arrows around the Live TV preview (PC addition, 2026-12-18): Right from a star
    /// moves onto the picture; Left out of the picture or its quality buttons goes back to
    /// the channel's row; Up and Down never cross between the lists and the preview. True
    /// when the key was used here.
    fn live_panel_key(&mut self, d: Dir) -> bool {
        if self.screen != "live" || self.p.is_some() || self.menu || self.f.is_some() || self.forget.is_some() || scope_of(&self.focused) != "live" {
            return false;
        }
        let scopes = self.scopes();
        if !self.reg.borrow().contains(&scopes, &self.focused) {
            return false;
        }
        let Some(id) = self.preview_id.clone() else { return false };
        let in_panel = is_preview_fid(&self.focused);
        if d == Dir::Right && act_of(&self.focused).starts_with("fav:") {
            let pic = format!("live/pv:{id}");
            if self.reg.borrow().contains(&scopes, &pic) {
                self.set_focus(&pic);
            }
            return true;
        }
        let best = self.reg.borrow().best_in_direction(&scopes, &self.focused, d);
        let crosses = best.as_deref().is_some_and(|b| scope_of(b) == "live" && is_preview_fid(b) != in_panel);
        if in_panel && d == Dir::Left && (crosses || best.is_none()) {
            self.focus_act(Some(&format!("play:{id}")));
            return true;
        }
        crosses
    }

    /// Esc while the window is full screen (PC, 2026-12-18): it leaves full screen and does
    /// nothing else. True if the window was full screen.
    fn leave_full_screen(&self) -> bool {
        let ui_ = self.ui();
        if ui_.window().is_fullscreen() {
            ui_.window().set_fullscreen(false);
            true
        } else {
            false
        }
    }

    /// The system clipboard, through the Slint platform the window runs on (the hidden test
    /// window has a stand-in). Slint has no public call for this in 1.19.1, which is pinned.
    fn clipboard_text(&self) -> Option<String> {
        use slint::private_unstable_api::re_exports::WindowInner;
        let ui_ = self.ui();
        WindowInner::from_pub(ui_.window()).context().platform().clipboard_text(slint::platform::Clipboard::DefaultClipboard)
    }

    fn alive_focus(&self) -> bool {
        self.reg.borrow().is_alive(&self.focused) && self.scopes().contains(&scope_of(&self.focused))
    }

    /// A key typed while a sign-in field has the focus.
    pub fn field_key(&mut self, fid: &str, text: &str, cursor: i32, anchor: i32) -> bool {
        use slint::platform::Key;
        let k = |key: Key| -> String { SharedString::from(key).to_string() };
        let ui_ = self.ui();
        let api = ui_.global::<Api>();
        let len = match fid {
            "login/lg-name" => api.get_login_name().len(),
            "login/lg-url" => api.get_login_address().len(),
            "login/lg-user" => api.get_login_username().len(),
            "account/ac-email" => api.get_account_email().len(),
            "account/ac-pass" => api.get_account_password().len(),
            _ => api.get_login_password().len(),
        } as i32;
        let (start, end) = (cursor.min(anchor), cursor.max(anchor));
        self.focused = fid.to_string();
        if text == k(Key::Escape) {
            if !self.leave_full_screen() {
                self.back();
            }
        } else if text == k(Key::UpArrow) {
            self.move_focus(Dir::Up);
        } else if text == k(Key::DownArrow) || text == k(Key::Return) {
            self.move_focus(Dir::Down);
        } else if text == k(Key::RightArrow) && start == len {
            self.move_focus(Dir::Right);
        } else if text == k(Key::LeftArrow) && end == 0 {
            self.move_focus(Dir::Left);
        } else {
            return false;
        }
        true
    }

    // ------------------------------------------------------------------ actions
    pub fn act(&mut self, a: String) {
        let (verb, arg) = match a.split_once(':') {
            Some((v, r)) => (v.to_string(), r.to_string()),
            None => (a.clone(), String::new()),
        };
        let ui_ = self.ui();
        let ev = ui_.global::<Events>();
        // anything but a second press on Import drops a waiting import
        if verb != "import" && self.import_offer.take().is_some() && self.screen == "settings" {
            self.rerender_screen();
        }
        match verb.as_str() {
            "go" => {
                if arg != self.screen || self.param.is_some() {
                    self.go(&arg, None, true);
                }
            }
            "back" => self.back(),
            "scat" => {
                if !self.open_settings_cat(&arg) {
                    self.enter_settings_panel();
                }
            }
            "refresh" => {
                // a second press while it runs does nothing
                if self.refresh != 1 {
                    ev.invoke_refresh_catalogue();
                    if self.real {
                        if let Some(h) = &self.hook {
                            h(Hook::Refresh);
                        }
                    } else {
                        self.refresh_started();
                        self.post_later(1500, &self.refresh_timer, || Ev::RefreshDone, TimerMode::SingleShot);
                    }
                }
            }
            "menu" => {
                if self.menu {
                    self.close_menu();
                    self.focus_act(Some("menu"));
                } else {
                    self.open_menu();
                }
            }
            "mylist" => {
                let on = self.lib.toggle_list(&arg);
                ev.invoke_list_toggled(ss(&arg), on);
                self.rerender_screen();
                self.toast(if on { "Added to My list" } else { "Removed from My list" });
            }
            "fav" => {
                let on = self.toggle_fav(&arg);
                ev.invoke_favourite_toggled(ss(&arg), on);
                self.rerender_screen();
                self.toast(if on { "Added to favourites" } else { "Removed from favourites" });
            }
            "forgetyes" => self.close_forget(true),
            "forgetno" => self.close_forget(false),
            "pwshow" => {
                self.pass_shown = !self.pass_shown;
                self.ui().global::<Vm>().set_login_pass_shown(self.pass_shown);
            }
            "signin" => self.sign_in(),
            "acsignin" => self.account_submit(false),
            "accreate" => self.account_submit(true),
            "acforgot" => {
                if self.account_busy {
                    return;
                }
                let email = ui_.global::<Api>().get_account_email().trim().to_string();
                if !iptviewer_core::cloud::email_ok(&email) {
                    self.account_say(if email.is_empty() { iptviewer_core::cloud::MSG_NEED_EMAIL } else { iptviewer_core::cloud::MSG_BAD_EMAIL }, false);
                    self.set_focus("account/ac-email");
                    return;
                }
                self.account_say("", false);
                ev.invoke_account_forgot(ss(&email));
                if !self.real {
                    self.account_say(iptviewer_core::cloud::MSG_RESET_SENT, true);
                }
            }
            // Settings › Check for updates, or Restart to update (and the Home notice)
            "update" => ev.invoke_update_now(),
            "acsync" => {
                ev.invoke_account_sync_now();
                if !self.real {
                    self.toast("Synced");
                }
            }
            "acout" => {
                if self.confirm.as_deref() == Some("acout") {
                    self.confirm = None;
                    ev.invoke_account_sign_out();
                    self.facts.sync_email = None;
                    self.facts.sync_line = None;
                    self.rerender_screen();
                    if !self.alive_focus() {
                        self.focus_act(Some("go:account"));
                    }
                    self.toast("Signed out of sync");
                } else {
                    self.confirm = Some("acout".into());
                    self.rerender_screen();
                }
            }
            "signout" => {
                ev.invoke_sign_out();
                self.hist.clear();
                // the app keeps the other providers: back to the list (the sample: Sign in)
                self.go(if self.real { "providers" } else { "login" }, None, false);
            }
            "prov" => {
                if self.p.is_some() {
                    self.close_player();
                }
                // the screens before belong to the provider left behind
                self.hist.clear();
                ev.invoke_provider_chosen(ss(&arg));
            }
            "provdel" => {
                let key = format!("prov:{arg}");
                if self.confirm.as_deref() == Some(key.as_str()) {
                    self.confirm = None;
                    ev.invoke_provider_removed(ss(&arg));
                    self.providers.retain(|p| p.id != arg);
                    self.rerender_screen();
                    if !self.alive_focus() {
                        self.focus_default();
                    }
                } else {
                    self.confirm = Some(key);
                    self.rerender_screen();
                }
            }
            "provadd" => {
                ev.invoke_provider_add();
                self.open_sign_in("", "");
            }
            // the app answers with `open_edit` (it keeps the username); the sample opens it here
            "provedit" => {
                self.confirm = None;
                if self.real {
                    ev.invoke_provider_edit(ss(&arg));
                } else if let Some(p) = self.providers.iter().find(|p| p.id == arg).cloned() {
                    self.open_edit(&p.id, &p.name, "", "");
                }
            }
            "set" => {
                let v = self.lib.cycle_setting(&arg);
                ev.invoke_setting_changed(ss(&arg), ss(&v));
                self.rerender_screen();
            }
            "confirm" => {
                if self.confirm.as_deref() == Some(arg.as_str()) {
                    if arg == "history" {
                        self.lib.clear_history();
                        ev.invoke_clear_history();
                    } else {
                        self.lib.clear_all_marks();
                        ev.invoke_clear_marks();
                    }
                    self.confirm = None;
                    self.rerender_screen();
                    self.toast(if arg == "history" { "Watch history cleared" } else { "Skip marks cleared" });
                } else {
                    self.confirm = Some(arg);
                    self.rerender_screen();
                }
            }
            // the app opens the save dialog, writes the file and says where (`toast`)
            "export" => ev.invoke_export_settings(),
            // the first press: the app opens the file dialog and says what the file would add
            // (`import_ready`); the second press imports it
            "import" => {
                if self.import_offer.take().is_some() {
                    ev.invoke_import_confirmed();
                    self.rerender_screen();
                } else {
                    ev.invoke_import_settings();
                }
            }
            "detail" => {
                ev.invoke_open_title(ss(&arg));
                self.go("detail", Some(arg), true);
            }
            "play" => self.open_player(&arg),
            // the Live TV preview: the picture plays the Default quality, a button its own
            "pv" => self.open_player(&arg),
            "playq" => {
                let (id, i) = arg.rsplit_once(':').unwrap_or((&arg, "0"));
                let q = self.station(id).and_then(|st| st.variants.get(i.parse::<usize>().unwrap_or(0)).cloned());
                self.open_player_q(id, q);
            }
            "pl" => self.player_act(&arg),
            "toast" => self.toast(&arg),
            "lcat" => {
                self.live_cat = arg;
                self.rerender_screen();
            }
            // Matches: a competition filter, a card (its first channel), one of a card's
            // channels, Try again
            "mfilt" => {
                self.m_filter = arg;
                self.rerender_screen();
            }
            "mplay" | "mplayq" => {
                let (card, i) = if verb == "mplayq" { arg.rsplit_once(':').map(|(c, i)| (c.to_string(), i.parse::<usize>().unwrap_or(0))).unwrap_or((arg.clone(), 0)) } else { (arg.clone(), 0) };
                if let Some(id) = self.m_cards.get(&card).and_then(|c| c.get(i)).cloned() {
                    self.open_player(&id);
                }
            }
            "mretry" => {
                if let Some(h) = &self.hook {
                    h(Hook::MatchesRetry);
                }
            }
            "fopen" => {
                let (key, facet) = arg.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
                if key == "live" {
                    self.take_waiting();
                    self.f = Some(FilterOpen { key, facet });
                    self.render_fpanel();
                    self.focus_default();
                    return;
                }
                let same = self.f.as_ref().is_some_and(|f| f.key == key && f.facet == facet);
                // details found meanwhile: more values, and a chosen filter finds more titles
                // (without one the list stays the same)
                if self.waiting.is_some() {
                    self.take_waiting();
                    if self.filters.get(&key).is_some_and(|f| !f.is_empty()) {
                        self.render_screen(false);
                    }
                }
                self.f = if same { None } else { Some(FilterOpen { key, facet }) };
                self.update_lib_filters();
                if self.f.is_some() {
                    self.focus_default();
                } else {
                    self.focus_act(Some(&a));
                }
            }
            "fset" => {
                let Some(o) = self.close_filter() else { return };
                let f = self.filters.entry(o.key.clone()).or_default();
                f.retain(|x| x.0 != o.facet);
                if !arg.is_empty() {
                    f.push((o.facet.clone(), arg.clone()));
                }
                ev.invoke_filter_chosen(ss(&o.key), ss(&o.facet), ss(&arg));
                // a new list starts at its top (the grid is built around the scroll position)
                self.reg.borrow_mut().offsets.insert("lib/grid".into(), 0.0);
                self.render_screen(false);
                if !self.focus_act(Some(&format!("fopen:{}:{}", o.key, o.facet))) {
                    self.focus_default();
                }
            }
            "fclear" => {
                self.close_filter();
                self.filters.insert(arg.clone(), vec![]);
                ev.invoke_filters_cleared(ss(&arg));
                self.reg.borrow_mut().offsets.insert("lib/grid".into(), 0.0);
                self.render_screen(false);
                self.focus_default();
            }
            "season" => {
                self.season = arg.trim_start_matches("Season ").parse().unwrap_or(1);
                self.rerender_screen();
            }
            "kb" => {
                self.kb = arg.clone();
                self.render_screen(false);
                self.focus_act(Some(&format!("kb:{}", if arg == "en" { "ar" } else { "en" })));
            }
            "q" => {
                self.q = arg;
                self.update_results();
            }
            "key" => {
                match arg.as_str() {
                    "space" => self.q.push(' '),
                    "del" => {
                        self.q.pop();
                    }
                    "clear" => self.q.clear(),
                    k => self.q.push_str(k),
                }
                self.update_results();
            }
            _ => {}
        }
    }

    fn toggle_fav(&mut self, id: &str) -> bool {
        let st = self.cat.stations.iter_mut().find(|s| s.id == id).expect("unknown channel");
        st.fav = !st.fav;
        st.fav
    }

    fn sign_in(&mut self) {
        let ui = self.ui();
        let api = ui.global::<Api>();
        let name = api.get_login_name().trim().to_string();
        let v = [api.get_login_address().trim().to_string(), api.get_login_username().trim().to_string(), api.get_login_password().to_string()];
        let vm = ui.global::<Vm>();
        if self.edit_busy {
            return;
        }
        if name.is_empty() {
            vm.set_login_error("Give this provider a name, for example Home.".into());
            self.set_focus("login/lg-name");
            return;
        }
        // editing: an empty password keeps the saved one
        let need = if self.edit_for.is_some() { 2 } else { 3 };
        if let Some(i) = v[..need].iter().position(|x| x.trim().is_empty()) {
            vm.set_login_error(if self.edit_for.is_some() { "Enter the provider address and username." } else { "Enter the provider address, username and password." }.into());
            self.set_focus(LOGIN_FIDS[i + 1]);
            return;
        }
        let ok = (v[0].starts_with("http://") || v[0].starts_with("https://")) && v[0].splitn(2, "://").nth(1).is_some_and(|r| !r.contains(char::is_whitespace) && r.contains('.') && !r.starts_with('.'));
        if !ok {
            vm.set_login_error("The address should look like http://provider.example:8080".into());
            self.set_focus("login/lg-url");
            return;
        }
        vm.set_login_error(SharedString::new());
        if let Some(id) = self.edit_for.clone() {
            ui.global::<Events>().invoke_provider_edited(ss(&id), ss(&name), ss(&v[0]), ss(&v[1]), ss(&v[2]));
            api.set_login_password(SharedString::new());
            // the app answers with `edit_done`, or `login_failed` when the provider refuses;
            // the sample saves at once
            if self.real {
                self.edit_busy = true;
                vm.set_login_busy(true);
            } else {
                if let Some(p) = self.providers.iter_mut().find(|p| p.id == id) {
                    p.name = name;
                }
                self.edit_done();
            }
            return;
        }
        ui.global::<Events>().invoke_sign_in_submitted(ss(&name), ss(&v[0]), ss(&v[1]), ss(&v[2]));
        // the screens never keep the password once it has been handed over
        api.set_login_password(SharedString::new());
        self.hist.clear();
        self.go("sync", None, false);
    }

    fn close_filter(&mut self) -> Option<FilterOpen> {
        let o = self.f.take();
        self.render_fpanel();
        o
    }

    fn open_menu(&mut self) {
        self.menu = true;
        let mut al = Alive::default();
        // Refresh catalogue left this menu for the top bar's refresh button
        let items: Vec<ResVM> = [("go:mylist", "My list"), ("go:settings", "Settings"), ("go:providers", "Switch provider"), ("signout", "Sign out")]
            .iter()
            .map(|(a, l)| ResVM { kind: 1, fid: al.id("menu", a, ""), title: ss(l), ..Default::default() })
            .collect();
        self.reg.borrow_mut().set_alive("menu", al.0.remove("menu").unwrap_or_default());
        let ui_ = self.ui();
        let vm = ui_.global::<Vm>();
        vm.set_menu_items(model(items));
        vm.set_menu_open(true);
        self.set_focus("menu/go:mylist");
    }

    fn close_menu(&mut self) {
        if self.menu {
            self.menu = false;
            self.ui().global::<Vm>().set_menu_open(false);
        }
    }

    // ------------------------------------------------------------------ navigation
    pub fn go(&mut self, screen: &str, param: Option<String>, push: bool) {
        if self.f.is_some() {
            self.close_filter();
        }
        self.close_menu();
        {
            let ui = self.ui();
            let nav = ui.global::<Nav>();
            nav.set_lift(0.0);
            nav.set_edit_open(false);
        }
        self.free_full();
        self.free_stills();
        self.confirm = None;
        self.import_offer = None;
        // leaving an edit: the form forgets what it showed (a later Sign in starts empty)
        if screen != "login" && self.edit_for.take().is_some() {
            let ui = self.ui();
            let api = ui.global::<Api>();
            for set in [Api::set_login_name, Api::set_login_address, Api::set_login_username, Api::set_login_password] {
                set(&api, SharedString::new());
            }
        }
        self.edit_busy = false;
        if screen == "settings" {
            self.settings_cat = SETTINGS_CATS[0].0;
        }
        // the account screen opens empty of messages, and never keeps a password
        if screen == "account" || self.screen == "account" {
            self.account_reset_form();
        }
        if push {
            let s = self.screen_scope();
            let offsets = self.reg.borrow().offsets.iter().filter(|(k, _)| scope_of(k) == s).map(|(k, v)| (k.clone(), *v)).collect();
            self.hist.push(Hist { screen: self.screen.clone(), param: self.param.clone(), focus: Some(act_of(&self.focused).to_string()), season: self.season, offsets });
        }
        self.screen = screen.to_string();
        self.param = param;
        if screen == "detail" {
            let r = self.param.as_deref().and_then(|id| self.find(id)).and_then(|it| self.lib.resume(it));
            self.season = r.map(|r| r.0).unwrap_or(1);
        }
        if screen == "sync" {
            self.sync_step = (0, 0);
            self.sync_state = [SyncRow::Waiting; 4];
            if self.real {
                if let Some(h) = &self.hook {
                    h(Hook::SyncScreen);
                }
            } else {
                self.post_later(110, &self.sync_timer, || Ev::SyncTick, TimerMode::Repeated);
            }
        }
        if screen == "providers" && self.real {
            if let Some(h) = &self.hook {
                h(Hook::ProvidersScreen);
            }
        }
        self.render_screen(true);
        self.focus_default();
    }

    fn render_providers(&mut self, vm: &Vm, al: &mut Alive) {
        let rows: Vec<ProviderVM> = self
            .providers
            .iter()
            .map(|p| ProviderVM {
                fid: al.id("providers", &format!("prov:{}", p.id), ""),
                edit_fid: al.id("providers", &format!("provedit:{}", p.id), ""),
                del_fid: al.id("providers", &format!("provdel:{}", p.id), ""),
                name: ss(&p.name),
                status: ss(&p.status),
                tone: p.tone,
                synced: ss(&p.synced),
                confirm: self.confirm.as_deref() == Some(format!("prov:{}", p.id).as_str()),
            })
            .collect();
        al.add("providers/provadd");
        self.auto_screen = Some(rows.first().map(|r| r.fid.to_string()).unwrap_or_else(|| "providers/provadd".into()));
        vm.set_provider_rows(model(rows));
    }

    /// The saved providers, for the Providers screen (redrawn if it shows).
    pub fn set_providers(&mut self, rows: Vec<ProviderRow>) {
        self.providers = rows;
        if self.screen == "providers" && self.p.is_none() {
            let keep = self.focused.clone();
            self.render_screen(false);
            if self.reg.borrow().is_alive(&keep) {
                self.set_focus(&keep);
            } else {
                self.focus_default();
            }
        } else if self.screen == "login" {
            self.ui().global::<Vm>().set_login_can_back(!self.providers.is_empty());
        }
    }

    /// Sign in for a new provider (empty) or again for a saved one (its name and address
    /// filled in; the username and password are typed again).
    pub fn open_sign_in(&mut self, name: &str, address: &str) {
        let ui = self.ui();
        let api = ui.global::<Api>();
        api.set_login_name(ss(name));
        api.set_login_address(ss(address));
        api.set_login_username(SharedString::new());
        api.set_login_password(SharedString::new());
        self.edit_for = None;
        self.hist.clear();
        self.go("login", None, false);
    }

    /// Sign in for a provider from the IPTViewer account: its name, address and username are
    /// filled in, so only the password is typed (the cursor starts there).
    pub fn open_sign_in_as(&mut self, name: &str, address: &str, username: &str) {
        let ui = self.ui();
        let api = ui.global::<Api>();
        api.set_login_name(ss(name));
        api.set_login_address(ss(address));
        api.set_login_username(ss(username));
        api.set_login_password(SharedString::new());
        self.edit_for = None;
        self.hist.clear();
        self.go("login", None, false);
    }

    /// Providers › Edit: the sign-in form as "Edit provider", with the saved name, address and
    /// username; the password stays empty (empty keeps the saved one).
    pub fn open_edit(&mut self, id: &str, name: &str, address: &str, username: &str) {
        let ui = self.ui();
        let api = ui.global::<Api>();
        api.set_login_name(ss(name));
        api.set_login_address(ss(address));
        api.set_login_username(ss(username));
        api.set_login_password(SharedString::new());
        self.hist.clear();
        self.edit_for = Some(id.to_string());
        self.edit_busy = false;
        self.go("login", None, false);
    }

    /// The provider the sign-in form is editing now, if any.
    pub fn editing(&self) -> Option<&str> {
        self.edit_for.as_deref().filter(|_| self.screen == "login")
    }

    /// The edit was saved: back to the Providers screen.
    pub fn edit_done(&mut self) {
        if self.edit_for.is_some() {
            self.go("providers", None, false);
            self.toast("Provider saved");
        }
    }

    /// A press outside an open panel or menu: close it, as Esc would. True if one was open.
    pub fn close_open(&mut self) -> bool {
        let open = self.menu || self.forget.is_some() || self.f.is_some() || self.p.as_ref().is_some_and(|p| p.panel.is_some());
        if open {
            self.back();
        }
        open
    }

    pub fn back(&mut self) {
        if self.menu {
            self.close_menu();
            self.focus_act(Some("menu"));
            return;
        }
        if self.forget.is_some() {
            self.close_forget(false);
            return;
        }
        // Sign in for another provider goes back to the list
        if self.screen == "login" && !self.providers.is_empty() {
            self.go("providers", None, false);
            return;
        }
        // the account screen goes back to Settings, keeping no password
        if BARE.contains(&self.screen.as_str()) && self.screen != "account" {
            return;
        }
        if self.screen == "account" {
            self.account_reset_form();
        }
        if self.f.is_some() {
            let o = self.close_filter().unwrap();
            if o.key != "live" {
                self.update_lib_filters();
            }
            if !self.focus_act(Some(&format!("fopen:{}:{}", o.key, o.facet))) {
                self.focus_default();
            }
            return;
        }
        if let Some(p) = &mut self.p {
            if let Some(panel) = p.panel.take() {
                // Audio and subtitles opened from Settings: back to Settings
                if panel == "tracks" && std::mem::take(&mut p.from_settings) {
                    p.panel = Some("settings".into());
                    self.render_player();
                    if !self.focus_act(Some("pl:panel:tracks")) {
                        self.focus_default();
                    }
                    return;
                }
                self.render_player();
                // Audio and subtitles has no button of its own: Settings holds it
                let on = if panel == "tracks" { "settings".to_string() } else { panel };
                if !self.focus_act(Some(&format!("pl:panel:{on}"))) {
                    self.focus_default();
                }
                self.wake(false);
            } else {
                self.close_player();
            }
            return;
        }
        // the Live TV preview's picture and quality buttons: back to the channel's row
        if self.screen == "live" && is_preview_fid(&self.focused) {
            if let Some(id) = self.preview_id.clone() {
                if self.focus_act(Some(&format!("play:{id}"))) {
                    return;
                }
            }
        }
        // Settings: from a panel back to the categories
        if self.keys_mode && self.in_settings_panel() && self.focus_act(Some(&format!("scat:{}", self.settings_cat))) {
            return;
        }
        let Some(h) = self.hist.pop() else {
            if self.screen != "home" {
                self.go("home", None, false);
            }
            return;
        };
        self.free_stills();
        self.screen = h.screen;
        self.param = h.param;
        self.season = h.season;
        // the scroll places as they were when the screen was left (PC, 2026-12-18), set
        // before drawing: the grid builds only the rows near what shows
        {
            let s = self.screen_scope();
            let mut r = self.reg.borrow_mut();
            r.offsets.retain(|k, _| scope_of(k) != s);
            r.offsets.extend(h.offsets);
        }
        self.scrolled();
        self.render_screen(false);
        // the scroll place already shows the control: focus it without scrolling (the
        // areas have not measured their new content yet, so a scroll now would clamp to 0)
        if !self.focus_act_still(h.focus.as_deref()) {
            self.focus_default();
        }
    }

    /// rerender(render): draw the screen again and keep the focus on the same action.
    /// The Text size setting: every text's size is multiplied by `T.ts` (Medium 1, the
    /// mockup's sizes). When it changes, the controls report where they are again.
    fn apply_text_size(&self) {
        let ts = match self.lib.setting("textsize").as_str() {
            "Small" => 0.875,
            "Large" => 1.15,
            _ => 1.0,
        };
        let ui = self.ui();
        let t = ui.global::<T>();
        if (t.get_ts() - ts).abs() > 0.0001 {
            t.set_ts(ts);
            let nav = ui.global::<Nav>();
            nav.set_epoch(nav.get_epoch() + 1);
        }
    }

    fn rerender_screen(&mut self) {
        let a = act_of(&self.focused).to_string();
        let keep = self.focused.clone();
        self.render_screen(false);
        if self.reg.borrow().is_alive(&keep) {
            self.set_focus(&keep);
        } else if !self.focus_act(Some(&a)) {
            self.focus_default();
        }
    }

    // ------------------------------------------------------------------ rendering
    /// render(): fill the view models of the current screen. `reset_scroll` puts its
    /// scrolling areas back at the top, as replacing the page's HTML does.
    pub fn render_screen(&mut self, reset_scroll: bool) {
        if self.waiting.as_ref().is_some_and(|w| w.screen != self.screen || w.param != self.param) {
            self.take_waiting();
        }
        let ui = self.ui();
        self.apply_text_size();
        let vm = ui.global::<Vm>();
        let mut al = Alive::default();
        if !BARE.contains(&self.screen.as_str()) {
            for f in TOP_FIDS {
                al.add(f);
            }
        }
        if reset_scroll {
            let s = self.screen_scope();
            self.reg.borrow_mut().offsets.retain(|k, _| scope_of(k) != s);
            self.scrolled();
        }
        self.auto_screen = None;
        match self.screen.as_str() {
            "home" => self.render_home(&vm, &mut al),
            "live" => self.render_live(&vm, &mut al),
            "movies" | "series" => self.render_library(&vm, &mut al),
            "mylist" => self.render_mylist(&vm, &mut al),
            "detail" => self.render_detail(&vm, &mut al),
            "search" => self.render_search(&vm, &mut al),
            "settings" => self.render_settings(&vm, &mut al),
            "login" => {
                for f in LOGIN_FIDS {
                    al.add(f);
                }
                let can_back = !self.providers.is_empty();
                if can_back {
                    al.add("login/go:providers");
                }
                // the first start: the providers can come from the IPTViewer account
                let offer_account = !can_back && self.edit_for.is_none() && self.facts.sync_email.is_none();
                if offer_account {
                    al.add("login/go:account");
                }
                vm.set_login_can_back(can_back);
                vm.set_login_account(offer_account);
                vm.set_login_edit(self.edit_for.is_some());
                vm.set_login_busy(self.edit_busy);
                let named = !ui.global::<Api>().get_login_name().is_empty();
                let user = !ui.global::<Api>().get_login_username().is_empty();
                self.auto_screen = Some(if named && user && self.edit_for.is_none() { "login/lg-pass" } else if named && self.edit_for.is_none() { "login/lg-user" } else { "login/lg-name" }.into());
                vm.set_login_error(SharedString::new());
                self.pass_shown = false;
                vm.set_login_pass_shown(false);
            }
            "account" => {
                for f in ACCOUNT_FIDS {
                    al.add(f);
                }
                let has_email = !ui.global::<Api>().get_account_email().is_empty();
                self.auto_screen = Some(if has_email { "account/ac-pass" } else { "account/ac-email" }.into());
                vm.set_account_busy(self.account_busy);
            }
            "sync" => self.render_sync(&vm),
            "providers" => self.render_providers(&vm, &mut al),
            "expired" => {
                for f in EXPIRED_FIDS {
                    al.add(f);
                }
                self.auto_screen = Some("expired/go:sync".into());
                vm.set_expired_meta(ss(self.facts.expired.clone().unwrap_or_else(|| "The provider says this account ended on 1 December 2026. Renew it with your provider, then try again.".into())));
            }
            _ => {}
        }
        let nav = if self.screen == "detail" {
            if self.param.as_deref().is_some_and(|p| p.starts_with('m')) { "movies" } else { "series" }
        } else {
            self.screen.as_str()
        };
        vm.set_nav_on(ss(nav));
        vm.set_offline(self.offline);
        vm.set_screen(ss(&self.screen));
        {
            let mut r = self.reg.borrow_mut();
            for s in ["top", "home", "live", "lib", "detail", "search", "settings", "login", "account", "sync", "expired", "providers"] {
                let set = al.0.remove(s).unwrap_or_default();
                r.set_alive(s, set);
            }
        }
        self.scrolled();
    }

    /// The words of a tile's IMDb badge ("8.8", "2.1M"); empty when the title has no rating.
    fn imdb_badge(&self, it: &Title) -> (SharedString, SharedString) {
        let waiting = self.waiting.as_ref().and_then(|w| {
            let list = if it.kind == Kind::Series { &w.series } else { &w.movies };
            list.get(it.id.get(1..)?.parse::<usize>().ok()?)
        });
        waiting.map_or(it.imdb, |w| w.1).map(|r| (ss(r.label()), ss(r.votes_label()))).unwrap_or_default()
    }

    fn poster_vm(&self, it: &Title, fid: SharedString) -> PosterVM {
        let (pic, rounded) = self.tile_pic(it, true);
        let (imdb, votes) = self.imdb_badge(it);
        PosterVM {
            rounded,
            blank: self.blanks.borrow_mut().entry(it.color).or_insert_with(|| blank_tile(it.color)).clone(),
            fid,
            id: ss(&it.id),
            listed: self.lib.in_list(&it.id),
            heart: true,
            title: ss(&it.title),
            caption: ss(caption(it)),
            color: col(it.color),
            has_poster: pic.is_some(),
            poster: pic.unwrap_or_default(),
            imdb,
            votes,
        }
    }

    /// The same, with a poster only if it is already loaded: nothing is asked for.
    fn poster_vm_quiet(&self, it: &Title, fid: SharedString) -> PosterVM {
        let (pic, rounded) = self.tile_pic(it, false);
        let (imdb, votes) = self.imdb_badge(it);
        PosterVM {
            rounded,
            blank: self.blanks.borrow_mut().entry(it.color).or_insert_with(|| blank_tile(it.color)).clone(),
            fid,
            id: ss(&it.id),
            listed: self.lib.in_list(&it.id),
            heart: true,
            title: ss(&it.title),
            caption: ss(caption(it)),
            color: col(it.color),
            has_poster: pic.is_some(),
            poster: pic.unwrap_or_default(),
            imdb,
            votes,
        }
    }

    /// A Home poster row's tiles that have been in view (at least the first screenful).
    fn row_seen_of(&self, name: &str) -> usize {
        self.row_seen.borrow().get(name).copied().unwrap_or(self.poster_cols() + 1)
    }

    /// A Home row scrolled: ask for the posters of the tiles that came into view.
    fn home_rows_scrolled(&self) {
        if self.screen != "home" {
            return;
        }
        use slint::Model;
        let rows = self.ui().global::<Vm>().get_rows();
        let lazy = self.home_lazy.borrow();
        for (i, row) in lazy.iter().enumerate() {
            let Some((name, ids)) = row else { continue };
            let zid = format!("home/r{i}");
            let (off, w) = {
                let reg = self.reg.borrow();
                (reg.offset(&zid), reg.zones.get(&zid).map(|z| z.w).unwrap_or(0.0))
            };
            let need = (((off + w) / 223.0).ceil() as usize + 1).min(ids.len());
            let seen = self.row_seen_of(name);
            if need <= seen {
                continue;
            }
            if let Some(r) = rows.row_data(i) {
                for (j, (id, fid)) in ids.iter().enumerate().take(need).skip(seen) {
                    if let Some(it) = self.find(id) {
                        r.posters.set_row_data(j, self.poster_vm(it, fid.clone()));
                    }
                }
            }
            self.row_seen.borrow_mut().insert(name.clone(), need);
        }
    }

    /// The banner's movies (the core's rule): the newest with a poster, no wrestling or
    /// sports shows, at most HERO_MAX.
    fn hero_movies(&self) -> Vec<&Title> {
        rules::banner(&self.cat.movies)
    }

    /// The banner for one movie.
    fn hero_vm(&self, f: &Title) -> HeroVM {
        let pic = self.poster_img(f.poster);
        if let (None, Some(i)) = (&pic, f.poster) {
            self.no_pic.borrow_mut().insert(f.id.clone(), i);
        }
        HeroVM {
            kicker: "Movie · Recently added".into(),
            title: ss(&f.title),
            meta: ss([meta_line(f), tag_line(f)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")),
            color: col(f.color),
            has_poster: pic.is_some(),
            poster: pic.unwrap_or_default(),
            play_fid: ss(format!("home/play:{}#hero", f.id)),
            info_fid: ss(format!("home/detail:{}#hero", f.id)),
            list_fid: ss(format!("home/mylist:{}#hero", f.id)),
            list_label: if self.lib.in_list(&f.id) { "In my list".into() } else { "Add to my list".into() },
            index: self.hero_ix as i32,
            count: self.hero_ids.len() as i32,
        }
    }

    /// Show banner movie `to` (wrapping round) in place: the rows stay as they are. A
    /// highlighted banner button stays highlighted, now for the new movie.
    fn hero_turn(&mut self, to: usize) {
        let n = self.hero_ids.len();
        if self.screen != "home" || n < 2 || to % n == self.hero_ix {
            return;
        }
        let kind = self.focused.ends_with("#hero").then(|| act_of(&self.focused).split(':').next().unwrap_or("").to_string());
        self.hero_ix = to % n;
        let Some(f) = self.find(&self.hero_ids[self.hero_ix]).cloned() else { return };
        let hero = self.hero_vm(&f);
        {
            let mut r = self.reg.borrow_mut();
            let mut set: HashSet<String> = r.alive_of("home").into_iter().filter(|x| !x.ends_with("#hero")).collect();
            set.extend([hero.play_fid.to_string(), hero.info_fid.to_string(), hero.list_fid.to_string()]);
            r.set_alive("home", set);
        }
        self.auto_screen = Some(hero.play_fid.to_string());
        self.ui().global::<Vm>().set_hero(hero);
        if let Some(k) = kind {
            let a = format!("{k}:{}", f.id);
            // with touch the highlight does not show, and must not scroll Home back up
            if self.touch { self.focus_act_still(Some(&a)) } else { self.focus_act(Some(&a)) };
        }
    }

    /// One banner movie back (-1) or on (1), by hand: the timer starts its 8 seconds again.
    fn hero_step(&mut self, d: i32) {
        let n = self.hero_ids.len();
        if n < 2 {
            return;
        }
        self.hero_turn((self.hero_ix as i64 + d as i64).rem_euclid(n as i64) as usize);
        self.restart_hero_timer();
    }

    fn restart_hero_timer(&self) {
        if self.hero_ids.len() > 1 {
            self.post_later(HERO_TURN_MS, &self.hero_timer, || Ev::HeroTick, TimerMode::Repeated);
        } else {
            self.hero_timer.stop();
        }
    }

    /// The titles of one catalogue row on Home, at most HOME_ROW_MAX (the core's rule).
    fn home_row_titles(&self, r: &crate::sample::HomeRow, hero: &str) -> Vec<&Title> {
        rules::row_titles(r, if r.series { &self.cat.series } else { &self.cat.movies }, hero)
    }

    /// Home's worked-out rows (the core's rule): "Because you watched X" and the actor of
    /// the day's row.
    fn watched_rows(&self) -> Vec<(String, Vec<&Title>)> {
        let watched = self.lib.watched();
        rules::watched_rows(&self.cat.movies, &self.cat.series, &watched, self.cat.day, |id| self.find(id).map(|t| (t, t.kind == Kind::Series)))
    }

    fn render_home(&mut self, vm: &Vm, al: &mut Alive) {
        let picks: Vec<String> = self.hero_movies().iter().map(|m| m.id.clone()).collect();
        let changed = picks != self.hero_ids;
        if changed {
            self.hero_ids = picks;
            self.hero_ix = 0;
        }
        self.hero_ix = self.hero_ix.min(self.hero_ids.len().saturating_sub(1));
        // Home is drawn again as posters arrive: that must not hold the banner back
        if changed || !self.hero_timer.running() {
            self.restart_hero_timer();
        }
        // the rows leave out the banner's first movie (they stay put while it turns)
        let first = self.hero_ids.first().and_then(|id| self.find(id)).map(|m| m.id.clone()).unwrap_or_default();
        // a downloaded update (not in the mockup, 2026-12-21): a small button above the banner
        match &self.facts.update_ready {
            Some(v) => {
                al.add("home/update");
                vm.set_update_label(ss(format!("Update {v} ready · Restart")));
            }
            None => vm.set_update_label(SharedString::new()),
        }
        let Some(f) = self.hero_ids.get(self.hero_ix).and_then(|id| self.find(id)).cloned() else {
            // no movies at all: no banner
            self.auto_screen = None;
            vm.set_hero(HeroVM::default());
            vm.set_rows(model(vec![]));
            return;
        };
        let hero = self.hero_vm(&f);
        for fid in [&hero.play_fid, &hero.info_fid, &hero.list_fid] {
            al.add(fid);
        }
        self.auto_screen = Some(hero.play_fid.to_string());
        let mut rows: Vec<RowVM> = vec![];
        let empty = || RowVM { title: SharedString::new(), kind: 0, posters: model(vec![]), wides: model(vec![]) };
        // Continue watching
        let wides: Vec<WideVM> = self
            .lib
            .continue_list(&self.cat)
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let it = self.find(&c.id)?;
                let pic = self.still_img(&c.key, it);
                let (imdb, votes) = self.imdb_badge(it);
                Some(WideVM {
                    fid: al.id("home", &format!("play:{}", c.key), &format!("c{i}")),
                    id: ss(&it.id),
                    key: ss(&c.key),
                    listed: self.lib.in_list(&it.id),
                    title: ss(&it.title),
                    sub: ss(&c.sub),
                    color: col(it.color),
                    has_still: pic.is_some(),
                    still: pic.unwrap_or_default(),
                    pct: c.pct,
                    live: false,
                    imdb,
                    votes,
                })
            })
            .collect();
        // Continue watching live TV (not in the mockup): the channels watched last, newest
        // first; a tile plays the channel again in the quality last picked
        let live_wides: Vec<WideVM> = self
            .lib
            .recent_channels()
            .iter()
            .filter_map(|(id, version)| self.station(id).map(|st| (st, version)))
            .enumerate()
            .map(|(i, (st, version))| {
                let v = st.variants.iter().position(|x| x == version).unwrap_or(0);
                WideVM {
                    fid: al.id("home", &format!("playq:{}:{v}", st.id), &format!("l{i}")),
                    id: ss(&st.id),
                    key: ss(&st.id),
                    listed: st.fav,
                    title: ss(&st.name),
                    sub: ss(iptviewer_core::rules::recent_channel_sub(st.num as usize, &st.cat)),
                    color: col(st.color),
                    has_still: false,
                    still: Image::default(),
                    pct: 0.0,
                    live: true,
                    imdb: SharedString::new(),
                    votes: SharedString::new(),
                }
            })
            .collect();
        // a row with nothing in it is left out
        // Home's rows scroll sideways (version 3): each shows all its titles, a catalogue row
        // its first HOME_ROW_MAX; posters are asked for as tiles come into view
        let mut lazy: Vec<Option<(String, Vec<(String, SharedString)>)>> = vec![];
        if !wides.is_empty() {
            rows.push(RowVM { title: "Continue watching".into(), kind: 1, wides: model(wides), ..empty() });
            lazy.push(None);
        }
        if !live_wides.is_empty() {
            rows.push(RowVM { title: "Continue watching live TV".into(), kind: 1, wides: model(live_wides), ..empty() });
            lazy.push(None);
        }
        let poster_row = |me: &Self, al: &mut Alive, lazy: &mut Vec<Option<(String, Vec<(String, SharedString)>)>>, title: &str, list: Vec<&Title>, n: usize| {
            let seen = me.row_seen_of(title);
            let mut ids = vec![];
            let posters: Vec<PosterVM> = list
                .into_iter()
                .enumerate()
                .map(|(j, it)| {
                    let fid = al.id("home", &format!("detail:{}", it.id), &format!("r{n}"));
                    ids.push((it.id.clone(), fid.clone()));
                    if j < seen { me.poster_vm(it, fid) } else { me.poster_vm_quiet(it, fid) }
                })
                .collect();
            lazy.push(Some((title.to_string(), ids)));
            RowVM { title: ss(title), kind: 0, posters: model(posters), ..empty() }
        };
        // the recently added rows, My list, then the suggestions (the provider sends no guide,
        // so there is no "On now" row); each row's tiles get their own number in their ids
        let mut n = 3;
        for r in self.cat.home_rows.iter().filter(|r| !r.suggested) {
            let list = self.home_row_titles(r, &first);
            if !list.is_empty() {
                rows.push(poster_row(self, al, &mut lazy, &r.title, list, n));
            }
            n += 1;
        }
        let my: Vec<String> = self.lib.my_list();
        if !my.is_empty() {
            let list: Vec<&Title> = my.iter().filter_map(|id| self.find(id)).collect();
            rows.push(poster_row(self, al, &mut lazy, "My list", list, 1));
        }
        for (title, list) in self.watched_rows() {
            if !list.is_empty() {
                rows.push(poster_row(self, al, &mut lazy, &title, list, n));
            }
            n += 1;
        }
        for r in self.cat.home_rows.iter().filter(|r| r.suggested) {
            let list = self.home_row_titles(r, &first);
            if !list.is_empty() {
                rows.push(poster_row(self, al, &mut lazy, &r.title, list, n));
            }
            n += 1;
        }
        vm.set_hero(hero);
        vm.set_rows(model(rows));
        *self.home_lazy.borrow_mut() = lazy;
    }

    fn render_live(&mut self, vm: &Vm, al: &mut Alive) {
        let mut cats: Vec<CatVM> = vec![];
        // Matches (PC addition, 2026-12-18) heads the list while Settings › Matches is on
        let on = self.matches_on();
        if !on && self.live_cat == "Matches" {
            self.live_cat = "Favourites".into();
        }
        let mf = if self.live_cat == "Matches" { self.m_filter.clone() } else { "All".to_string() };
        let mview = if on { Some(self.matches_view(&mf)) } else { None };
        if let Some(v) = &mview {
            self.m_drawn = (v.live, self.now_min);
            let small = if v.live > 0 { format!("{} live", v.live) } else { String::new() };
            cats.push(CatVM { fid: al.id("live", "lcat:Matches", ""), kind: 0, label: "Matches".into(), small: ss(small), on: self.live_cat == "Matches", dot: v.live > 0 });
        }
        let names: Vec<String> = ["Favourites", "All"].iter().map(|s| s.to_string()).chain(self.cat.categories.iter().cloned()).collect();
        for c in &names {
            cats.push(CatVM { fid: al.id("live", &format!("lcat:{c}"), ""), kind: 0, label: ss(c), small: ss(self.stations_in(c).len().to_string()), on: *c == self.live_cat, ..Default::default() });
        }
        cats.push(CatVM { kind: 1, label: "Filter".into(), ..Default::default() });
        for n in self.usable_facets("live") {
            let v = self.get_filter("live", n);
            cats.push(CatVM { fid: al.id("live", &format!("fopen:live:{n}"), ""), kind: 2, label: ss(n), small: ss(v.as_deref().map(crate::sample::shown).unwrap_or("All")), on: v.is_some(), dot: false });
        }
        if self.live_cat == "Matches" {
            if let Some(v) = mview {
                vm.set_live_cats(model(cats));
                self.render_matches(vm, al, v);
                return;
            }
        }
        vm.set_live_matches(false);
        let list = self.live_filtered();
        let none = list.is_empty();
        let at = |i: usize| self.cat.stations[i].id.clone();
        // the channel the preview showed stays when it is still listed (Back from the player
        // returns to its quality button)
        let first = self.preview_id.clone().filter(|p| list.iter().any(|i| self.cat.stations[*i].id == *p)).or_else(|| list.first().map(|i| at(*i)));
        let auto = list.first().map(|i| format!("live/play:{}", at(*i)));
        *self.live_list.borrow_mut() = list;
        // a shorter list than before: not scrolled past its end
        let off = self.reg.borrow().offset("live/list");
        if off > self.live_max() {
            self.reg.borrow_mut().offsets.insert("live/list".into(), self.live_max());
        }
        let (a, b) = self.live_window_wanted();
        let rows = self.live_rows(a, b, al);
        self.live_win.set((a, b));
        self.set_live_pads(vm, a, b);
        let empty = if !none {
            String::new()
        } else if self.live_cat == "Favourites" && self.stations_in("Favourites").is_empty() {
            "No favourite channels yet. Open All and press the star beside a channel.".into()
        } else {
            "No channels match these filters.".into()
        };
        self.auto_screen = auto;
        vm.set_live_cats(model(cats));
        vm.set_live_rows(model(rows));
        vm.set_live_empty(ss(empty));
        match first.and_then(|id| self.preview_vm(&id)) {
            Some((p, fids)) => {
                for f in &fids {
                    al.add(f);
                }
                vm.set_preview(p);
            }
            None => {
                self.preview_id = None;
                vm.set_preview(PreviewVM::default());
            }
        }
    }

    /// A channel row's height (live.slint).
    const LIVE_PITCH: f32 = 88.0;

    /// The channels of the chosen category that match the filters (indices).
    fn live_filtered(&self) -> Vec<usize> {
        let (cat, f) = (&self.live_cat, self.filter_of("live"));
        let here = |s: &Station| cat == "All" || (cat == "Favourites" && s.fav) || s.cat == *cat;
        self.cat.stations.iter().enumerate().filter(|(_, s)| here(s) && Self::matches(&s.t, &f)).map(|(i, _)| i).collect()
    }

    /// The channel list's height on screen (live.slint).
    fn live_h(&self) -> f32 {
        self.ui().global::<Nav>().get_stage_h() - 120.0
    }

    /// How far the channel list scrolls (its rows and the 60px under them).
    fn live_max(&self) -> f32 {
        (self.live_list.borrow().len() as f32 * Self::LIVE_PITCH + 60.0 - self.live_h()).max(0.0)
    }

    /// The channel rows a screen shows, and the first one in view.
    fn live_view(&self) -> (usize, usize) {
        let seen = (self.live_h() / Self::LIVE_PITCH).ceil() as usize + 1;
        let first = (self.reg.borrow().offset("live/list").max(0.0) / Self::LIVE_PITCH).floor() as usize;
        (first.min(self.live_list.borrow().len()), seen)
    }

    /// The channel rows to build: the ones in view and a screen above and below.
    fn live_window_wanted(&self) -> (usize, usize) {
        let (first, seen) = self.live_view();
        (first.saturating_sub(seen), (first + 2 * seen).min(self.live_list.borrow().len()))
    }

    fn live_rows(&self, a: usize, b: usize, al: &mut Alive) -> Vec<ChanRowVM> {
        self.live_list.borrow()[a..b]
            .iter()
            .map(|i| &self.cat.stations[*i])
            .map(|st| ChanRowVM {
                fid: al.id("live", &format!("play:{}", st.id), ""),
                fav_fid: al.id("live", &format!("fav:{}", st.id), ""),
                fav: st.fav,
                num: ss(st.num.to_string()),
                name: ss(&st.name),
                dot: col(st.color),
            })
            .collect()
    }

    /// The room the rows not built would take.
    fn set_live_pads(&self, vm: &Vm, a: usize, b: usize) {
        vm.set_live_pad_top(a as f32 * Self::LIVE_PITCH);
        vm.set_live_pad_bottom((self.live_list.borrow().len() - b) as f32 * Self::LIVE_PITCH);
    }

    /// The channel list scrolled: build the rows that came near the view, drop the far ones
    /// (2026-12-29: with every channel built, each step of the wheel took 15 ms).
    fn live_scrolled(&self) {
        let (ca, cb) = self.live_win.get();
        if self.screen != "live" || cb == 0 {
            return;
        }
        let (first, seen) = self.live_view();
        let spare = seen / 2;
        if (ca == 0 || first >= ca + spare) && (cb == self.live_list.borrow().len() || first + seen + spare <= cb) {
            return;
        }
        let (a, b) = self.live_window_wanted();
        use slint::Model;
        let ui = self.ui();
        let vm = ui.global::<Vm>();
        let mut al = Alive::default();
        if !slide(&vm.get_live_rows(), (ca, cb), (a, b), |x, y| self.live_rows(x, y, &mut al)) {
            vm.set_live_rows(model(self.live_rows(a, b, &mut al)));
        }
        let mut reg = self.reg.borrow_mut();
        let mut alive: HashSet<String> = reg.alive_of("live").into_iter().filter(|f| !matches!(act_of(f).split(':').next(), Some("play" | "fav"))).collect();
        for r in vm.get_live_rows().iter() {
            alive.insert(r.fid.to_string());
            alive.insert(r.fav_fid.to_string());
        }
        reg.set_alive("live", alive);
        drop(reg);
        self.live_win.set((a, b));
        self.set_live_pads(&vm, a, b);
    }

    /// The place in the channel list of the row "play:st4" or "fav:st4" is on.
    fn live_row_of(&self, act: &str) -> Option<usize> {
        if self.screen != "live" {
            return None;
        }
        let id = act.strip_prefix("play:").or_else(|| act.strip_prefix("fav:"))?;
        self.live_list.borrow().iter().position(|i| self.cat.stations[*i].id == id)
    }

    /// A channel, or a title whose row is not built, is about to get the focus: scroll to it,
    /// with the room the focus keeps from the edges, which builds its row. (A channel's place
    /// is worked out from the list: what its row reported can be from the list before.)
    fn list_reach(&mut self, act: &str) {
        let (zid, row, pitch, pad, h, margin, max) = if let Some(row) = self.live_row_of(act) {
            ("live/list", row, Self::LIVE_PITCH, 0.0, self.live_h(), 100.0, self.live_max())
        } else if let (true, Some(id)) = (matches!(self.screen.as_str(), "movies" | "series") && self.p.is_none(), act.strip_prefix("detail:")) {
            let all = if self.screen == "movies" { &self.cat.movies } else { &self.cat.series };
            let row = self.lib_list.borrow().iter().position(|i| all[*i].id == id).map(|n| n / self.poster_cols());
            let (Some(row), Some(h)) = (row, self.reg.borrow().zones.get("lib/grid").map(|z| z.h)) else { return };
            let (a, b) = self.lib_win.get();
            if (a..b).contains(&row) {
                return;
            }
            ("lib/grid", row, Self::LIB_PITCH, 20.0, h, 140.0, self.lib_max(h))
        } else {
            return;
        };
        let off = self.reg.borrow().offset(zid);
        let top = row as f32 * pitch + pad;
        let to = if top - off < margin {
            top - margin
        } else if top + pitch - off > h - margin {
            top + pitch - h + margin
        } else {
            return;
        };
        if (to.clamp(0.0, max) - off).abs() < 0.01 {
            return;
        }
        self.reg.borrow_mut().offsets.insert(zid.into(), to.clamp(0.0, max));
        self.scrolled();
    }

    /// How far the Movies/Series grid scrolls in an area `h` high (library.slint).
    fn lib_max(&self, h: f32) -> f32 {
        (self.lib_list.borrow().len().div_ceil(self.poster_cols()) as f32 * Self::LIB_PITCH - 24.0 + 100.0 - h).max(0.0)
    }

    // ------------------------------------------------------------------ matches

    fn matches_on(&self) -> bool {
        self.lib.setting("matches") != "Off"
    }

    /// The Matches view for a filter: the app's, or the sample's.
    fn matches_view(&self, filter: &str) -> matches::View {
        match &self.matches_src {
            Some(f) => f(filter),
            None if !self.real => crate::sample::matches_view(&self.cat, filter),
            None => matches::View { state: "loading".into(), message: "Loading the match schedule…".into(), ..Default::default() },
        }
    }

    /// A team logo when it is loaded; otherwise asks the app for it (initials meanwhile).
    fn team_logo(&self, url: &str) -> Option<Image> {
        if url.is_empty() {
            return None;
        }
        if let Some(i) = self.team_logos.get(url) {
            return Some(i.clone());
        }
        if let Some(h) = &self.hook {
            h(Hook::TeamLogo(url.to_string()));
        }
        None
    }

    /// Live TV › Matches: the competition filters, then the cards three to a row under their
    /// headings (docs/matches.md).
    fn render_matches(&mut self, vm: &Vm, al: &mut Alive, v: matches::View) {
        self.m_filter = v.filter.clone();
        let filters: Vec<TabVM> = v.filters.iter().map(|f| TabVM { fid: al.id("live", &format!("mfilt:{f}"), "live/mfilters"), label: ss(f), on: *f == v.filter, ..Default::default() }).collect();
        let mut rows: Vec<MRowVM> = vec![];
        self.m_cards.clear();
        let mut first = None;
        for g in &v.groups {
            rows.push(MRowVM { kind: 0, title: ss(&g.title), ..Default::default() });
            for chunk in g.cards.chunks(3) {
                let mut cards = vec![];
                for c in chunk {
                    let ids: Vec<String> = c.channels.iter().map(|ch| format!("st{}", ch.index)).collect();
                    let fid = al.id("live", &format!("mplay:{}", c.id), "");
                    first.get_or_insert_with(|| fid.to_string());
                    let chans: Vec<MChanVM> = if c.channels.len() > 1 {
                        c.channels.iter().enumerate().map(|(i, ch)| MChanVM { fid: al.id("live", &format!("mplayq:{}:{i}", c.id), ""), label: ss(&ch.name) }).collect()
                    } else {
                        vec![]
                    };
                    let note = if !c.note.is_empty() { c.note.clone() } else if !c.channels.is_empty() { "OK opens the channel".into() } else { String::new() };
                    let (hl, al_) = (self.team_logo(&c.home_logo), self.team_logo(&c.away_logo));
                    cards.push(MCardVM {
                        fid,
                        home: ss(&c.home),
                        away: ss(&c.away),
                        home_has: hl.is_some(),
                        away_has: al_.is_some(),
                        home_logo: hl.unwrap_or_default(),
                        away_logo: al_.unwrap_or_default(),
                        home_ini: ss(&c.home_initials),
                        away_ini: ss(&c.away_initials),
                        competition: ss(&c.competition),
                        time: ss(&c.time),
                        live: c.live,
                        channel: ss(if c.channels.len() == 1 { format!("▶ {}", c.channels[0].name) } else { String::new() }),
                        note: ss(note),
                        chans: model(chans),
                    });
                    self.m_cards.insert(c.id.clone(), ids);
                }
                rows.push(MRowVM { kind: 1, cards: model(cards), ..Default::default() });
            }
        }
        let retry = if v.state == "failed" { al.id("live", "mretry", "").to_string() } else { String::new() };
        self.auto_screen = first.or_else(|| (!retry.is_empty()).then(|| retry.clone())).or_else(|| filters.first().map(|f| f.fid.to_string()));
        vm.set_live_matches(true);
        vm.set_m_filters(model(filters));
        vm.set_m_rows(model(rows));
        vm.set_m_stale(ss(&v.stale));
        vm.set_m_message(ss(if v.state == "ok" { "" } else { v.message.as_str() }));
        vm.set_m_retry_fid(ss(retry));
        vm.set_live_rows(model(vec![]));
        self.live_list.borrow_mut().clear();
        self.live_win.set((0, 0));
        self.set_live_pads(vm, 0, 0);
        vm.set_live_empty(SharedString::new());
        self.preview_id = None;
        vm.set_preview(PreviewVM::default());
        if let Some(h) = &self.hook {
            h(Hook::MatchesShown(self.m_filter.clone()));
        }
    }

    /// Team logos arrived: (address, picture). Matches is drawn again when it shows.
    pub fn set_team_logos(&mut self, pics: Vec<(String, Image)>) {
        for (u, i) in pics {
            self.team_logos.insert(u, i);
        }
        if self.screen == "live" && self.live_cat == "Matches" {
            self.redraw_after_data();
        }
    }

    /// The saved schedule changed, or the clock moved on: Live TV is drawn again when it
    /// shows Matches, or when the live count beside Matches changed.
    pub fn matches_changed(&mut self, force: bool) {
        if self.screen != "live" || self.p.is_some() || !self.matches_on() {
            return;
        }
        let live = self.matches_view("All").live;
        let minute = self.now_min;
        if force || live != self.m_drawn.0 || (self.live_cat == "Matches" && minute != self.m_drawn.1) {
            self.redraw_after_data();
        }
    }

    /// The preview for one channel (PC addition, 2026-12-18): picture, "7 · Nile Sports",
    /// then a "Quality" button per version, best first, wrapped onto lines; with the ids it
    /// hands out. Sets `preview_id`.
    fn preview_vm(&mut self, id: &str) -> Option<(PreviewVM, Vec<String>)> {
        let st = self.station(id)?.clone();
        let ts = self.ui().global::<T>().get_ts();
        // the width the preview gets (live.slint `pv-w`)
        let pv_w = 640f32.min(self.stage_w() - 80.0 - 360.0 - 40.0 - 680.0 - 40.0 - 80.0);
        let pic = format!("live/pv:{}", st.id);
        let mut fids = vec![pic.clone()];
        let mut quals = vec![];
        let (mut x, mut y) = (0f32, 0f32);
        for (i, v) in st.variants.iter().enumerate() {
            // padding 20 each side; "Default" 16px after an 8px gap on the first
            let mut w = 40.0 + text_w(v, 22.0 * ts) + 2.0;
            if i == 0 {
                w += 8.0 + text_w("Default", 16.0 * ts);
            }
            w = w.ceil().min(pv_w);
            if x > 0.0 && x + w > pv_w {
                x = 0.0;
                y += 56.0 + 12.0;
            }
            let fid = format!("live/playq:{}:{i}", st.id);
            quals.push(QualVM { fid: ss(&fid), label: ss(v), first: i == 0, x, y, w });
            fids.push(fid);
            x += w + 12.0;
        }
        let quals_h = if quals.is_empty() { 0.0 } else { y + 56.0 };
        self.preview_id = Some(st.id.clone());
        let p = PreviewVM {
            name: ss(&st.name),
            color: col(st.color),
            kicker: ss(format!("{} · {}", st.num, st.cat)),
            show: true,
            pic_fid: ss(&pic),
            quals: model(quals),
            quals_h,
            hint: ss(self.hint_for(&st)),
        };
        Some((p, fids))
    }

    /// The line under the quality buttons: what OK (or a click) plays.
    fn hint_for(&self, st: &Station) -> String {
        let def = st.variants.first().cloned().unwrap_or_default();
        if self.touch {
            return if def.is_empty() { "Tap the picture to watch".into() } else { format!("Tap the picture to watch in {def}, or pick a quality") };
        }
        if !self.keys_mode {
            return if def.is_empty() { "Click the picture to watch".into() } else { format!("Click the picture to watch in {def}, or pick a quality") };
        }
        let a = act_of(&self.focused);
        let q = a
            .strip_prefix("playq:")
            .and_then(|r| r.rsplit_once(':'))
            .filter(|(id, _)| *id == st.id)
            .and_then(|(_, i)| i.parse::<usize>().ok())
            .and_then(|i| st.variants.get(i).cloned())
            .unwrap_or(def);
        if q.is_empty() { "OK to watch · Back to return".into() } else { format!("OK to watch in {q} · Back to return") }
    }

    /// The preview shows another channel: its view model, and its ids replace the old
    /// preview's among the screen's live ids.
    fn update_preview(&mut self, id: &str) {
        let Some((p, fids)) = self.preview_vm(id) else { return };
        {
            let mut r = self.reg.borrow_mut();
            let mut set: HashSet<String> = r.alive_of("live").into_iter().filter(|f| !is_preview_fid(f)).collect();
            set.extend(fids);
            r.set_alive("live", set);
        }
        self.ui().global::<Vm>().set_preview(p);
    }

    /// The hint follows the highlighted quality and the last input (keys or mouse).
    fn preview_hint(&self) {
        if self.screen != "live" {
            return;
        }
        let Some(st) = self.preview_id.as_deref().and_then(|id| self.station(id)) else { return };
        let ui = self.ui();
        let vm = ui.global::<Vm>();
        let mut p = vm.get_preview();
        let h = ss(self.hint_for(st));
        if p.show && p.hint != h {
            p.hint = h;
            vm.set_preview(p);
        }
    }

    fn render_fpanel(&mut self) {
        let ui_ = self.ui();
        let vm = ui_.global::<Vm>();
        let Some(f) = self.f.as_ref().filter(|f| f.key == "live") else {
            vm.set_fpanel_show(false);
            return;
        };
        let (key, facet) = (f.key.clone(), f.facet.clone());
        let cur = self.get_filter(&key, &facet).unwrap_or_default();
        let mut al = Alive::default();
        let base: Vec<&crate::sample::Tags> = self.stations_in(&self.live_cat).into_iter().map(|s| &s.t).collect();
        let mut items = vec![ResVM { kind: 1, fid: al.id("fpanel", "fset:", ""), title: "All".into(), on: cur.is_empty(), ..Default::default() }];
        for (v, n) in self.facet_values(&key, &facet, Some(base)) {
            items.push(ResVM { kind: 1, fid: al.id("fpanel", &format!("fset:{v}"), ""), title: ss(crate::sample::shown(&v)), side: ss(n.to_string()), on: cur == v, ..Default::default() });
        }
        self.auto_fpanel = items.iter().find(|i| i.on).map(|i| i.fid.to_string());
        self.reg.borrow_mut().set_alive("fpanel", al.0.remove("fpanel").unwrap_or_default());
        vm.set_fpanel_title(ss(&facet));
        vm.set_fpanel_items(model(items));
        vm.set_fpanel_show(true);
    }

    fn poster_rows(&self, list: &[&Title], al: &mut Alive) -> Vec<PosterRowVM> {
        list.chunks(self.poster_cols())
            .map(|ch| PosterRowVM { items: model(ch.iter().map(|it| self.poster_vm(it, al.id("lib", &format!("detail:{}", it.id), ""))).collect()) })
            .collect()
    }

    /// One grid row's height plus the gap: a poster (199 wide, 2:3, two caption lines) and 24.
    const LIB_PITCH: f32 = 199.0 * 1.5 + 66.0 + 24.0;

    /// The rows of the Movies/Series grid to build for the current scroll position: the ones in
    /// view and about a screen above and below. (first, end) in rows.
    fn lib_window_wanted(&self) -> (usize, usize) {
        let n = self.lib_list.borrow().len();
        let cols = self.poster_cols();
        let total = n.div_ceil(cols);
        let off = self.reg.borrow().offset("lib/grid");
        let h = self.ui().global::<Nav>().get_stage_h();
        let first = ((off - 20.0).max(0.0) / Self::LIB_PITCH).floor() as usize;
        let seen = (h / Self::LIB_PITCH).ceil() as usize + 1;
        let buf = seen;
        (first.saturating_sub(buf).min(total), (first + seen + buf).min(total))
    }

    /// Build the grid rows first..end of the filtered list.
    fn lib_rows(&self, a: usize, b: usize, al: &mut Alive) -> Vec<PosterRowVM> {
        let key = self.screen.clone();
        let all: &Vec<Title> = if key == "movies" { &self.cat.movies } else { &self.cat.series };
        let cols = self.poster_cols();
        let idx = self.lib_list.borrow();
        let from = (a * cols).min(idx.len());
        let to = (b * cols).min(idx.len());
        let list: Vec<&Title> = idx[from..to].iter().map(|i| &all[*i]).collect();
        self.poster_rows(&list, al)
    }

    /// The room the rows not built would take, above and below the built ones (the layout puts
    /// a 24px gap after a spacer, so it is left out of the spacer).
    fn set_lib_pads(&self, vm: &Vm, a: usize, b: usize) {
        let total = self.lib_list.borrow().len().div_ceil(self.poster_cols());
        let top = if a > 0 { a as f32 * Self::LIB_PITCH - 24.0 } else { 0.0 };
        let bottom = if b < total { (total - b) as f32 * Self::LIB_PITCH - 24.0 } else { 0.0 };
        vm.set_lib_pad_top(top);
        vm.set_lib_pad_bottom(bottom);
    }

    /// The grid scrolled: build the rows that came near the view, drop the ones far from it.
    fn lib_scrolled(&self) {
        if self.screen != "movies" && self.screen != "series" {
            return;
        }
        let (a, b) = self.lib_window_wanted();
        let (ca, cb) = self.lib_win.get();
        let total = self.lib_list.borrow().len().div_ceil(self.poster_cols());
        // still a screen's worth built on each side that has more: nothing to do
        let seen = (self.ui().global::<Nav>().get_stage_h() / Self::LIB_PITCH).ceil() as usize + 1;
        let first = ((self.reg.borrow().offset("lib/grid") - 20.0).max(0.0) / Self::LIB_PITCH).floor() as usize;
        let ok_top = ca == 0 || first >= ca + 1;
        let ok_bottom = cb == total || first + seen + 1 <= cb;
        if ok_top && ok_bottom {
            return;
        }
        if (a, b) == (ca, cb) {
            return;
        }
        use slint::Model;
        let ui = self.ui();
        let vm = ui.global::<Vm>();
        let mut al = Alive::default();
        // the rows still wanted stay as they are (their tiles neither rebuild nor report
        // again); only the rows that came near the view are built (2026-12-21)
        if !slide(&vm.get_lib_rows(), (ca, cb), (a, b), |x, y| self.lib_rows(x, y, &mut al)) {
            vm.set_lib_rows(model(self.lib_rows(a, b, &mut al)));
        }
        // what can take the focus: the tiles of every built row
        let rows = vm.get_lib_rows();
        let mut tiles: HashSet<String> = HashSet::new();
        for r in 0..rows.row_count() {
            if let Some(row) = rows.row_data(r) {
                tiles.extend(row.items.iter().map(|p| p.fid.to_string()));
            }
        }
        {
            let mut reg = self.reg.borrow_mut();
            let mut alive: HashSet<String> = reg.alive_of("lib").into_iter().filter(|f| !act_of(f).starts_with("detail:")).collect();
            alive.extend(tiles);
            reg.set_alive("lib", alive);
        }
        self.lib_win.set((a, b));
        self.set_lib_pads(&vm, a, b);
    }

    /// The titles of Movies or Series that match its filters (indices).
    fn lib_filtered(&self, key: &str) -> Vec<usize> {
        let f = self.filter_of(key);
        let all = if key == "movies" { &self.cat.movies } else { &self.cat.series };
        all.iter().enumerate().filter(|(_, x)| Self::matches(&x.t, &f)).map(|(i, _)| i).collect()
    }

    fn render_library(&mut self, vm: &Vm, al: &mut Alive) {
        let key = self.screen.clone();
        let all: &Vec<Title> = if key == "movies" { &self.cat.movies } else { &self.cat.series };
        let idx = self.lib_filtered(&key);
        let list: Vec<&Title> = idx.iter().map(|i| &all[*i]).collect();
        vm.set_lib_title(ss(if key == "movies" { "Movies" } else { "Series" }));
        vm.set_lib_small(ss(format!("{} of {}", list.len(), all.len())));
        let none = list.is_empty();
        drop(list);
        *self.lib_list.borrow_mut() = idx;
        // a shorter list than before: not scrolled past its end
        let h = self.reg.borrow().zones.get("lib/grid").map(|z| z.h);
        if let Some(max) = h.map(|h| self.lib_max(h)).filter(|m| self.reg.borrow().offset("lib/grid") > *m) {
            self.reg.borrow_mut().offsets.insert("lib/grid".into(), max);
        }
        let (a, b) = self.lib_window_wanted();
        let rows = self.lib_rows(a, b, al);
        self.lib_win.set((a, b));
        self.set_lib_pads(vm, a, b);
        vm.set_lib_rows(model(rows));
        vm.set_lib_empty(ss(if none { "Nothing matches these filters." } else { "" }));
        self.fill_lib_filters(vm, &key, al);
    }

    /// The filter names and the open value row of Movies or Series (the focus goes to the
    /// chosen value, else the first filter).
    fn fill_lib_filters(&mut self, vm: &Vm, key: &str, al: &mut Alive) {
        let key = key.to_string();
        let f = self.filter_of(&key);
        let open = self.f.as_ref().filter(|o| o.key == key).map(|o| o.facet.clone());
        let mut names: Vec<TabVM> = self
            .usable_facets(&key)
            .into_iter()
            .map(|n| {
                let v = self.get_filter(&key, n);
                TabVM {
                    fid: al.id("lib", &format!("fopen:{key}:{n}"), ""),
                    label: ss(match &v {
                        Some(v) => format!("{n}: {}", crate::sample::shown(v)),
                        None => n.to_string(),
                    }),
                    on: v.is_some(),
                    open: open.as_deref() == Some(n),
                    ..Default::default()
                }
            })
            .collect();
        if !f.is_empty() {
            names.push(TabVM { fid: al.id("lib", &format!("fclear:{key}"), ""), label: "Clear filters".into(), ..Default::default() });
        }
        self.auto_screen = names.first().map(|t| t.fid.to_string());
        let mut values = vec![];
        if let Some(facet) = &open {
            let cur = self.get_filter(&key, facet).unwrap_or_default();
            values.push(TabVM { fid: al.id("lib", "fset:", ""), label: "All".into(), on: cur.is_empty(), ..Default::default() });
            for (v, n) in self.facet_values(&key, facet, None) {
                values.push(TabVM { fid: al.id("lib", &format!("fset:{v}"), ""), label: ss(crate::sample::shown(&v)), small: ss(n.to_string()), on: cur == v, ..Default::default() });
            }
            self.auto_screen = values.iter().find(|t| t.on).map(|t| t.fid.to_string());
        }
        vm.set_lib_filters(model(names));
        vm.set_lib_values(model(values));
        vm.set_lib_values_show(open.is_some());
    }

    /// A value row opened, switched or closed: only the filter names and the value row are
    /// drawn again; the list and its posters stay as they are.
    fn update_lib_filters(&mut self) {
        let key = self.screen.clone();
        if key != "movies" && key != "series" {
            self.render_screen(false);
            return;
        }
        let ui_ = self.ui();
        let vm = ui_.global::<Vm>();
        let mut al = Alive::default();
        self.fill_lib_filters(&vm, &key, &mut al);
        let mut r = self.reg.borrow_mut();
        let mut set: HashSet<String> = r
            .alive_of("lib")
            .into_iter()
            .filter(|fid| {
                let a = act_of(fid);
                !(a.starts_with("fopen:") || a.starts_with("fset:") || a.starts_with("fclear:"))
            })
            .collect();
        set.extend(al.0.remove("lib").unwrap_or_default());
        r.set_alive("lib", set);
    }

    fn render_mylist(&mut self, vm: &Vm, al: &mut Alive) {
        let ids = self.lib.my_list();
        let list: Vec<&Title> = ids.iter().filter_map(|id| self.find(id)).collect();
        vm.set_lib_title("My list".into());
        vm.set_lib_small(ss(format!("{} {}", list.len(), if list.len() == 1 { "title" } else { "titles" })));
        vm.set_lib_filters(model(vec![]));
        vm.set_lib_values(model(vec![]));
        vm.set_lib_values_show(false);
        let rows = self.poster_rows(&list, al);
        self.lib_list.borrow_mut().clear();
        self.set_lib_pads(vm, 0, 0);
        let auto = list.first().map(|it| format!("lib/detail:{}", it.id));
        let none = list.is_empty();
        drop(list);
        self.auto_screen = auto;
        vm.set_lib_rows(model(rows));
        vm.set_lib_empty(ss(if none { "Nothing here yet. Press “Add to my list” on any movie or series." } else { "" }));
    }

    fn render_detail(&mut self, vm: &Vm, al: &mut Alive) {
        let Some(it) = self.param.as_deref().and_then(|id| self.find(id)).cloned() else { return };
        let is_s = it.kind == Kind::Series;
        let (primary_fid, primary_label);
        let mut eps = vec![];
        let mut seasons = vec![];
        let mut more = vec![];
        let mut more_title = String::new();
        if is_s {
            let se = self.season;
            let n = Self::episodes_in(&it, se);
            // finished: offer the next one
            let pe = rules::resume_episode(self.lib.resume(&it), |s| Self::episodes_in(&it, s));
            let from = self.lib.start_pos(&it, pe.0, pe.1);
            primary_fid = al.id("detail", &format!("play:{}:{}:{}", it.id, pe.0, pe.1), "");
            primary_label = rules::play_label(Some(pe), from);
            let names = self.cat.episode_names.get(&it.id);
            for e in 1..=n {
                let k = pkey(&it, se, e);
                let p = self.lib.pct_of(&k);
                let state = rules::episode_state(p, self.lib.entry(&k), self.lib.len_of(&it, se, e));
                let name = names.and_then(|n| n.get(se as usize - 1)).and_then(|n| n.get(e as usize - 1)).map(|n| n.as_str());
                let pic = self.still_img(&k, &it);
                eps.push(EpisodeVM {
                    fid: al.id("detail", &format!("play:{k}"), ""),
                    num: ss(e.to_string()),
                    title: ss(rules::episode_title(name, e)),
                    state: ss(state),
                    color: col(it.color),
                    has_still: pic.is_some(),
                    still: pic.unwrap_or_default(),
                    pct: p,
                });
            }
            for i in 1..=it.seasons.len() {
                seasons.push(TabVM { fid: al.id("detail", &format!("season:Season {i}"), ""), label: ss(format!("Season {i}")), on: i as u32 == se, ..Default::default() });
            }
        } else {
            let from = self.lib.start_pos(&it, 0, 0);
            primary_fid = al.id("detail", &format!("play:{}", it.id), "");
            primary_label = rules::play_label(None, from);
            if let Some((title, list)) = rules::more_like(&it, &self.cat.movies) {
                more = list.into_iter().map(|x| PosterVM { heart: false, ..self.poster_vm(x, al.id("detail", &format!("detail:{}", x.id), "")) }).collect();
                more_title = title;
            }
        }
        // the tiles' copy at once when the full poster is still to come
        let pic = self.poster_img(it.poster).or_else(|| self.tile_copy(it.poster?));
        let d = DetailVM {
            is_series: is_s,
            color: col(it.color),
            has_poster: pic.is_some(),
            poster: pic.unwrap_or_default(),
            kicker: ss(rules::detail_kicker(is_s, it.t.get("Genre"))),
            title: ss(&it.title),
            meta: ss(meta_line(&it)),
            tagline: ss(tag_line(&it)),
            primary_fid: primary_fid.clone(),
            primary_label: ss(primary_label),
            list_fid: al.id("detail", &format!("mylist:{}", it.id), ""),
            list_label: ss(if self.lib.in_list(&it.id) { "In my list" } else { "Add to my list" }),
            from_cats: ss(rules::provider_category(&it.cats)),
            from_listed: ss(rules::listed_as(&it.raws)),
            more_title: ss(more_title),
        };
        // the Back button at the top left (PC addition): its action is "back"
        al.add("detail/back");
        self.auto_screen = Some(primary_fid.to_string());
        vm.set_detail(d);
        vm.set_detail_seasons(model(seasons));
        vm.set_detail_episodes(model(eps));
        vm.set_detail_more(model(more));
    }

    fn render_search(&mut self, vm: &Vm, al: &mut Alive) {
        let keys: Vec<char> = if self.kb == "en" { KB_EN.chars().collect() } else { KB_AR.chars().collect() };
        let rows: Vec<KeyRowVM> = keys
            .chunks(6)
            .map(|ch| KeyRowVM { items: model(ch.iter().map(|k| KeyVM { fid: al.id("search", &format!("key:{k}"), ""), label: ss(k.to_string()) }).collect()) })
            .collect();
        self.auto_screen = Some(format!("search/key:{}", keys[0]));
        let wide = vec![
            KeyVM { fid: al.id("search", "key:space", ""), label: "Space".into() },
            KeyVM { fid: al.id("search", "key:del", ""), label: "Delete".into() },
            KeyVM { fid: al.id("search", "key:clear", ""), label: "Clear".into() },
            KeyVM { fid: al.id("search", &format!("kb:{}", if self.kb == "en" { "ar" } else { "en" }), ""), label: ss(if self.kb == "en" { "عربي" } else { "English" }) },
        ];
        vm.set_keys(model(rows));
        vm.set_keys_wide(model(wide));
        self.fill_results(vm, al);
    }

    fn fill_results(&mut self, vm: &Vm, al: &mut Alive) {
        vm.set_query(ss(&self.q));
        let mut out: Vec<ResVM> = vec![];
        let h2 = |t: &str| ResVM { kind: 0, title: ss(t), ..Default::default() };
        if self.q.trim().is_empty() {
            out.push(h2("Try a search"));
            let sugg: Vec<String> = self.facts.suggestions.clone().unwrap_or_else(|| SUGGEST.iter().map(|s| s.to_string()).collect());
            for s in sugg {
                out.push(ResVM { kind: 1, fid: al.id("search", &format!("q:{s}"), ""), title: ss(s), ..Default::default() });
            }
        } else {
            let r = if self.real { self.hits_results() } else { search::search(&self.cat, &self.q) };
            let mut parts: Vec<ResVM> = vec![];
            if !r.channels.is_empty() {
                parts.push(h2("Channels"));
                for (i, st) in r.channels.iter().enumerate() {
                    // the logo when it is loaded; asked for (and drawn in on arrival) if not
                    let pic = self.poster_img(st.poster);
                    parts.push(ResVM {
                        kind: 1,
                        fid: al.id("search", &format!("play:{}", st.id), &format!("c{i}")),
                        title: ss(&st.name),
                        side: ss(versions(st)),
                        dot: 1,
                        dot_color: col(st.color),
                        has_pic: pic.is_some(),
                        pic: pic.unwrap_or_default(),
                        ..Default::default()
                    });
                }
            }
            for (label, list) in [("Movie", &r.movies), ("Series", &r.series)] {
                if list.is_empty() {
                    continue;
                }
                parts.push(h2(if label == "Movie" { "Movies" } else { "Series" }));
                for (i, m) in list.iter().enumerate() {
                    let c = caption(m);
                    // the poster when it is loaded; asked for (and drawn in on arrival) if not
                    let pic = self.poster_img(m.poster);
                    parts.push(ResVM {
                        kind: 1,
                        fid: al.id("search", &format!("detail:{}", m.id), &format!("v{i}")),
                        title: ss(&m.title),
                        sub: ss(format!("{label}{}", if c.is_empty() { String::new() } else { format!(" · {c}") })),
                        side: ss(m.t.get("Quality").join(" · ")),
                        dot: 2,
                        dot_color: col(m.color),
                        has_pic: pic.is_some(),
                        pic: pic.unwrap_or_default(),
                        ..Default::default()
                    });
                }
            }
            if parts.is_empty() {
                out.push(h2(&format!("No results for “{}”", self.q)));
                out.push(ResVM { kind: 3, title: "Check the spelling, or try a channel name or number.".into(), on: true, ..Default::default() });
            } else {
                if !r.tags.is_empty() {
                    out.push(ResVM { kind: 2, title: ss(format!("Filters understood: {}", r.tags.join(" · "))), ..Default::default() });
                }
                out.extend(parts);
            }
        }
        vm.set_results(model(out));
    }

    /// updateResults(): new results under the keyboard, keeping the focus where it was.
    fn hits_results(&self) -> search::Results<'_> {
        let mut r = search::Results { channels: vec![], movies: vec![], series: vec![], tags: vec![] };
        let Some(h) = &self.hits else { return r };
        r.tags = h.tags.clone();
        r.channels = h.channels.iter().filter_map(|id| self.station(id)).collect();
        r.movies = h.movies.iter().filter_map(|id| self.find(id)).collect();
        r.series = h.series.iter().filter_map(|id| self.find(id)).collect();
        r
    }

    /// The app's search answer: shown when it is for what is typed now.
    pub fn set_search_hits(&mut self, h: Hits) {
        if h.q != self.q {
            return;
        }
        self.hits = Some(h);
        self.refresh_results();
    }

    fn update_results(&mut self) {
        if self.screen != "search" {
            return;
        }
        self.ui().global::<Events>().invoke_search_text_changed(ss(&self.q));
        // with the app searching, the last answer stays until the one for this text arrives
        self.refresh_results();
    }

    fn refresh_results(&mut self) {
        if self.screen != "search" {
            return;
        }
        let ui = self.ui();
        let vm = ui.global::<Vm>();
        let had = self.reg.borrow().items.iter().any(|i| i.fid == self.focused && i.zone == "search/results");
        let was = act_of(&self.focused).to_string();
        let mut al = Alive::default();
        // the keys stay as they are: only the results change
        let keep: HashSet<String> = self.reg.borrow().alive_of("search").into_iter().filter(|f| act_of(f).starts_with("key:") || act_of(f).starts_with("kb:")).collect();
        self.fill_results(&vm, &mut al);
        let mut set = al.0.remove("search").unwrap_or_default();
        set.extend(keep);
        self.reg.borrow_mut().set_alive("search", set);
        self.reg.borrow_mut().offsets.insert("search/results".into(), 0.0);
        self.scrolled();
        if had && !self.focus_act(Some(&was)) {
            let first = self.reg.borrow().alive_of("search").into_iter().filter(|f| !act_of(f).starts_with("key:") && !act_of(f).starts_with("kb:")).min();
            match first {
                Some(f) => self.set_focus(&f),
                None => self.focus_default(),
            }
        }
    }

    /// Settings (redesigned 2026-12-22): the categories, and the open one's panel.
    fn render_settings(&mut self, vm: &Vm, al: &mut Alive) {
        let cat = self.settings_cat;
        let cats: Vec<SCatVM> = SETTINGS_CATS.iter().map(|(id, t)| SCatVM { fid: al.id("settings", &format!("scat:{id}"), ""), title: ss(t), icon: ss(id), on: *id == cat }).collect();
        vm.set_settings_title(ss(SETTINGS_CATS.iter().find(|c| c.0 == cat).map(|c| c.1).unwrap_or_default()));
        vm.set_settings_cats(model(cats));
        let mut rows = vec![];
        let info = |t: &str, v: &str| SRowVM { kind: 2, title: ss(t), side: ss(v), ..Default::default() };
        let row = |al: &mut Alive, act: &str, icon: &str, t: &str, v: &str| SRowVM { kind: 1, fid: al.id("settings", act, ""), icon: ss(icon), title: ss(t), side: ss(v), warn: v.starts_with("Press again"), ..Default::default() };
        let set = |al: &mut Alive, k: &str, t: &str| {
            let v = self.lib.setting(k);
            let switch = matches!(k, "autoskip" | "matches");
            SRowVM { look: if switch { 1 } else { 2 }, on: v == "On", ..row(al, &format!("set:{k}"), "", t, &v) }
        };
        let conf = |k: &str| if self.confirm.as_deref() == Some(k) { "Press again to clear" } else { "" };
        match cat {
            // the IPTViewer account (not in the mockup, 2026-12-19)
            "account" => match self.facts.sync_email.clone() {
                None => rows.push(row(al, "go:account", "refresh", "Sync across devices", "Off")),
                Some(email) => {
                    rows.push(info("Signed in as", &email));
                    rows.push(info(self.facts.sync_line.as_deref().unwrap_or("Not synced yet"), ""));
                    rows.push(row(al, "acsync", "refresh", "Sync now", ""));
                    let out = if self.confirm.as_deref() == Some("acout") { "Press again to sign out" } else { "" };
                    rows.push(row(al, "acout", "signout", "Sign out of sync", out));
                }
            },
            "provider" => {
                rows.push(SRowVM { kind: 3, title: ss(self.facts.account.as_deref().unwrap_or("Active until 14 June 2027")), ..Default::default() });
                rows.push(SRowVM { kind: 4, ..Default::default() });
                let synced = match self.facts.last_synced.as_deref().unwrap_or("Today 20:58") {
                    "Never" => "Last synced never".to_string(),
                    l => iptviewer_core::labels::synced_line(l),
                };
                rows.push(row(al, "refresh", "refresh", "Refresh catalogue now", &synced));
                rows.push(row(al, "signout", "signout", "Sign out", ""));
            }
            "display" => rows.push(set(al, "textsize", "Text size")),
            // Matches on or off (PC addition, 2026-12-18)
            "live" => rows.push(SRowVM { sub: "Football matches on beIN, in Live TV".into(), ..set(al, "matches", "Matches") }),
            "playback" => {
                rows.push(set(al, "autoskip", "Skip intro automatically"));
                rows.push(set(al, "audio", "Preferred audio"));
                rows.push(set(al, "subs", "Subtitles by default"));
            }
            "library" => {
                rows.push(row(al, "confirm:history", "clear", "Clear watch history", conf("history")));
                rows.push(row(al, "confirm:marks", "clear", "Clear skip marks", conf("marks")));
                rows.push(row(al, "export", "export", "Export settings", "To a file"));
                match &self.import_offer {
                    Some(what) => {
                        rows.push(row(al, "import", "import", "Import settings", "Press again to import"));
                        // one line per provider (and one for the settings): the parts are " · "-joined
                        for line in what.split(" · ") {
                            rows.push(info(line, ""));
                        }
                    }
                    None => rows.push(row(al, "import", "import", "Import settings", "From a file")),
                }
            }
            "shortcuts" => rows.push(SRowVM { kind: 5, ..Default::default() }),
            _ => {
                rows.push(info("Version", self.facts.version.as_deref().unwrap_or("0.1 (sample data)")));
                // auto update (not in the mockup, 2026-12-21)
                if let Some(line) = &self.facts.update_line {
                    match (&self.facts.update_ready, &self.facts.update_manual) {
                        (Some(v), _) => rows.push(row(al, "update", "refresh", "Restart to update", &format!("Version {v} is ready"))),
                        (None, Some(v)) => rows.push(row(al, "update", "import", &format!("Get version {v}"), "Opens the download page")),
                        (None, None) => rows.push(row(al, "update", "refresh", "Check for updates", line)),
                    }
                }
                if let Some((details, ratings)) = &self.facts.details_line {
                    rows.push(info("Movie and series details", details));
                    rows.push(info("IMDb ratings", ratings));
                }
                // the credit TVmaze's licence asks for (CC BY-SA)
                rows.push(info("Series posters and details from TVmaze.com (CC BY-SA)", ""));
                // the words IMDb asks for (its ratings, and which of two titles is meant): two
                // rows, as one would be cut short
                for part in iptviewer_core::ratings::IMDB_CREDIT.split_inclusive(". ") {
                    rows.push(info(part.trim(), ""));
                }
            }
        }
        let tile = |n: usize, l: &str| STileVM { value: ss(thousands(n)), label: ss(l) };
        vm.set_settings_tiles(model(vec![tile(self.cat.stations.len(), "Channels"), tile(self.cat.movies.len(), "Movies"), tile(self.cat.series.len(), "Series")]));
        self.auto_screen = Some(format!("settings/scat:{cat}"));
        let keys = [
            ("Space or K", "Play / pause"),
            ("← →", "Back / forward 10 seconds"),
            ("↑ ↓", "Volume"),
            ("M", "Mute"),
            ("F", "Full screen"),
            ("S or A", "Subtitles and audio"),
            ("C", "Channel list (live)"),
            ("N", "Next episode"),
            ("I", "Skip intro"),
            ("O", "Skip outro / next episode"),
            ("0 – 9", "Jump to 0% – 90%"),
            ("/", "Search"),
            ("Esc", "Leave full screen, then Back"),
            ("Backspace", "Back"),
        ];
        vm.set_settings_rows(model(rows));
        vm.set_settings_keys(model(keys.iter().map(|(a, b)| KeyHelpVM { keys: ss(a), what: ss(b) }).collect()));
    }

    fn sync_rows(&self) -> Vec<SyncRowVM> {
        SYNC_LABELS
            .iter()
            .zip(self.sync_state)
            .map(|(label, r)| {
                let (count, pct, done) = r.view();
                SyncRowVM { label: ss(label), count: ss(count), pct, done }
            })
            .collect()
    }

    fn render_sync(&mut self, vm: &Vm) {
        vm.set_sync_rows(model(self.sync_rows()));
    }

    /// runSync(): the counts run up, then Home. The app replaces this with real progress.
    fn sync_tick(&mut self) {
        if self.screen != "sync" {
            self.sync_timer.stop();
            return;
        }
        let (mut i, mut n) = self.sync_step;
        n = (n + if i == 1 { 9 } else { 17 }).min(100);
        if n >= 100 {
            i += 1;
            n = 0;
        }
        self.sync_step = (i, n);
        // the sample's rows, one after another
        let totals = [self.cat.stations.len() as u32, self.cat.movies.len() as u32, self.cat.series.len() as u32, 0];
        for (k, total) in totals.into_iter().enumerate() {
            self.sync_state[k] = if k < i {
                SyncRow::Done(total)
            } else if k == i && n > 0 {
                if k < 3 { SyncRow::Downloading(total as u64 * 900 * n as u64 / 100) } else { SyncRow::Reading(n) }
            } else {
                SyncRow::Waiting
            };
        }
        let ui_ = self.ui();
        let vm = ui_.global::<Vm>();
        vm.set_sync_rows(model(self.sync_rows()));
        if i >= 4 {
            self.sync_timer.stop();
            self.hist.clear();
            self.post_later(500, &self.sync_timer, || Ev::SyncDone, TimerMode::SingleShot);
        }
    }

    /// Advance the first sync by hand (pictures and tests, which have no clock).
    pub fn sync_steps(&mut self, n: usize) {
        for _ in 0..n {
            self.sync_tick();
        }
    }

    // ------------------------------------------------------------------ player
    fn kind_of(id: &str) -> Kind {
        if id.starts_with("st") { Kind::Live } else if id.starts_with('m') { Kind::Movie } else { Kind::Series }
    }

    pub fn open_player(&mut self, arg: &str) {
        self.open_player_q(arg, None);
    }

    /// open_player with a version chosen (a quality button under the Live TV preview).
    fn open_player_q(&mut self, arg: &str, quality: Option<String>) {
        let mut parts = arg.split(':');
        let id = parts.next().unwrap_or("").to_string();
        let se: u32 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let ep: u32 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let k = Self::kind_of(&id);
        let (se, ep) = if k == Kind::Series && se == 0 { (1, 1) } else { (se, ep) };
        self.p = Some(Player {
            id: id.clone(),
            se,
            ep,
            panel: None,
            from_settings: false,
            paused: false,
            audio: "Arabic".into(),
            subs: "Off".into(),
            quality,
            pos: 0,
            len: 0,
            vol: 80,
            muted: false,
            flash: 0,
            ui: true,
            video_mode: false,
            mark_start: None,
            offer: String::new(),
            error: false,
            error_why: String::new(),
            return_to: Some(act_of(&self.focused).to_string()),
            audio_opts: vec!["Arabic".into(), "English".into()],
            subs_opts: vec!["Off".into(), "Arabic".into(), "English".into()],
            saved_pos: 0,
        });
        self.load_pos();
        self.note_live();
        let start = self.p.as_ref().map(|p| p.pos).unwrap_or(0);
        self.ui().global::<Events>().invoke_play(ss(arg), start as i32);
        self.render_player();
        self.focus_default();
        self.wake(false);
        if !self.real {
            self.post_later(1000, &self.play_timer, || Ev::PlayTick, TimerMode::Repeated);
        }
    }

    /// A live channel is playing (opened, CH+/−, another channel or quality): it heads
    /// Home's "Continue watching live TV", with the quality it plays in.
    fn note_live(&mut self) {
        let Some(p) = &self.p else { return };
        if Self::kind_of(&p.id) != Kind::Live {
            return;
        }
        let (id, q) = (p.id.clone(), p.quality.clone().unwrap_or_default());
        self.lib.note_channel(&id, &q);
    }

    fn load_pos(&mut self) {
        let Some(p) = &self.p else { return };
        if Self::kind_of(&p.id) == Kind::Live {
            return;
        }
        let Some(it) = self.find(&p.id).cloned() else { return };
        let (se, ep) = (p.se, p.ep);
        let len = self.lib.len_of(&it, se, ep);
        let pos = self.lib.start_pos(&it, se, ep);
        let p = self.p.as_mut().unwrap();
        p.len = len;
        p.pos = pos;
        p.saved_pos = pos;
        if pos > 0 {
            self.toast(&format!("Resuming from {}", fmt(pos)));
        }
    }

    fn keep_pos(&mut self) {
        let Some(p) = &self.p else { return };
        if Self::kind_of(&p.id) == Kind::Live {
            return;
        }
        let (id, se, ep, pos, len) = (p.id.clone(), p.se, p.ep, p.pos, p.len);
        let Some(it) = self.find(&id).cloned() else { return };
        self.lib.save_pos(&it, se, ep, pos, len);
        self.p.as_mut().unwrap().saved_pos = pos;
    }

    pub fn close_player(&mut self) {
        self.keep_pos();
        let back = self.p.take().and_then(|p| p.return_to);
        self.play_timer.stop();
        self.wake_timer.stop();
        self.ui().global::<Events>().invoke_player_action("close".into(), SharedString::new());
        self.ui().global::<Vm>().set_player(PlayerVM::default());
        self.reg.borrow_mut().set_alive("player", HashSet::new());
        self.reg.borrow_mut().set_alive("ppanel", HashSet::new());
        // redraw the screen underneath so its bars and Resume buttons show the new
        // position, keeping its scroll positions
        self.render_screen(false);
        if !self.focus_act(back.as_deref()) {
            self.focus_default();
        }
    }

    /// The controls hide after 4 seconds of playing; any key or mouse move brings them back.
    fn wake(&mut self, focus: bool) {
        let Some(p) = &mut self.p else { return };
        let was = p.ui;
        p.ui = true;
        if !was {
            self.push_player_vm();
        }
        self.post_later(4000, &self.wake_timer, || Ev::Wake, TimerMode::SingleShot);
        if !was && focus {
            self.focus_default();
        }
    }

    /// A headphone or keyboard media button (Windows' media controls; not in the mockup):
    /// play and pause as the on-screen button, next / previous channel on live TV, the next
    /// episode on a series; the controls come back. Nothing outside the player.
    pub fn media_button(&mut self, b: &str) {
        let Some(p) = &self.p else { return };
        let (kind, paused) = (Self::kind_of(&p.id), p.paused);
        if p.error {
            return;
        }
        self.wake(false);
        match b {
            "play" | "pause" | "playpause" if kind == Kind::Live => self.toast("Live channels cannot be paused"),
            "play" if paused => self.player_act("toggle"),
            "pause" if !paused => self.player_act("toggle"),
            "playpause" => self.player_act("toggle"),
            "next" if kind == Kind::Live => self.player_act("next"),
            "previous" if kind == Kind::Live => self.player_act("prev"),
            "next" if kind == Kind::Series => self.player_act("nextep"),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ touch (src/touch.rs)
    /// A finger is what works the screens now, or no longer: the look follows (`Nav.touch`).
    pub fn set_touch(&mut self, on: bool) {
        if self.touch == on {
            return;
        }
        self.touch = on;
        if on {
            self.keys_mode = false;
        }
        let ui = self.ui();
        let nav = ui.global::<Nav>();
        nav.set_touch(on);
        nav.set_lift(0.0);
        self.preview_hint();
    }

    /// The finger moved a scrolling area by `d` stage pixels; false when it was at its end.
    pub(crate) fn touch_scroll(&mut self, zid: &str, d: f32) -> bool {
        let moved = self.reg.borrow_mut().wheel(zid, d);
        if moved {
            self.scrolled();
        }
        moved
    }

    /// Live TV: a tap on this channel only shows it in the preview, for there is one and it
    /// shows another channel.
    pub(crate) fn tap_previews(&self, id: &str) -> bool {
        // (the preview is left out when less than 400 is left for it: live.slint `pv-w`)
        self.stage_w() >= 1680.0 && self.preview_id.as_deref() != Some(id)
    }

    /// A tap on the video. The controls wait a moment to show or hide: a second tap jumps 10
    /// seconds, back on the left half and forward on the right (nothing on live TV).
    fn video_tap(&mut self, x: f32) {
        let Some(p) = &self.p else { return };
        if p.error || p.panel.is_some() {
            return;
        }
        if !self.tap_timer.running() {
            return self.post_later(300, &self.tap_timer, || Ev::VideoTapAlone, TimerMode::SingleShot);
        }
        self.tap_timer.stop();
        let (pos, ui) = (p.pos, p.ui);
        if Self::kind_of(&p.id) == Kind::Live {
            return;
        }
        if ui {
            self.wake(false);
        }
        let fwd = x > self.stage_w() / 2.0;
        self.seek_to(pos + if fwd { 10 } else { -10 }, if fwd { "+10s" } else { "−10s" });
    }

    fn toggle_controls(&mut self) {
        let Some(p) = &self.p else { return };
        if p.error || p.panel.is_some() {
            return;
        }
        if p.ui { self.hide_controls() } else { self.wake(false) }
    }

    /// A click on the video: play or pause (once for a double click), the keys go to the
    /// video and the controls hide.
    fn video_click(&mut self) {
        let Some(p) = &self.p else { return };
        if p.error || p.panel.is_some() {
            return;
        }
        if self.click_guard.running() {
            self.click_guard.stop();
            return;
        }
        // Windows' standard double-click time
        self.click_guard.start(TimerMode::SingleShot, Duration::from_millis(500), || {});
        if Self::kind_of(&p.id) == Kind::Live {
            self.toast("Live channels cannot be paused");
        } else {
            self.player_act("toggle");
        }
        let p = self.p.as_mut().unwrap();
        p.video_mode = true;
        p.ui = false;
        self.wake_timer.stop();
        self.push_player_vm();
        if matches!(scope_of(&self.focused), "player") {
            self.blur();
        }
    }

    pub fn hide_controls(&mut self) {
        let Some(p) = &mut self.p else { return };
        if p.panel.is_none() && !p.paused && !p.error {
            p.ui = false;
            self.push_player_vm();
            if scope_of(&self.focused) == "player" {
                self.blur();
            }
        }
    }

    fn play_tick(&mut self) {
        let Some(p) = &mut self.p else { return self.play_timer.stop() };
        if Self::kind_of(&p.id) == Kind::Live || p.paused || p.error {
            return;
        }
        p.pos = (p.pos + 1).min(p.len);
        if p.pos >= p.len {
            p.paused = true;
            self.keep_pos();
            self.wake(false);
            self.redraw_player();
            return;
        }
        if self.offer_changed() {
            return;
        }
        let pos = self.p.as_ref().unwrap().pos;
        self.push_player_vm();
        if pos % 5 == 0 {
            self.keep_pos();
        }
    }

    /// After the position moved: skip the intro when "Skip intro automatically" is on, or
    /// redraw when a Skip button appears or goes away. True when it redrew.
    fn offer_changed(&mut self) -> bool {
        let o = self.skip_offer(self.p.as_ref().unwrap());
        if let Some(o) = &o {
            if o.intro && self.lib.setting("autoskip") == "On" {
                let to = o.to;
                self.ui().global::<Events>().invoke_player_action("skip".into(), SharedString::new());
                self.seek_to(to, "Intro skipped");
                return true;
            }
        }
        let label = o.map(|o| o.label).unwrap_or("");
        if label != self.p.as_ref().unwrap().offer {
            self.redraw_player();
            return true;
        }
        false
    }

    // ---------------------------------------------------------- the real player (app)

    /// The player's position and length in seconds.
    pub fn player_time(&mut self, pos: f64, len: f64) {
        let Some(p) = &mut self.p else { return };
        if Self::kind_of(&p.id) == Kind::Live || p.error {
            return;
        }
        if len > 0.0 {
            p.len = len.round() as i64;
        }
        p.pos = (pos.max(0.0) as i64).min(p.len.max(0));
        if self.offer_changed() {
            return;
        }
        self.push_player_vm();
        let p = self.p.as_ref().unwrap();
        if !p.paused && (p.pos - p.saved_pos).abs() >= 5 {
            self.keep_pos();
        }
    }

    /// The player paused or went on playing (also when mpv did it by itself).
    pub fn player_paused(&mut self, paused: bool) {
        let Some(p) = &mut self.p else { return };
        if p.paused == paused || Self::kind_of(&p.id) == Kind::Live {
            return;
        }
        p.paused = paused;
        if paused {
            self.keep_pos();
        }
        self.wake(false);
        self.redraw_player();
    }

    /// The movie or episode played to its end.
    pub fn player_ended(&mut self) {
        let Some(p) = &mut self.p else { return };
        if Self::kind_of(&p.id) == Kind::Live {
            return;
        }
        p.pos = p.len;
        p.paused = true;
        self.keep_pos();
        self.wake(false);
        self.redraw_player();
    }

    /// The tracks the stream has: audio names, and subtitle names with "Off" first.
    pub fn set_tracks(&mut self, audio: Vec<String>, subs: Vec<String>, audio_now: String, subs_now: String) {
        let Some(p) = &mut self.p else { return };
        p.audio_opts = audio;
        p.subs_opts = subs;
        p.audio = audio_now;
        p.subs = subs_now;
        if p.panel.as_deref() == Some("tracks") {
            let keep = self.focused.clone();
            self.render_player();
            if self.reg.borrow().is_alive(&keep) {
                self.set_focus(&keep);
            } else {
                self.focus_default();
            }
        }
    }

    /// The position key of what plays now ("m3", "s1:2:5", "st4"), if anything.
    pub fn playing(&self) -> Option<String> {
        let p = self.p.as_ref()?;
        Some(if Self::kind_of(&p.id) == Kind::Series { format!("{}:{}:{}", p.id, p.se, p.ep) } else { p.id.clone() })
    }

    /// The channel version playing now (its label), if a channel plays.
    /// The level and mute state the player's volume bar shows (80%, sound on, when nothing
    /// plays): a new channel or episode starts with them.
    pub fn player_sound(&self) -> (u32, bool) {
        self.p.as_ref().map(|p| (p.vol.clamp(0, 100) as u32, p.muted)).unwrap_or((80, false))
    }

    pub fn playing_version(&self) -> Option<String> {
        let p = self.p.as_ref()?;
        let v = self.versions_of(&p.id);
        if v.is_empty() {
            return None;
        }
        Some(p.quality.clone().unwrap_or_else(|| v[0].clone()))
    }

    // ---------------------------------------------------------- data from the app

    /// A new catalogue. `moved`: it is the open provider's, refreshed: what is on screen stays
    /// on the same titles, and the pictures that did not change stay loaded. (Never while
    /// something plays: the app waits for the player to close.)
    pub fn set_catalogue(&mut self, cat: Catalogue, moved: Option<Moved>) {
        self.waiting = None;
        let Some(mv) = moved else {
            self.cat = cat;
            self.tiles.borrow_mut().clear();
            self.full_wanted.borrow_mut().clear();
            self.stills.clear();
            self.catalogue_replaced();
            if self.screen == "detail" && self.param.as_deref().and_then(|id| self.find(id)).is_none() {
                self.hist.clear();
                self.screen = "home".into();
                self.param = None;
            }
            self.hist.retain(|h| h.screen != "detail");
            self.redraw_after_data();
            return;
        };
        // where the lists stand: the highlighted title (or the first in view) of each
        let here = self.list_anchor(&self.screen, &act_of(&self.focused).to_string(), None);
        let back: Vec<Option<(String, usize)>> = self.hist.iter().map(|h| self.list_anchor(&h.screen, h.focus.as_deref().unwrap_or(""), Some(&h.offsets))).collect();
        let old = std::mem::replace(&mut self.cat, cat);
        // the pictures
        {
            let mut tiles = self.tiles.borrow_mut();
            let mut full = self.full_wanted.borrow_mut();
            let (was, wanted) = (std::mem::take(&mut *tiles), std::mem::take(&mut *full));
            for (new, o) in &mv.slots {
                if let Some(t) = was.get(o) {
                    tiles.insert(*new, t.clone());
                }
                if wanted.contains(o) {
                    full.insert(*new);
                }
                if let (Some(to), Some(img)) = (self.cat.posters.get_mut(*new), old.posters.get(*o)) {
                    *to = img.clone();
                }
            }
        }
        self.stills = std::mem::take(&mut self.stills).into_iter().filter_map(|(k, v)| mv.key(&k).map(|k| (k, v))).collect();
        // the episode lists read so far (the app asks again for the one on screen)
        for t in old.series.iter().filter(|t| !t.seasons.is_empty()) {
            let Some(id) = (mv.id)(&t.id) else { continue };
            if let Some(n) = self.cat.series.iter_mut().find(|x| x.id == id) {
                n.seasons = t.seasons.clone();
                if let Some(names) = old.episode_names.get(&t.id) {
                    self.cat.episode_names.insert(id, names.clone());
                }
            }
        }
        drop(old);
        self.catalogue_replaced();
        self.preview_id = self.preview_id.take().and_then(|id| (mv.id)(&id));
        // the screens behind
        let hist = std::mem::take(&mut self.hist);
        for (mut h, anchor) in hist.into_iter().zip(back) {
            if h.screen == "detail" {
                match h.param.as_deref().and_then(|id| (mv.id)(id)) {
                    Some(id) => h.param = Some(id),
                    None => continue,
                }
            }
            h.focus = h.focus.and_then(|a| mv.act(&a));
            if let Some((zid, by, _)) = anchor.and_then(|a| self.list_shift(&h.screen, a, &mv)) {
                if let Some(o) = h.offsets.iter_mut().find(|o| o.0 == zid) {
                    o.1 = (o.1 + by).max(0.0);
                }
            }
            self.hist.push(h);
        }
        // the open title is gone: back to its list
        if self.screen == "detail" {
            let was = self.param.take().unwrap_or_default();
            self.param = (mv.id)(&was);
            if self.param.is_none() {
                let list = if was.starts_with('m') { "movies" } else { "series" };
                self.hist.retain(|h| h.screen != list);
                self.go(list, None, false);
                return;
            }
        }
        // the dialog asks about a title: closed when that is gone
        if let Some((key, title, fid)) = self.forget.take() {
            match mv.key(&key) {
                Some(k) => self.forget = Some((k, title, mv.fid(&fid).unwrap_or(fid))),
                None => self.ui().global::<Vm>().set_forget_show(false),
            }
        }
        // this screen: the highlighted title stays where it is
        let gone = here.as_ref().is_some_and(|(id, _)| (mv.id)(id).is_none());
        let shift = here.and_then(|a| self.list_shift(&self.screen, a, &mv));
        let focus = mv.fid(&self.focused);
        if let Some((zid, by, id)) = shift {
            let off = self.reg.borrow().offset(zid);
            self.reg.borrow_mut().offsets.insert(zid.into(), (off + by).max(0.0));
            self.focused = match focus {
                Some(f) => f,
                // it is gone: the one now in its place
                None if gone && zid == "live/list" => format!("live/play:{id}"),
                None => format!("lib/detail:{id}"),
            };
            if self.p.is_some() {
                return;
            }
            self.render_screen(false);
            let a = act_of(&self.focused).to_string();
            if !self.focus_act_still(Some(&a)) {
                self.focus_default();
            }
            self.scrolled();
            return;
        }
        self.focused = focus.unwrap_or_default();
        self.redraw_after_data();
        // a tile that moved says so on the next frame: it is scrolled into view then
        if !matches!(self.screen.as_str(), "live" | "movies" | "series") {
            self.reg.borrow_mut().pending_scroll = Some(self.focused.clone()).filter(|f| !f.is_empty());
        }
    }

    /// What was worked out from the catalogue before.
    fn catalogue_replaced(&mut self) {
        self.no_pic.borrow_mut().clear();
        self.facets_cache.borrow_mut().clear();
        self.values_cache.borrow_mut().clear();
        self.hits = None;
    }

    /// In a long list (Live TV, Movies, Series): the title that should stay where it is, and
    /// its place in the list: the highlighted one when it is in view, else the first in view
    /// once scrolled. `offsets`: the scroll places of a screen that was left.
    fn list_anchor(&self, screen: &str, focus: &str, offsets: Option<&Vec<(String, f32)>>) -> Option<(String, usize)> {
        let (zid, pitch, cols, list) = self.long_list(screen)?;
        let off = match offsets {
            Some(o) => o.iter().find(|x| x.0 == zid).map(|x| x.1).unwrap_or(0.0),
            None => self.reg.borrow().offset(zid),
        };
        let h = self.ui().global::<Nav>().get_stage_h();
        let id = focus.split(':').nth(1).unwrap_or("");
        let row = |n: usize| (n / cols) as f32 * pitch;
        if let Some(n) = list.iter().position(|x| x == id).filter(|n| row(*n) + pitch > off && row(*n) < off + h) {
            return Some((id.to_string(), n));
        }
        let n = (off / pitch).floor() as usize * cols;
        (off > 0.0).then(|| list.get(n).map(|id| (id.clone(), n))).flatten()
    }

    /// How far the list scrolls so that title stays put in the new catalogue, and its id now
    /// (the title in its place when it is gone): (the area, how far, id).
    fn list_shift(&self, screen: &str, (id, was): (String, usize), mv: &Moved) -> Option<(&'static str, f32, String)> {
        let (zid, pitch, cols, list) = self.long_list(screen)?;
        let now = (mv.id)(&id).and_then(|id| list.iter().position(|x| *x == id)).unwrap_or(was).min(list.len().checked_sub(1)?);
        Some((zid, ((now / cols) as f32 - (was / cols) as f32) * pitch, list[now].clone()))
    }

    /// (scrolling area, row height, titles in a row, the ids listed) of a long list's screen.
    fn long_list(&self, screen: &str) -> Option<(&'static str, f32, usize, Vec<String>)> {
        Some(match screen {
            "live" if self.live_cat != "Matches" => ("live/list", Self::LIVE_PITCH, 1, self.live_filtered().into_iter().map(|i| self.cat.stations[i].id.clone()).collect()),
            "movies" | "series" => {
                let all = if screen == "movies" { &self.cat.movies } else { &self.cat.series };
                ("lib/grid", Self::LIB_PITCH, self.poster_cols(), self.lib_filtered(screen).into_iter().map(|i| all[i].id.clone()).collect())
            }
            _ => return None,
        })
    }

    /// A refresh found the same catalogue: only Home's rows for the day can differ.
    pub fn catalogue_unchanged(&mut self, day: i64) {
        if self.cat.day != day {
            self.cat.day = day;
            self.cat.home_rows = crate::sample::home_rows(day);
            if self.screen == "home" {
                self.redraw_after_data();
            }
        }
    }

    /// Puts the focus on the control with this act (tests).
    pub fn focus_on(&mut self, act: &str) -> bool {
        self.focus_act(Some(act))
    }
    /// Is this position's left-off picture loaded? (tests)
    pub fn has_still(&self, key: &str) -> bool {
        self.stills.contains_key(key)
    }

    /// The title whose page is open.
    pub fn open_page(&self) -> Option<&str> {
        self.param.as_deref().filter(|_| self.screen == "detail")
    }

    /// Years, countries, languages, genres and IMDb ratings were found for the titles, in the
    /// catalogue's order. On a list the badges show at once and nothing moves; the rest is
    /// taken in when the viewer goes on.
    pub fn set_details(&mut self, movies: Looked, series: Looked) {
        if movies.len() != self.cat.movies.len() || series.len() != self.cat.series.len() {
            return;
        }
        self.waiting = Some(Waiting { screen: self.screen.clone(), param: self.param.clone(), movies, series });
        if self.f.is_some() || !matches!(self.screen.as_str(), "home" | "movies" | "series" | "mylist" | "search") {
            self.take_waiting();
        }
        self.redraw_after_data();
    }

    fn take_waiting(&mut self) {
        let Some(w) = self.waiting.take() else { return };
        for (list, looked) in [(&mut self.cat.movies, w.movies), (&mut self.cat.series, w.series)] {
            for (t, (tags, imdb)) in list.iter_mut().zip(looked) {
                (t.t, t.imdb) = (tags, imdb);
            }
        }
        self.facets_cache.borrow_mut().clear();
        self.values_cache.borrow_mut().clear();
    }

    /// Poster pictures arrived: (index into `Catalogue::posters`, picture).
    /// (index into `Catalogue::posters`, picture, the tiles' copy with round corners).
    pub fn set_posters(&mut self, pics: Vec<(usize, Image, Option<Image>)>) {
        let arrived: HashSet<usize> = pics.iter().map(|(i, _, _)| *i).collect();
        for (i, img, tile) in pics {
            if let Some(slot) = self.cat.posters.get_mut(i) {
                // the full poster only where it is shown, or without a tiles' copy
                if tile.is_none() || self.full_wanted.borrow().contains(&i) {
                    *slot = img;
                }
                if let Some(t) = tile {
                    self.tile_clock.set(self.tile_clock.get() + 1);
                    self.tiles.borrow_mut().insert(i, (t, self.tile_clock.get()));
                }
            }
        }
        self.free_tiles();
        // Live TV shows no posters: nothing to draw again (2026-12-21: it drew its whole
        // channel list again for every batch)
        if self.screen == "live" {
            return;
        }
        // Search: only the result rows still waiting for a poster change
        if self.screen == "search" && self.p.is_none() {
            use slint::Model;
            let results = self.ui().global::<Vm>().get_results();
            for r in 0..results.row_count() {
                let Some(mut row) = results.row_data(r) else { continue };
                if row.kind != 1 || row.dot == 0 || row.has_pic {
                    continue;
                }
                // a movie or series row's poster, a channel row's logo
                let act = act_of(&row.fid).to_string();
                let slot = match act.strip_prefix("detail:") {
                    Some(id) => self.find(id).and_then(|it| it.poster),
                    None => act.strip_prefix("play:").and_then(|id| self.station(id)).and_then(|st| st.poster),
                };
                let pic = slot.and_then(|i| self.cat.posters.get(i)).filter(|img| img.size().width > 0).cloned();
                if let Some(pic) = pic {
                    row.pic = pic;
                    row.has_pic = true;
                    results.set_row_data(r, row);
                }
            }
            return;
        }
        // Movies, Series, My list and Home: only the tiles still waiting for one of these
        // posters change (2026-12-21: drawing the whole screen again for each batch made
        // scrolling stutter)
        if matches!(self.screen.as_str(), "movies" | "series" | "mylist" | "home") && self.p.is_none() {
            if self.fill_posters(&arrived) {
                return;
            }
        }
        self.redraw_after_data();
    }

    /// Puts arrived posters (their slots) into the tiles on screen that wait for them.
    /// False when Home has a tile that is not a poster tile waiting for one (Continue
    /// watching falls back on the poster): then the screen is drawn again.
    fn fill_posters(&self, arrived: &HashSet<usize>) -> bool {
        use slint::Model;
        // the titles drawn without a picture whose poster arrived, by id
        let mut slot_of: HashMap<String, usize> = HashMap::new();
        self.no_pic.borrow_mut().retain(|id, i| {
            let here = arrived.contains(i);
            if here {
                slot_of.insert(id.clone(), *i);
            }
            !here
        });
        if slot_of.is_empty() {
            return true;
        }
        let pic = |id: &str| slot_of.get(id).and_then(|i| self.cat.posters.get(*i)).filter(|img| img.size().width > 0).cloned();
        let tile = |id: &str| slot_of.get(id).and_then(|i| self.tile_copy(*i));
        let fill = |m: &ModelRc<PosterVM>| {
            for r in 0..m.row_count() {
                let Some(mut p) = m.row_data(r) else { continue };
                if p.has_poster {
                    continue;
                }
                let t = tile(&p.id);
                p.rounded = t.is_some();
                if let Some(img) = t.or_else(|| pic(&p.id)) {
                    p.poster = img;
                    p.has_poster = true;
                    m.set_row_data(r, p);
                }
            }
        };
        let ui = self.ui();
        let vm = ui.global::<Vm>();
        if self.screen == "home" {
            let rows = vm.get_rows();
            for r in 0..rows.row_count() {
                let Some(row) = rows.row_data(r) else { continue };
                fill(&row.posters);
                for w in 0..row.wides.row_count() {
                    if row.wides.row_data(w).is_some_and(|x| !x.has_still && slot_of.contains_key(x.id.as_str())) {
                        return false;
                    }
                }
            }
            let mut hero = vm.get_hero();
            if !hero.has_poster {
                let id = act_of(&hero.play_fid).strip_prefix("play:").unwrap_or("").to_string();
                if let Some(img) = pic(&id) {
                    hero.poster = img;
                    hero.has_poster = true;
                    vm.set_hero(hero);
                }
            }
        } else {
            let rows = vm.get_lib_rows();
            for r in 0..rows.row_count() {
                if let Some(row) = rows.row_data(r) {
                    fill(&row.items);
                }
            }
        }
        true
    }

    /// Left-off pictures arrived: (position key, picture).
    pub fn set_stills(&mut self, pics: Vec<(String, Image)>) {
        for (k, img) in pics {
            self.tile_clock.set(self.tile_clock.get() + 1);
            self.stills.insert(k, (img, std::cell::Cell::new(self.tile_clock.get())));
        }
        self.redraw_after_data();
    }

    /// The seasons of a series: episodes per season, and episode names (may be empty).
    pub fn set_episodes(&mut self, id: &str, seasons: Vec<u32>, names: Vec<Vec<String>>) {
        let Some(it) = self.cat.series.iter_mut().find(|x| x.id == id) else { return };
        it.seasons = seasons;
        self.cat.episode_names.insert(id.to_string(), names);
        if self.screen == "detail" && self.param.as_deref() == Some(id) && self.p.is_none() {
            let n = self.find(id).map(|it| it.seasons.len() as u32).unwrap_or(0);
            if self.season > n {
                self.season = 1;
            }
            self.rerender_screen();
        }
    }

    /// Redraw the screen for new data, unless the player covers it (closing redraws it).
    fn redraw_after_data(&mut self) {
        if self.p.is_some() || BARE.contains(&self.screen.as_str()) {
            return;
        }
        self.rerender_screen();
    }

    /// First sync progress: each row's state (channels, movies, series, reading names and
    /// tags). The lists download at the same time, so several rows can move at once.
    pub fn sync_progress(&mut self, rows: [SyncRow; 4]) {
        self.sync_state = rows;
        if self.screen == "sync" {
            let rows = self.sync_rows();
            self.ui().global::<Vm>().set_sync_rows(model(rows));
        }
    }

    /// The sync finished: Home.
    pub fn sync_finished(&mut self) {
        if self.screen == "sync" {
            self.hist.clear();
            self.go("home", None, false);
        }
    }

    /// The account screen's Sign in or Create account: checked here, then handed to the app
    /// (the password is emptied from the screen at once).
    fn account_submit(&mut self, create: bool) {
        if self.account_busy {
            return;
        }
        let ui = self.ui();
        let api = ui.global::<Api>();
        let email = api.get_account_email().trim().to_string();
        let password = api.get_account_password().to_string();
        if let Some(msg) = iptviewer_core::cloud::check(&email, &password) {
            let field = if msg == iptviewer_core::cloud::MSG_WEAK { "account/ac-pass" } else { "account/ac-email" };
            self.account_say(msg, false);
            self.set_focus(field);
            return;
        }
        self.account_say("", false);
        ui.global::<Events>().invoke_account_sign_in(ss(&email), ss(&password), create);
        drop(password);
        api.set_account_password(SharedString::new());
        if self.real {
            self.account_busy = true;
            ui.global::<Vm>().set_account_busy(true);
        } else {
            self.account_signed_in(&email);
        }
    }

    /// Opening or leaving the account screen: no password, message or wait carried over.
    fn account_reset_form(&mut self) {
        self.account_busy = false;
        let ui = self.ui();
        ui.global::<Api>().set_account_password(SharedString::new());
        let vm = ui.global::<Vm>();
        vm.set_account_message(SharedString::new());
        vm.set_account_message_ok(false);
        vm.set_account_busy(false);
    }

    /// The line under the account screen's fields: an error, or (`ok`) what happened.
    fn account_say(&mut self, msg: &str, ok: bool) {
        let ui = self.ui();
        let vm = ui.global::<Vm>();
        vm.set_account_message(ss(msg));
        vm.set_account_message_ok(ok);
    }

    /// Signed in to the IPTViewer account: back to Settings, which shows it.
    pub fn account_signed_in(&mut self, email: &str) {
        self.account_busy = false;
        self.facts.sync_email = Some(email.to_string());
        if self.screen == "account" {
            self.back();
        } else if self.screen == "settings" {
            self.rerender_screen();
        }
        self.toast("Signed in. Your lists will sync.");
    }

    /// The account service refused (or could not be reached): the line says why.
    pub fn account_failed(&mut self, msg: &str) {
        self.account_busy = false;
        if self.screen == "account" {
            self.ui().global::<Vm>().set_account_busy(false);
            self.account_say(msg, false);
        }
    }

    /// Something the account service did (the reset email is on its way).
    pub fn account_note(&mut self, msg: &str) {
        if self.screen == "account" {
            self.account_say(msg, true);
        }
    }

    /// The account check refused the login: back to Sign in with the error line.
    pub fn login_failed(&mut self, msg: &str) {
        self.hist.clear();
        self.go("login", None, false);
        self.ui().global::<Vm>().set_login_error(ss(msg));
    }

    /// The provider says the account has ended.
    pub fn account_expired(&mut self, sentence: &str) {
        self.facts.expired = Some(sentence.to_string());
        self.hist.clear();
        self.go("expired", None, false);
    }

    /// Lines only the app knows (account, last synced, …). Redraws Settings if it shows.
    pub fn set_facts(&mut self, f: Facts) {
        let notice = f.update_ready != self.facts.update_ready;
        self.facts = f;
        self.ui().global::<Vm>().set_offline_text(ss(self.offline_text()));
        if self.screen == "settings" || (notice && self.screen == "home") {
            self.rerender_screen();
        }
    }

    /// The real time, in minutes since midnight.
    pub fn set_now(&mut self, minutes: i32) {
        self.now_min = minutes;
    }

    /// Let the sample clock run `secs` seconds (pictures and tests have no real clock).
    pub fn advance(&mut self, secs: u32) {
        for _ in 0..secs {
            self.play_tick();
        }
    }

    /// The versions the viewer can choose between: a channel's variants, or a movie's
    /// qualities (the provider lists the same film more than once). One or none: no choice.
    fn versions_of(&self, id: &str) -> Vec<String> {
        match Self::kind_of(id) {
            Kind::Live => self.station(id).map(|s| s.variants.clone()).unwrap_or_default(),
            Kind::Movie => self.find(id).map(|it| it.t.get("Quality").to_vec()).unwrap_or_default(),
            Kind::Series => vec![],
        }
    }

    fn redraw_player(&mut self) {
        // (while the keys work the video no control takes the focus)
        let ui_on = self.p.as_ref().is_some_and(|p| p.ui && !p.video_mode);
        if ui_on {
            let keep = self.focused.clone();
            let a = act_of(&keep).to_string();
            self.render_player();
            if self.reg.borrow().is_alive(&keep) {
                self.set_focus(&keep);
            } else if !self.focus_act(Some(&a)) {
                self.focus_default();
            }
        } else {
            self.render_player();
        }
    }

    /// The mouse let go of the time bar at `fraction` (0..1) of its width.
    pub fn seek_fraction(&mut self, fraction: f32) {
        let Some(p) = &self.p else { return };
        if Self::kind_of(&p.id) == Kind::Live || p.len <= 0 {
            return;
        }
        let pos = (fraction.clamp(0.0, 1.0) * p.len as f32).round() as i64;
        self.wake(false);
        self.seek_to(pos, "");
    }

    /// The mouse pressed or dragged on the volume bar at `fraction` (0..1) of its width.
    pub fn volume_fraction(&mut self, fraction: f32) {
        if self.p.is_none() {
            return;
        }
        self.wake(false);
        self.set_volume((fraction.clamp(0.0, 1.0) * 100.0).round() as i32);
    }

    /// Sets the volume (0..=100; it also unmutes) and redraws the bar; returns the level.
    fn set_volume(&mut self, v: i32) -> i32 {
        let Some(p) = &mut self.p else { return 0 };
        let v = v.clamp(0, 100);
        let changed = p.vol != v || p.muted;
        p.vol = v;
        p.muted = false;
        if changed {
            self.ui().global::<Events>().invoke_player_action("volume".into(), ss(v.to_string()));
            self.push_player_vm();
        }
        v
    }

    /// The mute button and the M key: mute, or go back to the level it had. Unmuting at 0%
    /// goes to 50%, so the sound comes back.
    fn toggle_mute(&mut self) {
        let Some(p) = &mut self.p else { return };
        if p.muted || p.vol == 0 {
            let v = if p.vol == 0 { 50 } else { p.vol };
            self.set_volume(v);
            self.toast(&format!("Sound on · {v}%"));
        } else {
            p.muted = true;
            self.ui().global::<Events>().invoke_player_action("mute".into(), ss("on"));
            self.push_player_vm();
            self.toast("Muted");
        }
    }

    fn seek_to(&mut self, pos: i64, label: &str) {
        let Some(p) = &mut self.p else { return };
        p.pos = pos.clamp(0, (p.len - 1).max(0));
        let (ui, pos) = (p.ui, p.pos);
        self.keep_pos();
        self.ui().global::<Events>().invoke_player_action("seek-to".into(), ss(pos.to_string()));
        self.redraw_player();
        if !ui {
            self.toast(&if label.is_empty() { fmt(pos) } else { format!("{label} · {}", fmt(pos)) });
        }
    }

    /// The labels and look of the player, from P (renderPlayer without the panels).
    fn push_player_vm(&mut self) {
        let Some(p) = &self.p else { return };
        let k = Self::kind_of(&p.id);
        let mut v = PlayerVM { show: true, ui: p.ui, dim: p.panel.is_some(), error: p.error, panel: if p.panel.is_some() { 1 } else { 0 }, ..Default::default() };
        if k == Kind::Live {
            let st = self.station(&p.id).unwrap();
            v.color = col(st.color);
            v.video_title = ss(&st.name);
            v.live = true;
            // there is no guide: the channel's name is the title, with no programme bar
            v.kicker = ss(format!("{} · {} · {}", st.num, st.cat, p.quality.clone().unwrap_or(st.variants[0].clone())));
            v.title = ss(&st.name);
            v.error_meta = ss(error_meta(&st.name, &p.error_why));
        } else {
            let it = self.find(&p.id).unwrap();
            v.color = col(it.color);
            v.video_title = ss(&it.title);
            v.kicker = ss(if k == Kind::Movie { meta_line(it) } else { format!("{} · Season {} · Episode {}", it.title, p.se, p.ep) });
            v.title = ss(if k == Kind::Movie { it.title.clone() } else { format!("Episode {}", p.ep) });
            v.time_left = ss(fmt(p.pos));
            v.time_right = ss(fmt(p.len));
            v.pct = if p.len > 0 { p.pos as f32 / p.len as f32 * 100.0 } else { 0.0 };
            v.len = p.len as f32;
            v.seek_fid = SEEK_FID.into();
            v.error_meta = ss(error_meta(&it.title, &p.error_why));
        }
        v.error_why = ss(&p.error_why);
        v.mute_fid = MUTE_FID.into();
        v.vol_fid = VOL_FID.into();
        v.vol = p.vol as f32;
        v.muted = p.muted;
        v.flash = p.flash;
        v.flash_paused = p.paused;
        let offer = if k == Kind::Live { None } else { self.skip_offer(p) };
        if let Some(o) = &offer {
            v.skip_fid = SKIP_FID.into();
            v.skip_label = o.label.into();
            v.skip_next_icon = !o.intro && !o.last;
        }
        let label = offer.map(|o| o.label.to_string()).unwrap_or_default();
        self.p.as_mut().unwrap().offer = label;
        self.ui().global::<Vm>().set_player(v);
    }

    pub fn render_player(&mut self) {
        let Some(p) = &self.p else { return };
        let k = Self::kind_of(&p.id);
        let mut al = Alive::default();
        let b = |al: &mut Alive, act: &str, label: &str, icon: i32, after: bool| PBtnVM { fid: al.id("player", act, ""), label: ss(label), icon, icon_after: after, icon_only: false };
        // seek and play/pause are squares with the icon alone (2026-12-18)
        let sq = |al: &mut Alive, act: &str, label: &str, icon: i32| PBtnVM { icon_only: true, ..b(al, act, label, icon, false) };
        let mut buttons = vec![];
        let auto;
        // two groups (2026-12-15): these on the left, Settings alone at the right end
        if k == Kind::Live {
            let st = self.station(&p.id).unwrap();
            buttons.push(b(&mut al, "pl:prev", "Previous channel", ICON_PREV, false));
            buttons.push(b(&mut al, "pl:panel:channels", "Channels", ICON_LIST, false));
            buttons.push(b(&mut al, "pl:next", "Next channel", ICON_NEXT, true));
            if st.variants.len() > 1 {
                buttons.push(b(&mut al, "pl:panel:quality", "Quality", ICON_LAYERS, false));
            }
            buttons.push(b(&mut al, "pl:fav", if st.fav { "Favourite" } else { "Add to favourites" }, if st.fav { ICON_STAR_ON } else { ICON_STAR }, false));
            auto = "player/pl:panel:channels".to_string();
        } else {
            buttons.push(sq(&mut al, "pl:seek:-10", "−10s", ICON_REWIND10));
            buttons.push(sq(&mut al, "pl:toggle", if p.paused { "Play" } else { "Pause" }, if p.paused { ICON_PLAY } else { ICON_PAUSE }));
            buttons.push(sq(&mut al, "pl:seek:10", "+10s", ICON_FORWARD10));
            if self.versions_of(&p.id).len() > 1 {
                buttons.push(b(&mut al, "pl:panel:quality", "Quality", ICON_LAYERS, false));
            }
            if k == Kind::Series {
                buttons.push(b(&mut al, "pl:panel:episodes", "Episodes", ICON_LIST, false));
                buttons.push(b(&mut al, "pl:nextep", "Next episode", ICON_NEXT, true));
            }
            al.add(SEEK_FID);
            auto = "player/pl:toggle".to_string();
        }
        al.add(MUTE_FID);
        al.add(VOL_FID);
        al.add(SETTINGS_FID);
        al.add("player/back");
        al.add("player/pl:skip");
        // the stream error state replaces the controls
        let mut err = vec![];
        if p.error {
            err.push(b(&mut al, "pl:retry", "Try again", ICON_NONE, false));
            if k == Kind::Live && self.station(&p.id).unwrap().variants.len() > 1 {
                err.push(b(&mut al, "pl:otherversion", "Try another version", ICON_NONE, false));
            }
            err.push(b(&mut al, "back", "Back", ICON_NONE, false));
            for x in err.iter_mut().skip(1).filter(|x| x.label == "Back") {
                x.fid = al.id("player", "back", "2");
            }
            self.auto_player = Some("player/pl:retry".into());
        } else {
            self.auto_player = Some(auto);
        }
        // panels
        let mut items = vec![];
        let keys: Vec<KeyHelpVM> = vec![];
        let mut title = String::new();
        let mut auto_panel = None;
        match p.panel.as_deref() {
            Some("channels") => {
                let st = self.station(&p.id).unwrap();
                title = st.cat.clone();
                for s in self.stations_in(&st.cat) {
                    let fid = al.id("ppanel", &format!("pl:ch:{}", s.id), "");
                    if s.id == st.id {
                        auto_panel = Some(fid.to_string());
                    }
                    items.push(ResVM { kind: 1, fid, num: ss(s.num.to_string()), title: ss(&s.name), on: s.id == st.id, ..Default::default() });
                }
            }
            // Settings: Audio and subtitles, and the skip marks (movies and episodes)
            Some("settings") => {
                title = "Settings".into();
                let mut opt = |al: &mut Alive, act: &str, label: &str| {
                    let fid = al.id("ppanel", act, "");
                    items.push(ResVM { kind: 1, fid, title: ss(label), ..Default::default() });
                };
                opt(&mut al, "pl:panel:tracks", "Audio and subtitles");
                if k != Kind::Live {
                    if k == Kind::Series {
                        opt(&mut al, "pl:mark:intro", if p.mark_start.is_none() { "Mark intro" } else { "Mark intro end" });
                    }
                    opt(&mut al, "pl:mark:outro", "Mark outro");
                    if self.lib.has_marks(&p.id) {
                        opt(&mut al, "pl:mark:clear", "Clear marks");
                    }
                }
                auto_panel = Some("ppanel/pl:panel:tracks".to_string());
            }
            // Episodes: the season playing first, then the others under their own headings
            Some("episodes") => {
                let it = self.find(&p.id).unwrap();
                title = format!("Season {}", p.se);
                let names = self.cat.episode_names.get(&it.id);
                let mut order: Vec<u32> = vec![p.se];
                order.extend((1..=it.seasons.len() as u32).filter(|s| *s != p.se));
                for se in order {
                    let n = Self::episodes_in(it, se);
                    if n == 0 {
                        continue;
                    }
                    if se != p.se {
                        items.push(ResVM { kind: 0, title: ss(format!("Season {se}")), ..Default::default() });
                    }
                    for e in 1..=n {
                        let fid = al.id("ppanel", &format!("pl:ep:{se}:{e}"), "");
                        let cur = se == p.se && e == p.ep;
                        if cur {
                            auto_panel = Some(fid.to_string());
                        }
                        let name = names.and_then(|n| n.get(se as usize - 1)).and_then(|n| n.get(e as usize - 1)).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| format!("Episode {e}"));
                        items.push(ResVM { kind: 1, fid, num: ss(e.to_string()), title: ss(name), side: ss(if cur { "Playing" } else { "" }), on: cur, ..Default::default() });
                    }
                }
                if items.is_empty() {
                    items.push(ResVM { kind: 3, title: "The episode list has not arrived yet.".into(), ..Default::default() });
                }
            }
            Some("tracks") => {
                title = "Audio".into();
                let opt = |al: &mut Alive, grp: &str, v: &str, cur: &str| ResVM { kind: 1, fid: al.id("ppanel", &format!("pl:{grp}:{v}"), ""), title: ss(v), side: ss(if v == cur { "Selected" } else { "" }), on: v == cur, ..Default::default() };
                // the stream has not said which audio it carries yet: its own choice plays
                let audio: Vec<String> = if p.audio_opts.is_empty() { vec!["Default".to_string()] } else { p.audio_opts.clone() };
                let cur_audio = if p.audio_opts.is_empty() { "Default".to_string() } else { p.audio.clone() };
                for v in audio.iter() {
                    let o = opt(&mut al, "audio", v, &cur_audio);
                    if o.on {
                        auto_panel = Some(o.fid.to_string());
                    }
                    items.push(o);
                }
                items.push(ResVM { kind: 0, title: "Subtitles".into(), ..Default::default() });
                for v in p.subs_opts.iter() {
                    items.push(opt(&mut al, "subs", v, &p.subs));
                }
            }
            Some("quality") => {
                title = "Quality".into();
                let versions = self.versions_of(&p.id);
                let cur = p.quality.clone().unwrap_or_else(|| versions.first().cloned().unwrap_or_default());
                for v in &versions {
                    let fid = al.id("ppanel", &format!("pl:quality:{v}"), "");
                    if *v == cur {
                        auto_panel = Some(fid.to_string());
                    }
                    items.push(ResVM { kind: 1, fid, title: ss(v), side: ss(if *v == cur { "Selected" } else { "" }), on: *v == cur, ..Default::default() });
                }
            }
            _ => {}
        }
        self.auto_panel = auto_panel;
        // the panel's Back button (the Back key does the same)
        if p.panel.is_some() {
            al.add("ppanel/back");
        }
        {
            let mut r = self.reg.borrow_mut();
            r.set_alive("player", al.0.remove("player").unwrap_or_default());
            r.set_alive("ppanel", al.0.remove("ppanel").unwrap_or_default());
        }
        let ui_ = self.ui();
        let vm = ui_.global::<Vm>();
        vm.set_player_buttons(model(buttons));
        vm.set_error_buttons(model(err));
        vm.set_player_back_fid("player/back".into());
        vm.set_player_settings_fid(SETTINGS_FID.into());
        vm.set_panel_title(ss(title));
        vm.set_panel_items(model(items));
        vm.set_panel_keys(model(keys));
        vm.set_panel_close_fid("ppanel/back".into());
        self.push_player_vm();
    }

    /// The no-internet bar (the app sets this from its connection check).
    pub fn set_offline(&mut self, on: bool) {
        self.offline = on;
        let ui = self.ui();
        let vm = ui.global::<Vm>();
        vm.set_offline_text(ss(self.offline_text()));
        vm.set_offline(on);
    }

    /// The bar's sentence with the catalogue's real sync time (Settings › Last synced's
    /// label, in the Providers screen's wording); the sample time until the app sends one.
    fn offline_text(&self) -> String {
        let label = self.facts.last_synced.as_deref().unwrap_or("Today 20:58");
        let saved = if label == "Never" {
            "the saved catalogue".to_string()
        } else {
            iptviewer_core::labels::synced_line(label).replacen("Last synced", "the catalogue saved", 1)
        };
        format!("No internet · showing {saved}. Playback needs a connection.")
    }

    /// Show the stream error state (the app calls this when a stream will not play).
    pub fn stream_error(&mut self) {
        self.stream_error_because("");
    }

    /// The same, with the reason in plain words. It must never hold the address or the login.
    pub fn stream_error_because(&mut self, why: &str) {
        if let Some(p) = &mut self.p {
            p.error = true;
            p.error_why = why.to_string();
            p.ui = true;
            self.render_player();
            self.focus_default();
        }
    }

    /// PC keyboard shortcuts in the player. Returns true when the key was used.
    fn player_key(&mut self, text: &str, modifier: bool) -> bool {
        use slint::platform::Key;
        let k = |key: Key| -> String { SharedString::from(key).to_string() };
        let Some(p) = &self.p else { return false };
        if modifier || text == k(Key::Escape) || text == k(Key::Backspace) {
            return false;
        }
        let low = text.to_lowercase();
        let kind = Self::kind_of(&p.id);
        let live = kind == Kind::Live;
        let arrow = [Key::LeftArrow, Key::RightArrow, Key::UpArrow, Key::DownArrow].iter().any(|a| text == k(*a));
        if p.panel.is_some() || p.error {
            return false; // arrows and Enter work inside an open panel
        }
        if p.ui && self.focused == SEEK_FID && (text == k(Key::LeftArrow) || text == k(Key::RightArrow)) {
            self.wake(false);
            self.player_act(if text == k(Key::LeftArrow) { "seek:-10" } else { "seek:10" });
            return true;
        }
        // the volume bar with the focus: Left/Right move 5%; at either end the arrow moves
        // the focus on as usual
        if p.ui && self.focused == VOL_FID && (text == k(Key::LeftArrow) || text == k(Key::RightArrow)) {
            let up = text == k(Key::RightArrow);
            let now = if p.muted { 0 } else { p.vol };
            if (up && now < 100) || (!up && now > 0) {
                self.wake(false);
                self.set_volume(now + if up { 5 } else { -5 });
                return true;
            }
            self.wake(false);
            return false;
        }
        let ui_ = self.ui();
        let ev = ui_.global::<Events>();
        if text == " " || low == "k" {
            if live { self.toast("Live channels cannot be paused") } else { self.player_act("toggle") }
            return true;
        }
        if low == "m" {
            self.toggle_mute();
            return true;
        }
        if low == "f" {
            ev.invoke_player_action("full-screen".into(), SharedString::new());
            self.toast("Full screen");
            return true;
        }
        if low == "s" || low == "a" {
            self.player_act("panel:tracks");
            return true;
        }
        if low == "c" && live {
            self.player_act("panel:channels");
            return true;
        }
        if low == "n" && kind == Kind::Series {
            self.player_act("nextep");
            return true;
        }
        if (low == "i" || low == "o") && !live {
            let want_intro = low == "i";
            let o = self.skip_offer(self.p.as_ref().unwrap());
            if o.as_ref().is_some_and(|o| o.intro == want_intro) {
                self.player_act("skip");
            } else {
                let m = self.lib.marks_of(&self.p.as_ref().unwrap().id);
                let name = if want_intro { "intro" } else { "outro" };
                let none = if want_intro { m.ie.is_none() } else { m.oe.is_none() };
                self.toast(&if none { format!("No {name} marked yet · use Mark {name}") } else { format!("Not in the {name} now") });
            }
            return true;
        }
        if text.len() == 1 && text.chars().all(|c| c.is_ascii_digit()) && !live {
            let d: i64 = text.parse().unwrap();
            let len = self.p.as_ref().unwrap().len;
            self.seek_to(len * d / 10, &format!("{}%", d * 10));
            return true;
        }
        let p = self.p.as_ref().unwrap();
        // Enter while the keys work the video and the controls show (the mouse moved): the
        // keys go back to the controls
        if p.ui && p.video_mode && text == k(Key::Return) {
            self.p.as_mut().unwrap().video_mode = false;
            self.wake(false);
            self.focus_default();
            return true;
        }
        if !p.ui || p.video_mode {
            if text == k(Key::Return) {
                if !p.offer.is_empty() {
                    self.player_act("skip")
                } else {
                    self.p.as_mut().unwrap().video_mode = false;
                    self.wake(true)
                }
                return true;
            }
            if text == k(Key::LeftArrow) || text == k(Key::RightArrow) {
                let fwd = text == k(Key::RightArrow);
                if live {
                    self.player_act(if fwd { "next" } else { "prev" });
                } else {
                    let pos = p.pos;
                    self.seek_to(pos + if fwd { 10 } else { -10 }, if fwd { "+10s" } else { "−10s" });
                }
                return true;
            }
            if text == k(Key::UpArrow) || text == k(Key::DownArrow) {
                let p = self.p.as_ref().unwrap();
                let now = if p.muted { 0 } else { p.vol };
                let v = self.set_volume(now + if text == k(Key::UpArrow) { 5 } else { -5 });
                self.toast(&format!("Volume {v}%"));
                return true;
            }
        } else if arrow || text == k(Key::Return) {
            self.wake(false); // controls are showing: arrows move between them
        }
        false
    }

    fn player_act(&mut self, arg: &str) {
        let mut parts = arg.splitn(2, ':');
        let v = parts.next().unwrap_or("").to_string();
        let a = parts.next().unwrap_or("").to_string();
        let Some(p) = &self.p else { return };
        let id = p.id.clone();
        let ui_ = self.ui();
        let ev = ui_.global::<Events>();
        match v.as_str() {
            "panel" => {
                let p = self.p.as_mut().unwrap();
                p.from_settings = a == "tracks" && p.panel.as_deref() == Some("settings");
                p.panel = Some(a);
                p.ui = true;
                self.render_player();
                self.focus_default();
            }
            "prev" | "next" => {
                let n = self.cat.stations.len();
                let i = self.cat.stations.iter().position(|s| s.id == id).unwrap_or(0);
                let j = (i + if v == "next" { 1 } else { n - 1 }) % n;
                let nid = self.cat.stations[j].id.clone();
                ev.invoke_player_action(ss(&v), ss(&nid));
                let p = self.p.as_mut().unwrap();
                p.id = nid.clone();
                p.quality = None;
                let ui = p.ui;
                self.note_live();
                self.redraw_player();
                if !ui {
                    let st = self.station(&nid).unwrap();
                    let msg = format!("{} · {}", st.num, st.name);
                    self.toast(&msg);
                }
            }
            "ch" => {
                ev.invoke_player_action("channel".into(), ss(&a));
                let p = self.p.as_mut().unwrap();
                p.id = a;
                p.quality = None;
                p.panel = None;
                self.note_live();
                self.render_player();
                self.focus_default();
            }
            "audio" if a == "Default" && self.p.as_ref().is_some_and(|p| p.audio_opts.is_empty()) => {}
            "audio" | "subs" | "quality" => {
                ev.invoke_player_action(ss(&v), ss(&a));
                let p = self.p.as_mut().unwrap();
                match v.as_str() {
                    "audio" => p.audio = a.clone(),
                    "subs" => p.subs = a.clone(),
                    _ => p.quality = Some(a.clone()),
                }
                if v == "quality" {
                    self.note_live();
                }
                let keep = self.focused.clone();
                self.render_player();
                self.set_focus(&keep);
                let name = match v.as_str() {
                    "subs" => "Subtitles",
                    "audio" => "Audio",
                    _ => "Quality",
                };
                self.toast(&format!("{name}: {a}"));
            }
            "toggle" => {
                let p = self.p.as_mut().unwrap();
                p.paused = !p.paused;
                p.flash += 1;
                let paused = p.paused;
                if paused {
                    self.keep_pos();
                }
                ev.invoke_player_action("toggle".into(), ss(if paused { "paused" } else { "playing" }));
                self.wake(false);
                self.redraw_player();
            }
            "seek" => {
                let d: i64 = a.parse().unwrap_or(0);
                let pos = self.p.as_ref().unwrap().pos;
                self.seek_to(pos + d, "");
            }
            "fav" => {
                let on = self.toggle_fav(&id);
                ev.invoke_favourite_toggled(ss(&id), on);
                self.redraw_player();
                self.toast(if on { "Added to favourites" } else { "Removed from favourites" });
            }
            "retry" => {
                ev.invoke_retry_stream(ss(&id));
                let p = self.p.as_mut().unwrap();
                p.error = false;
                p.ui = true;
                self.render_player();
                self.focus_default();
                self.wake(false);
                self.toast("Trying again…");
            }
            "otherversion" => {
                let st = self.station(&id).unwrap().clone();
                let p = self.p.as_mut().unwrap();
                let cur = p.quality.clone().unwrap_or(st.variants[0].clone());
                let i = st.variants.iter().position(|x| *x == cur).unwrap_or(0);
                let q = st.variants[(i + 1) % st.variants.len()].clone();
                p.quality = Some(q.clone());
                p.error = false;
                p.ui = true;
                self.note_live();
                ev.invoke_try_other_version(ss(&id), ss(&q));
                self.render_player();
                self.focus_default();
                self.wake(false);
                self.toast(&format!("Trying {q}"));
            }
            "mark" => {
                let msg = self.mark(&a);
                ev.invoke_player_action(ss(format!("mark-{a}")), SharedString::new());
                // from the Settings panel: it acts and the panel closes
                if self.p.as_ref().is_some_and(|p| p.panel.is_some()) {
                    self.p.as_mut().unwrap().panel = None;
                    self.render_player();
                    self.focus_act(Some("pl:panel:settings"));
                    self.wake(false);
                } else {
                    self.redraw_player();
                }
                self.toast(&msg);
            }
            // Episodes › one: it plays from where it was left
            "ep" => {
                let mut nums = a.split(':').map(|x| x.parse::<u32>().unwrap_or(0));
                let (se, ep) = (nums.next().unwrap_or(0), nums.next().unwrap_or(0));
                let p = self.p.as_ref().unwrap();
                if se == 0 || ep == 0 || (se, ep) == (p.se, p.ep) {
                    let p = self.p.as_mut().unwrap();
                    p.panel = None;
                    self.render_player();
                    self.focus_act(Some("pl:panel:episodes"));
                    return;
                }
                self.keep_pos();
                let p = self.p.as_mut().unwrap();
                p.se = se;
                p.ep = ep;
                p.panel = None;
                p.paused = false;
                p.mark_start = None;
                let key = format!("{id}:{se}:{ep}");
                ev.invoke_player_action("next-episode".into(), ss(&key));
                self.load_pos();
                self.render_player();
                self.focus_act(Some("pl:panel:episodes"));
                self.wake(false);
            }
            "skip" => {
                let Some(o) = self.skip_offer(self.p.as_ref().unwrap()) else { return };
                ev.invoke_player_action("skip".into(), SharedString::new());
                if o.intro {
                    self.seek_to(o.to, "Intro skipped");
                } else if o.last {
                    let len = self.p.as_ref().unwrap().len;
                    self.seek_to(len, "");
                } else {
                    self.player_act("nextep");
                }
            }
            "seekbar" | "volbar" => {} // Enter on the time bar or volume bar: nothing to do
            "mute" => self.toggle_mute(),
            "nextep" => {
                let Some(it) = self.find(&id).cloned() else { return };
                let p = self.p.as_ref().unwrap();
                if Self::is_last(&it, p.se, p.ep) {
                    return self.toast("This is the last episode");
                }
                self.keep_pos();
                let p = self.p.as_mut().unwrap();
                if p.ep < Self::episodes_in(&it, p.se) {
                    p.ep += 1;
                } else {
                    p.se += 1;
                    p.ep = 1;
                }
                p.paused = false;
                p.mark_start = None;
                let key = format!("{}:{}:{}", id, p.se, p.ep);
                ev.invoke_player_action("next-episode".into(), ss(&key));
                self.load_pos();
                self.redraw_player();
            }
            _ => {}
        }
    }

    /// One step of marking (mark() in shared.js); returns the message to show.
    fn mark(&mut self, what: &str) -> String {
        let p = self.p.as_ref().unwrap();
        let (id, pos, len) = (p.id.clone(), p.pos, p.len);
        let series = Self::kind_of(&id) == Kind::Series;
        match what {
            "clear" => {
                self.lib.clear_marks(&id);
                self.p.as_mut().unwrap().mark_start = None;
                "Marks cleared".into()
            }
            "outro" => {
                self.lib.set_outro(&id, len - pos);
                format!("Credits marked: the last {}{}", fmt(len - pos), if series { " of every episode" } else { "" })
            }
            _ => {
                let p = self.p.as_mut().unwrap();
                match p.mark_start {
                    None => {
                        p.mark_start = Some(pos);
                        format!("Intro starts at {} · press again where it ends", fmt(pos))
                    }
                    Some(a) if pos <= a => "The end must be after the start".into(),
                    Some(a) => {
                        p.mark_start = None;
                        self.lib.set_intro(&id, a, pos);
                        format!("Intro marked {} – {} for every episode", fmt(a), fmt(pos))
                    }
                }
            }
        }
    }
}
