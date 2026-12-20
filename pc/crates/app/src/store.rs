//! The screens' storage (`iptviewer_ui::library::Store`) kept in the core `Library`:
//! watch positions, My list, skip marks and settings, under the core's merge keys so they
//! survive every sync.
//!
//! - Each provider has its own library; `lib` holds the one open now and is swapped when
//!   another provider is chosen. Settings are shared: they live in `settings.db`.
//! - My list is kept as core favourites of kind Movie or Series.
//! - Episode positions use the screens' season and episode numbers (see `convert`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use iptviewer_core::{FavouriteKind, Library, NextEpisode, WatchItem};
use iptviewer_core::rules;
use iptviewer_ui::library::{continue_sub, ContinueItem, Marks, Store};
use iptviewer_ui::sample::{Catalogue, Kind, Title};

use crate::convert::Ids;
use crate::log;

pub struct AppStore {
    /// the open provider's library (swapped by the app)
    pub lib: Rc<RefCell<Rc<Library>>>,
    /// settings, shared by every provider
    pub settings: Rc<Library>,
    pub ids: Rc<RefCell<Ids>>,
    /// Episode lengths the provider gave in its series information, by position key.
    pub lens: Rc<RefCell<HashMap<String, i64>>>,
    /// set after each change the account syncs (the app syncs within a minute, then clears it)
    pub changed: Rc<std::cell::Cell<bool>>,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn ok<T: Default>(r: Result<T, iptviewer_core::Error>, what: &str) -> T {
    r.unwrap_or_else(|e| {
        log::line(&format!("library: {what}: {e}"));
        T::default()
    })
}

impl AppStore {
    fn lib(&self) -> Rc<Library> {
        self.lib.borrow().clone()
    }

    fn mark_changed(&self) {
        self.changed.set(true);
    }

    fn kind_key(&self, id: &str) -> Option<(FavouriteKind, String)> {
        let (k, _) = Ids::parse(id)?;
        let key = self.ids.borrow().key(id)?.to_string();
        Some((
            match k {
                Kind::Movie => FavouriteKind::Movie,
                Kind::Series => FavouriteKind::Series,
                Kind::Live => FavouriteKind::Channel,
            },
            key,
        ))
    }

    /// The core's watch item for a position key ("m3", "s1:2:5").
    pub fn item(&self, k: &str) -> Option<WatchItem> {
        let mut parts = k.split(':');
        let id = parts.next()?;
        let (kind, key) = self.kind_key(id)?;
        match kind {
            FavouriteKind::Movie => Some(WatchItem::movie(&key)),
            FavouriteKind::Series => {
                let se: i64 = parts.next()?.parse().ok()?;
                let ep: i64 = parts.next()?.parse().ok()?;
                Some(WatchItem::episode(&key, se, ep))
            }
            FavouriteKind::Channel => None,
        }
    }

    fn item_of(&self, it: &Title, se: u32, ep: u32) -> Option<WatchItem> {
        self.item(&iptviewer_ui::library::pkey(it, se, ep))
    }

    fn position(&self, k: &str) -> Option<iptviewer_core::Position> {
        let item = self.item(k)?;
        ok(self.lib().position(&item).map(Some), "position").flatten()
    }
}

/// The episode after (se, ep) by the screens' numbering, if any.
pub fn next_of(it: &Title, se: u32, ep: u32) -> Option<(u32, u32)> {
    rules::next_of(&it.seasons, se, ep)
}

impl Store for AppStore {
    fn pos_of(&self, k: &str) -> i64 {
        self.position(k).map(|p| p.pos as i64).unwrap_or(0)
    }

    fn pct_of(&self, k: &str) -> f32 {
        self.position(k).map(|p| p.percent() as f32).unwrap_or(0.0)
    }

    fn entry(&self, k: &str) -> Option<(i64, i64)> {
        self.position(k).map(|p| (p.pos as i64, p.len as i64))
    }

    fn len_of(&self, it: &Title, se: u32, ep: u32) -> i64 {
        let k = iptviewer_ui::library::pkey(it, se, ep);
        if let Some(p) = self.position(&k).filter(|p| p.len > 0.0) {
            return p.len.round() as i64;
        }
        self.lens.borrow().get(&k).copied().unwrap_or(0)
    }

    fn save_pos(&mut self, it: &Title, se: u32, ep: u32, pos: i64, len: i64) {
        let len = if len > 0 { len } else { self.len_of(it, se, ep) };
        if len <= 0 {
            return; // without a length "finished" cannot be told; the player reports it first
        }
        let Some(item) = self.item_of(it, se, ep) else { return };
        let next = if it.kind == Kind::Series { next_of(it, se, ep).map(|(s, e)| NextEpisode { season: s as i64, episode: e as i64 }) } else { None };
        ok(self.lib().save_position(&item, pos.clamp(0, len) as f64, len as f64, now_ms(), next), "save position");
        self.mark_changed();
    }

    fn start_pos(&self, it: &Title, se: u32, ep: u32) -> i64 {
        let Some(item) = self.item_of(it, se, ep) else { return 0 };
        ok(self.lib().start_position(&item), "start position").floor() as i64
    }

    fn resume(&self, it: &Title) -> Option<(u32, u32, f32)> {
        let key = self.ids.borrow().key(&it.id)?.to_string();
        let (se, ep) = ok(self.lib().last_episode(&key), "last episode")?;
        let pct = ok(self.lib().percent(&WatchItem::episode(&key, se, ep)), "percent") as f32;
        Some((se.max(1) as u32, ep.max(1) as u32, pct))
    }

    fn continue_list(&self, cat: &Catalogue) -> Vec<ContinueItem> {
        let ids = self.ids.borrow();
        let mut out = vec![];
        for e in ok(self.lib().continue_watching(), "continue watching") {
            // the mockup lists only started titles: an up-next episode appears once begun
            if !rules::continue_shown(&e) {
                continue;
            }
            let (id, key, kind, se, ep) = match &e.item {
                WatchItem::Movie { key } => {
                    let Some(id) = ids.movie_id(key) else { continue };
                    (id.clone(), id, Kind::Movie, 0, 0)
                }
                WatchItem::Episode { series_key, season, episode } => {
                    let Some(id) = ids.series_id(series_key) else { continue };
                    let (se, ep) = (*season as u32, *episode as u32);
                    (id.clone(), format!("{id}:{se}:{ep}"), Kind::Series, se, ep)
                }
            };
            let exists = match kind {
                Kind::Movie => Ids::parse(&id).is_some_and(|(_, i)| i < cat.movies.len()),
                _ => Ids::parse(&id).is_some_and(|(_, i)| i < cat.series.len()),
            };
            if !exists {
                continue;
            }
            out.push(ContinueItem { id, key, se, ep, sub: continue_sub(kind, se, ep, e.left.round() as i64), pct: e.percent as f32, at: e.at.max(0) as u64 });
        }
        out
    }

    fn watched(&self) -> Vec<(String, bool)> {
        let ids = self.ids.borrow();
        let items = ok(self.lib().history(), "history").into_iter().filter_map(|(item, p)| {
            let id = match &item {
                WatchItem::Movie { key } => ids.movie_id(key)?,
                WatchItem::Episode { series_key, .. } => ids.series_id(series_key)?,
            };
            Some((id, p.finished()))
        });
        iptviewer_ui::library::watched_once(items)
    }

    fn in_list(&self, id: &str) -> bool {
        let Some((kind, key)) = self.kind_key(id) else { return false };
        ok(self.lib().is_favourite(kind, &key), "my list")
    }

    fn toggle_list(&mut self, id: &str) -> bool {
        let Some((kind, key)) = self.kind_key(id) else { return false };
        let on = !self.in_list(id);
        ok(self.lib().set_favourite(kind, &key, on, now_ms()), "my list");
        self.mark_changed();
        on
    }

    fn my_list(&self) -> Vec<String> {
        // movies and series together, newest first
        let ids = self.ids.borrow();
        let movies = ok(self.lib().favourites_with_time(FavouriteKind::Movie), "my list");
        let series = ok(self.lib().favourites_with_time(FavouriteKind::Series), "my list");
        rules::my_list_order(movies, series).into_iter().filter_map(|(is_series, key)| if is_series { ids.series_id(&key) } else { ids.movie_id(&key) }).collect()
    }

    fn setting(&self, k: &str) -> String {
        rules::setting_or_default(k, ok(self.settings.setting(k), "setting"))
    }

    fn cycle_setting(&mut self, k: &str) -> String {
        let Some(v) = rules::next_choice(k, &self.setting(k)) else { return String::new() };
        ok(self.settings.set_setting_at(k, &v, now_ms()), "setting");
        self.mark_changed();
        v
    }

    fn clear_history(&mut self) {
        ok(self.lib().clear_positions_at(now_ms()), "clear history");
        self.mark_changed();
    }

    fn forget(&mut self, k: &str) {
        if let Some(item) = self.item(k) {
            ok(self.lib().forget_at(&item, now_ms()), "forget position");
            self.mark_changed();
        }
    }

    fn marks_of(&self, id: &str) -> Marks {
        let Some((kind, key)) = self.kind_key(id) else { return Marks::default() };
        let m = ok(self.lib().marks(kind, &key), "marks");
        Marks { is: m.intro.map(|x| x.0.round() as i64), ie: m.intro.map(|x| x.1.round() as i64), oe: m.outro.map(|x| x.round() as i64) }
    }

    fn has_marks(&self, id: &str) -> bool {
        let m = self.marks_of(id);
        m.is.is_some() || m.oe.is_some()
    }

    fn set_intro(&mut self, id: &str, start: i64, end: i64) {
        let Some((kind, key)) = self.kind_key(id) else { return };
        ok(self.lib().set_intro_at(kind, &key, start as f64, end as f64, now_ms()), "mark intro");
        self.mark_changed();
    }

    fn set_outro(&mut self, id: &str, from_end: i64) {
        let Some((kind, key)) = self.kind_key(id) else { return };
        // the core stores length − position: position 0 of a title `from_end` long
        ok(self.lib().set_outro_at(kind, &key, 0.0, from_end as f64, now_ms()), "mark outro");
        self.mark_changed();
    }

    fn clear_marks(&mut self, id: &str) {
        let Some((kind, key)) = self.kind_key(id) else { return };
        ok(self.lib().clear_marks_at(kind, &key, now_ms()), "clear marks");
        self.mark_changed();
    }

    fn clear_all_marks(&mut self) {
        ok(self.lib().clear_all_marks_at(now_ms()), "clear marks");
        self.mark_changed();
    }

    fn note_channel(&mut self, id: &str, version: &str) {
        let Some((FavouriteKind::Channel, key)) = self.kind_key(id) else { return };
        ok(self.lib().note_channel(&key, version, now_ms()), "recent channel");
    }

    fn recent_channels(&self) -> Vec<(String, String)> {
        let ids = self.ids.borrow();
        ok(self.lib().recent_channels(), "recent channels").into_iter().filter_map(|(key, v)| Some((ids.channel_id(&key)?, v))).collect()
    }

    fn forget_channel(&mut self, id: &str) {
        let Some((FavouriteKind::Channel, key)) = self.kind_key(id) else { return };
        ok(self.lib().forget_channel(&key), "recent channel");
    }
}
