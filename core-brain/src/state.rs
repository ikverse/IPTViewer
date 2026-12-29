//! What the brain holds and every call of `samsung/contract/brain.d.ts`, made from the core's
//! rules the same way the PC app makes its screens (`pc/crates/app/src/store.rs`,
//! `pc/crates/ui/src/controller.rs`).
//!
//! - The login stays in memory here: never saved, never in an error text. Only stream and
//!   provider request addresses carry it (the Xtream format).
//! - Watch state, My list, favourites and marks live in a [`MemLibrary`] per open provider;
//!   settings in another, shared by every provider. After a change the brain hands back the
//!   bytes to save.
//! - Times are kept in milliseconds, as the PC keeps them, so a settings file moves between
//!   the PC and the TV with "the newer position wins" still right.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use iptviewer_core::art;
use iptviewer_core::backup;
use iptviewer_core::files;
use iptviewer_core::labels::{self, AccountOutcome};
use iptviewer_core::matches;
use iptviewer_core::ratings::Rating;
use iptviewer_core::rules;
use iptviewer_core::xtream::{self, api_url, stream_url, LIST_ACTIONS};
use iptviewer_core::{Catalog, Credentials, Episode, Facet, FavouriteKind, MemLibrary, NextEpisode, ProviderLists, SearchIndex, Title, WatchItem};
use serde_json::{json, Value};

use crate::ids::{self, Kind, Places, Pos};
use crate::views;

/// Why a call failed (`BrainError`).
pub struct Fail {
    pub kind: &'static str,
    pub message: String,
}

pub type Out = Result<Value, Fail>;

fn fail(kind: &'static str, message: impl Into<String>) -> Fail {
    Fail { kind, message: message.into() }
}
fn invalid(what: &str) -> Fail {
    fail("invalid", what.to_string())
}
fn no_catalogue() -> Fail {
    fail("no-catalogue", "There is no catalogue yet. Sync the provider's lists first.")
}
fn no_login() -> Fail {
    fail("no-login", "No provider is signed in.")
}

const CATALOGUE_FORMAT: &str = "IPTViewer catalogue";
const CATALOGUE_VERSION: i64 = 1;

const SETTING_TITLES: [(&str, &str); 5] = [("autoskip", "Skip intro automatically"), ("audio", "Preferred audio"), ("subs", "Subtitles by default"), ("textsize", "Text size"), ("matches", "Matches")];

/// A catalogue ready for browsing: the lists, where each key sits, and the search index
/// (made at the first search, or when the worker is idle, so Home need not wait for it).
struct Ready {
    cat: Catalog,
    places: Places,
    index: OnceCell<SearchIndex>,
}

/// Writes nowhere and keeps the 64-bit FNV-1a hash of what was written: the same bytes give
/// the same number in every build of the app.
struct Print(u64);

impl std::io::Write for Print {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        for &x in b {
            self.0 = (self.0 ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What a catalogue holds as one number, to tell whether a refresh brought anything new. Taken
/// from a catalogue just built: before its sync time and before looked-up details go in.
fn fingerprint(cat: &Catalog) -> Option<u64> {
    let mut p = Print(0xcbf2_9ce4_8422_2325);
    serde_json::to_writer(&mut p, cat).ok()?;
    Some(p.0)
}

/// Where the titles were in the catalogue before the open one: a number per key, by place
/// (the keys themselves would take megabytes).
#[derive(Default)]
struct Before {
    movies: Vec<u64>,
    series: Vec<u64>,
    channels: Vec<u64>,
}

fn key_number(key: &str) -> u64 {
    let mut p = Print(0xcbf2_9ce4_8422_2325);
    let _ = std::io::Write::write(&mut p, key.as_bytes());
    p.0
}

impl Before {
    fn new(cat: &Catalog) -> Before {
        Before {
            movies: cat.movies.iter().map(|t| key_number(&t.key)).collect(),
            series: cat.series.iter().map(|t| key_number(&t.key)).collect(),
            channels: cat.channels.iter().map(|c| key_number(&c.key)).collect(),
        }
    }
}

fn place<'a>(mut keys: impl Iterator<Item = &'a str>, number: u64) -> Option<usize> {
    keys.position(|k| key_number(k) == number)
}

impl Ready {
    fn index(&self) -> &SearchIndex {
        self.index.get_or_init(|| SearchIndex::new(&self.cat))
    }
}

#[derive(Default)]
pub struct State {
    login: Option<Credentials>,
    /// the lists read since the last build
    lists: ProviderLists,
    ready: Option<Ready>,
    /// the open catalogue's fingerprint (None: saved before there were any)
    print: Option<u64>,
    /// the catalogue before the last refresh that changed something (see `moved_ids`)
    before: Option<Before>,
    /// the open provider's watch state, My list, favourites and marks
    pub(crate) lib: MemLibrary,
    /// the shared settings
    pub(crate) settings: MemLibrary,
    /// now, in Unix milliseconds (set before each call): when a removal or a setting
    /// happened, so the IPTViewer account keeps the newest change
    pub now: i64,
    /// the IPTViewer account (`account.rs`)
    pub(crate) cloud: crate::account::Cloud,
    /// series place -> its episodes by season (`[season - 1][episode - 1]`), once read
    episodes: HashMap<usize, Vec<Vec<Episode>>>,
    /// the last Movies or Series list asked for ("movies|{filters}") and the places in it,
    /// so its next pages are not filtered again
    pages: RefCell<Option<(String, Vec<usize>)>>,
    pub lib_changed: bool,
    pub settings_changed: bool,
    /// Live TV › Matches: the schedule, beIN's channels and the team logos found
    matches: matches::Store,
    pub matches_changed: bool,
    /// years, countries, languages, genres and ratings looked up, for all providers
    details: files::Store,
    /// the details files being read
    job: Option<files::Job>,
    /// `details` knows more than the open catalogue shows
    unfilled: bool,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}
fn ms(seconds: f64) -> i64 {
    (seconds * 1000.0).round() as i64
}

impl State {
    pub fn new() -> State {
        State::default()
    }

    // ------------------------------------------------------------------ helpers

    fn ready(&self) -> Result<&Ready, Fail> {
        self.ready.as_ref().ok_or_else(no_catalogue)
    }

    fn login(&self) -> Result<&Credentials, Fail> {
        self.login.as_ref().ok_or_else(no_login)
    }

    fn movie(&self, id: &str) -> Result<(usize, &Title), Fail> {
        let r = self.ready()?;
        match ids::parse(id) {
            Some((Kind::Movie, i)) => r.cat.movies.get(i).map(|t| (i, t)).ok_or_else(|| invalid("Unknown movie")),
            _ => Err(invalid("Unknown movie")),
        }
    }

    fn series(&self, id: &str) -> Result<(usize, &Title), Fail> {
        let r = self.ready()?;
        match ids::parse(id) {
            Some((Kind::Series, i)) => r.cat.series.get(i).map(|t| (i, t)).ok_or_else(|| invalid("Unknown series")),
            _ => Err(invalid("Unknown series")),
        }
    }

    /// A movie or series: (is it a series, place, title).
    fn title(&self, id: &str) -> Result<(bool, usize, &Title), Fail> {
        match ids::parse(id) {
            Some((Kind::Movie, _)) => self.movie(id).map(|(i, t)| (false, i, t)),
            Some((Kind::Series, _)) => self.series(id).map(|(i, t)| (true, i, t)),
            _ => Err(invalid("Unknown title")),
        }
    }

    fn channel_place(&self, id: &str) -> Result<usize, Fail> {
        let r = self.ready()?;
        match ids::parse(id) {
            Some((Kind::Live, i)) if i < r.cat.channels.len() => Ok(i),
            _ => Err(invalid("Unknown channel")),
        }
    }

    /// The kind and stable key the library keeps an id under.
    fn kind_key(&self, id: &str) -> Result<(FavouriteKind, String), Fail> {
        match ids::parse(id) {
            Some((Kind::Live, _)) => {
                let i = self.channel_place(id)?;
                Ok((FavouriteKind::Channel, self.ready()?.cat.channels[i].key.clone()))
            }
            _ => {
                let (series, _, t) = self.title(id)?;
                Ok((if series { FavouriteKind::Series } else { FavouriteKind::Movie }, t.key.clone()))
            }
        }
    }

    fn pos(&self, key: &str) -> Result<Pos, Fail> {
        let p = ids::parse_pos(key).ok_or_else(|| invalid("Unknown position"))?;
        let r = self.ready()?;
        let len = if p.kind == Kind::Movie { r.cat.movies.len() } else { r.cat.series.len() };
        if p.index >= len {
            return Err(invalid("Unknown position"));
        }
        Ok(p)
    }

    /// The library's watch item for a position key.
    fn item(&self, p: &Pos) -> Result<WatchItem, Fail> {
        let r = self.ready()?;
        Ok(match p.kind {
            Kind::Movie => WatchItem::movie(&r.cat.movies[p.index].key),
            _ => WatchItem::episode(&r.cat.series[p.index].key, p.season as i64, p.episode as i64),
        })
    }

    /// Episodes per season of a series, once read (empty before).
    fn season_counts(&self, series: usize) -> Vec<u32> {
        self.episodes.get(&series).map(|s| s.iter().map(|e| e.len() as u32).collect()).unwrap_or_default()
    }

    fn episodes_in(&self, series: usize, season: u32) -> u32 {
        if season == 0 { 0 } else { self.season_counts(series).get(season as usize - 1).copied().unwrap_or(0) }
    }

    fn episode(&self, series: usize, season: u32, episode: u32) -> Option<&Episode> {
        self.episodes.get(&series)?.get((season as usize).checked_sub(1)?)?.get((episode as usize).checked_sub(1)?)
    }

    /// The length of a movie or episode: the saved one, else the provider's; 0 when unknown.
    fn len_of(&self, p: &Pos) -> i64 {
        if let Some(l) = self.item(p).ok().and_then(|i| self.lib.position(&i)).map(|x| x.len).filter(|l| *l > 0.0) {
            return l.round() as i64;
        }
        if p.kind == Kind::Series {
            if let Some(d) = self.episode(p.index, p.season, p.episode).and_then(|e| e.duration_secs).filter(|d| *d > 0) {
                return d;
            }
        }
        0
    }

    fn in_list(&self, series: bool, t: &Title) -> bool {
        self.lib.is_favourite(if series { FavouriteKind::Series } else { FavouriteKind::Movie }, &t.key)
    }

    fn tile(&self, series: bool, i: usize, t: &Title) -> Value {
        let id = if series { ids::series_id(i) } else { ids::movie_id(i) };
        views::tile(id, t, series, self.in_list(series, t), self.rating(series, t))
    }

    /// A tile for a title the rules picked (they hand back references into the lists).
    fn tile_of(&self, series: bool, t: &Title) -> Option<Value> {
        let r = self.ready.as_ref()?;
        let i = *(if series { &r.places.series } else { &r.places.movies }).get(&t.key)?;
        Some(self.tile(series, i, t))
    }

    fn channel_row(&self, i: usize) -> Value {
        let c = &self.ready.as_ref().unwrap().cat.channels[i];
        views::channel_row(ids::channel_id(i), c, self.lib.is_favourite(FavouriteKind::Channel, &c.key))
    }

    fn set_ready(&mut self, mut cat: Catalog) -> Value {
        self.details.fill(&mut cat);
        self.unfilled = false;
        let places = Places::new(&cat);
        self.episodes.clear();
        self.pages.replace(None);
        self.ready = Some(Ready { cat, places, index: OnceCell::new() });
        self.summary_of()
    }

    /// Makes the search index now if it is not made yet (the worker asks when it is idle).
    pub fn warm_search(&self) -> Out {
        if let Some(r) = &self.ready {
            r.index();
        }
        Ok(Value::Null)
    }

    fn summary_of(&self) -> Value {
        match &self.ready {
            Some(r) => json!({ "channels": r.cat.channels.len(), "movies": r.cat.movies.len(), "series": r.cat.series.len(), "lastSynced": r.cat.last_synced }),
            None => Value::Null,
        }
    }

    // ------------------------------------------------------------------ provider

    pub fn set_login(&mut self, a: &Value) -> Out {
        self.login = Some(Credentials::new(&s(a, "server"), &s(a, "username"), &s(a, "password")));
        Ok(Value::Null)
    }

    pub fn clear_login(&mut self) -> Out {
        self.login = None;
        Ok(Value::Null)
    }

    pub fn requests(&self) -> Out {
        let c = self.login()?;
        let lists: Vec<Value> = LIST_ACTIONS.iter().map(|a| json!({ "action": a, "url": api_url(c, Some(a), &[]) })).collect();
        Ok(json!({ "account": api_url(c, None, &[]), "lists": lists }))
    }

    pub fn mask(&self, text: &str) -> String {
        match &self.login {
            Some(c) => c.mask(text),
            None => text.to_string(),
        }
    }

    /// `now` is added by the worker (the contract's call has none).
    pub fn read_account(&self, text: &str, tz: i64, now: i64) -> Out {
        let a = xtream::parse_account(text).map_err(|_| fail("parse", "The provider's answer could not be read. Check the server address."))?;
        let check = match labels::account_outcome(&a, now) {
            AccountOutcome::Accepted { expires } => json!({
                "state": "active", "expires": expires, "accountLine": labels::account_line(expires, tz),
                "expiredSentence": labels::expired_sentence(expires, tz), "refusedText": "",
            }),
            AccountOutcome::Expired(expires) => json!({
                "state": "expired", "expires": expires, "accountLine": labels::account_line(expires, tz),
                "expiredSentence": labels::expired_sentence(expires, tz), "refusedText": "",
            }),
            AccountOutcome::Refused(text) => json!({
                "state": "refused", "expires": a.expires, "accountLine": labels::account_line(a.expires, tz),
                "expiredSentence": labels::expired_sentence(a.expires, tz), "refusedText": text,
                // a banned or disabled account was accepted as a login: the Providers line
                // reads its dates, as on the PC
                "_auth": a.auth,
            }),
        };
        Ok(check)
    }

    pub fn provider_line(&self, state: &Value, tz: i64, now: i64) -> Out {
        let (status, tone) = match s(state, "kind").as_str() {
            "checking" => labels::status_checking(),
            "signed-out" => labels::status_signed_out(),
            "unreachable" => labels::status_unreachable(),
            "checked" => {
                let c = state.get("check").cloned().unwrap_or(Value::Null);
                let expires = c.get("expires").and_then(|x| x.as_i64());
                let auth = match s(&c, "state").as_str() {
                    "refused" => c.get("_auth").and_then(|x| x.as_bool()).unwrap_or(false),
                    _ => true,
                };
                let status = if s(&c, "state") == "expired" { "Expired" } else { "Active" };
                let a = iptviewer_core::Account { auth, status: status.into(), expires, ..Default::default() };
                labels::provider_status(&a, now, tz)
            }
            _ => return Err(invalid("Unknown provider state")),
        };
        Ok(json!({ "status": status, "tone": tone }))
    }

    // ------------------------------------------------------------------ catalogue

    pub fn read_list(&mut self, action: &str, text: &str) -> Out {
        let bad = |_| fail("parse", "The provider's list could not be read.");
        let l = &mut self.lists;
        let count = match action {
            "get_live_categories" => {
                l.live_categories = xtream::parse_categories(text).map_err(bad)?;
                l.live_categories.len()
            }
            "get_live_streams" => {
                l.live_streams = xtream::parse_live_streams(text).map_err(bad)?;
                l.live_streams.len()
            }
            "get_vod_categories" => {
                l.vod_categories = xtream::parse_categories(text).map_err(bad)?;
                l.vod_categories.len()
            }
            "get_vod_streams" => {
                l.vod_streams = xtream::parse_vod_streams(text).map_err(bad)?;
                l.vod_streams.len()
            }
            "get_series_categories" => {
                l.series_categories = xtream::parse_categories(text).map_err(bad)?;
                l.series_categories.len()
            }
            "get_series" => {
                l.series = xtream::parse_series(text).map_err(bad)?;
                l.series.len()
            }
            _ => return Err(invalid("Unknown list")),
        };
        Ok(json!(count))
    }

    /// The summary says whether anything `changed` against the catalogue open before.
    pub fn build_catalogue(&mut self, now: i64) -> Out {
        let lists = std::mem::take(&mut self.lists);
        // the old catalogue goes first, so the new one is built in its memory (calls wait
        // for the build anyway)
        let before = self.ready.take().map(|r| Before::new(&r.cat));
        self.pages.replace(None);
        let mut cat = Catalog::build(&lists);
        drop(lists);
        let print = fingerprint(&cat);
        // details waiting to go in change the lists too
        let changed = before.is_none() || print.is_none() || print != self.print || self.unfilled;
        cat.last_synced = Some(now);
        let mut sum = self.set_ready(cat);
        self.print = print;
        self.before = if changed { before } else { None };
        sum["changed"] = json!(changed);
        Ok(sum)
    }

    /// Where these ids of the catalogue before the last refresh are now: the same title's or
    /// channel's id, or null when it is gone. A position key ("s3:2:5") keeps its episode. When
    /// the refresh changed nothing they are the same.
    pub fn moved_ids(&self, ids: &Value) -> Out {
        let r = self.ready()?;
        let ids: Vec<&str> = ids.as_array().map(|a| a.iter().map(|v| v.as_str().unwrap_or("")).collect()).unwrap_or_default();
        let Some(b) = &self.before else { return Ok(json!(ids)) };
        let moved = |id: &str| -> Option<String> {
            let (head, rest) = match id.find(':') {
                Some(i) => id.split_at(i),
                None => (id, ""),
            };
            let (kind, i) = ids::parse(head)?;
            Some(match kind {
                Kind::Movie => ids::movie_id(place(r.cat.movies.iter().map(|t| t.key.as_str()), *b.movies.get(i)?)?),
                Kind::Series => ids::series_id(place(r.cat.series.iter().map(|t| t.key.as_str()), *b.series.get(i)?)?),
                Kind::Live => ids::channel_id(place(r.cat.channels.iter().map(|c| c.key.as_str()), *b.channels.get(i)?)?),
            } + rest)
        };
        Ok(json!(ids.into_iter().map(moved).collect::<Vec<_>>()))
    }

    pub fn save_catalogue(&self) -> Result<Vec<u8>, Fail> {
        #[derive(serde::Serialize)]
        struct Saving<'a> {
            format: &'a str,
            version: i64,
            #[serde(skip_serializing_if = "Option::is_none")]
            print: Option<u64>,
            catalog: &'a Catalog,
        }
        /// Counts the bytes written, to size the buffer once.
        struct Count(usize);
        impl std::io::Write for Count {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0 += b.len();
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let r = self.ready()?;
        let saving = Saving { format: CATALOGUE_FORMAT, version: CATALOGUE_VERSION, print: self.print, catalog: &r.cat };
        // written straight from the catalogue into a buffer of the exact size (a growing
        // buffer would double up to 32 MB, copying as it goes)
        let mut n = Count(0);
        serde_json::to_writer(&mut n, &saving).map_err(|e| invalid(&e.to_string()))?;
        let mut out = Vec::with_capacity(n.0);
        serde_json::to_writer(&mut out, &saving).map_err(|e| invalid(&e.to_string()))?;
        Ok(out)
    }

    pub fn load_catalogue(&mut self, bytes: Vec<u8>) -> Out {
        #[derive(serde::Deserialize)]
        struct Saved {
            format: String,
            version: i64,
            /// not in catalogues saved before 2026-12-29
            #[serde(default)]
            print: Option<u64>,
            catalog: Catalog,
        }
        // The catalogue takes about twice the saved bytes: take that memory in one step
        // (held free for what follows) instead of growing it in hundreds of small ones.
        let room: Vec<u8> = Vec::with_capacity(bytes.len().saturating_mul(2));
        drop(std::hint::black_box(room));
        let saved = serde_json::from_slice::<Saved>(&bytes);
        // the bytes go before anything else is made, which can use their memory
        drop(bytes);
        self.before = None;
        self.print = None;
        match saved {
            Ok(sv) if sv.format == CATALOGUE_FORMAT && sv.version == CATALOGUE_VERSION => {
                self.print = sv.print;
                Ok(self.set_ready(sv.catalog))
            }
            _ => Ok(Value::Null),
        }
    }

    pub fn summary(&self) -> Out {
        Ok(self.summary_of())
    }

    // ------------------------------------------------------------------ browsing

    /// `day`: today, in days since 1970-01-01, local.
    pub fn home(&self, day: i64) -> Out {
        let r = self.ready()?;
        let banner = rules::banner(&r.cat.movies);
        let first = banner.first().map(|t| t.key.clone()).unwrap_or_default();
        let banner_v: Vec<Value> = banner
            .iter()
            .filter_map(|t| {
                let i = *r.places.movies.get(&t.key)?;
                Some(views::banner_movie(ids::movie_id(i), t, self.in_list(false, t)))
            })
            .collect();
        let mut rows: Vec<Value> = vec![];
        if r.cat.movies.is_empty() {
            return Ok(json!({ "banner": [], "rows": [] }));
        }
        let cont = self.continue_tiles();
        if !cont.is_empty() {
            rows.push(json!({ "kind": "continue", "title": "Continue watching", "tiles": cont }));
        }
        // not in the mockup: the channels watched last, newest first
        let recent = self.recent_channel_tiles();
        if !recent.is_empty() {
            rows.push(json!({ "kind": "live", "title": "Continue watching live TV", "tiles": recent }));
        }
        let home_rows = rules::home_rows(day);
        let mut poster_row = |title: &str, tiles: Vec<Value>| {
            if !tiles.is_empty() {
                rows.push(json!({ "kind": "posters", "title": title, "tiles": tiles }));
            }
        };
        let row_tiles = |hr: &rules::HomeRow| -> Vec<Value> {
            let pool = if hr.series { &r.cat.series } else { &r.cat.movies };
            rules::row_titles(hr, pool, &first).into_iter().filter_map(|t| self.tile_of(hr.series, t)).collect()
        };
        for hr in home_rows.iter().filter(|h| !h.suggested) {
            poster_row(&hr.title, row_tiles(hr));
        }
        poster_row("My list", self.my_list_tiles());
        for (title, list) in self.watched_rows(day) {
            poster_row(&title, list);
        }
        for hr in home_rows.iter().filter(|h| h.suggested) {
            poster_row(&hr.title, row_tiles(hr));
        }
        Ok(json!({ "banner": banner_v, "rows": rows }))
    }

    /// Home's "Continue watching live TV": the recently watched channels that are still in
    /// the catalogue, newest first.
    fn recent_channel_tiles(&self) -> Vec<Value> {
        let Some(r) = self.ready.as_ref() else { return vec![] };
        self.lib
            .recent_channels()
            .iter()
            .filter_map(|(key, version)| Some((r.cat.channels.iter().position(|c| &c.key == key)?, version)))
            .map(|(i, version)| {
                let c = &r.cat.channels[i];
                let mut v = self.channel_row(i);
                v["shelf"] = json!(c.shelf);
                // the version last picked, to play again (0, the best, when it is gone)
                v["version"] = json!(c.versions.iter().position(|x| &x.label == version).unwrap_or(0));
                v["sub"] = json!(rules::recent_channel_sub(c.number, &c.shelf));
                v
            })
            .collect()
    }

    fn continue_tiles(&self) -> Vec<Value> {
        let Some(r) = self.ready.as_ref() else { return vec![] };
        let mut out = vec![];
        for e in self.lib.continue_watching() {
            // only started titles: an up-next episode appears once begun
            if !rules::continue_shown(&e) {
                continue;
            }
            let (series, i, key, se, ep) = match &e.item {
                WatchItem::Movie { key } => {
                    let Some(&i) = r.places.movies.get(key) else { continue };
                    (false, i, ids::movie_id(i), 0, 0)
                }
                WatchItem::Episode { series_key, season, episode } => {
                    let Some(&i) = r.places.series.get(series_key) else { continue };
                    let (se, ep) = (*season as u32, *episode as u32);
                    (true, i, ids::episode_key(i, se, ep), se, ep)
                }
            };
            let t = if series { &r.cat.series[i] } else { &r.cat.movies[i] };
            let listed = self.in_list(series, t);
            let (rating, votes) = views::imdb(self.rating(series, t));
            out.push(json!({
                "id": if series { ids::series_id(i) } else { ids::movie_id(i) },
                "key": key,
                "title": t.title,
                "sub": rules::continue_sub(series, se, ep, e.left.round() as i64),
                "colour": t.color,
                "poster": t.poster.trim(),
                "pct": e.percent,
                "listed": listed,
                "imdb": rating,
                "votes": votes,
            }));
        }
        out
    }

    /// Every title watched, most recent first, each once: (stable key, is it a series,
    /// finished, the last position key).
    fn watched(&self) -> Vec<(String, bool, bool, String, i64)> {
        let Some(r) = self.ready.as_ref() else { return vec![] };
        let mut out: Vec<(String, bool, bool, String, i64)> = vec![];
        for (item, p) in self.lib.history() {
            let (key, series, pos_key) = match &item {
                WatchItem::Movie { key } => {
                    let Some(&i) = r.places.movies.get(key) else { continue };
                    (key.clone(), false, ids::movie_id(i))
                }
                WatchItem::Episode { series_key, season, episode } => {
                    let Some(&i) = r.places.series.get(series_key) else { continue };
                    (series_key.clone(), true, ids::episode_key(i, *season as u32, *episode as u32))
                }
            };
            match out.iter_mut().find(|x| x.0 == key && x.1 == series) {
                Some(x) => x.2 |= p.finished(),
                None => out.push((key, series, p.finished(), pos_key, p.at)),
            }
        }
        out
    }

    fn watched_rows(&self, day: i64) -> Vec<(String, Vec<Value>)> {
        let Some(r) = self.ready.as_ref() else { return vec![] };
        let w = self.watched();
        let kinds: HashMap<String, bool> = w.iter().map(|x| (x.0.clone(), x.1)).collect();
        let pairs: Vec<(String, bool)> = w.iter().map(|x| (x.0.clone(), x.2)).collect();
        let find = |key: &str| -> Option<(&Title, bool)> {
            let series = *kinds.get(key)?;
            let t = if series { r.places.series.get(key).map(|i| &r.cat.series[*i]) } else { r.places.movies.get(key).map(|i| &r.cat.movies[*i]) };
            t.map(|t| (t, series))
        };
        rules::watched_rows(&r.cat.movies, &r.cat.series, &pairs, day, find)
            .into_iter()
            .map(|(title, list)| {
                // a row's titles are all from one list: movies, or the series of a watched series
                let tiles = list
                    .into_iter()
                    .filter_map(|t| {
                        let series = r.places.series.get(&t.key).is_some_and(|i| std::ptr::eq(&r.cat.series[*i], t));
                        self.tile_of(series, t)
                    })
                    .collect();
                (title, tiles)
            })
            .collect()
    }

    fn my_list_tiles(&self) -> Vec<Value> {
        let Some(r) = self.ready.as_ref() else { return vec![] };
        let movies = self.lib.favourites_with_time(FavouriteKind::Movie);
        let series = self.lib.favourites_with_time(FavouriteKind::Series);
        rules::my_list_order(movies, series)
            .into_iter()
            .filter_map(|(is_series, key)| {
                let places = if is_series { &r.places.series } else { &r.places.movies };
                let i = *places.get(&key)?;
                let t = if is_series { &r.cat.series[i] } else { &r.cat.movies[i] };
                Some(self.tile(is_series, i, t))
            })
            .collect()
    }

    pub fn my_list(&self) -> Out {
        self.ready()?;
        Ok(json!(self.my_list_tiles()))
    }

    /// The channels in a category: "Favourites", "All" or a shelf.
    fn channels_in(&self, category: &str) -> Vec<usize> {
        let Some(r) = self.ready.as_ref() else { return vec![] };
        r.cat
            .channels
            .iter()
            .enumerate()
            .filter(|(_, c)| category == "All" || (category == "Favourites" && self.lib.is_favourite(FavouriteKind::Channel, &c.key)) || c.shelf == category)
            .map(|(i, _)| i)
            .collect()
    }

    /// Counted as on the PC: every channel in the category, whatever filters are chosen.
    pub fn live_categories(&self, _filters: &Value) -> Out {
        let r = self.ready()?;
        let names = ["Favourites".to_string(), "All".to_string()].into_iter().chain(r.cat.shelves.iter().cloned());
        Ok(json!(names.map(|c| json!({ "name": c, "count": self.channels_in(&c).len() })).collect::<Vec<_>>()))
    }

    pub fn channels(&self, category: &str, filters: &Value, from: usize, count: usize) -> Out {
        let r = self.ready()?;
        let f = views::filters_of(filters);
        let list: Vec<usize> = self.channels_in(category).into_iter().filter(|i| rules::matches(&r.cat.channels[*i].tags, &f)).collect();
        let items = list.iter().skip(from).take(count).map(|i| self.channel_row(*i)).collect();
        Ok(views::page(from, items, list.len()))
    }

    pub fn channel(&self, id: &str) -> Out {
        let i = self.channel_place(id)?;
        Ok(self.channel_row(i))
    }

    pub fn favourite_channels(&self) -> Out {
        self.ready()?;
        Ok(json!(self.channels_in("Favourites").into_iter().map(|i| self.channel_row(i)).collect::<Vec<_>>()))
    }

    fn pool(&self, list: &str) -> Result<Vec<&iptviewer_core::Tags>, Fail> {
        let r = self.ready()?;
        Ok(match list {
            "live" => r.cat.channels.iter().map(|c| &c.tags).collect(),
            "movies" => r.cat.movies.iter().map(|t| &t.tags).collect(),
            "series" => r.cat.series.iter().map(|t| &t.tags).collect(),
            _ => return Err(invalid("Unknown list")),
        })
    }

    pub fn filters(&self, list: &str, chosen: &Value) -> Out {
        let pool = self.pool(list)?;
        let c = views::filters_of(chosen);
        let out: Vec<Value> = rules::usable_filters(pool.iter().copied())
            .into_iter()
            .map(|f| {
                let v = c.iter().find(|x| x.0 == f).map(|x| x.1.clone());
                json!({ "facet": f.name(), "shown": v.as_deref().map(rules::shown).unwrap_or("All"), "value": v })
            })
            .collect();
        Ok(json!(out))
    }

    pub fn filter_values(&self, list: &str, facet: &str, chosen: &Value) -> Out {
        let pool = self.pool(list)?;
        let f = Facet::from_name(facet).ok_or_else(|| invalid("Unknown filter"))?;
        let rest: Vec<(Facet, String)> = views::filters_of(chosen).into_iter().filter(|x| x.0 != f).collect();
        let out: Vec<Value> = rules::filter_values(pool.iter().copied(), f, &rest).into_iter().map(|(v, n)| json!({ "label": rules::shown(&v), "value": v, "count": n })).collect();
        Ok(json!(out))
    }

    pub fn titles(&self, list: &str, chosen: &Value, from: usize, count: usize) -> Out {
        let r = self.ready()?;
        let series = match list {
            "movies" => false,
            "series" => true,
            _ => return Err(invalid("Unknown list")),
        };
        let all = if series { &r.cat.series } else { &r.cat.movies };
        let key = format!("{}|{chosen}", if series { "series" } else { "movies" });
        let mut kept = self.pages.borrow_mut();
        if kept.as_ref().is_none_or(|(k, _)| *k != key) {
            let f = views::filters_of(chosen);
            let list: Vec<usize> = all.iter().enumerate().filter(|(_, t)| rules::matches(&t.tags, &f)).map(|(i, _)| i).collect();
            *kept = Some((key, list));
        }
        let list = &kept.as_ref().unwrap().1;
        let items = list.iter().skip(from).take(count).map(|i| self.tile(series, *i, &all[*i])).collect();
        Ok(views::page(from, items, list.len()))
    }

    pub fn detail(&self, id: &str, season: Option<u32>) -> Out {
        let (series, i, t) = self.title(id)?;
        let listed = self.in_list(series, t);
        let mut v = json!({
            "id": id,
            "kind": if series { "series" } else { "movie" },
            "title": t.title,
            "kicker": rules::detail_kicker(series, t.tags.get(Facet::Genre)),
            "meta": iptviewer_core::tags::meta_line(&t.tags),
            "tagline": iptviewer_core::tags::tag_line(&t.tags),
            "colour": t.color,
            "poster": t.poster.trim(),
            "listed": listed,
            "listLabel": views::list_label(listed),
            "fromCategories": rules::provider_category(&t.categories),
            "fromListed": rules::listed_as(&t.raws),
            "copies": [],
            "seasons": [],
            "season": 0,
            "episodes": [],
            "moreTitle": "",
            "more": [],
        });
        if series {
            let last = self.lib.last_episode(&t.key).map(|(se, ep)| {
                let pct = self.lib.percent(&WatchItem::episode(&t.key, se, ep)) as f32;
                (se.max(1) as u32, ep.max(1) as u32, pct)
            });
            // finished: offer the next one
            let pe = rules::resume_episode(last, |s| self.episodes_in(i, s));
            let play_pos = Pos { kind: Kind::Series, index: i, season: pe.0, episode: pe.1 };
            let from = self.lib.start_position(&self.item(&play_pos)?).floor() as i64;
            v["play"] = json!({ "key": ids::episode_key(i, pe.0, pe.1), "label": rules::play_label(Some(pe), from) });
            let counts = self.season_counts(i);
            if !counts.is_empty() {
                let se = season.filter(|s| *s >= 1 && (*s as usize) <= counts.len()).unwrap_or(if (pe.0 as usize) <= counts.len() { pe.0 } else { 1 });
                let mut eps = vec![];
                for e in 1..=self.episodes_in(i, se) {
                    let p = Pos { kind: Kind::Series, index: i, season: se, episode: e };
                    let item = self.item(&p)?;
                    let saved = self.lib.position(&item);
                    let pct = saved.map(|x| x.percent() as f32).unwrap_or(0.0);
                    let state = rules::episode_state(pct, saved.map(|x| (x.pos as i64, x.len as i64)), self.len_of(&p));
                    let ep = self.episode(i, se, e);
                    let name = ep.map(|x| rules::episode_name(&t.title, x));
                    eps.push(json!({
                        "key": ids::episode_key(i, se, e),
                        "num": e,
                        "title": rules::episode_title(name.as_deref(), e),
                        "state": state,
                        "pct": pct,
                        "picture": ep.map(|x| x.image.trim().to_string()).unwrap_or_default(),
                    }));
                }
                v["seasons"] = json!((1..=counts.len()).map(|n| format!("Season {n}")).collect::<Vec<_>>());
                v["season"] = json!(se);
                v["episodes"] = json!(eps);
            }
        } else {
            let from = self.lib.start_position(&WatchItem::movie(&t.key)).floor() as i64;
            v["play"] = json!({ "key": ids::movie_id(i), "label": rules::play_label(None, from) });
            v["copies"] = json!(t.tags.quality.iter().map(|q| json!({ "label": q })).collect::<Vec<_>>());
            let r = self.ready()?;
            if let Some((title, list)) = rules::more_like(t, &r.cat.movies) {
                v["moreTitle"] = json!(title);
                v["more"] = json!(list.into_iter().filter_map(|x| self.tile_of(false, x)).collect::<Vec<_>>());
            }
        }
        Ok(v)
    }

    pub fn episodes_request(&self, id: &str) -> Out {
        let (_, t) = self.series(id)?;
        let c = self.login()?;
        let sid = t.copies.first().map(|c| c.stream_id).ok_or_else(|| invalid("This series has no copy to ask about"))?;
        Ok(json!(api_url(c, Some("get_series_info"), &[("series_id", &sid.to_string())])))
    }

    pub fn read_episodes(&mut self, id: &str, text: &str) -> Out {
        let (i, _) = self.series(id)?;
        let info = xtream::parse_series_info(text).map_err(|_| fail("parse", "The provider's episode list could not be read."))?;
        self.episodes.insert(i, rules::seasons(&info));
        Ok(Value::Null)
    }

    // ------------------------------------------------------------------ search

    pub fn search(&self, query: &str) -> Out {
        let r = self.ready()?;
        let res = r.index().search(&r.cat, query, &self.lib.search_context());
        Ok(json!({
            "query": query,
            "tags": res.tags,
            "channels": res.channels.iter().map(|i| self.channel_row(*i)).collect::<Vec<_>>(),
            "movies": res.movies.iter().map(|i| self.tile(false, *i, &r.cat.movies[*i])).collect::<Vec<_>>(),
            "series": res.series.iter().map(|i| self.tile(true, *i, &r.cat.series[*i])).collect::<Vec<_>>(),
            "episodes": [],
        }))
    }

    // ------------------------------------------------------------------ watch state

    pub fn save_position(&mut self, key: &str, pos: f64, len: f64, now: f64) -> Out {
        let p = self.pos(key)?;
        let len = if len > 0.0 { len.round() as i64 } else { self.len_of(&p) };
        if len <= 0 {
            return Ok(Value::Null); // without a length "finished" cannot be told
        }
        let item = self.item(&p)?;
        let next = if p.kind == Kind::Series {
            rules::next_of(&self.season_counts(p.index), p.season, p.episode).map(|(s, e)| NextEpisode { season: s as i64, episode: e as i64 })
        } else {
            None
        };
        let pos = (pos.max(0.0).floor() as i64).clamp(0, len);
        self.lib.save_position(&item, pos as f64, len as f64, ms(now), next);
        self.lib_changed = true;
        Ok(Value::Null)
    }

    pub fn start_position(&self, key: &str) -> Out {
        let p = self.pos(key)?;
        Ok(json!(self.lib.start_position(&self.item(&p)?).floor() as i64))
    }

    pub fn progress(&self, key: &str) -> Out {
        let p = self.pos(key)?;
        Ok(match self.lib.position(&self.item(&p)?) {
            Some(x) => json!({ "pos": x.pos, "len": x.len, "pct": x.percent(), "finished": x.finished() }),
            None => Value::Null,
        })
    }

    fn next_key(&self, p: &Pos) -> Option<String> {
        if p.kind != Kind::Series {
            return None;
        }
        rules::next_of(&self.season_counts(p.index), p.season, p.episode).map(|(s, e)| ids::episode_key(p.index, s, e))
    }

    pub fn next_episode(&self, key: &str) -> Out {
        let p = self.pos(key)?;
        Ok(json!(self.next_key(&p)))
    }

    pub fn remove_from_continue(&mut self, key: &str) -> Out {
        let p = self.pos(key)?;
        let item = self.item(&p)?;
        self.lib.forget_at(&item, self.now);
        self.lib_changed = true;
        Ok(Value::Null)
    }

    /// A live channel started playing in its `version` (also after CH+/− or another
    /// quality): it heads Home's "Continue watching live TV".
    pub fn watched_channel(&mut self, id: &str, version: usize, now: f64) -> Out {
        let i = self.channel_place(id)?;
        let c = &self.ready()?.cat.channels[i];
        let (key, label) = (c.key.clone(), c.versions.get(version).map(|v| v.label.clone()).unwrap_or_default());
        self.lib.note_channel(&key, &label, ms(now));
        self.lib_changed = true;
        Ok(Value::Null)
    }

    /// Removes a channel from Home's "Continue watching live TV".
    pub fn remove_recent_channel(&mut self, id: &str) -> Out {
        let i = self.channel_place(id)?;
        let key = self.ready()?.cat.channels[i].key.clone();
        self.lib.forget_channel(&key);
        self.lib_changed = true;
        Ok(Value::Null)
    }

    pub fn history(&self) -> Out {
        let r = self.ready()?;
        let out: Vec<Value> = self
            .watched()
            .into_iter()
            .filter_map(|(key, series, finished, pos_key, at)| {
                let i = *(if series { &r.places.series } else { &r.places.movies }).get(&key)?;
                Some(json!({ "id": if series { ids::series_id(i) } else { ids::movie_id(i) }, "key": pos_key, "at": at / 1000, "finished": finished }))
            })
            .collect();
        Ok(json!(out))
    }

    pub fn clear_history(&mut self) -> Out {
        self.lib.clear_positions_at(self.now);
        self.lib_changed = true;
        Ok(Value::Null)
    }

    // ------------------------------------------------------------------ My list, favourites

    pub fn set_in_list(&mut self, id: &str, on: bool, now: f64, channel: bool) -> Out {
        let (kind, key) = self.kind_key(id)?;
        if (kind == FavouriteKind::Channel) != channel {
            return Err(invalid(if channel { "Unknown channel" } else { "Unknown title" }));
        }
        self.lib.set_favourite(kind, &key, on, ms(now));
        self.lib_changed = true;
        Ok(json!(self.lib.is_favourite(kind, &key)))
    }

    pub fn is_in_list(&self, id: &str, channel: bool) -> Out {
        let (kind, key) = self.kind_key(id)?;
        if (kind == FavouriteKind::Channel) != channel {
            return Err(invalid(if channel { "Unknown channel" } else { "Unknown title" }));
        }
        Ok(json!(self.lib.is_favourite(kind, &key)))
    }

    // ------------------------------------------------------------------ skip marks

    fn title_kind_key(&self, id: &str) -> Result<(FavouriteKind, String), Fail> {
        let (kind, key) = self.kind_key(id)?;
        if kind == FavouriteKind::Channel {
            return Err(invalid("Unknown title"));
        }
        Ok((kind, key))
    }

    pub fn marks(&self, id: &str) -> Out {
        let (kind, key) = self.title_kind_key(id)?;
        let m = self.lib.marks(kind, &key);
        Ok(json!({ "intro": m.intro.map(|(a, b)| json!({ "start": a, "end": b })), "outro": m.outro }))
    }

    pub fn set_intro(&mut self, id: &str, start: f64, end: f64) -> Out {
        let (kind, key) = self.title_kind_key(id)?;
        self.lib.set_intro_at(kind, &key, start, end, self.now).map_err(|_| invalid("The end must be after the start"))?;
        self.lib_changed = true;
        Ok(Value::Null)
    }

    pub fn set_outro(&mut self, id: &str, from_end: f64) -> Out {
        let (kind, key) = self.title_kind_key(id)?;
        // the core keeps length − position: position 0 of a title `from_end` long
        self.lib.set_outro_at(kind, &key, 0.0, from_end, self.now);
        self.lib_changed = true;
        Ok(Value::Null)
    }

    pub fn clear_marks(&mut self, id: &str) -> Out {
        let (kind, key) = self.title_kind_key(id)?;
        self.lib.clear_marks_at(kind, &key, self.now);
        self.lib_changed = true;
        Ok(Value::Null)
    }

    pub fn clear_all_marks(&mut self) -> Out {
        self.lib.clear_all_marks_at(self.now);
        self.lib_changed = true;
        Ok(Value::Null)
    }

    pub fn skip_offer(&self, key: &str, pos: f64, len: f64) -> Out {
        let p = self.pos(key)?;
        let id = if p.kind == Kind::Series { ids::series_id(p.index) } else { ids::movie_id(p.index) };
        let (kind, k) = self.title_kind_key(&id)?;
        let m = self.lib.marks(kind, &k);
        // the last episode of the last season, and every movie
        let last = p.kind == Kind::Movie || (p.episode >= self.episodes_in(p.index, p.season) && p.season as usize >= self.season_counts(p.index).len());
        Ok(match iptviewer_core::skip_offer(&m, pos, len, last) {
            Some(iptviewer_core::SkipOffer::Intro { to }) => json!({ "label": "Skip intro", "to": to }),
            Some(o) => json!({ "label": o.label(), "next": if last { None } else { self.next_key(&p) } }),
            None => Value::Null,
        })
    }

    // ------------------------------------------------------------------ posters

    pub fn poster_lookup(&self, id: &str) -> Out {
        let (series, _, t) = self.title(id)?;
        if !t.poster.trim().is_empty() {
            return Ok(Value::Null);
        }
        let src = art::Sources::default();
        let mut steps = vec![];
        if series {
            steps.push(json!({ "service": "tvmaze", "url": art::tvmaze_url(&src.tvmaze, &t.title) }));
        }
        for base in art::wiki_sites(&src, &t.title) {
            let service = if base == src.wiki_ar { "wikipedia-ar" } else { "wikipedia-en" };
            steps.push(json!({ "service": service, "url": art::wiki_url(base, &t.title) }));
        }
        Ok(json!({ "steps": steps, "pictureHosts": src.pictures }))
    }

    pub fn poster_from_answer(&self, id: &str, service: &str, text: &str) -> Out {
        let (series, _, t) = self.title(id)?;
        let year = t.tags.year.first().and_then(|y| y.parse::<i32>().ok());
        let Ok(answer) = serde_json::from_str::<Value>(text) else { return Ok(Value::Null) };
        let picks = match service {
            "tvmaze" => art::tvmaze_pick(&answer, &t.title, year),
            "wikipedia-ar" | "wikipedia-en" => art::wiki_pick(&answer, &t.title, series, year),
            _ => return Err(invalid("Unknown poster service")),
        };
        let src = art::Sources::default();
        Ok(json!(picks.into_iter().find(|u| art::picture_allowed(&src, u).is_some())))
    }

    // ------------------------------------------------------------------ details

    /// What the device knows about titles, for all its providers. Given once, before the first
    /// catalogue.
    pub fn load_details(&mut self, text: &str) {
        self.job = None;
        // the ones before go first, so the new ones can use their memory
        self.details = Default::default();
        self.details = files::Store::from_text(text);
    }

    pub fn details_text(&self) -> String {
        self.details.to_text()
    }

    /// Whether something is to be looked up now. `list`: the packed `files.json`; `slow`: a TV.
    pub fn details_due(&self, list: &str, now: i64, slow: bool) -> Out {
        let r = self.ready()?;
        Ok(json!(self.details.due(&r.cat, list, now, slow)))
    }

    /// What to read: `{files, ratings}`, the names of the packed files and, after them and the
    /// questions, the address of IMDb's file or null.
    pub fn details_begin(&mut self, list: &str, now: i64, slow: bool) -> Out {
        self.job = None;
        let r = self.ready.as_ref().ok_or_else(no_catalogue)?;
        let job = self.details.begin(&r.cat, list, now, slow).map_err(|e| fail("parse", &e.to_string()))?;
        let files: Vec<&str> = job.files().iter().map(|s| s.name()).collect();
        let out = json!({ "files": files, "ratings": job.wants_ratings().then(files::Store::ratings_url) });
        self.job = Some(job);
        Ok(out)
    }

    /// The next question to send, `{url, query, pause}`, or null.
    pub fn details_question(&mut self) -> Out {
        Ok(self.job()?.question().map_or(Value::Null, |q| json!({ "url": q.url, "query": q.query, "pause": q.pause })))
    }

    /// Its answer; null when the service could not be reached.
    pub fn details_answer(&mut self, answer: &Value) -> Out {
        self.job()?.answer(answer.as_str());
        Ok(Value::Null)
    }

    fn job(&mut self) -> Result<&mut files::Job, Fail> {
        self.job.as_mut().ok_or_else(|| invalid("No details are being read"))
    }

    pub fn details_open(&mut self, name: &str) -> Out {
        let job = self.job.as_mut().ok_or_else(|| invalid("No details are being read"))?;
        job.open(name, &self.details).map_err(|e| invalid(&e.to_string()))?;
        Ok(Value::Null)
    }

    /// The open file's next piece.
    pub fn read_piece(&mut self, piece: &[u8]) -> Out {
        self.job()?.feed(piece).map_err(|_| fail("parse", "The file could not be read."))?;
        Ok(Value::Null)
    }

    /// The open file's end: fails when it was damaged or cut short.
    pub fn details_close(&mut self) -> Out {
        self.job()?.close().map_err(|_| fail("parse", "The file could not be read."))?;
        Ok(Value::Null)
    }

    /// Everything was read (IMDb's file may be missing: the details are then taken in without
    /// it). True when something new is known: the badges show from now on, and the rest once
    /// `details_fill` is called.
    pub fn details_end(&mut self, now: i64) -> Out {
        let job = self.job.take().ok_or_else(|| invalid("No details are being read"))?;
        let changed = self.details.finish(job, now).map_err(|e| invalid(&e.to_string()))?;
        self.unfilled |= changed && self.ready.is_some();
        Ok(json!(changed))
    }

    pub fn details_stop(&mut self) -> Out {
        self.job = None;
        Ok(Value::Null)
    }

    /// Puts what `details_end` found into the open catalogue: filters, details and Home's rows
    /// change, so the app calls it when no list is being looked at. Places and ids stay.
    pub fn details_fill(&mut self) -> Out {
        if std::mem::take(&mut self.unfilled) {
            if let Some(r) = &mut self.ready {
                self.details.fill(&mut r.cat);
                self.pages.replace(None);
            }
        }
        Ok(Value::Null)
    }

    /// The IMDb badge of each of these titles, for tiles drawn before it was known.
    pub fn badges(&self, ids: &Value) -> Out {
        let of = |id: &Value| {
            let (series, _, t) = self.title(id.as_str().unwrap_or("")).ok()?;
            Some(views::imdb(self.rating(series, t)))
        };
        Ok(json!(ids.as_array().into_iter().flatten().map(|id| of(id).unwrap_or_default()).collect::<Vec<_>>()))
    }

    /// Settings › About: the words after "Movie and series details" and "IMDb ratings".
    /// `doing`: "reading", "failed" or "".
    pub fn details_lines(&self, doing: &str) -> Out {
        let r = self.ready()?;
        let doing = match doing {
            "reading" => files::Doing::Reading,
            "failed" => files::Doing::Failed,
            _ => files::Doing::Nothing,
        };
        Ok(json!(files::status_lines(&self.details.counts(&r.cat), doing)))
    }

    /// A title's rating, also while the catalogue is not filled in yet.
    fn rating(&self, series: bool, t: &Title) -> Option<Rating> {
        if self.unfilled { self.details.rating(t, series) } else { t.imdb }
    }

    // ------------------------------------------------------------------ settings

    pub fn settings(&self) -> Out {
        let out: Vec<Value> = rules::SETTINGS
            .iter()
            .map(|(key, choices)| {
                let title = SETTING_TITLES.iter().find(|x| x.0 == *key).map(|x| x.1).unwrap_or("");
                json!({ "key": key, "title": title, "value": rules::setting_or_default(key, self.settings.setting(key)), "choices": choices })
            })
            .collect();
        Ok(json!(out))
    }

    pub fn cycle_setting(&mut self, key: &str) -> Out {
        let cur = rules::setting_or_default(key, self.settings.setting(key));
        let next = rules::next_choice(key, &cur).ok_or_else(|| invalid("Unknown setting"))?;
        self.settings.set_setting_at(key, &next, self.now);
        self.settings_changed = true;
        Ok(json!(next))
    }

    /// The other providers' libraries, as the worker passes them: (name, saved text or null).
    fn others(others: &Value) -> Vec<(String, MemLibrary)> {
        others
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|o| {
                        let lib = o.get("library").and_then(|x| x.as_str()).and_then(|t| MemLibrary::from_bytes(t.as_bytes()).ok()).unwrap_or_default();
                        (s(o, "name"), lib)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn export_settings(&self, open_name: &str, others: &Value) -> Out {
        let mut providers = vec![(open_name.to_string(), self.lib.export_data())];
        for (name, lib) in Self::others(others) {
            if name != open_name {
                providers.push((name, lib.export_data()));
            }
        }
        let text = backup::write(&self.settings.settings_all(), &providers).map_err(|_| fail("file", backup::NOT_SAVED))?;
        Ok(json!(text))
    }

    fn import_lines(&self, b: &backup::Backup, open_name: &str, others: &[(String, MemLibrary)]) -> (Vec<String>, bool) {
        let changed = backup::settings_changed(|k| self.settings.setting(k), b);
        backup::preview_lines(
            b,
            |part| {
                if part.name == open_name {
                    Some(self.lib.merge_preview(&part.data))
                } else {
                    others.iter().find(|(n, _)| *n == part.name).map(|(_, l)| l.merge_preview(&part.data))
                }
            },
            changed,
        )
    }

    pub fn preview_import(&self, text: &str, open_name: &str, others: &Value) -> Out {
        let b = backup::read(text).map_err(|e| fail("file", e))?;
        let (lines, changes) = self.import_lines(&b, open_name, &Self::others(others));
        Ok(json!({ "lines": lines, "changes": changes }))
    }

    pub fn merge_import(&mut self, text: &str, open_name: &str, others: &Value) -> Out {
        let b = backup::read(text).map_err(|e| fail("file", e))?;
        let mut others = Self::others(others);
        let (lines, _) = self.import_lines(&b, open_name, &others);
        let mut changed_others: HashSet<String> = HashSet::new();
        for part in &b.providers {
            if part.name == open_name {
                if !self.lib.merge_data(&part.data).is_empty() {
                    self.lib_changed = true;
                }
            } else if let Some((name, lib)) = others.iter_mut().find(|(n, _)| *n == part.name) {
                if !lib.merge_data(&part.data).is_empty() {
                    changed_others.insert(name.clone());
                }
            }
        }
        for (k, v) in &b.settings {
            self.settings.set_setting_at(k, v, self.now);
        }
        self.settings_changed = true;
        let libraries: Vec<Value> = others
            .iter()
            .filter(|(n, _)| changed_others.contains(n))
            .map(|(n, l)| json!({ "name": n, "library": String::from_utf8_lossy(&l.to_bytes()) }))
            .collect();
        Ok(json!({ "lines": lines, "settings": self.settings_text(), "libraries": libraries }))
    }

    // ------------------------------------------------------------------ streams

    pub fn live_url(&self, id: &str, version: usize) -> Out {
        let i = self.channel_place(id)?;
        let c = self.login()?;
        let ch = &self.ready()?.cat.channels[i];
        let v = ch.versions.get(version).or(ch.versions.first()).ok_or_else(|| invalid("This channel has no version to play"))?;
        Ok(json!(stream_url(c, "live", &v.stream_id.to_string(), "ts")))
    }

    pub fn movie_url(&self, id: &str, copy: usize) -> Out {
        let (_, t) = self.movie(id)?;
        let c = self.login()?;
        // the copy of this quality (the player's Quality button), else the best one
        let chosen = t.tags.quality.get(copy).and_then(|q| t.copies.iter().find(|c| c.quality.iter().any(|x| x == q)));
        let rank = |q: &[String]| q.iter().filter_map(|x| iptviewer_core::tags::QUALS.iter().position(|o| o == x)).min().unwrap_or(iptviewer_core::tags::QUALS.len() - 1);
        let cp = chosen.or_else(|| t.copies.iter().enumerate().min_by_key(|(i, c)| (rank(&c.quality), *i)).map(|(_, c)| c)).ok_or_else(|| invalid("This movie has no copy to play"))?;
        let ext = if cp.extension.is_empty() { "mp4" } else { cp.extension.as_str() };
        Ok(json!(stream_url(c, "movie", &cp.stream_id.to_string(), ext)))
    }

    pub fn episode_url(&self, key: &str) -> Out {
        let p = self.pos(key)?;
        if p.kind != Kind::Series {
            return Err(invalid("Unknown episode"));
        }
        let c = self.login()?;
        let e = self.episode(p.index, p.season, p.episode).ok_or_else(|| invalid("Open the series first: its episodes are not read yet"))?;
        let ext = if e.extension.is_empty() { "mp4" } else { e.extension.as_str() };
        Ok(json!(stream_url(c, "series", &e.id, ext)))
    }

    // ------------------------------------------------------------------ saving

    pub fn load_library(&mut self, text: Option<&str>) -> Out {
        self.lib = match text {
            Some(t) => MemLibrary::from_bytes(t.as_bytes()).map_err(|_| invalid("The saved watch state could not be read"))?,
            None => MemLibrary::new(),
        };
        Ok(Value::Null)
    }

    pub fn load_settings(&mut self, text: Option<&str>) -> Out {
        self.settings = match text {
            Some(t) => MemLibrary::from_bytes(t.as_bytes()).map_err(|_| invalid("The saved settings could not be read"))?,
            None => MemLibrary::new(),
        };
        Ok(Value::Null)
    }

    pub fn library_text(&self) -> String {
        String::from_utf8_lossy(&self.lib.to_bytes()).into_owned()
    }

    pub fn settings_text(&self) -> String {
        String::from_utf8_lossy(&self.settings.to_bytes()).into_owned()
    }

    // ------------------------------------------------------------------ matches

    /// `loadMatches`: the saved text (or null).
    pub fn load_matches(&mut self, text: Option<&str>) -> Out {
        self.matches = text.map(matches::Store::from_text).unwrap_or_default();
        Ok(Value::Null)
    }

    pub fn matches_text(&self) -> String {
        self.matches.to_text()
    }

    fn match_channels(&self) -> &[iptviewer_core::Channel] {
        self.ready.as_ref().map(|r| r.cat.channels.as_slice()).unwrap_or(&[])
    }

    /// `matchesDue`: what to download now: beIN's channel list (weekly), the schedule (every
    /// 3 hours, 10 minutes after a failure, or now when `force`), or nothing. The device does
    /// each request with `userAgent` and passes the answer to `matchesFromAnswer`.
    pub fn matches_due(&self, now: i64, days: i64, force: bool) -> Out {
        let src = matches::Sources::default();
        let channels = matches::channels_due(&self.matches, now).then(|| matches::channels_url(&src));
        let schedule = if channels.is_none() && (force || matches::schedule_due(&self.matches, now)) {
            matches::schedule_url(&self.matches, &src, self.match_channels(), now, days)
        } else {
            None
        };
        Ok(json!({ "channels": channels, "schedule": schedule, "userAgent": matches::USER_AGENT }))
    }

    /// `matchesFromAnswer`: `kind` "channels" or "schedule"; `text` null when the download
    /// failed. A bad answer keeps what was saved.
    pub fn matches_from_answer(&mut self, kind: &str, text: Option<&str>, now: i64) -> Out {
        let r = match (kind, text) {
            ("channels", Some(t)) => matches::read_channels(&mut self.matches, t, now),
            ("schedule", Some(t)) => matches::read_schedule(&mut self.matches, t, now),
            ("schedule", None) => {
                matches::schedule_failed(&mut self.matches, now);
                Err("download failed".into())
            }
            ("channels", None) => Err("download failed".into()),
            _ => return Err(invalid("Unknown matches answer")),
        };
        self.matches_changed = true;
        Ok(match r {
            Ok(n) => json!({ "ok": true, "count": n }),
            Err(e) => json!({ "ok": false, "message": e }),
        })
    }

    fn match_view(&self, filter: &str, now: i64, days: i64) -> matches::View {
        matches::view(&self.matches, self.match_channels(), now, filter, days)
    }

    /// `matchesView`: the cards, with the screens' channel ids ("st4") in place of places.
    pub fn matches_view(&self, filter: &str, now: i64, days: i64) -> Out {
        let v = self.match_view(filter, now, days);
        let mut out = json!(v);
        for g in out["groups"].as_array_mut().into_iter().flatten() {
            for c in g["cards"].as_array_mut().into_iter().flatten() {
                for ch in c["channels"].as_array_mut().into_iter().flatten() {
                    let i = ch["index"].as_u64().unwrap_or(0) as usize;
                    ch["id"] = json!(ids::channel_id(i));
                }
            }
        }
        Ok(out)
    }

    /// `matchesLive`: how many matches are live now on the provider's channels.
    pub fn matches_live(&self, now: i64) -> Out {
        Ok(json!(self.match_view("All", now, matches::DAYS_WIDE).live))
    }

    /// `logoSteps`: the logo lookups still to make for the cards of this view, at most `max`.
    pub fn logo_steps(&self, filter: &str, now: i64, days: i64, max: usize) -> Out {
        let v = self.match_view(filter, now, days);
        let cards: Vec<&matches::Card> = v.groups.iter().flat_map(|g| &g.cards).collect();
        let mut steps = matches::logo_steps(&self.matches, &matches::Sources::default(), &cards, now);
        steps.truncate(max);
        Ok(json!(steps))
    }

    /// `logoFromAnswer`: the answer to a step (`{service,key,url}`); null when the download
    /// failed (asked again later).
    pub fn logo_from_answer(&mut self, step: &Value, text: Option<&str>, now: i64) -> Out {
        let Some(text) = text else { return Ok(json!(0)) };
        let step = matches::LogoStep { service: s(step, "service"), key: s(step, "key"), url: s(step, "url") };
        let n = matches::read_logos(&mut self.matches, &matches::Sources::default(), &step, text, now);
        self.matches_changed = true;
        Ok(json!(n))
    }
}
