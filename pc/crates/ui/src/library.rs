//! Watch positions, My list, favourites, skip marks and settings for the sample run:
//! the mockup's `W` store (shared.js), kept in memory. The core crate owns the real one.

use crate::sample::{fmt, hash_of, Catalogue, Kind, Title};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
    /// intro start / end, seconds from the beginning
    pub is: Option<i64>,
    pub ie: Option<i64>,
    /// outro: seconds counted back from the end
    pub oe: Option<i64>,
}

#[derive(Default)]
pub struct Library {
    /// key -> (position s, length s, when)
    pub pos: HashMap<String, (i64, i64, u64)>,
    /// series id -> last (season, episode)
    pub last: HashMap<String, (u32, u32)>,
    pub marks: HashMap<String, Marks>,
    /// title id -> when added
    pub mylist: Vec<(String, u64)>,
    pub settings: HashMap<String, String>,
    /// recently watched channels, newest first: (station id, version)
    pub recent: Vec<(String, String)>,
    clock: u64,
}

pub const REWIND: i64 = 5;
/// The playback settings and their choices (the core's list).
pub use iptviewer_core::rules::SETTINGS;

pub fn pkey(it: &Title, se: u32, ep: u32) -> String {
    if it.kind == Kind::Series { format!("{}:{}:{}", it.id, se, ep) } else { it.id.clone() }
}

pub fn len_of(it: &Title, se: u32, ep: u32) -> i64 {
    if it.kind == Kind::Movie { 5400 + (hash_of(&it.id) % 2400) as i64 } else { 2400 + (hash_of(&pkey(it, se, ep)) % 600) as i64 }
}

pub struct ContinueItem {
    pub id: String,
    pub key: String,
    pub se: u32,
    pub ep: u32,
    pub sub: String,
    pub pct: f32,
    pub at: u64,
}

/// (title id, finished) pairs, most recent first, folded to one per title: finished when any
/// of its entries is.
pub fn watched_once(items: impl Iterator<Item = (String, bool)>) -> Vec<(String, bool)> {
    iptviewer_core::rules::watched_once(items)
}

/// The caption under a Continue watching tile: "S1 E2 · 12:34 left" or "1:02:03 left".
pub fn continue_sub(kind: Kind, se: u32, ep: u32, left: i64) -> String {
    iptviewer_core::rules::continue_sub(kind == Kind::Series, se, ep, left)
}

/// Where watch positions, My list, skip marks and settings are kept. The sample run keeps
/// them in memory (`Library`); the app keeps them in the core crate's library.
/// `id` is a title id ("m3", "s1"); `k` a position key from [`pkey`] ("m3", "s1:2:5").
pub trait Store {
    fn pos_of(&self, k: &str) -> i64;
    fn pct_of(&self, k: &str) -> f32;
    /// (position, length) in seconds, when something is saved for `k`
    fn entry(&self, k: &str) -> Option<(i64, i64)>;
    /// The length of a movie or episode in seconds; 0 when not known yet.
    fn len_of(&self, it: &Title, se: u32, ep: u32) -> i64;
    /// `len` is the length the player reported (0 when not known).
    fn save_pos(&mut self, it: &Title, se: u32, ep: u32, pos: i64, len: i64);
    /// A finished title starts again from the beginning; anything else resumes 5 seconds back.
    fn start_pos(&self, it: &Title, se: u32, ep: u32) -> i64;
    /// (season, episode, percent) of the episode last watched
    fn resume(&self, it: &Title) -> Option<(u32, u32, f32)>;
    /// Most recently watched first; finished titles drop out.
    fn continue_list(&self, cat: &Catalogue) -> Vec<ContinueItem>;
    /// Every title with a saved position, most recently watched first, each once: (title id,
    /// whether it or one of its episodes was finished). For Home's suggestions.
    fn watched(&self) -> Vec<(String, bool)>;
    fn in_list(&self, id: &str) -> bool;
    fn toggle_list(&mut self, id: &str) -> bool;
    /// newest first
    fn my_list(&self) -> Vec<String>;
    fn setting(&self, k: &str) -> String;
    fn cycle_setting(&mut self, k: &str) -> String;
    fn clear_history(&mut self);
    /// Continue watching › Remove: forgets one saved position (`k` from [`pkey`]).
    fn forget(&mut self, k: &str);
    fn marks_of(&self, id: &str) -> Marks;
    fn has_marks(&self, id: &str) -> bool;
    /// intro start and end, seconds from the beginning
    fn set_intro(&mut self, id: &str, start: i64, end: i64);
    /// outro: seconds counted back from the end
    fn set_outro(&mut self, id: &str, from_end: i64);
    fn clear_marks(&mut self, id: &str);
    fn clear_all_marks(&mut self);
    /// A live channel (station id) played in `version` ("FHD"; "" for the default): it heads
    /// Home's "Continue watching live TV" (not in the mockup), which keeps the newest 10.
    fn note_channel(&mut self, id: &str, version: &str);
    /// The recently watched channels, newest first: (station id, version).
    fn recent_channels(&self) -> Vec<(String, String)>;
    /// "Continue watching live TV" › Remove.
    fn forget_channel(&mut self, id: &str);
}

impl Store for Library {

    fn watched(&self) -> Vec<(String, bool)> {
        let mut all: Vec<(&String, &(i64, i64, u64))> = self.pos.iter().collect();
        all.sort_by(|a, b| b.1 .2.cmp(&a.1 .2).then(a.0.cmp(b.0)));
        watched_once(all.into_iter().map(|(k, &(p, l, _))| (k.split(':').next().unwrap_or("").to_string(), l > 0 && p as f64 >= l as f64 * 0.95)))
    }

    fn pos_of(&self, k: &str) -> i64 {
        self.pos.get(k).map(|p| p.0).unwrap_or(0)
    }

    fn pct_of(&self, k: &str) -> f32 {
        self.pos.get(k).map(|p| ((p.0 as f32 / p.1 as f32 * 100.0).round()).min(100.0)).unwrap_or(0.0)
    }

    fn entry(&self, k: &str) -> Option<(i64, i64)> {
        self.pos.get(k).map(|p| (p.0, p.1))
    }

    fn len_of(&self, it: &Title, se: u32, ep: u32) -> i64 {
        len_of(it, se, ep)
    }

    fn save_pos(&mut self, it: &Title, se: u32, ep: u32, pos: i64, len: i64) {
        let len = if len > 0 { len } else { len_of(it, se, ep) };
        self.save_at(it, se, ep, pos, len);
    }

    /// A finished title starts again from the beginning; anything else resumes 5 seconds back.
    fn start_pos(&self, it: &Title, se: u32, ep: u32) -> i64 {
        let p = self.pos_of(&pkey(it, se, ep));
        let l = len_of(it, se, ep);
        if p as f64 >= l as f64 * 0.95 { 0 } else { (p - REWIND).max(0) }
    }

    /// (season, episode, percent) of the episode last watched
    fn resume(&self, it: &Title) -> Option<(u32, u32, f32)> {
        self.last.get(&it.id).map(|&(se, ep)| (se, ep, self.pct_of(&format!("{}:{}:{}", it.id, se, ep))))
    }

    /// Most recently watched first; finished titles drop out.
    fn continue_list(&self, cat: &Catalogue) -> Vec<ContinueItem> {
        let mut out = Vec::new();
        let mut push = |it: &Title, se: u32, ep: u32, label: String| {
            let k = pkey(it, se, ep);
            let p = self.pct_of(&k);
            if self.pos_of(&k) > 0 && p < 95.0 {
                let w = self.pos[&k];
                out.push(ContinueItem { id: it.id.clone(), key: k, se, ep, sub: format!("{label}{} left", fmt(w.1 - w.0)), pct: p, at: w.2 });
            }
        };
        for s in &cat.series {
            if let Some(&(se, ep)) = self.last.get(&s.id) {
                push(s, se, ep, format!("S{se} E{ep} · "));
            }
        }
        for m in &cat.movies {
            push(m, 0, 0, String::new());
        }
        out.sort_by(|a, b| b.at.cmp(&a.at));
        out
    }

    fn in_list(&self, id: &str) -> bool {
        self.mylist.iter().any(|x| x.0 == id)
    }

    fn toggle_list(&mut self, id: &str) -> bool {
        if self.in_list(id) {
            self.mylist.retain(|x| x.0 != id);
            false
        } else {
            let at = self.now();
            self.mylist.push((id.to_string(), at));
            true
        }
    }

    /// newest first
    fn my_list(&self) -> Vec<String> {
        let mut v = self.mylist.clone();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.into_iter().map(|x| x.0).collect()
    }

    fn setting(&self, k: &str) -> String {
        iptviewer_core::rules::setting_or_default(k, self.settings.get(k).cloned())
    }

    fn cycle_setting(&mut self, k: &str) -> String {
        let v = iptviewer_core::rules::next_choice(k, &self.setting(k)).expect("unknown setting");
        self.settings.insert(k.to_string(), v.clone());
        v
    }

    fn clear_history(&mut self) {
        self.pos.clear();
        self.last.clear();
        self.recent.clear();
    }

    fn forget(&mut self, k: &str) {
        self.pos.remove(k);
        let mut parts = k.split(':');
        if let (Some(id), Some(se), Some(ep)) = (parts.next(), parts.next().and_then(|x| x.parse().ok()), parts.next().and_then(|x| x.parse().ok())) {
            if self.last.get(id) == Some(&(se, ep)) {
                self.last.remove(id);
            }
        }
    }

    fn marks_of(&self, id: &str) -> Marks {
        self.marks.get(id).copied().unwrap_or_default()
    }

    fn has_marks(&self, id: &str) -> bool {
        self.marks.contains_key(id)
    }

    fn set_intro(&mut self, id: &str, start: i64, end: i64) {
        let m = self.marks.entry(id.to_string()).or_default();
        m.is = Some(start);
        m.ie = Some(end);
    }

    fn set_outro(&mut self, id: &str, from_end: i64) {
        self.marks.entry(id.to_string()).or_default().oe = Some(from_end);
    }

    fn clear_marks(&mut self, id: &str) {
        self.marks.remove(id);
    }

    fn clear_all_marks(&mut self) {
        self.marks.clear();
    }

    fn note_channel(&mut self, id: &str, version: &str) {
        self.recent.retain(|(k, _)| k != id);
        self.recent.insert(0, (id.to_string(), version.to_string()));
        self.recent.truncate(iptviewer_core::library::RECENT_CHANNELS_MAX);
    }

    fn recent_channels(&self) -> Vec<(String, String)> {
        self.recent.clone()
    }

    fn forget_channel(&mut self, id: &str) {
        self.recent.retain(|(k, _)| k != id);
    }
}

impl Library {
    fn now(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn save_at(&mut self, it: &Title, se: u32, ep: u32, pos: i64, len: i64) {
        let k = pkey(it, se, ep);
        let at = self.now();
        self.pos.insert(k, (pos, len, at));
        if it.kind == Kind::Series {
            self.last.insert(it.id.clone(), (se, ep));
        }
    }

    /// Sample history so there is something to continue (the mockup seeds the same way).
    pub fn seed(&mut self, cat: &Catalogue) {
        let seed = |lib: &mut Library, it: &Title, se: u32, ep: u32, pct: i64| {
            for e in 1..ep {
                lib.save_at(it, se, e, len_of(it, se, e), len_of(it, se, e));
            }
            lib.save_at(it, se, ep, len_of(it, se, ep) * pct / 100, len_of(it, se, ep));
        };
        // oldest first, so the first one seeded ends up last in Continue watching
        let picks: [(&Title, u32, u32, i64); 5] = [
            (&cat.movies[18], 0, 0, 20),
            (&cat.series[4], 1, 2, 25),
            (&cat.movies[11], 0, 0, 55),
            (&cat.series[1], 1, 4, 42),
            (&cat.series[0], 1, 7, 80),
        ];
        for (it, se, ep, pct) in picks {
            seed(self, it, se, ep, pct);
        }
    }
}
