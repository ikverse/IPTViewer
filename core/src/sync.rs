//! Account sync: what one device keeps about the viewer, in a shape that two devices can
//! merge so that the newest change wins, removals included. Like the export file it never
//! holds a login, a password, a server address or a stream link: only the catalogue's stable
//! keys, numbers, known settings and times (Unix milliseconds, by each device's own clock).
//!
//! The merge is a pure function, so the SQLite store and the memory store give the same
//! answer: each store exports its [`SyncData`], [`merge`] joins it with the other device's,
//! and the store is then made equal to the result.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::library::{SavedFavourite, SavedLastEpisode, SavedPosition};

pub const FORMAT: &str = "IPTViewer sync";
pub const VERSION: i64 = 1;

pub const NOT_SYNC: &str = "This is not IPTViewer sync data.";
pub const TOO_NEW: &str = "This sync data is from a newer IPTViewer.";

/// Kinds of [`Removed`] records. My list and favourite channels use the favourite kinds
/// ("movie", "series", "channel") with the title's key.
pub mod removed {
    /// One watch position; the key is the position's key ("movie:<key>", "episode:…").
    pub const POSITION: &str = "position";
    /// A series' last-watched episode; the key is the series key.
    pub const LAST_EPISODE: &str = "last";
    /// One title's skip marks; the key is the owner ("series:<key>", "movie:<key>").
    pub const MARKS: &str = "marks";
    /// "Clear watch history": every position and last episode up to that time; key "".
    pub const HISTORY: &str = "history";
    /// "Clear skip marks": every title's marks up to that time; key "".
    pub const ALL_MARKS: &str = "all_marks";
}

/// Everything one device syncs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SyncData {
    #[serde(default)]
    pub positions: Vec<SavedPosition>,
    #[serde(default)]
    pub last_episodes: Vec<SavedLastEpisode>,
    #[serde(default)]
    pub marks: Vec<SyncMarks>,
    #[serde(default)]
    pub favourites: Vec<SavedFavourite>,
    #[serde(default)]
    pub settings: Vec<SyncSetting>,
    #[serde(default)]
    pub removed: Vec<Removed>,
}

/// One title's skip marks and when they were last changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyncMarks {
    /// "series:<key>" or "movie:<key>"
    pub owner: String,
    pub intro_start: Option<f64>,
    pub intro_end: Option<f64>,
    pub outro: Option<f64>,
    pub at: i64,
}

/// One setting and when it was last changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSetting {
    pub key: String,
    pub value: String,
    pub at: i64,
}

/// Something removed, and when: anything of that kind and key not changed after it is gone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Removed {
    pub kind: String,
    pub key: String,
    pub at: i64,
}

/// What a merge means for each side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncResult {
    /// This device's data changed (screens should be refreshed).
    pub local_changed: bool,
    /// The other side lacks something this device has (this device should send its data).
    pub remote_behind: bool,
}

/// The text to send: the data with its format and version.
pub fn write(d: &SyncData) -> Result<String, String> {
    let mut v = serde_json::to_value(d).map_err(|e| e.to_string())?;
    if let Value::Object(o) = &mut v {
        o.insert("format".into(), json!(FORMAT));
        o.insert("version".into(), json!(VERSION));
    }
    serde_json::to_string(&v).map_err(|e| e.to_string())
}

/// Reads text from [`write`]. Anything else is refused.
pub fn read(text: &str) -> Result<SyncData, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| NOT_SYNC.to_string())?;
    if v.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(NOT_SYNC.into());
    }
    if v.get("version").and_then(|x| x.as_i64()).unwrap_or(0) > VERSION {
        return Err(TOO_NEW.into());
    }
    let mut d: SyncData = serde_json::from_value(v).map_err(|_| NOT_SYNC.to_string())?;
    normalize(&mut d);
    Ok(d)
}

/// Puts every list in one fixed order, so two equal data compare equal.
pub fn normalize(d: &mut SyncData) {
    d.positions.sort_by(|a, b| a.key.cmp(&b.key));
    d.last_episodes.sort_by(|a, b| a.series_key.cmp(&b.series_key));
    d.marks.sort_by(|a, b| a.owner.cmp(&b.owner));
    d.favourites.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.at.cmp(&b.at)).then(a.key.cmp(&b.key)));
    d.settings.sort_by(|a, b| a.key.cmp(&b.key));
    d.removed.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.key.cmp(&b.key)));
}

/// The removal times, by (kind, key).
struct Gone(BTreeMap<(String, String), i64>);

impl Gone {
    fn at(&self, kind: &str, key: &str) -> Option<i64> {
        self.0.get(&(kind.to_string(), key.to_string())).copied()
    }
    /// Whether something of `kind` and `key` changed at `at` was removed since.
    fn covers(&self, kind: &str, key: &str, at: i64) -> bool {
        self.at(kind, key).is_some_and(|r| r >= at)
    }
    fn position(&self, key: &str, at: i64) -> bool {
        self.covers(removed::POSITION, key, at) || self.covers(removed::HISTORY, "", at)
    }
    fn last_episode(&self, series_key: &str, at: i64) -> bool {
        self.covers(removed::LAST_EPISODE, series_key, at) || self.covers(removed::HISTORY, "", at)
    }
    fn marks(&self, owner: &str, at: i64) -> bool {
        self.covers(removed::MARKS, owner, at) || self.covers(removed::ALL_MARKS, "", at)
    }
}

/// Keeps, per key, the item that `better` prefers.
fn pick<T: Clone>(out: &mut BTreeMap<String, T>, key: String, item: &T, better: impl Fn(&T, &T) -> bool) {
    match out.get(&key) {
        Some(old) if !better(item, old) => {}
        _ => {
            out.insert(key, item.clone());
        }
    }
}

/// Skip marks the stores accept: a series or movie owner, an intro whose end is after its
/// start (or no intro), and at least one mark.
fn marks_ok(m: &SyncMarks) -> bool {
    let owner = m.owner.starts_with("series:") || m.owner.starts_with("movie:");
    let intro = match (m.intro_start, m.intro_end) {
        (Some(a), Some(b)) => b > a,
        (None, None) => true,
        _ => false,
    };
    owner && intro && (m.intro_start.is_some() || m.outro.is_some())
}

fn favourite_ok(f: &SavedFavourite) -> bool {
    ["channel", "movie", "series"].contains(&f.kind.as_str())
}

/// A stable order for values that tie on time, so both devices pick the same one.
fn tie<T: std::fmt::Debug>(a: &T, b: &T) -> bool {
    format!("{a:?}") > format!("{b:?}")
}

/// Joins two devices' data. Per item the newest change wins: a removal beats anything of
/// its kind and key changed at or before it, and something changed after a removal stays.
/// Positions, last episodes, skip marks and settings keep the newest; My list and favourite
/// channels keep the earliest time a title was added. Ties are broken the same way on both
/// devices, so `merge(a, b)` and `merge(b, a)` are equal.
pub fn merge(a: &SyncData, b: &SyncData) -> SyncData {
    let mut gone: BTreeMap<(String, String), i64> = BTreeMap::new();
    for r in a.removed.iter().chain(&b.removed) {
        let e = gone.entry((r.kind.clone(), r.key.clone())).or_insert(r.at);
        *e = (*e).max(r.at);
    }
    let gone = Gone(gone);

    let mut positions: BTreeMap<String, SavedPosition> = BTreeMap::new();
    for p in a.positions.iter().chain(&b.positions).filter(|p| !gone.position(&p.key, p.at)) {
        pick(&mut positions, p.key.clone(), p, |new, old| new.at > old.at || (new.at == old.at && tie(new, old)));
    }

    let mut lasts: BTreeMap<String, SavedLastEpisode> = BTreeMap::new();
    for e in a.last_episodes.iter().chain(&b.last_episodes).filter(|e| !gone.last_episode(&e.series_key, e.at)) {
        pick(&mut lasts, e.series_key.clone(), e, |new, old| new.at > old.at || (new.at == old.at && tie(new, old)));
    }

    let mut marks: BTreeMap<String, SyncMarks> = BTreeMap::new();
    for m in a.marks.iter().chain(&b.marks).filter(|m| marks_ok(m) && !gone.marks(&m.owner, m.at)) {
        pick(&mut marks, m.owner.clone(), m, |new, old| new.at > old.at || (new.at == old.at && tie(new, old)));
    }

    let mut favourites: BTreeMap<String, SavedFavourite> = BTreeMap::new();
    for f in a.favourites.iter().chain(&b.favourites).filter(|f| favourite_ok(f) && !gone.covers(&f.kind, &f.key, f.at)) {
        pick(&mut favourites, format!("{}\n{}", f.kind, f.key), f, |new, old| new.at < old.at);
    }

    let mut settings: BTreeMap<String, SyncSetting> = BTreeMap::new();
    for s in a.settings.iter().chain(&b.settings).filter(|s| crate::backup::known(&s.key, &s.value)) {
        pick(&mut settings, s.key.clone(), s, |new, old| new.at > old.at || (new.at == old.at && new.value > old.value));
    }

    for p in positions.values_mut() {
        p.pos = p.pos.max(0.0);
        p.len = p.len.max(0.0);
    }
    let mut d = SyncData {
        positions: positions.into_values().collect(),
        last_episodes: lasts.into_values().collect(),
        marks: marks.into_values().collect(),
        favourites: favourites.into_values().collect(),
        settings: settings.into_values().collect(),
        removed: gone.0.into_iter().map(|((kind, key), at)| Removed { kind, key, at }).collect(),
    };
    normalize(&mut d);
    d
}

/// What merging `remote` into `local` means for each side; `merged` is [`merge`]'s answer.
pub fn result(local: &SyncData, remote: &SyncData, merged: &SyncData) -> SyncResult {
    let norm = |d: &SyncData| {
        let mut d = d.clone();
        normalize(&mut d);
        d
    };
    SyncResult { local_changed: norm(local) != *merged, remote_behind: norm(remote) != *merged }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(key: &str, pos: f64, at: i64) -> SavedPosition {
        SavedPosition { key: key.into(), pos, len: 6000.0, at }
    }
    fn fav(kind: &str, key: &str, at: i64) -> SavedFavourite {
        SavedFavourite { kind: kind.into(), key: key.into(), at }
    }
    fn gone(kind: &str, key: &str, at: i64) -> Removed {
        Removed { kind: kind.into(), key: key.into(), at }
    }
    fn set(key: &str, value: &str, at: i64) -> SyncSetting {
        SyncSetting { key: key.into(), value: value.into(), at }
    }

    #[test]
    fn write_then_read() {
        let d = SyncData { positions: vec![pos("movie:a", 10.0, 5)], settings: vec![set("audio", "English", 3)], removed: vec![gone("movie", "b", 4)], ..Default::default() };
        let back = read(&write(&d).unwrap()).unwrap();
        assert_eq!(back, d);
        assert_eq!(read("nope").err().as_deref(), Some(NOT_SYNC));
        assert_eq!(read(r#"{"format":"other"}"#).err().as_deref(), Some(NOT_SYNC));
        assert_eq!(read(r#"{"format":"IPTViewer sync","version":2}"#).err().as_deref(), Some(TOO_NEW));
    }

    #[test]
    fn merge_is_the_same_both_ways() {
        let a = SyncData {
            positions: vec![pos("movie:a", 10.0, 5), pos("movie:t", 1.0, 7)],
            favourites: vec![fav("movie", "x", 9), fav("channel", "c", 2)],
            settings: vec![set("audio", "English", 0), set("subs", "Off", 8)],
            marks: vec![SyncMarks { owner: "series:s".into(), intro_start: Some(1.0), intro_end: Some(2.0), outro: None, at: 0 }],
            ..Default::default()
        };
        let b = SyncData {
            positions: vec![pos("movie:a", 20.0, 6), pos("movie:t", 2.0, 7)],
            favourites: vec![fav("movie", "x", 4)],
            settings: vec![set("audio", "Arabic", 0), set("subs", "English", 3)],
            marks: vec![SyncMarks { owner: "series:s".into(), intro_start: Some(3.0), intro_end: Some(4.0), outro: None, at: 0 }],
            removed: vec![gone("channel", "c", 3)],
            ..Default::default()
        };
        let m = merge(&a, &b);
        assert_eq!(m, merge(&b, &a));
        assert_eq!(m.positions.iter().find(|p| p.key == "movie:a").unwrap().pos, 20.0);
        assert_eq!(m.favourites, vec![fav("movie", "x", 4)]);
        assert_eq!(m.settings, vec![set("audio", "English", 0), set("subs", "Off", 8)]);
        let r = result(&a, &b, &m);
        assert!(r.local_changed && r.remote_behind);
        assert_eq!(result(&m, &m, &merge(&m, &m)), SyncResult::default());
    }
}
