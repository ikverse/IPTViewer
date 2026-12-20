//! Live TV › Matches (docs/matches.md): beIN's football schedule and the team logos,
//! downloaded on background threads. The rules (what is kept, Egypt time, linking to the
//! provider's channels, logo names) are the core's (`iptviewer_core::matches`); this part
//! only fetches and keeps.
//!
//! - The saved schedule is `matches.json` in the data folder (the same for every provider);
//!   logos are kept in `teams\`.
//! - The schedule is fetched every 3 hours (10 minutes after a failure), and at once when
//!   asked (the catalogue is ready, Settings › Matches turned on, the refresh button, Try
//!   again). Nothing starts while a video plays, or while Settings › Matches is off.
//! - Logos: one lookup and one picture download at a time, TheSportsDB at most every 2
//!   seconds, a 10-minute pause when a service refuses (429) or cannot be reached.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use iptviewer_core::matches::{self, LogoStep, Sources, Store, View};
use iptviewer_core::Catalog;

use crate::paths::{fnv, Paths};
use crate::posters::{decode, Pic};
use crate::{account, log};

const LIST_BYTES_MAX: u64 = 32 * 1024 * 1024;
const LOGO_BYTES_MAX: u64 = 2 * 1024 * 1024;
const LOGO_SIZE: (u32, u32) = (80, 80);

/// What a background download brought back.
pub enum Got {
    /// "channels" or "schedule": the answer, or None when the download failed
    List(&'static str, Option<String>),
    /// a logo lookup: the answer, or the failure (an HTTP status, 0 when unreachable)
    Lookup(LogoStep, Result<String, u16>),
    /// a logo picture (its address), None when it could not be had
    Logo(String, Option<Pic>),
}

/// What the app does after `Matches::got`.
pub enum After {
    /// the saved schedule or logos changed: draw Matches again
    Changed,
    /// a logo picture arrived
    Logo(String, Option<Pic>),
    Nothing,
}

pub struct Matches {
    store: Rc<RefCell<Store>>,
    /// goes up whenever the store changes (the screens' view cache follows it)
    version: Rc<Cell<u64>>,
    src: Sources,
    file: PathBuf,
    teams: PathBuf,
    agent: ureq::Agent,
    done: Arc<dyn Fn(Got) + Send + Sync>,
    list_busy: bool,
    /// fetch the schedule at the next chance, due or not
    force: bool,
    /// the channel list could not be had at this time: not asked again for 10 minutes
    channels_failed: i64,
    lookups: VecDeque<LogoStep>,
    lookup_busy: bool,
    pause_until: i64,
    pics_asked: HashSet<String>,
    pics: Vec<String>,
    pic_busy: bool,
}

impl Matches {
    /// Reads the saved schedule; `done` is called on a background thread with each answer.
    pub fn new(root: &Paths, src: Sources, done: Arc<dyn Fn(Got) + Send + Sync>) -> Matches {
        let file = root.matches();
        let teams = root.teams();
        let _ = std::fs::create_dir_all(&teams);
        let store = std::fs::read_to_string(&file).map(|t| Store::from_text(&t)).unwrap_or_default();
        Matches {
            store: Rc::new(RefCell::new(store)),
            version: Rc::new(Cell::new(0)),
            src,
            file,
            teams,
            agent: agent(),
            done,
            list_busy: false,
            force: false,
            channels_failed: i64::MIN / 2,
            lookups: VecDeque::new(),
            lookup_busy: false,
            pause_until: 0,
            pics_asked: HashSet::new(),
            pics: vec![],
            pic_busy: false,
        }
    }

    /// Where the screens get their cards: the saved schedule linked to this catalogue's
    /// channels, worked out once a minute per filter (and when the schedule changes).
    pub fn source(&self, cat: Arc<Catalog>, days: i64) -> Rc<dyn Fn(&str) -> View> {
        let (store, version) = (self.store.clone(), self.version.clone());
        let cache: RefCell<HashMap<String, (u64, i64, View)>> = RefCell::new(HashMap::new());
        Rc::new(move |filter: &str| {
            let now = account::now_secs();
            let key = (version.get(), now / 60);
            if let Some((g, m, v)) = cache.borrow().get(filter) {
                if (*g, *m) == key {
                    return v.clone();
                }
            }
            let v = matches::view(&store.borrow(), &cat.channels, now, filter, days);
            cache.borrow_mut().insert(filter.to_string(), (key.0, key.1, v.clone()));
            v
        })
    }

    /// Starts what is due: beIN's channel list (weekly), the schedule (every 3 hours, or now
    /// when `force`), then the logo lookups waiting. `on`: Settings › Matches.
    pub fn run(&mut self, cat: Option<&Catalog>, on: bool, playing: bool, force: bool) {
        self.force |= force;
        if !on || playing {
            return;
        }
        self.next_lookup();
        self.next_pic();
        let Some(cat) = cat else { return };
        if self.list_busy {
            return;
        }
        let now = account::now_secs();
        let st = self.store.borrow();
        if matches::channels_due(&st, now) && now - self.channels_failed >= matches::RETRY_AFTER {
            let url = matches::channels_url(&self.src);
            drop(st);
            self.fetch_list("channels", url);
        } else if self.force || matches::schedule_due(&st, now) {
            let url = matches::schedule_url(&st, &self.src, &cat.channels, now, matches::DAYS_WIDE);
            drop(st);
            self.force = false;
            if let Some(url) = url {
                self.fetch_list("schedule", url);
            }
        }
    }

    fn fetch_list(&mut self, kind: &'static str, url: String) {
        self.list_busy = true;
        let (agent, done) = (self.agent.clone(), self.done.clone());
        let _ = std::thread::Builder::new().name("matches".into()).spawn(move || {
            let r = get(&agent, &url, LIST_BYTES_MAX).and_then(|b| String::from_utf8(b).map_err(|_| 0));
            if let Err(code) = &r {
                log::line(&format!("matches: the {kind} download failed ({code})"));
            }
            done(Got::List(kind, r.ok()));
        });
    }

    /// Takes an answer in. `on` and `playing` as for `run` (the next step starts at once).
    pub fn got(&mut self, g: Got, cat: Option<&Catalog>, on: bool, playing: bool) -> After {
        let now = account::now_secs();
        let after = match g {
            Got::List(kind, body) => {
                self.list_busy = false;
                let mut st = self.store.borrow_mut();
                match (kind, body) {
                    ("channels", Some(t)) => {
                        if let Err(e) = matches::read_channels(&mut st, &t, now) {
                            log::line(&format!("matches: beIN's channel list: {e}"));
                            self.channels_failed = now;
                        }
                        // the schedule follows straight away
                        self.force = true;
                    }
                    ("channels", None) => {
                        self.channels_failed = now;
                        if st.channels.is_empty() {
                            matches::schedule_failed(&mut st, now);
                        } else {
                            self.force = true;
                        }
                    }
                    (_, Some(t)) => match matches::read_schedule(&mut st, &t, now) {
                        Ok(n) => log::line(&format!("matches: {n} matches saved")),
                        Err(e) => log::line(&format!("matches: the schedule could not be read: {e}")),
                    },
                    (_, None) => matches::schedule_failed(&mut st, now),
                }
                drop(st);
                self.save();
                After::Changed
            }
            Got::Lookup(step, r) => {
                self.lookup_busy = false;
                match r {
                    Ok(body) => {
                        matches::read_logos(&mut self.store.borrow_mut(), &self.src, &step, &body, now);
                        self.save();
                        After::Changed
                    }
                    Err(code) => {
                        // refused (429) or unreachable: wait, then ask again
                        log::line(&format!("matches: a logo lookup failed ({code}); waiting 10 minutes"));
                        self.pause_until = now + matches::RETRY_AFTER;
                        self.lookups.push_front(step);
                        After::Nothing
                    }
                }
            }
            Got::Logo(url, pic) => {
                self.pic_busy = false;
                After::Logo(url, pic)
            }
        };
        self.run(cat, on, playing, false);
        after
    }

    /// Matches is drawn with this filter: look up the logos its cards still lack.
    pub fn shown(&mut self, filter: &str, cat: Option<&Catalog>, on: bool, playing: bool) {
        let Some(cat) = cat else { return };
        let now = account::now_secs();
        let st = self.store.borrow();
        let v = matches::view(&st, &cat.channels, now, filter, matches::DAYS_WIDE);
        let cards: Vec<&matches::Card> = v.groups.iter().flat_map(|g| &g.cards).collect();
        let steps = matches::logo_steps(&st, &self.src, &cards, now);
        drop(st);
        self.lookups = steps.into();
        if on && !playing {
            self.next_lookup();
        }
    }

    fn next_lookup(&mut self) {
        if self.lookup_busy || account::now_secs() < self.pause_until {
            return;
        }
        let Some(step) = self.lookups.pop_front() else { return };
        self.lookup_busy = true;
        let (agent, done) = (self.agent.clone(), self.done.clone());
        let _ = std::thread::Builder::new().name("team-lookup".into()).spawn(move || {
            // TheSportsDB asks for no more than one search every 2 seconds
            if step.service == "tsdb" {
                std::thread::sleep(Duration::from_secs(2));
            }
            let r = get(&agent, &step.url, LIST_BYTES_MAX).and_then(|b| String::from_utf8(b).map_err(|_| 0));
            done(Got::Lookup(step, r));
        });
    }

    /// A logo on a card is not loaded: from the teams folder, else downloaded once.
    pub fn want_logo(&mut self, url: &str) {
        if !matches::logo_allowed(&self.src, url) || !self.pics_asked.insert(url.to_string()) {
            return;
        }
        self.pics.push(url.to_string());
        self.next_pic();
    }

    fn next_pic(&mut self) {
        if self.pic_busy {
            return;
        }
        // the newest first: what is on screen now
        let Some(url) = self.pics.pop() else { return };
        self.pic_busy = true;
        let (agent, done) = (self.agent.clone(), self.done.clone());
        let file = self.teams.join(format!("{:016x}.img", fnv(&url)));
        let _ = std::thread::Builder::new().name("team-logo".into()).spawn(move || {
            let pic = std::fs::read(&file).ok().and_then(|b| decode(&b, LOGO_SIZE)).or_else(|| {
                let bytes = get(&agent, &url, LOGO_BYTES_MAX).ok()?;
                let pic = decode(&bytes, LOGO_SIZE)?;
                let tmp = file.with_extension("part");
                if std::fs::write(&tmp, &bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, &file);
                }
                Some(pic)
            });
            done(Got::Logo(url, pic));
        });
    }

    /// A picture that could not be had is asked for again the next time it shows.
    pub fn logo_failed(&mut self, url: &str) {
        self.pics_asked.remove(url);
    }

    fn save(&self) {
        self.version.set(self.version.get() + 1);
        let tmp = self.file.with_extension("part");
        if std::fs::write(&tmp, self.store.borrow().to_text()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.file);
        }
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    // beIN refuses a request with no browser-like name; ours is enough
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(60))).tls_config(tls).user_agent(matches::USER_AGENT).build().into()
}

/// The answer's bytes, or the HTTP status (0 when the server could not be reached).
fn get(agent: &ureq::Agent, url: &str, max: u64) -> Result<Vec<u8>, u16> {
    match agent.get(url).call() {
        Ok(mut r) => r.body_mut().with_config().limit(max).read_to_vec().map_err(|_| 0),
        Err(ureq::Error::StatusCode(c)) => Err(c),
        Err(_) => Err(0),
    }
}
