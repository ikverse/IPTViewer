//! The coordinator: everything the screens ask for, every player event and every
//! background result arrives here as a message, and is handled on the UI thread.
//!
//! Callbacks from the screens and the player never act directly: they put a message in the
//! inbox and wake the UI thread, which then calls `App::drain`. That keeps the screens'
//! controller from being called back into while it is busy.
//!
//! Several providers can be saved (see `providers`). The app starts on the Providers screen
//! (Sign in when there are none); choosing one opens its own catalogue and library.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use iptviewer_core::labels;
use iptviewer_core::rules;
use iptviewer_core::{Catalog, CatalogueStore, Client, Credentials, FavouriteKind, Library, SeriesInfo, WatchItem};
use iptviewer_player::{EndReason, PlayerEvent, TrackKind};
use iptviewer_ui::controller::{Facts, Hits, Hook, Moved, ProviderRow};
use iptviewer_ui::sample::Kind;
use iptviewer_ui::{Events, Screens, Vm};
use slint::{ComponentHandle, Image};

use crate::account::{self, Job, Report};
use crate::art::{Art, ArtJob, Found, Grabber, Sources};
use crate::details::{Details, Places};
use crate::cloud::{Answer, Cloud};
use iptviewer_core::cloud::{self as cloudcore, Content, Fail, Finish, Session, SyncProvider};
use crate::awake;
use crate::convert::{self, Ids};
use crate::log;
use crate::paths::Paths;
use crate::playback::{self, Tracks, Video};
use crate::posters::{Done, Fetch, Loader};
use crate::providers::{self, Provider, Providers};
use crate::search::Searcher;
use crate::secrets::{account_login, provider_entry, Login, Secrets, ACCOUNT_ENTRY, OLD_TMDB_ENTRY};
use crate::store::{now_ms, AppStore};

/// The catalogue is refreshed in the background once it is older than this.
pub const DAILY: i64 = 24 * 3600;

pub const MSG_REFUSED_FALLBACK: &str = "The provider did not accept this username and password.";
pub const MSG_UNREACHABLE: &str = "Could not reach the provider. Check the address and your internet connection.";
pub const MSG_UNREADABLE: &str = "The provider's answer could not be read. Check the address.";
pub const MSG_NO_LISTS: &str = "The lists could not be downloaded. Check your internet connection, then sign in again.";
pub const MSG_REFRESH_FAILED: &str = "Couldn't refresh. Your saved catalogue is still here.";
/// The Providers screen's status of a provider from the IPTViewer account, before its
/// password is typed on this PC.
pub const MSG_ENTER_PASSWORD: &str = "Enter password";
pub use iptviewer_ui::controller::MSG_REFRESHED;

pub enum Msg {
    // from the screens
    /// the name typed for the provider, and the login
    SignIn(String, Login),
    ProviderChosen(String),
    ProviderAdd,
    ProviderRemoved(String),
    /// Providers › Edit: fill the form; then the form came back (id, name, login typed: an
    /// empty password keeps the saved one)
    ProviderEdit(String),
    ProviderEdited(String, String, Login),
    /// Settings › Export settings / Import settings, and the second press on Import
    ExportSettings,
    ImportSettings,
    ImportConfirmed,
    SignOut,
    Favourite(String, bool),
    OpenTitle(String),
    Play(String, i32),
    Action(String, String),
    Retry,
    OtherVersion(String),
    SearchText(String),
    Want(Hook),
    // from background threads
    /// (job number, report): reports of a job left behind (another provider) are dropped
    Account(u64, Report),
    /// a provider's account check for the Providers screen: (id, status line, tone)
    /// an account check's answer: (provider, check number, status line, tone)
    Status(String, u64, String, i32),
    /// a found poster: (generation, slot, result)
    Art(u64, usize, Found),
    Pictures(Done),
    Hits(Hits),
    /// (the catalogue's number, series id, its episodes)
    SeriesInfo(u64, String, Result<SeriesInfo, String>),
    Player(PlayerEvent),
    FrameTimeout(u64),
    /// once a minute: the clock and the daily refresh
    Tick,
    /// Live TV › Matches: a background download's answer
    Matches(crate::matches::Got),
    /// years, countries, languages, genres and ratings found for the open catalogue
    Details(crate::details::Got),
    /// a setting changed in Settings (key, new value)
    Setting(String, String),
    /// the provider's answer on an edited login: (id, name, login, what it said)
    EditChecked(String, String, Login, Report),
    /// a headphone or keyboard media button: "play", "pause", "next", "previous"
    MediaButton(String),
    /// the IPTViewer account (not in the mockup): sign in or create (email, password,
    /// create), the reset email, Sync now, Sign out of sync
    AccountSignIn(String, String, bool),
    AccountForgot(String),
    AccountSyncNow,
    AccountSignOut,
    /// the account service's answer
    Cloud(Answer),
    /// auto update (not in the mockup): Settings › Check for updates / Restart to update /
    /// Get version, or Home's update button; then the background check's answers
    UpdateNow,
    Update(crate::update::Got),
}

/// Auto update (src/update.rs).
#[derive(Default)]
struct Upd {
    busy: bool,
    /// when the last check began (seconds); None: not yet
    last: Option<i64>,
    /// Settings' line: "Checking…", "Up to date", …
    line: String,
    /// downloaded, waiting for the restart: (version, the file)
    ready: Option<(String, PathBuf)>,
    /// newer, but this folder cannot be written to: (version, release page)
    manual: Option<(String, String)>,
    /// the check was asked for in Settings
    asked: bool,
    /// Restart to update was pressed: main() starts this exe (the new one now) once the
    /// window has closed
    restart: Option<PathBuf>,
}

/// The IPTViewer account on this PC (docs/account-sync.md).
#[derive(Default)]
struct Acct {
    /// signed in: the saved account (server = account id, username = email,
    /// password = the long-lived sync pass)
    saved: Option<Login>,
    /// the short-lived pass, in memory only, and until when it is used (seconds)
    session: Option<(Session, i64)>,
    /// the latest sign-in attempt and sync (older answers are dropped)
    signing_no: u64,
    sync_no: u64,
    /// a sync runs; `again`: run another when it ends
    busy: bool,
    again: bool,
    /// the last sync failed (tried again in 5 minutes)
    failed: bool,
    /// when the last sync ended well, and when one last began (seconds)
    last: Option<i64>,
    last_try: i64,
}

/// A sync runs every 5 minutes while signed in, and within a minute after a change.
pub const SYNC_EVERY: i64 = 5 * 60;

/// Where messages go; `wake` makes the UI thread call `App::drain`.
#[derive(Clone)]
pub struct Inbox {
    tx: Sender<Msg>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Inbox {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> (Inbox, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Inbox { tx, wake }, rx)
    }
    pub fn send(&self, m: Msg) {
        if self.tx.send(m).is_ok() {
            (self.wake)();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum JobKind {
    SignIn,
    /// on the sync screen: the first sync, or Try again
    Refresh,
    /// in the background, begun by the app: on opening a provider, and once a day
    Quiet,
    /// in the background, asked for with the refresh button: ends with a toast
    Button,
}

struct Playing {
    /// what the screens play: "st4", "m3", "s1:2:5"
    arg: String,
    kind: Kind,
    duration: f64,
    pos: f64,
    prefs_done: bool,
}

/// What the app is given besides the data folder (tests replace the outside world).
pub struct Outside {
    pub secrets: Box<dyn Secrets>,
    /// where posters are looked for (tests: made-up servers)
    pub sources: Sources,
    /// where the match schedule and team logos come from (tests: a made-up server)
    pub matches: iptviewer_core::matches::Sources,
    pub grabber: Option<Arc<dyn Grabber>>,
    /// Settings › Export and Import: the save and open dialogs (tests: a made-up answer)
    pub files: Box<dyn crate::files::FilePicker>,
    /// the IPTViewer account's services (tests: a made-up server)
    pub cloud: cloudcore::Endpoints,
}

pub struct App {
    pub screens: Rc<Screens>,
    rx: Receiver<Msg>,
    inbox: Inbox,
    /// the data folder
    root: Paths,
    /// the open provider's folder (the data folder while none is open)
    paths: Paths,
    secrets: Box<dyn Secrets>,
    video: Option<Box<dyn Video>>,
    providers: Providers,
    /// the provider open now
    current: Option<String>,
    /// signing in again to this saved provider (else a new one is added)
    signin_for: Option<String>,
    /// the new provider's id while its first sign-in runs
    pending: Option<String>,
    /// the provider a running sign-in is for, and the name typed for it
    signing: Option<String>,
    typed_name: String,
    /// status line and tone of each provider, from its last account check
    statuses: HashMap<String, (String, i32)>,
    /// the account check running for each provider, by number: an answer is used only if
    /// it is from the latest check (signing out, in, or editing the login cancels a check)
    checking: HashMap<String, u64>,
    check_no: u64,
    /// Windows' media controls, joined when something first plays (the window exists then)
    media: Option<crate::media::MediaButtons>,
    media_tried: bool,
    job_no: u64,
    settings: Rc<Library>,
    /// the store's library: the open provider's (swapped on a change)
    lib_cell: Rc<RefCell<Rc<Library>>>,
    lib: Rc<Library>,
    ids: Rc<RefCell<Ids>>,
    lens: Rc<RefCell<HashMap<String, i64>>>,
    catalog: Option<Arc<Catalog>>,
    /// goes up when another catalogue is taken in: ids and poster slots are places in it, so
    /// answers asked for with an earlier number are dropped
    cat_no: u64,
    /// when the provider's lists were last fetched (a refresh that finds the same lists
    /// leaves the catalogue as it is)
    synced_at: Option<i64>,
    /// a refreshed catalogue that waits for the player to close: what plays is known by its
    /// place in the lists, which the new ones may have moved
    held: Option<Arc<Catalog>>,
    poster_urls: Vec<String>,
    poster_owner: Vec<convert::Owner>,
    asked_posters: HashSet<usize>,
    art: Art,
    art_gen: u64,
    asked_stills: HashSet<String>,
    new_posters: Vec<(usize, Image, Option<Image>)>,
    new_stills: Vec<(String, Image)>,
    loader: Loader,
    searcher: Searcher,
    login: Option<Login>,
    typed: Option<(String, Login)>,
    /// the typed login while its account check runs
    trying: Option<Login>,
    client: Option<Arc<Client>>,
    job: Option<JobKind>,
    /// the providers whose catalogue was refreshed (or is being) since the app started
    refreshed: HashSet<String>,
    expires: Option<i64>,
    infos: HashMap<String, Arc<Vec<Vec<iptviewer_core::Episode>>>>,
    info_asked: HashSet<String>,
    waiting_play: Option<(String, f64)>,
    playing: Option<Playing>,
    tracks: Tracks,
    generation: u64,
    closing: Option<(u64, String)>,
    offset: i64,
    files: Box<dyn crate::files::FilePicker>,
    /// a settings file read and shown, waiting for the second press on Import
    import_pending: Option<crate::backup::Backup>,
    /// Live TV › Matches: the schedule and logos
    matches: crate::matches::Matches,
    /// missing years, countries, languages and genres, and IMDb ratings
    details: Details,
    /// Settings › About: the words for the details and for IMDb's ratings
    details_line: Option<(String, String)>,
    /// the IPTViewer account and its sync
    cloud: Cloud,
    acct: Acct,
    upd: Upd,
    /// set by the store after each change the account syncs
    changed: Rc<Cell<bool>>,
}

impl App {
    /// Reads the saved providers, builds the window and starts on the Providers screen (Sign
    /// in when there are none). The Slint platform must already be chosen.
    pub fn new(root: Paths, outside: Outside, inbox: Inbox, rx: Receiver<Msg>) -> Result<App, String> {
        let Outside { secrets, sources, matches, grabber, files, cloud } = outside;
        let providers = Providers::load(&root, secrets.as_ref());
        let settings = Rc::new(Library::open(&root.settings()).map_err(|e| format!("settings: {e}"))?);
        let offset = account::local_offset();
        let day = account::when(account::now_secs() + offset).days;
        let ids = Rc::new(RefCell::new(Ids::default()));
        let lens = Rc::new(RefCell::new(HashMap::new()));
        let conv = convert::convert(&Catalog::default(), &HashSet::new(), day);
        // no provider open yet: the store points at the settings until one is
        let lib_cell = Rc::new(RefCell::new(settings.clone()));
        let start = if providers.list.is_empty() { "login" } else { "providers" };
        let changed = Rc::new(Cell::new(false));
        let store = AppStore { lib: lib_cell.clone(), settings: settings.clone(), ids: ids.clone(), lens: lens.clone(), changed: changed.clone() };
        let ib = inbox.clone();
        let hook: Rc<dyn Fn(Hook)> = Rc::new(move |h| ib.send(Msg::Want(h)));
        let screens = Rc::new(Screens::with_data(conv.cat, Box::new(store), start, hook).map_err(|e| format!("window: {e}"))?);
        wire_events(&screens, &inbox);

        let ib = inbox.clone();
        let loader = Loader::new(root.clone(), 4, Arc::new(move |d| ib.send(Msg::Pictures(d))));
        let ib = inbox.clone();
        let searcher = Searcher::new(Arc::new(move |h| ib.send(Msg::Hits(h))));
        let ib = inbox.clone();
        let art = Art::new(sources, grabber, Arc::new(move |g, slot, f| ib.send(Msg::Art(g, slot, f))));
        let ib = inbox.clone();
        let matches = crate::matches::Matches::new(&root, matches, Arc::new(move |g| ib.send(Msg::Matches(g))));
        // `main.rs` gives the title database, tests a made-up one (`set_details`)
        let details = Details::new(None, |_| {});
        let ib = inbox.clone();
        let cloud = Cloud::new(cloud, Arc::new(move |a| ib.send(Msg::Cloud(a))));
        // the IPTViewer account signed in on this PC, if any
        let saved = secrets.load(ACCOUNT_ENTRY);
        if let Some(l) = &saved {
            log::add_secret(&l.password);
            log::add_secret(&l.username);
        }
        // version 2 kept a TMDB key: posters need none now, so it is deleted
        if let Some(l) = secrets.load(OLD_TMDB_ENTRY) {
            log::add_secret(&l.password);
            match secrets.delete(OLD_TMDB_ENTRY) {
                Ok(()) => log::line("the TMDB key of version 2 was deleted"),
                Err(e) => log::line(&e),
            }
        }
        let mut app = App {
            screens,
            rx,
            inbox,
            paths: root.clone(),
            root,
            secrets,
            video: None,
            providers,
            current: None,
            signin_for: None,
            pending: None,
            signing: None,
            typed_name: String::new(),
            statuses: HashMap::new(),
            checking: HashMap::new(),
            check_no: 0,
            media: None,
            media_tried: false,
            job_no: 0,
            settings: settings.clone(),
            lib_cell,
            lib: settings,
            ids,
            lens,
            catalog: None,
            cat_no: 0,
            synced_at: None,
            held: None,
            poster_urls: conv.poster_urls,
            poster_owner: conv.poster_owner,
            asked_posters: HashSet::new(),
            art,
            art_gen: 0,
            asked_stills: HashSet::new(),
            new_posters: vec![],
            new_stills: vec![],
            loader,
            searcher,
            login: None,
            typed: None,
            trying: None,
            client: None,
            job: None,
            refreshed: HashSet::new(),
            expires: None,
            infos: HashMap::new(),
            info_asked: HashSet::new(),
            waiting_play: None,
            playing: None,
            tracks: Tracks::default(),
            generation: 0,
            closing: None,
            offset,
            files,
            import_pending: None,
            matches,
            details,
            details_line: None,
            cloud,
            acct: Acct { saved, last_try: account::now_secs(), ..Default::default() },
            upd: Upd::default(),
            changed,
        };
        app.update_facts();
        app.tick();
        app.show_providers(true);
        log::line(&format!("started on {start} ({} saved providers)", app.providers.list.len()));
        Ok(app)
    }

    /// The player, once the window exists (see `main.rs` for the order).
    pub fn set_video(&mut self, v: Box<dyn Video>) {
        self.video = Some(v);
    }

    /// Looks missing details up from now on.
    pub fn set_details(&mut self, places: Places) {
        let ib = self.inbox.clone();
        self.details = Details::new(Some(places), move |g| ib.send(Msg::Details(g)));
        self.details.set_playing(self.playing.is_some());
        self.details.open(self.catalog.clone().filter(|_| self.current.is_some()).map(|c| (&self.paths, c)));
    }

    pub fn inbox(&self) -> Inbox {
        self.inbox.clone()
    }

    /// Handles every waiting message; then hands new pictures to the screens in one go.
    pub fn drain(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            self.handle(m);
        }
        if self.held.is_some() && !self.watching() {
            if let Some(cat) = self.held.take() {
                self.refreshed_catalog(cat);
            }
        }
        if !self.new_posters.is_empty() {
            let p = std::mem::take(&mut self.new_posters);
            self.screens.with(|c| c.set_posters(p));
        }
        if !self.new_stills.is_empty() {
            let p = std::mem::take(&mut self.new_stills);
            self.screens.with(|c| c.set_stills(p));
        }
        // a background refresh that was dropped (another provider opened, signed out)
        if self.job.is_none() {
            self.screens.with(|c| c.refresh_dropped());
        }
    }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::SignIn(name, l) => self.typed = Some((name, l)),
            Msg::SignOut => self.sign_out(),
            Msg::ProviderChosen(id) => self.open_provider(&id),
            Msg::ProviderAdd => self.signin_for = None,
            Msg::ProviderRemoved(id) => self.remove_provider(&id),
            Msg::ProviderEdit(id) => self.edit_provider(&id),
            Msg::ProviderEdited(id, name, l) => self.provider_edited(id, name, l),
            Msg::EditChecked(id, name, l, r) => self.edit_checked(id, name, l, r),
            Msg::ExportSettings => self.export_settings(),
            Msg::ImportSettings => self.import_settings(),
            Msg::ImportConfirmed => self.import_confirmed(),
            Msg::Status(id, no, text, tone) => {
                // an answer from a check that was cancelled (or overtaken) is dropped: it
                // would put back "Active" after signing out
                if self.checking.get(&id) == Some(&no) {
                    self.checking.remove(&id);
                    self.statuses.insert(id, (text, tone));
                    self.show_providers(false);
                }
            }
            Msg::Art(g, slot, f) => {
                if g == self.art_gen {
                    match f {
                        Found::Pic(p) => {
                            self.asked_posters.remove(&slot);
                            self.new_posters.push((slot, p.to_image(), p.tile_image()))
                        }
                        Found::Later => {
                            self.asked_posters.remove(&slot);
                        }
                        Found::Nothing => {} // the coloured tile stays
                    }
                }
            }
            Msg::Favourite(id, on) => {
                if let Some(key) = self.ids.borrow().key(&id) {
                    if let Err(e) = self.lib.set_favourite(FavouriteKind::Channel, key, on, now_ms()) {
                        log::line(&format!("favourite: {e}"));
                    }
                }
                self.changed.set(true);
            }
            Msg::AccountSignIn(email, password, create) => {
                self.acct.signing_no += 1;
                self.cloud.sign_in(self.acct.signing_no, email, password, create);
            }
            Msg::AccountForgot(email) => self.cloud.reset(email),
            Msg::AccountSyncNow => self.cloud_sync(),
            Msg::AccountSignOut => self.account_sign_out(),
            Msg::Cloud(a) => self.cloud_answer(a),
            Msg::UpdateNow => self.update_now(),
            Msg::Update(g) => self.update_got(g),
            Msg::OpenTitle(id) => {
                if Ids::parse(&id).is_some_and(|(k, _)| k == Kind::Series) {
                    self.ensure_info(&id);
                }
            }
            Msg::Play(arg, start) => self.start_play(&arg, start.max(0) as f64),
            Msg::MediaButton(b) => self.screens.with(|c| c.media_button(&b)),
            Msg::Action(name, arg) => self.action(&name, &arg),
            Msg::Retry => {
                if let Some(p) = &self.playing {
                    let (arg, pos) = (p.arg.clone(), if p.kind == Kind::Live { 0.0 } else { p.pos });
                    self.start_play(&arg, pos);
                }
            }
            Msg::OtherVersion(channel) => self.start_play(&channel, 0.0),
            Msg::SearchText(q) => {
                let ctx = self.lib.search_context().unwrap_or_default();
                self.searcher.query(&q, ctx);
            }
            Msg::Want(h) => self.want(h),
            Msg::Account(n, r) => {
                if n == self.job_no {
                    self.account(r)
                }
            }
            Msg::Details(g) => self.details_got(g),
            Msg::Pictures(d) => match d {
                Done::Poster(no, ..) | Done::Still(no, ..) if no != self.cat_no => {} // see `cat_no`
                Done::Poster(_, i, Some(p)) => {
                    // the screens free posters not seen for long, then ask again
                    self.asked_posters.remove(&i);
                    self.new_posters.push((i, p.to_image(), p.tile_image()))
                }
                // the provider's poster could not be had: look for another
                Done::Poster(_, i, None) => self.ask_art(i),
                Done::Still(_, k, Some(p)) => {
                    // the screens free the ones not seen for long, then ask again
                    self.asked_stills.remove(&k);
                    self.new_stills.push((k, p.to_image()))
                }
                _ => {} // could not be had: the coloured tile stays
            },
            Msg::Hits(h) => self.screens.with(|c| c.set_search_hits(h)),
            Msg::SeriesInfo(no, id, r) => {
                if no == self.cat_no {
                    self.series_info(&id, r)
                }
            }
            Msg::Player(ev) => self.player_event(ev),
            Msg::FrameTimeout(g) => {
                if self.closing.as_ref().is_some_and(|c| c.0 == g) {
                    self.closing = None;
                    self.video_do(|v| v.stop());
                }
            }
            Msg::Tick => self.tick(),
            Msg::Matches(g) => {
                let (on, playing) = (self.matches_on(), self.playing.is_some());
                match self.matches.got(g, self.catalog.as_deref(), on, playing) {
                    crate::matches::After::Changed => self.screens.with(|c| c.matches_changed(true)),
                    crate::matches::After::Logo(url, Some(p)) => self.screens.with(|c| c.set_team_logos(vec![(url, p.to_image())])),
                    crate::matches::After::Logo(url, None) => self.matches.logo_failed(&url),
                    crate::matches::After::Nothing => {}
                }
            }
            Msg::Setting(k, v) => {
                // Matches turned on: the schedule now (turned off: the screens hide it)
                if k == "matches" && v == "On" {
                    self.matches_run(true);
                }
            }
        }
    }

    // ------------------------------------------------------------ sign in and sync

    fn want(&mut self, h: Hook) {
        match h {
            Hook::Poster(i) => {
                if let Some(url) = self.poster_urls.get(i) {
                    if self.asked_posters.insert(i) {
                        if url.is_empty() {
                            self.ask_art(i);
                        } else {
                            self.loader.ask(Fetch::Poster(self.cat_no, i, url.clone()));
                        }
                    }
                }
            }
            Hook::ProvidersScreen => self.show_providers(true),
            Hook::Still(k) => {
                if self.asked_stills.contains(&k) {
                    return;
                }
                self.asked_stills.insert(k.clone());
                if let Some(path) = self.frame_path(&k).filter(|p| p.is_file()) {
                    self.loader.ask(Fetch::Still(self.cat_no, k, path));
                }
            }
            Hook::SyncScreen => {
                if self.job.is_some() {
                    return;
                }
                if let Some((name, l)) = self.typed.take() {
                    self.begin_sign_in(name, l);
                } else if let Some(l) = self.login.clone() {
                    self.start_job(Job::Refresh { login: l, quiet: false }, JobKind::Refresh);
                } else {
                    self.screens.with(|c| c.login_failed(""));
                }
            }
            Hook::MatchesShown(filter) => {
                let (on, playing) = (self.matches_on(), self.playing.is_some());
                self.matches.shown(&filter, self.catalog.as_deref(), on, playing);
            }
            Hook::TeamLogo(url) => self.matches.want_logo(&url),
            Hook::MatchesRetry => self.matches_run(true),
            Hook::Refresh => {
                self.matches_run(true);
                // one already running (begun by the app) is the refresh asked for
                if self.job.is_none() {
                    if let Some(l) = self.login.clone() {
                        self.start_job(Job::Refresh { login: l, quiet: true }, JobKind::Button);
                    }
                }
            }
        }
    }

    fn start_job(&mut self, job: Job, kind: JobKind) {
        self.job = Some(kind);
        if kind != JobKind::SignIn {
            self.trying = None;
        }
        if matches!(kind, JobKind::Quiet | JobKind::Button) {
            self.screens.with(|c| c.refresh_started());
        }
        // (a sign-in is for a provider that is not open yet: marked when its sync ends)
        if kind != JobKind::SignIn {
            if let Some(id) = self.current.clone() {
                self.refreshed.insert(id);
            }
        }
        self.job_no += 1;
        let (ib, n) = (self.inbox.clone(), self.job_no);
        account::start(job, self.paths.clone(), Arc::new(move |r| ib.send(Msg::Account(n, r))));
    }

    /// Sign in: again to a saved provider, or a new one (its folder is made now and kept
    /// only if the provider accepts the login).
    fn begin_sign_in(&mut self, name: String, l: Login) {
        self.stop_playing();
        let id = match self.signin_for.clone().filter(|id| self.providers.get(id).is_some()) {
            Some(id) => id,
            None => {
                let id = self.providers.new_id(&self.root);
                self.pending = Some(id.clone());
                id
            }
        };
        match self.root.provider(&id) {
            Ok(p) => self.paths = p,
            Err(e) => {
                log::line(&format!("provider folder: {e}"));
                self.pending = None;
                self.screens.with(|c| c.login_failed("The app's data folder could not be written."));
                return;
            }
        }
        self.trying = Some(l.clone());
        self.typed_name = name;
        self.signing = Some(id);
        self.start_job(Job::SignIn(l), JobKind::SignIn);
    }

    /// A sign-in did not get through: a new provider's folder goes; the open one stays.
    fn sign_in_failed(&mut self) {
        if let Some(id) = self.pending.take() {
            providers::remove_folder(&self.root, &id);
        }
        self.signing = None;
        self.paths = match &self.current {
            Some(id) => self.root.provider(id).unwrap_or_else(|_| self.root.clone()),
            None => self.root.clone(),
        };
    }

    fn account(&mut self, r: Report) {
        let Some(kind) = self.job else { return };
        let loud = kind != JobKind::Quiet;
        match r {
            Report::Accepted { expires } => {
                self.expires = expires;
                if kind == JobKind::SignIn {
                    if let Some(l) = self.trying.take() {
                        self.keep_login(l);
                    }
                }
                self.update_facts();
            }
            Report::Progress(rows) => {
                if loud {
                    self.screens.with(|c| c.sync_progress(rows));
                }
            }
            Report::Refused(msg) => {
                self.job = None;
                self.trying = None;
                if kind == JobKind::SignIn {
                    self.sign_in_failed();
                }
                if loud {
                    let msg = if msg.is_empty() { MSG_REFUSED_FALLBACK.to_string() } else { msg };
                    self.screens.with(|c| c.login_failed(&msg));
                }
            }
            Report::Unreachable | Report::Unreadable => {
                self.job = None;
                self.trying = None;
                if kind == JobKind::SignIn {
                    self.sign_in_failed();
                }
                let text = if matches!(r, Report::Unreachable) { MSG_UNREACHABLE } else { MSG_UNREADABLE };
                self.refresh_failed(kind, text, matches!(r, Report::Unreachable));
            }
            Report::Expired(x) => {
                self.job = None;
                self.trying = None;
                if kind == JobKind::SignIn {
                    self.sign_in_failed();
                }
                self.expires = x;
                let s = account::expired_sentence(x, self.offset);
                if loud {
                    self.screens.with(|c| c.account_expired(&s));
                }
            }
            Report::Synced(cat) => {
                self.job = None;
                if let Some(id) = self.current.clone() {
                    self.refreshed.insert(id);
                }
                if let Some(p) = self.current.clone().and_then(|id| self.providers.get_mut(&id)) {
                    p.last_synced = cat.last_synced;
                    self.providers.save(&self.root);
                }
                self.synced_at = cat.last_synced;
                self.held = None;
                if self.watching() {
                    self.held = Some(cat);
                    self.update_facts();
                } else {
                    self.refreshed_catalog(cat);
                }
                self.screens.with(|c| {
                    c.set_offline(false);
                    c.sync_finished();
                    match kind {
                        JobKind::Button => c.refresh_ended(true, Some(MSG_REFRESHED)),
                        JobKind::Quiet => c.refresh_ended(true, None),
                        _ => {}
                    }
                });
            }
            Report::Failed { network } => {
                self.job = None;
                self.refresh_failed(kind, MSG_NO_LISTS, network);
            }
        }
    }

    /// The job ended without a new catalogue.
    fn refresh_failed(&mut self, kind: JobKind, sign_in_text: &str, network: bool) {
        let have = self.catalog.as_ref().is_some_and(|c| !c.channels.is_empty() || !c.movies.is_empty() || !c.series.is_empty());
        if network {
            // the no-internet bar says when the catalogue was saved: "today" stays true
            self.update_facts();
        }
        match kind {
            JobKind::SignIn => self.screens.with(|c| c.login_failed(sign_in_text)),
            _ if !have => self.screens.with(|c| c.login_failed(sign_in_text)),
            JobKind::Refresh => self.screens.with(|c| {
                c.sync_finished();
                c.set_offline(network);
                c.toast(MSG_REFRESH_FAILED);
            }),
            JobKind::Button => self.screens.with(|c| {
                c.set_offline(network);
                c.refresh_ended(false, Some(MSG_REFRESH_FAILED));
            }),
            JobKind::Quiet => self.screens.with(|c| {
                c.set_offline(network);
                c.refresh_ended(false, None);
            }),
        }
    }

    /// The login the job just used is good: keep it (the credential store, under its
    /// provider) and open that provider; a new one joins the saved list now.
    fn keep_login(&mut self, l: Login) {
        let Some(id) = self.signing.take() else { return };
        // a new username or password is a change the account syncs (2026-12-20)
        let login_changed = self.secrets.load(&provider_entry(&id)).is_none_or(|old| old.username != l.username || old.password != l.password);
        if let Err(e) = self.secrets.save(&provider_entry(&id), &l) {
            log::line(&e);
        }
        let name = self.typed_name.trim().to_string();
        let now = now_ms();
        if self.pending.take().as_deref() == Some(id.as_str()) {
            self.providers.list.push(Provider { id: id.clone(), name, server: l.server.clone(), last_synced: None, username: String::new(), at: now });
        } else if let Some(p) = self.providers.get_mut(&id) {
            let old = p.name.trim().to_string();
            let changed = old != name || p.server != l.server || login_changed;
            p.name = name.clone();
            p.server = l.server.clone();
            if changed {
                p.at = now;
                if old != name {
                    self.providers.note_removed(&old, now);
                }
            }
        }
        self.providers.save(&self.root);
        self.changed.set(true);
        self.signin_for = None;
        self.statuses.remove(&id);
        self.checking.remove(&id);
        if self.current.as_deref() != Some(id.as_str()) {
            self.switch_to(&id, true);
        }
        self.client = Some(Arc::new(Client::new(Credentials::new(&l.server, &l.username, &l.password))));
        self.login = Some(l);
        log::line(&format!("signed in to provider {id}"));
    }

    /// Something plays, is about to, or its left-off picture is still being saved.
    fn watching(&self) -> bool {
        self.playing.is_some() || self.closing.is_some() || self.waiting_play.is_some() || self.screens.with(|c| c.p.is_some())
    }

    /// The open provider's lists were fetched again. The same as before (2026-12-29): the
    /// screens and their pictures stay as they are.
    fn refreshed_catalog(&mut self, cat: Arc<Catalog>) {
        let same = self.catalog.as_ref().is_some_and(|old| {
            old.channels == cat.channels && old.movies == cat.movies && old.series == cat.series && old.shelves == cat.shelves && old.habits == cat.habits
        });
        if same {
            log::line("refresh: nothing changed");
            self.synced_at = cat.last_synced;
            // a series' episodes, and pictures that could not be had, are asked for again
            self.infos.clear();
            self.info_asked.clear();
            self.asked_posters.clear();
            self.asked_stills.clear();
            let day = self.today();
            self.screens.with(|c| c.catalogue_unchanged(day));
            self.update_facts();
            self.matches_run(true);
        } else {
            let refreshed = self.catalog.is_some();
            self.take_catalog(cat, refreshed);
        }
        self.ask_open_series();
    }

    /// The series page that is open shows the provider's episodes of now.
    fn ask_open_series(&mut self) {
        let open = self.screens.with(|c| c.open_page().map(str::to_string));
        if let Some(id) = open.filter(|id| Ids::parse(id).is_some_and(|(k, _)| k == Kind::Series)) {
            self.ensure_info(&id);
        }
    }

    fn today(&self) -> i64 {
        account::when(account::now_secs() + self.offset).days
    }

    /// Another provider's catalogue (or none).
    fn apply_catalog(&mut self, cat: Arc<Catalog>) {
        self.held = None;
        self.take_catalog(cat, false);
    }

    /// `refreshed`: the open provider's, fetched again: titles are followed by their keys, and
    /// pictures that did not change stay loaded.
    fn take_catalog(&mut self, cat: Arc<Catalog>, refreshed: bool) {
        let conv = convert::convert(&cat, &favourite_channels(&self.lib), self.today());
        let now = Rc::new(Ids::new(&cat));
        let was = self.ids.replace((*now).clone());
        let moved = refreshed.then(|| Moved {
            slots: self.kept_slots(&cat, &conv),
            id: Box::new(move |id| {
                let key = was.key(id)?;
                match Ids::parse(id)?.0 {
                    Kind::Live => now.channel_id(key),
                    Kind::Movie => now.movie_id(key),
                    Kind::Series => now.series_id(key),
                }
            }),
        });
        self.cat_no += 1;
        self.synced_at = cat.last_synced;
        self.poster_urls = conv.poster_urls;
        self.poster_owner = conv.poster_owner;
        self.art_gen = self.art.reset(self.current.as_ref().map(|_| self.paths.clone()));
        self.details.open(self.current.as_ref().map(|_| (&self.paths, cat.clone())));
        self.asked_posters.clear();
        self.asked_stills.clear();
        self.new_posters.clear();
        self.new_stills.clear();
        self.loader.clear();
        self.infos.clear();
        self.info_asked.clear();
        self.lens.borrow_mut().clear();
        self.searcher.set_catalog(cat.clone());
        let src = self.matches.source(cat.clone(), iptviewer_core::matches::DAYS_WIDE);
        self.catalog = Some(cat);
        self.screens.with(|c| {
            c.matches_src = Some(src);
            c.set_catalogue(conv.cat, moved)
        });
        self.update_facts();
        // the schedule asks for this provider's beIN channels: fetched once it is ready
        self.matches_run(true);
    }

    /// (slot in the new catalogue, slot now) of the posters whose picture stays the same: the
    /// provider's by address, the ones found elsewhere by their title.
    fn kept_slots(&self, cat: &Catalog, conv: &convert::Converted) -> Vec<(usize, usize)> {
        let Some(old) = &self.catalog else { return vec![] };
        let title = |cat: &'_ Catalog, o: convert::Owner| match o {
            convert::Owner::Movie(i) => cat.movies.get(i).map(|t| (false, t.key.clone())),
            convert::Owner::Series(i) => cat.series.get(i).map(|t| (true, t.key.clone())),
            convert::Owner::Channel => None,
        };
        let mut by_url: HashMap<&str, usize> = HashMap::new();
        let mut by_title: HashMap<(bool, String), usize> = HashMap::new();
        for (i, url) in self.poster_urls.iter().enumerate() {
            if !url.is_empty() {
                by_url.insert(url, i);
            } else if let Some(t) = self.poster_owner.get(i).and_then(|o| title(old, *o)) {
                by_title.insert(t, i);
            }
        }
        let was = |(i, url): (usize, &String)| {
            let o = if url.is_empty() { title(cat, conv.poster_owner[i]).and_then(|t| by_title.get(&t)) } else { by_url.get(url.as_str()) };
            o.map(|o| (i, *o))
        };
        conv.poster_urls.iter().enumerate().filter_map(was).collect()
    }

    /// Details were found (or could not be): the titles take them where they are, and no
    /// row moves on the open screen.
    fn details_got(&mut self, g: crate::details::Got) {
        if !self.catalog.as_ref().is_some_and(|c| Arc::ptr_eq(c, &g.base)) {
            return; // about a catalogue that is no longer open
        }
        if let Some(cat) = g.cat {
            self.searcher.set_catalog(cat.clone());
            let src = self.matches.source(cat.clone(), iptviewer_core::matches::DAYS_WIDE);
            let (movies, series) = (convert::details(&cat.movies), convert::details(&cat.series));
            self.catalog = Some(cat);
            self.screens.with(|c| {
                c.matches_src = Some(src);
                c.set_details(movies, series)
            });
        }
        if self.details_line.as_ref() != Some(&g.lines) {
            self.details_line = Some(g.lines);
            self.update_facts();
        }
    }

    /// Settings › Matches
    fn matches_on(&self) -> bool {
        rules::setting_or_default("matches", self.settings.setting("matches").ok().flatten()) != "Off"
    }

    /// Live TV › Matches: starts the downloads that are due (`force`: the schedule now).
    fn matches_run(&mut self, force: bool) {
        let (on, playing) = (self.matches_on(), self.playing.is_some());
        self.matches.run(self.catalog.as_deref(), on, playing, force);
    }

    /// Signs out of the open provider only: its login is forgotten, its lists and history
    /// stay (choosing it again asks for the login).
    fn sign_out(&mut self) {
        if let Some(id) = &self.current {
            if let Err(e) = self.secrets.delete(&provider_entry(id)) {
                log::line(&e);
            }
            self.statuses.remove(id);
            self.checking.remove(id);
        }
        self.login = None;
        self.typed = None;
        self.trying = None;
        self.client = None;
        self.job = None;
        self.playing = None;
        self.art.set_playing(false);
        self.details.set_playing(false);
        self.video_do(|v| v.stop());
        log::line("signed out");
        self.show_providers(false);
    }

    fn update_facts(&mut self) {
        let now = account::now_secs() + self.offset;
        let synced = self.synced_at.map(|t| account::synced_label(t + self.offset, now));
        let f = Facts {
            account: Some(account::account_line(self.expires, self.offset)),
            last_synced: Some(synced.unwrap_or_else(|| "Never".into())),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            details_line: self.details_line.clone(),
            expired: Some(account::expired_sentence(self.expires, self.offset)),
            suggestions: Some(convert::suggestions(account::when(now).year as i32)),
            sync_email: self.acct.saved.as_ref().map(|l| l.username.clone()),
            sync_line: Some(if self.acct.busy {
                "Syncing…".to_string()
            } else if self.acct.failed {
                "Couldn't sync".to_string()
            } else {
                match self.acct.last {
                    Some(t) => labels::synced_line(&account::synced_label(t + self.offset, now)),
                    None => "Not synced yet".to_string(),
                }
            }),
            update_line: Some(self.upd.line.clone()),
            update_ready: self.upd.ready.as_ref().map(|(v, _)| v.clone()),
            update_manual: self.upd.manual.as_ref().map(|(v, _)| v.clone()),
        };
        self.screens.with(|c| c.set_facts(f));
    }

    /// The clock, and the daily refresh once the catalogue is a day old.
    pub fn tick(&mut self) {
        let now = account::now_secs();
        let local = now + self.offset;
        let w = account::when(local);
        self.screens.window().global::<Vm>().set_clock(account::clock_label(local).into());
        self.screens.with(|c| c.set_now((w.hour * 60 + w.minute) as i32));
        let old = self.synced_at.is_some_and(|t| now - t >= DAILY);
        if old && self.job.is_none() {
            if let Some(l) = self.login.clone() {
                if self.screens.with(|c| !matches!(c.screen.as_str(), "sync" | "login" | "providers" | "expired")) {
                    self.start_job(Job::Refresh { login: l, quiet: true }, JobKind::Quiet);
                }
            }
        }
        self.matches_run(false);
        self.screens.with(|c| c.matches_changed(false));
        // auto update: a release build looks once a day, never while a video plays
        let due = self.upd.last.is_none_or(|t| now - t >= crate::update::EVERY);
        if due && crate::update::release_build() && self.playing.is_none() {
            self.update_check();
        }
        // the account: within a minute after a change, and every 5 minutes
        if self.acct.saved.is_some() && !self.acct.busy && (self.changed.get() || now - self.acct.last_try >= SYNC_EVERY) {
            self.cloud_sync();
        }
    }

    // ------------------------------------------------------------ auto update

    /// Looks for a newer pc-v release (and downloads it), unless one is ready or a check runs.
    fn update_check(&mut self) {
        if self.upd.busy || self.upd.ready.is_some() {
            return;
        }
        self.upd.busy = true;
        self.upd.last = Some(account::now_secs());
        self.upd.line = "Checking…".into();
        let ib = self.inbox.clone();
        crate::update::check(Arc::new(move |g| ib.send(Msg::Update(g))));
        self.update_facts();
    }

    /// Settings' row and Home's button: restart into the downloaded version, open the
    /// download page, or check now.
    fn update_now(&mut self) {
        if let Some((v, file)) = self.upd.ready.clone() {
            match crate::update::swap(&file) {
                Ok(exe) => {
                    log::line(&format!("update: restarting into version {v}"));
                    self.upd.restart = Some(exe);
                    self.video_do(|v| v.stop());
                    let _ = self.screens.window().hide();
                    let _ = slint::quit_event_loop();
                }
                Err(e) => {
                    log::line(&format!("update: {e}"));
                    self.upd.ready = None;
                    self.upd.line = "Couldn't update".into();
                    self.screens.with(|c| c.toast("Couldn't update. Try again later."));
                    self.update_facts();
                }
            }
            return;
        }
        if let Some((_, page)) = &self.upd.manual {
            crate::update::open_page(page);
            return;
        }
        if !crate::update::release_build() {
            self.upd.line = "Only in release builds".into();
            self.update_facts();
            return;
        }
        self.upd.asked = true;
        self.update_check();
    }

    fn update_got(&mut self, g: crate::update::Got) {
        use crate::update::Got;
        match g {
            Got::Found(v) => self.upd.line = format!("Downloading {v}…"),
            Got::UpToDate => {
                self.upd.busy = false;
                self.upd.line = "Up to date".into();
            }
            Got::Ready(v, file) => {
                self.upd.busy = false;
                self.upd.line = format!("Version {v} is ready");
                self.screens.with(|c| c.toast(&format!("Update {v} is ready · Restart to update")));
                self.upd.ready = Some((v, file));
            }
            Got::Manual(v, page) => {
                self.upd.busy = false;
                self.upd.line = format!("Version {v} is out");
                if self.upd.asked {
                    self.screens.with(|c| c.toast(&format!("Version {v} is out · get it from the download page")));
                }
                self.upd.manual = Some((v, page));
            }
            Got::Failed => {
                self.upd.busy = false;
                self.upd.line = "Couldn't check".into();
                // tried again in an hour, not a day
                self.upd.last = Some(account::now_secs() - crate::update::EVERY + 60 * 60);
            }
        }
        self.upd.asked = false;
        self.update_facts();
    }

    /// Restart to update was pressed: main() starts the new exe after the window closed.
    pub fn restart_wanted(&self) -> Option<PathBuf> {
        self.upd.restart.clone()
    }

    // ------------------------------------------------------------ the IPTViewer account

    /// Syncs the open provider's library and the shared settings with the account (one
    /// more after this one when one runs).
    pub fn cloud_sync(&mut self) {
        let Some(saved) = self.acct.saved.clone() else { return };
        if self.acct.busy {
            self.acct.again = true;
            return;
        }
        let mut docs = vec![(cloudcore::PROVIDERS_DOC.to_string(), Content::Providers(self.providers.sync_list(self.secrets.as_ref())))];
        match self.settings.export_sync() {
            Ok(d) => docs.push((cloudcore::SETTINGS_DOC.to_string(), Content::Data(cloudcore::settings_part(&d)))),
            Err(e) => log::line(&format!("sync: settings: {e}")),
        }
        if let Some(p) = self.current.as_deref().and_then(|id| self.providers.get(id)) {
            match self.lib.export_sync() {
                Ok(d) => docs.push((cloudcore::provider_doc(&p.name), Content::Data(cloudcore::provider_part(&d)))),
                Err(e) => log::line(&format!("sync: library: {e}")),
            }
        }
        let now = account::now_secs();
        self.changed.set(false);
        self.acct.busy = true;
        self.acct.sync_no += 1;
        self.acct.last_try = now;
        let session = self.acct.session.as_ref().filter(|(_, until)| now < *until).map(|(s, _)| s.clone());
        self.cloud.sync(self.acct.sync_no, session, saved.username, saved.server, saved.password, docs);
        self.update_facts();
    }

    fn cloud_answer(&mut self, a: Answer) {
        match a {
            Answer::Signed(no, r) => {
                if no != self.acct.signing_no {
                    return;
                }
                match r {
                    Ok(s) => self.account_signed_in(s),
                    Err(e) => self.screens.with(|c| c.account_failed(e.message())),
                }
            }
            Answer::Reset(r) => match r {
                Ok(()) => self.screens.with(|c| c.account_note(cloudcore::MSG_RESET_SENT)),
                Err(e) => self.screens.with(|c| c.account_failed(e.message())),
            },
            Answer::Synced(no, out) => {
                if no == self.acct.sync_no && self.acct.saved.is_some() {
                    self.synced(out);
                }
            }
        }
    }

    fn keep_session(&mut self, s: Session) {
        log::add_secret(&s.id_token);
        log::add_secret(&s.refresh_token);
        let until = account::now_secs() + (s.expires_in - 120).max(60);
        self.acct.session = Some((s, until));
    }

    fn account_signed_in(&mut self, s: Session) {
        let l = account_login(&s.uid, &s.email, &s.refresh_token);
        log::add_secret(&s.email);
        if let Err(e) = self.secrets.save(ACCOUNT_ENTRY, &l) {
            log::line(&e);
            self.screens.with(|c| c.account_failed(&e));
            return;
        }
        log::line("signed in to the IPTViewer account");
        let email = s.email.clone();
        self.acct.saved = Some(l);
        self.acct.failed = false;
        self.acct.last = None;
        self.keep_session(s);
        self.screens.with(|c| c.account_signed_in(&email));
        self.cloud_sync();
    }

    fn synced(&mut self, out: Finish) {
        self.acct.busy = false;
        if let Some(s) = out.session {
            // a renewed pass may come with a new long-lived one: kept instead
            if let Some(saved) = self.acct.saved.as_mut() {
                if saved.password != s.refresh_token {
                    *saved = account_login(&s.uid, &saved.username, &s.refresh_token);
                    if let Err(e) = self.secrets.save(ACCOUNT_ENTRY, saved) {
                        log::line(&e);
                    }
                }
            }
            self.keep_session(s);
        }
        match out.result {
            Ok(docs) => {
                let mut changed = false;
                for (doc, content) in docs {
                    let data = match content {
                        Content::Providers(list) => {
                            self.apply_providers(list);
                            continue;
                        }
                        Content::Data(d) => d,
                    };
                    let Some(lib) = self.library_for_doc(&doc) else { continue };
                    match lib.merge_sync(&data) {
                        Ok(r) => changed |= r.local_changed,
                        Err(e) => log::line(&format!("sync: merge: {e}")),
                    }
                }
                self.acct.failed = false;
                self.acct.last = Some(account::now_secs());
                if changed {
                    log::line("sync: changes from other devices added");
                    self.screens.with(|c| c.library_changed());
                }
            }
            Err(Fail::SignedOut) => {
                self.account_forget();
                self.screens.with(|c| c.toast(cloudcore::MSG_SIGNED_OUT));
            }
            Err(Fail::Failed) => self.acct.failed = true,
        }
        self.update_facts();
        if std::mem::take(&mut self.acct.again) {
            self.cloud_sync();
        }
    }

    /// The account's providers (merged, newest change first): new ones join the list, signed
    /// in with the account's password (2026-12-20), or with "Enter password" when the account
    /// has none; ones removed on another device leave it (their folder stays); a newer login
    /// from the account replaces this PC's, and one with no password here takes the
    /// account's address and username.
    fn apply_providers(&mut self, list: Vec<SyncProvider>) {
        let had_none = self.providers.list.is_empty();
        let mut changed = false;
        for r in &list {
            log::add_secret(&r.username);
            log::add_secret(&r.password);
            let local = self.providers.list.iter().find(|p| p.name.trim() == r.name).map(|p| p.id.clone());
            match (local, r.removed) {
                (Some(id), true) => {
                    log::line(&format!("provider {id} was removed on another device"));
                    self.drop_provider(&id, true);
                    changed = true;
                }
                (Some(id), false) => {
                    let saved = self.secrets.load(&provider_entry(&id));
                    let Some(p) = self.providers.get(&id) else { continue };
                    let newer = r.at > p.at;
                    let take_login = !r.password.is_empty()
                        && match &saved {
                            None => true,
                            Some(l) => newer && (l.server != r.server || l.username != r.username || l.password != r.password),
                        };
                    if take_login {
                        let l = Login { server: r.server.clone(), username: r.username.clone(), password: r.password.clone() };
                        if let Err(e) = self.secrets.save(&provider_entry(&id), &l) {
                            log::line(&e);
                            continue;
                        }
                        log::line(&format!("provider {id}: login from the IPTViewer account"));
                    }
                    if let Some(p) = self.providers.get_mut(&id) {
                        if take_login || (saved.is_none() && newer && (p.server != r.server || p.username != r.username)) {
                            p.server = r.server.clone();
                            p.username = r.username.clone();
                            p.at = p.at.max(r.at);
                            self.statuses.remove(&id);
                            self.checking.remove(&id);
                            changed = true;
                        }
                    }
                }
                (None, false) => {
                    let id = self.providers.new_id(&self.root);
                    if !r.password.is_empty() {
                        let l = Login { server: r.server.clone(), username: r.username.clone(), password: r.password.clone() };
                        if let Err(e) = self.secrets.save(&provider_entry(&id), &l) {
                            log::line(&e);
                        }
                    }
                    log::line(&format!("provider {id} came from the IPTViewer account"));
                    self.providers.list.push(Provider { id, name: r.name.clone(), server: r.server.clone(), last_synced: None, username: r.username.clone(), at: r.at });
                    changed = true;
                }
                (None, true) => {}
            }
        }
        // the removals stay known, so they reach devices that still have them
        for r in list.iter().filter(|r| r.removed) {
            if !self.providers.removed.iter().any(|x| x.name == r.name && x.at >= r.at) {
                self.providers.note_removed(&r.name, r.at);
            }
        }
        self.providers.save(&self.root);
        if !changed {
            return;
        }
        self.show_providers(false);
        // the first start: Sign in gives way to the providers from the account
        if had_none && !self.providers.list.is_empty() && self.current.is_none() {
            self.screens.with(|c| {
                if c.screen == "login" && c.editing().is_none() {
                    c.go("providers", None, false);
                }
            });
        }
    }

    /// The library a document belongs to: the settings, or a provider's by its name.
    fn library_for_doc(&self, doc: &str) -> Option<Rc<Library>> {
        if doc == cloudcore::SETTINGS_DOC {
            return Some(self.settings.clone());
        }
        let p = self.providers.list.iter().find(|p| cloudcore::provider_doc(&p.name) == doc)?;
        if self.current.as_deref() == Some(p.id.as_str()) {
            return Some(self.lib.clone());
        }
        self.root.provider(&p.id).ok().and_then(|pp| Library::open(&pp.library()).ok()).map(Rc::new)
    }

    /// Settings › Sign out of sync: the account is forgotten on this PC; the lists stay.
    fn account_sign_out(&mut self) {
        self.account_forget();
        log::line("signed out of the IPTViewer account");
        self.update_facts();
    }

    fn account_forget(&mut self) {
        if let Err(e) = self.secrets.delete(ACCOUNT_ENTRY) {
            log::line(&e);
        }
        let (signing_no, sync_no) = (self.acct.signing_no, self.acct.sync_no + 1);
        self.acct = Acct { signing_no, sync_no, ..Default::default() };
    }

    // ------------------------------------------------------------ providers

    /// The Providers screen's rows; `check`: ask each provider about its account again
    /// (the last answer shows meanwhile).
    fn show_providers(&mut self, check: bool) {
        let now = account::now_secs() + self.offset;
        let mut rows = vec![];
        let ids: Vec<String> = self.providers.list.iter().map(|p| p.id.clone()).collect();
        for id in ids {
            if (check || !self.statuses.contains_key(&id)) && !self.checking.contains_key(&id) {
                self.check_status(&id);
            }
            let p = self.providers.get(&id).unwrap();
            let (status, tone) = self.statuses.get(&id).cloned().unwrap_or_else(labels::status_checking);
            let synced = p.last_synced.map(|t| labels::synced_line(&account::synced_label(t + self.offset, now))).unwrap_or_default();
            rows.push(ProviderRow { id: p.id.clone(), name: p.name.clone(), status, tone, synced });
        }
        self.screens.with(|c| c.set_providers(rows));
    }

    /// Asks the provider about the account, in the background (Providers screen status).
    fn check_status(&mut self, id: &str) {
        let Some(l) = self.secrets.load(&provider_entry(id)) else {
            let from_account = self.providers.get(id).is_some_and(|p| !p.username.is_empty());
            let status = if from_account { (MSG_ENTER_PASSWORD.to_string(), 0) } else { labels::status_signed_out() };
            self.statuses.insert(id.to_string(), status);
            return;
        };
        log::add_secret(&l.password);
        log::add_secret(&l.username);
        self.check_no += 1;
        let no = self.check_no;
        self.checking.insert(id.to_string(), no);
        let (ib, id, offset) = (self.inbox.clone(), id.to_string(), self.offset);
        let _ = std::thread::Builder::new().name("account-check".into()).spawn(move || {
            let client = Client::new(Credentials::new(&l.server, &l.username, &l.password));
            drop(l);
            // the status words are the core's
            let (text, tone) = match client.account() {
                Ok(a) => labels::provider_status(&a, account::now_secs(), offset),
                Err(e) => {
                    log::line(&format!("account check: {}", log::mask(&e.to_string())));
                    labels::status_unreachable()
                }
            };
            ib.send(Msg::Status(id, no, text, tone));
        });
    }

    /// Stops playing and anything running for the provider open now.
    fn stop_playing(&mut self) {
        if self.playing.is_some() {
            self.playing = None;
            self.video_do(|v| v.stop());
        }
        self.closing = None;
        self.waiting_play = None;
        self.art.set_playing(false);
        self.details.set_playing(false);
    }

    /// Opens a saved provider's folder: its library, catalogue, posters and login.
    // ------------------------------------------------------------------ export and import

    /// Each saved provider's name and library (the open one's is the one in use).
    fn libraries(&self) -> Vec<(String, Rc<Library>)> {
        let mut v = vec![];
        for p in &self.providers.list {
            let lib = if self.current.as_deref() == Some(p.id.as_str()) {
                Some(self.lib.clone())
            } else {
                self.root.provider(&p.id).ok().and_then(|pp| Library::open(&pp.library()).ok()).map(Rc::new)
            };
            match lib {
                Some(l) => v.push((p.name.clone(), l)),
                None => log::line("export/import: a provider's library could not be opened"),
            }
        }
        v
    }

    /// Settings › Export settings: the save dialog, then the file.
    fn export_settings(&mut self) {
        let owner = owner_of(self.screens.window().window());
        let Some(path) = self.files.save(owner, crate::backup::SUGGESTED) else { return };
        let libs = self.libraries();
        let refs: Vec<(String, &Library)> = libs.iter().map(|(n, l)| (n.clone(), l.as_ref())).collect();
        let done = crate::backup::write(&self.settings, &refs).map_err(|e| e.to_string()).and_then(|text| std::fs::write(&path, text).map_err(|e| e.to_string()));
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match done {
            Ok(()) => {
                log::line("settings exported");
                self.screens.with(|c| c.toast(&iptviewer_core::backup::saved_to(&name)));
            }
            Err(e) => {
                log::line(&format!("settings export failed: {e}"));
                self.screens.with(|c| c.toast(iptviewer_core::backup::NOT_SAVED));
            }
        }
    }

    /// Settings › Import settings, first press: the open dialog, then what the file would add.
    fn import_settings(&mut self) {
        let owner = owner_of(self.screens.window().window());
        let Some(path) = self.files.open(owner) else { return };
        let read = std::fs::read_to_string(&path).map_err(|_| iptviewer_core::backup::NOT_READ.to_string()).and_then(|t| crate::backup::read(&t));
        let b = match read {
            Ok(b) => b,
            Err(e) => {
                self.screens.with(|c| c.toast(&e));
                return;
            }
        };
        let libs = self.libraries();
        let changed = crate::backup::settings_changed(&self.settings, &b);
        let (lines, any) = iptviewer_core::backup::preview_lines(
            &b,
            |part| libs.iter().find(|(n, _)| *n == part.name).map(|(_, lib)| lib.merge_preview(&part.data).unwrap_or_default()),
            changed,
        );
        if !any {
            self.screens.with(|c| c.toast(iptviewer_core::backup::NOTHING_NEW));
            return;
        }
        let what = iptviewer_core::backup::join_lines(&lines);
        self.import_pending = Some(b);
        self.screens.with(|c| c.import_ready(&what));
    }

    /// Settings › Import settings, second press: add the file's lists and settings.
    fn import_confirmed(&mut self) {
        let Some(b) = self.import_pending.take() else { return };
        let libs = self.libraries();
        for part in &b.providers {
            if let Some((_, lib)) = libs.iter().find(|(n, _)| *n == part.name) {
                if let Err(e) = lib.merge_data(&part.data) {
                    log::line(&format!("settings import failed: {e}"));
                }
            }
        }
        for (k, v) in &b.settings {
            let _ = self.settings.set_setting_at(k, v, now_ms());
        }
        self.changed.set(true);
        log::line("settings imported");
        self.screens.with(|c| {
            c.library_changed();
            c.toast(iptviewer_core::backup::IMPORTED);
        });
    }

    /// `own_job`: the job running now is this provider's first sign-in (it carries on).
    fn switch_to(&mut self, id: &str, own_job: bool) {
        self.stop_playing();
        if !own_job {
            self.job = None;
            self.job_no += 1; // reports of a job still running for the old one are dropped
        }
        let paths = match self.root.provider(id) {
            Ok(p) => p,
            Err(e) => {
                log::line(&format!("provider folder: {e}"));
                return;
            }
        };
        let lib = match Library::open(&paths.library()) {
            Ok(l) => Rc::new(l),
            Err(e) => {
                log::line(&format!("library: {e}"));
                return;
            }
        };
        *self.lib_cell.borrow_mut() = lib.clone();
        self.lib = lib;
        self.loader.set_paths(paths.clone());
        self.paths = paths;
        self.current = Some(id.to_string());
        // versions up to 1.1 kept what was looked up here, for each provider
        let _ = std::fs::remove_file(self.paths.root.join("details.json"));
        if !own_job {
            self.expires = None; // the sign-in that opens it has just said
        }
        self.login = self.secrets.load(&provider_entry(id));
        if let Some(l) = &self.login {
            log::add_secret(&l.password);
            log::add_secret(&l.username);
        }
        self.client = self.login.as_ref().map(|l| Arc::new(Client::new(Credentials::new(&l.server, &l.username, &l.password))));
        let mut cat = CatalogueStore::open(&self.paths.catalogue()).and_then(|s| s.load());
        if let Ok(Some(c)) = &mut cat {
            crate::details::fill(&self.paths, c);
        }
        let cat = match cat {
            Ok(c) => c,
            Err(e) => {
                log::line(&format!("catalogue: {e}"));
                None
            }
        };
        match cat {
            Some(c) => self.apply_catalog(Arc::new(c)),
            None => {
                self.apply_catalog(Arc::new(Catalog::default()));
                self.catalog = None;
            }
        }
        self.screens.with(|c| c.set_offline(false));
        log::line(&format!("opened provider {id}"));
        // its lists from the account
        self.cloud_sync();
    }

    /// Providers › a provider: its Home (the first time: the sync; signed out: Sign in).
    fn open_provider(&mut self, id: &str) {
        let Some(p) = self.providers.get(id).cloned() else { return };
        if self.current.as_deref() != Some(id) || self.login.is_none() {
            self.switch_to(id, false);
        } else {
            self.stop_playing();
        }
        if self.login.is_none() {
            self.signin_for = Some(id.to_string());
            self.screens.with(|c| c.open_sign_in_as(&p.name, &p.server, &p.username));
        } else if self.catalog.is_none() {
            self.screens.with(|c| c.go("sync", None, false));
        } else {
            self.screens.with(|c| c.go("home", None, false));
            // opened for the first time since the app started: its catalogue is refreshed
            // in the background
            if self.job.is_none() && !self.refreshed.contains(id) {
                if let Some(l) = self.login.clone() {
                    self.start_job(Job::Refresh { login: l, quiet: true }, JobKind::Quiet);
                }
            }
        }
    }

    /// Providers › Remove (pressed twice): its login, lists, history and pictures go.
    fn remove_provider(&mut self, id: &str) {
        self.drop_provider(id, false);
    }

    /// `from_account`: removed on another device (its folder stays on this PC).
    fn drop_provider(&mut self, id: &str, from_account: bool) {
        if self.current.as_deref() == Some(id) {
            self.stop_playing();
            self.job = None;
            self.job_no += 1;
            self.current = None;
            self.login = None;
            self.client = None;
            // let go of its files before they are deleted
            *self.lib_cell.borrow_mut() = self.settings.clone();
            self.lib = self.settings.clone();
            self.paths = self.root.clone();
            self.loader.set_paths(self.root.clone());
            self.apply_catalog(Arc::new(Catalog::default()));
            self.catalog = None;
        }
        if from_account {
            self.providers.forget(&self.root, self.secrets.as_ref(), id);
        } else {
            self.providers.remove(&self.root, self.secrets.as_ref(), id, now_ms());
            self.changed.set(true);
        }
        self.statuses.remove(id);
        self.checking.remove(id);
        log::line(&format!("removed provider {id}"));
        if self.providers.list.is_empty() {
            self.signin_for = None;
            self.screens.with(|c| c.set_providers(vec![]));
            self.screens.with(|c| c.open_sign_in("", ""));
        } else {
            self.show_providers(false);
        }
    }

    /// Providers › Edit: the form, with the saved name, address and username (never the
    /// password).
    fn edit_provider(&mut self, id: &str) {
        let Some(p) = self.providers.get(id).cloned() else { return };
        let user = self.secrets.load(&provider_entry(id)).map(|l| {
            log::add_secret(&l.password);
            log::add_secret(&l.username);
            l.username.clone()
        });
        self.screens.with(|c| c.open_edit(id, &p.name, &p.server, user.as_deref().unwrap_or("")));
    }

    /// The edit form came back. A new name alone is saved at once; a changed address,
    /// username or password is checked with the provider first (`edit_checked`).
    fn provider_edited(&mut self, id: String, name: String, mut l: Login) {
        if self.providers.get(&id).is_none() {
            return;
        }
        let saved = self.secrets.load(&provider_entry(&id));
        if let Some(s) = &saved {
            log::add_secret(&s.password);
            log::add_secret(&s.username);
        }
        let typed_pass = !l.password.is_empty();
        if !typed_pass {
            match &saved {
                Some(s) => l.password = s.password.clone(),
                None => {
                    self.screens.with(|c| c.login_failed("This provider has no saved password. Enter it."));
                    return;
                }
            }
        }
        let same = saved.as_ref().is_some_and(|s| s.server == l.server && s.username == l.username && s.password == l.password);
        if same {
            self.save_edit(&id, name, None);
            return;
        }
        let (ib, id2, name2, l2) = (self.inbox.clone(), id, name, l.clone());
        let _ = std::thread::Builder::new().name("edit-check".into()).spawn(move || {
            let client = Client::new(Credentials::new(&l.server, &l.username, &l.password));
            drop(l);
            let r = match client.account() {
                Err(iptviewer_core::Error::Parse(_)) => Report::Unreadable,
                Err(e) => {
                    log::line(&format!("edit check: {}", log::mask(&e.to_string())));
                    Report::Unreachable
                }
                Ok(a) if !a.auth => Report::Refused(MSG_REFUSED_FALLBACK.into()),
                Ok(a) => Report::Accepted { expires: a.expires },
            };
            ib.send(Msg::EditChecked(id2, name2, l2, r));
        });
    }

    /// The provider's answer on an edited login: saved only if accepted, and only while the
    /// form still waits for it (Back drops it).
    fn edit_checked(&mut self, id: String, name: String, l: Login, r: Report) {
        if !self.screens.with(|c| c.editing() == Some(id.as_str())) {
            return;
        }
        match r {
            Report::Accepted { .. } => self.save_edit(&id, name, Some(l)),
            Report::Refused(msg) => self.screens.with(|c| c.login_failed(&msg)),
            Report::Unreadable => self.screens.with(|c| c.login_failed(MSG_UNREADABLE)),
            _ => self.screens.with(|c| c.login_failed(MSG_UNREACHABLE)),
        }
    }

    /// Keeps an edit: the name, and a login the provider accepted. The provider's folder,
    /// lists and history stay as they are.
    fn save_edit(&mut self, id: &str, name: String, login: Option<Login>) {
        if let Some(l) = &login {
            if let Err(e) = self.secrets.save(&provider_entry(id), l) {
                log::line(&e);
                self.screens.with(|c| c.login_failed("The login could not be saved in Windows' credential store."));
                return;
            }
        }
        let Some(p) = self.providers.get_mut(id) else { return };
        let (old, now) = (p.name.trim().to_string(), now_ms());
        p.name = name.trim().to_string();
        if let Some(l) = &login {
            p.server = l.server.clone();
        }
        p.at = now;
        let renamed = old != p.name;
        if renamed {
            self.providers.note_removed(&old, now);
        }
        self.providers.save(&self.root);
        self.changed.set(true);
        if let Some(l) = login {
            self.statuses.remove(id);
            self.checking.remove(id);
            if self.current.as_deref() == Some(id) {
                self.client = Some(Arc::new(Client::new(Credentials::new(&l.server, &l.username, &l.password))));
                self.login = Some(l);
            }
        }
        log::line(&format!("edited provider {id}"));
        self.screens.with(|c| c.edit_done());
        self.show_providers(false);
    }

    // ------------------------------------------------------------ posters the provider lacks

    /// Looks for a poster for slot `i` (on screen now): TVmaze (series), Wikipedia, else a
    /// frame of the stream.
    fn ask_art(&mut self, i: usize) {
        let (Some(cat), Some(&owner)) = (self.catalog.clone(), self.poster_owner.get(i)) else { return };
        // a channel's logo is the provider's or none: the coloured square stays
        let (series, idx) = match owner {
            convert::Owner::Movie(idx) => (false, idx),
            convert::Owner::Series(idx) => (true, idx),
            convert::Owner::Channel => return,
        };
        let list = if series { &cat.series } else { &cat.movies };
        let Some(t) = list.get(idx) else { return };
        let year = t.tags.year.iter().find_map(|y| y.trim().parse::<i32>().ok());
        let client = self.client.clone();
        let stream: Option<crate::art::StreamOf> = match client {
            None => None,
            Some(client) if !series => {
                let cat = cat.clone();
                Some(Box::new(move || playback::movie_url(&client, &cat, idx, None)))
            }
            Some(client) => {
                let sid = playback::series_id(&cat, idx);
                Some(Box::new(move || {
                    let info = client.series_info(sid?).ok()?;
                    let seasons = convert::seasons(&info);
                    let e = seasons.iter().flatten().next()?;
                    Some(playback::episode_url(&client, e))
                }))
            }
        };
        let key = format!("{}:{}", if series { "series" } else { "movie" }, t.key);
        self.art.ask(ArtJob { slot: i, key, series, title: t.title.clone(), year, stream });
    }

    // ------------------------------------------------------------ episodes

    fn ensure_info(&mut self, id: &str) {
        if let Some(s) = self.infos.get(id).cloned() {
            self.apply_info(id, &s);
            return;
        }
        if !self.info_asked.insert(id.to_string()) {
            return;
        }
        let (Some(client), Some(cat)) = (self.client.clone(), self.catalog.clone()) else { return };
        let Some((_, i)) = Ids::parse(id) else { return };
        let Some(sid) = playback::series_id(&cat, i) else { return };
        let (ib, no) = (self.inbox.clone(), self.cat_no);
        let id = id.to_string();
        let _ = std::thread::Builder::new().name("series-info".into()).spawn(move || {
            let r = client.series_info(sid).map_err(|e| log::mask(&e.to_string()));
            ib.send(Msg::SeriesInfo(no, id, r));
        });
    }

    fn series_info(&mut self, id: &str, r: Result<SeriesInfo, String>) {
        match r {
            Ok(info) => {
                let s = Arc::new(convert::seasons(&info));
                {
                    let mut lens = self.lens.borrow_mut();
                    for (si, season) in s.iter().enumerate() {
                        for (ei, e) in season.iter().enumerate() {
                            if let Some(d) = e.duration_secs.filter(|d| *d > 0) {
                                lens.insert(format!("{id}:{}:{}", si + 1, ei + 1), d);
                            }
                        }
                    }
                }
                self.infos.insert(id.to_string(), s.clone());
                self.apply_info(id, &s);
                if let Some((arg, start)) = self.waiting_play.clone() {
                    if arg.split(':').next() == Some(id) {
                        self.waiting_play = None;
                        self.start_play(&arg, start);
                    }
                }
            }
            Err(e) => {
                log::line(&format!("series info {id}: {e}"));
                self.info_asked.remove(id);
                if self.waiting_play.as_ref().is_some_and(|w| w.0.split(':').next() == Some(id)) {
                    self.waiting_play = None;
                    self.screens.with(|c| c.stream_error());
                }
            }
        }
    }

    fn apply_info(&mut self, id: &str, s: &[Vec<iptviewer_core::Episode>]) {
        let title = self.catalog.as_ref().and_then(|c| Ids::parse(id).and_then(|(_, i)| c.series.get(i))).map(|t| t.title.clone()).unwrap_or_default();
        let (counts, names) = convert::episode_lists(&title, s);
        self.screens.with(|c| c.set_episodes(id, counts, names));
    }

    // ------------------------------------------------------------ playing

    fn video_do(&self, f: impl FnOnce(&dyn Video) -> Result<(), String>) {
        if let Some(v) = &self.video {
            if let Err(e) = f(v.as_ref()) {
                log::line(&format!("player: {}", log::mask(&e)));
            }
        }
    }

    /// The stream for what the screens play, or `None` (then the error state shows).
    fn url_for(&mut self, arg: &str, start: f64) -> Result<Option<String>, ()> {
        let (Some(client), Some(cat)) = (self.client.clone(), self.catalog.clone()) else { return Err(()) };
        let mut parts = arg.split(':');
        let id = parts.next().unwrap_or("");
        let Some((kind, i)) = Ids::parse(id) else { return Err(()) };
        match kind {
            Kind::Live => {
                let version = self.screens.with(|c| c.playing_version());
                playback::channel_url(&client, &cat, i, version.as_deref()).map(Some).ok_or(())
            }
            Kind::Movie => {
                let version = self.screens.with(|c| c.playing_version());
                playback::movie_url(&client, &cat, i, version.as_deref()).map(Some).ok_or(())
            }
            Kind::Series => {
                let se: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(1);
                let ep: usize = parts.next().and_then(|x| x.parse().ok()).unwrap_or(1);
                let Some(s) = self.infos.get(id).cloned() else {
                    // the episode list is not here yet: play once it is
                    self.waiting_play = Some((format!("{id}:{se}:{ep}"), start));
                    self.ensure_info(id);
                    return Ok(None);
                };
                let e = s.get(se.wrapping_sub(1)).and_then(|x| x.get(ep.wrapping_sub(1))).ok_or(())?;
                Ok(Some(playback::episode_url(&client, e)))
            }
        }
    }

    fn start_play(&mut self, arg: &str, start: f64) {
        self.generation += 1;
        self.closing = None;
        if !self.media_tried {
            self.media_tried = true;
            self.media = crate::media::MediaButtons::start(owner_of(self.screens.window().window()), self.inbox.clone());
        }
        if let Some(m) = &self.media {
            m.set_playing(true);
        }
        let kind = Ids::parse(arg.split(':').next().unwrap_or("")).map(|x| x.0).unwrap_or(Kind::Movie);
        self.playing = Some(Playing { arg: arg.to_string(), kind, duration: 0.0, pos: start, prefs_done: false });
        self.tracks = Tracks::default();
        // no lookups while something plays
        self.art.set_playing(true);
        self.details.set_playing(true);
        let url = match self.url_for(arg, start) {
            Ok(Some(u)) => u,
            Ok(None) => return, // waiting for the episode list
            Err(()) => {
                log::line(&format!("play {arg}: no stream for it"));
                awake::set(false);
                self.screens.with(|c| c.stream_error());
                return;
            }
        };
        log::line(&format!("play {arg} from {start:.0}s"));
        let start = if kind == Kind::Live { 0.0 } else { start };
        // the level the volume bar shows, also after a channel or episode change
        let (vol, muted) = self.screens.with(|c| c.player_sound());
        let r = match &self.video {
            Some(v) => {
                let _ = v.set_mute(muted);
                let _ = v.set_volume(vol);
                v.load(&url, start)
            }
            None => Err("no player".into()),
        };
        drop(url);
        if let Err(e) = r {
            log::line(&format!("play {arg}: {}", log::mask(&e)));
            awake::set(false);
            self.screens.with(|c| c.stream_error_because(&playback::reason(&e)));
        } else {
            awake::set(true);
        }
    }

    /// Where playback of a position key starts (saved position − 5 s).
    fn start_of(&self, k: &str) -> f64 {
        let store = AppStore { lib: self.lib_cell.clone(), settings: self.settings.clone(), ids: self.ids.clone(), lens: self.lens.clone(), changed: self.changed.clone() };
        store.item(k).and_then(|it| self.lib.start_position(&it).ok()).unwrap_or(0.0)
    }

    fn frame_path(&self, k: &str) -> Option<PathBuf> {
        let store = AppStore { lib: self.lib_cell.clone(), settings: self.settings.clone(), ids: self.ids.clone(), lens: self.lens.clone(), changed: self.changed.clone() };
        let name = match store.item(k)? {
            WatchItem::Movie { key } => format!("movie:{key}"),
            WatchItem::Episode { series_key, season, episode } => format!("episode:{series_key}:{season}:{episode}"),
        };
        Some(self.paths.frame_of(&name))
    }

    fn action(&mut self, name: &str, arg: &str) {
        match name {
            "toggle" => {
                self.video_do(|v| if arg == "paused" { v.pause() } else { v.play() });
                if let Some(m) = &self.media {
                    m.set_playing(arg != "paused");
                }
            }
            "seek-to" => {
                let s: f64 = arg.parse().unwrap_or(0.0);
                if let Some(p) = &mut self.playing {
                    p.pos = s;
                }
                self.video_do(|v| v.seek_to(s));
            }
            "mute" => self.video_do(|v| v.set_mute(arg == "on")),
            "volume" => {
                let n: u32 = arg.parse().unwrap_or(80);
                self.video_do(|v| v.set_mute(false).and_then(|_| v.set_volume(n.min(100))));
            }
            "full-screen" => {
                let w = self.screens.window().window();
                w.set_fullscreen(!w.is_fullscreen());
            }
            "prev" | "next" | "channel" | "quality" => {
                let id = if name == "quality" { self.playing.as_ref().map(|p| p.arg.clone()).unwrap_or_default() } else { arg.to_string() };
                self.start_play(&id, 0.0);
            }
            "audio" => {
                if let Some(id) = self.tracks.audio.iter().find(|t| t.0 == arg).map(|t| t.1) {
                    self.video_do(|v| v.select_audio(Some(id)));
                }
            }
            "subs" => {
                if let Some(id) = self.tracks.subs.iter().find(|t| t.0 == arg).map(|t| t.1) {
                    self.video_do(|v| v.select_subtitle(id));
                }
            }
            "next-episode" => {
                let start = self.start_of(arg);
                self.start_play(arg, start);
            }
            "close" => self.close_video(),
            _ => {} // marks and skips are handled by the screens and the store
        }
    }

    /// Leaving the player: save the left-off picture, then stop (after the picture is
    /// written, or after 1 second at most).
    fn close_video(&mut self) {
        self.art.set_playing(false);
        self.details.set_playing(false);
        if let Some(m) = &self.media {
            m.stopped();
        }
        awake::set(false);
        let Some(p) = self.playing.take() else {
            self.video_do(|v| v.stop());
            return;
        };
        self.waiting_play = None;
        let frame = if p.kind != Kind::Live && p.pos > 1.0 { self.frame_path(&p.arg) } else { None };
        let Some(path) = frame else {
            self.video_do(|v| v.stop());
            return;
        };
        let g = self.generation;
        self.closing = Some((g, p.arg.clone()));
        self.video_do(|v| v.save_frame(&path));
        let ib = self.inbox.clone();
        let _ = std::thread::Builder::new().name("frame-wait".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            ib.send(Msg::FrameTimeout(g));
        });
    }

    fn player_event(&mut self, ev: PlayerEvent) {
        let live = self.playing.as_ref().is_some_and(|p| p.kind == Kind::Live);
        match ev {
            PlayerEvent::Loaded => {
                if let Some(p) = &mut self.playing {
                    p.prefs_done = false;
                }
            }
            PlayerEvent::Duration(d) => {
                if let Some(p) = &mut self.playing {
                    p.duration = d;
                }
            }
            PlayerEvent::Position(pos) => {
                let Some(p) = &mut self.playing else { return };
                p.pos = pos;
                let d = p.duration;
                if !live {
                    self.screens.with(|c| c.player_time(pos, d));
                }
            }
            PlayerEvent::Paused(b) => {
                if self.playing.is_some() {
                    awake::set(!b);
                }
                if self.playing.is_some() && !live {
                    self.screens.with(|c| c.player_paused(b));
                }
            }
            PlayerEvent::TracksChanged(list) => {
                if self.playing.is_none() {
                    return;
                }
                let first = self.playing.as_ref().is_some_and(|p| !p.prefs_done);
                if first {
                    self.playing.as_mut().unwrap().prefs_done = true;
                    let audio = self.settings.setting("audio").ok().flatten().unwrap_or_else(|| "Arabic".into());
                    let subs = self.settings.setting("subs").ok().flatten().unwrap_or_else(|| "Off".into());
                    if let Some(id) = playback::preferred(&list, TrackKind::Audio, &audio) {
                        if !list.iter().any(|t| t.id == id && t.kind == TrackKind::Audio && t.selected) {
                            self.video_do(|v| v.select_audio(Some(id)));
                        }
                    }
                    if subs == "Off" {
                        if list.iter().any(|t| t.kind == TrackKind::Subtitle && t.selected) {
                            self.video_do(|v| v.select_subtitle(None));
                        }
                    } else if let Some(id) = playback::preferred(&list, TrackKind::Subtitle, &subs) {
                        self.video_do(|v| v.select_subtitle(Some(id)));
                    }
                }
                self.tracks = playback::tracks(&list);
                let t = self.tracks.clone();
                self.screens.with(|c| c.set_tracks(t.audio.iter().map(|x| x.0.clone()).collect(), t.subs.iter().map(|x| x.0.clone()).collect(), t.audio_now.clone(), t.subs_now.clone()));
            }
            PlayerEvent::Ended(EndReason::Finished) => {
                if self.playing.is_none() {
                    return;
                }
                awake::set(false);
                if live {
                    log::line("live stream ended");
                    self.screens.with(|c| c.stream_error_because("The channel stopped sending."));
                } else {
                    self.screens.with(|c| c.player_ended());
                }
            }
            PlayerEvent::Ended(EndReason::Error(t)) => {
                log::line(&format!("stream error: {}", log::mask(&t)));
                if self.playing.is_some() {
                    awake::set(false);
                    self.screens.with(|c| c.stream_error_because(&playback::reason(&t)));
                }
            }
            PlayerEvent::Ended(EndReason::Stopped) | PlayerEvent::Buffering(_) => {}
            PlayerEvent::Error(t) => log::line(&format!("player: {}", log::mask(&t))),
            PlayerEvent::FrameSaved(r) => {
                let Some((g, key)) = self.closing.clone() else { return };
                if g != self.generation {
                    return;
                }
                self.closing = None;
                self.video_do(|v| v.stop());
                match r {
                    Ok(path) => {
                        self.asked_stills.insert(key.clone());
                        self.loader.ask(Fetch::Still(self.cat_no, key, path));
                    }
                    Err(e) => log::line(&format!("left-off picture: {}", log::mask(&e))),
                }
            }
        }
    }

    // ------------------------------------------------------------ for tests

    /// The screen showing now.
    pub fn screen(&self) -> String {
        self.screens.with(|c| c.screen.clone())
    }
    /// Is a sign-in or sync running?
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn catalog(&self) -> Option<Arc<Catalog>> {
        self.catalog.clone()
    }
    /// The number answers about this catalogue must carry (`cat_no`).
    pub fn catalogue_no(&self) -> u64 {
        self.cat_no
    }
    pub fn library(&self) -> Rc<Library> {
        self.lib.clone()
    }
    pub fn signed_in(&self) -> bool {
        self.login.is_some()
    }
    /// The provider open now.
    pub fn current(&self) -> Option<String> {
        self.current.clone()
    }
    pub fn providers(&self) -> Vec<Provider> {
        self.providers.list.clone()
    }
}

fn favourite_channels(lib: &Library) -> HashSet<String> {
    lib.favourites(FavouriteKind::Channel).unwrap_or_default().into_iter().collect()
}

/// Runs `f` on the real (winit) window; nothing on the tests' headless one.
/// The window's Windows handle, so a dialog belongs to it (0 with no real window).
pub(crate) fn owner_of(w: &slint::Window) -> isize {
    let mut h = 0;
    with_winit(w, |ww| {
        use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(wh) = ww.window_handle() {
            if let RawWindowHandle::Win32(r) = wh.as_raw() {
                h = r.hwnd.get();
            }
        }
    });
    h
}

fn with_winit(w: &slint::Window, f: impl FnOnce(&slint::winit_030::winit::window::Window)) {
    use slint::winit_030::WinitWindowAccessor;
    if w.has_winit_window() {
        w.with_winit_window(f);
    }
}

/// The screens' callbacks: each becomes a message.
fn wire_events(screens: &Screens, inbox: &Inbox) {
    let ev = screens.window().global::<Events>();
    let ib = inbox.clone();
    ev.on_sign_in_submitted(move |name, server, user, pass| {
        let l = Login { server: server.trim().trim_end_matches('/').to_string(), username: user.trim().to_string(), password: pass.to_string() };
        log::add_secret(&l.password);
        log::add_secret(&l.username);
        ib.send(Msg::SignIn(name.to_string(), l));
    });
    let ib = inbox.clone();
    ev.on_provider_chosen(move |id| ib.send(Msg::ProviderChosen(id.to_string())));
    let ib = inbox.clone();
    ev.on_provider_add(move || ib.send(Msg::ProviderAdd));
    let ib = inbox.clone();
    ev.on_provider_removed(move |id| ib.send(Msg::ProviderRemoved(id.to_string())));
    let ib = inbox.clone();
    ev.on_provider_edit(move |id| ib.send(Msg::ProviderEdit(id.to_string())));
    let ib = inbox.clone();
    ev.on_provider_edited(move |id, name, server, user, pass| {
        let l = Login { server: server.trim().trim_end_matches('/').to_string(), username: user.trim().to_string(), password: pass.to_string() };
        log::add_secret(&l.password);
        log::add_secret(&l.username);
        ib.send(Msg::ProviderEdited(id.to_string(), name.trim().to_string(), l));
    });
    let ib = inbox.clone();
    ev.on_export_settings(move || ib.send(Msg::ExportSettings));
    let ib = inbox.clone();
    ev.on_import_settings(move || ib.send(Msg::ImportSettings));
    let ib = inbox.clone();
    ev.on_import_confirmed(move || ib.send(Msg::ImportConfirmed));
    let ib = inbox.clone();
    ev.on_account_sign_in(move |email, password, create| {
        log::add_secret(&password);
        log::add_secret(email.trim());
        ib.send(Msg::AccountSignIn(email.trim().to_string(), password.to_string(), create));
    });
    let ib = inbox.clone();
    ev.on_account_forgot(move |email| ib.send(Msg::AccountForgot(email.trim().to_string())));
    let ib = inbox.clone();
    ev.on_account_sync_now(move || ib.send(Msg::AccountSyncNow));
    let ib = inbox.clone();
    ev.on_update_now(move || ib.send(Msg::UpdateNow));
    let ib = inbox.clone();
    ev.on_account_sign_out(move || ib.send(Msg::AccountSignOut));
    // the frameless window's own controls act at once (a drag must start while the
    // button is still down); with no real window (tests) they do nothing
    let w = screens.window().as_weak();
    ev.on_window_action(move |name| {
        let Some(win) = w.upgrade() else { return };
        if name == "close" {
            let _ = win.hide();
            let _ = slint::quit_event_loop();
            return;
        }
        with_winit(win.window(), |ww| match name.as_str() {
            "minimize" => ww.set_minimized(true),
            "maximize" => ww.set_maximized(!ww.is_maximized()),
            _ => {}
        });
    });
    let w = screens.window().as_weak();
    ev.on_window_drag(move || {
        if let Some(win) = w.upgrade() {
            with_winit(win.window(), |ww| {
                let _ = ww.drag_window();
            });
        }
    });
    let w = screens.window().as_weak();
    ev.on_window_resize(move |dir| {
        use slint::winit_030::winit::window::ResizeDirection as D;
        let d = match dir.as_str() {
            "n" => D::North,
            "s" => D::South,
            "e" => D::East,
            "w" => D::West,
            "ne" => D::NorthEast,
            "nw" => D::NorthWest,
            "se" => D::SouthEast,
            "sw" => D::SouthWest,
            _ => return,
        };
        if let Some(win) = w.upgrade() {
            with_winit(win.window(), |ww| {
                let _ = ww.drag_resize_window(d);
            });
        }
    });
    let ib = inbox.clone();
    ev.on_sign_out(move || ib.send(Msg::SignOut));
    let ib = inbox.clone();
    ev.on_favourite_toggled(move |id, on| ib.send(Msg::Favourite(id.to_string(), on)));
    let ib = inbox.clone();
    ev.on_open_title(move |id| ib.send(Msg::OpenTitle(id.to_string())));
    let ib = inbox.clone();
    ev.on_play(move |arg, start| ib.send(Msg::Play(arg.to_string(), start)));
    let ib = inbox.clone();
    ev.on_player_action(move |name, arg| ib.send(Msg::Action(name.to_string(), arg.to_string())));
    let ib = inbox.clone();
    ev.on_retry_stream(move |_| ib.send(Msg::Retry));
    let ib = inbox.clone();
    ev.on_try_other_version(move |channel, _| ib.send(Msg::OtherVersion(channel.to_string())));
    let ib = inbox.clone();
    ev.on_search_text_changed(move |q| ib.send(Msg::SearchText(q.to_string())));
    let ib = inbox.clone();
    ev.on_setting_changed(move |k, v| ib.send(Msg::Setting(k.to_string(), v.to_string())));
    // My list, settings, marks and clearing are saved by the store as they happen;
    // the catalogue refresh comes through `Hook::Refresh` (and the first sync through the sync screen opening); export and import of
    // settings are not part of this version.
}
