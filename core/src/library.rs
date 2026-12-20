//! The viewer's own data: watch positions, continue watching, skip marks and favourites,
//! kept in SQLite. Titles are identified by their merge key (`Title::key`, `Channel::key`),
//! which stays the same across syncs, so a re-sync does not lose anything.
//!
//! Rules from the mockup: one saved position per movie and per episode; coming back starts
//! 5 seconds earlier; a title counts as finished at 95%, starts again from the beginning and
//! drops out of continue watching. Skip marks belong to a series (or a movie): the intro by
//! its start and end from the beginning, the outro by its length measured back from the end,
//! because episodes differ a little in length.

#[cfg(feature = "storage")]
use std::path::Path;

#[cfg(feature = "storage")]
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::sync::{self, removed, Removed, SyncData, SyncMarks, SyncResult, SyncSetting};
use crate::Error;

/// Seconds the player goes back when resuming.
pub const REWIND: f64 = 5.0;
/// Share of the length after which a title counts as finished.
pub const FINISHED: f64 = 0.95;
/// How many live channels Home's "Continue watching live TV" keeps (not in the mockup).
pub const RECENT_CHANNELS_MAX: usize = 10;

/// Something with a watch position.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WatchItem {
    Movie { key: String },
    Episode { series_key: String, season: i64, episode: i64 },
}

impl WatchItem {
    pub fn movie(key: &str) -> Self {
        WatchItem::Movie { key: key.to_string() }
    }
    pub fn episode(series_key: &str, season: i64, episode: i64) -> Self {
        WatchItem::Episode { series_key: series_key.to_string(), season, episode }
    }
    fn db_key(&self) -> String {
        match self {
            WatchItem::Movie { key } => format!("movie:{key}"),
            WatchItem::Episode { series_key, season, episode } => format!("episode:{series_key}:{season}:{episode}"),
        }
    }
    /// The item a `db_key` names (series keys may hold ':', so the numbers are read from the end).
    fn from_db_key(k: &str) -> Option<Self> {
        if let Some(key) = k.strip_prefix("movie:") {
            return Some(WatchItem::movie(key));
        }
        let mut parts = k.strip_prefix("episode:")?.rsplitn(3, ':');
        let episode = parts.next()?.parse().ok()?;
        let season = parts.next()?.parse().ok()?;
        Some(WatchItem::episode(parts.next()?, season, episode))
    }
}

/// A saved position.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// Seconds into the title.
    pub pos: f64,
    /// The title's length in seconds.
    pub len: f64,
    /// When it was saved (Unix milliseconds).
    pub at: i64,
}

impl Position {
    /// `pctOf`: whole percent watched, at most 100.
    pub fn percent(&self) -> u32 {
        if self.len <= 0.0 {
            return 0;
        }
        (self.pos / self.len * 100.0).round().clamp(0.0, 100.0) as u32
    }
    /// Finished: at or past 95% of the length.
    pub fn finished(&self) -> bool {
        self.len > 0.0 && self.pos >= self.len * FINISHED
    }
    /// `startPos`: a finished title starts again from the beginning; anything else
    /// resumes 5 seconds back.
    pub fn start(&self) -> f64 {
        if self.finished() { 0.0 } else { (self.pos - REWIND).max(0.0) }
    }
}

/// The episode to offer after the one being saved, when the caller knows it (from
/// `SeriesInfo::next_episode`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextEpisode {
    pub season: i64,
    pub episode: i64,
}

/// One entry of the continue-watching row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContinueEntry {
    pub item: WatchItem,
    /// Seconds to start from.
    pub start: f64,
    pub pos: f64,
    pub len: f64,
    pub percent: u32,
    /// Seconds left.
    pub left: f64,
    pub at: i64,
    /// True when this is the next episode after a finished one (not started yet).
    pub up_next: bool,
}

/// Skip marks of one series or movie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Marks {
    /// Intro start and end, seconds from the beginning.
    pub intro: Option<(f64, f64)>,
    /// Outro length, seconds back from the end.
    pub outro: Option<f64>,
}

/// What the player should offer at a moment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SkipOffer {
    /// "Skip intro": jump to `to`.
    Intro { to: f64 },
    /// "Next episode", or "Skip credits" on the last episode or a movie.
    Outro { last: bool },
}

impl SkipOffer {
    pub fn label(&self) -> &'static str {
        match self {
            SkipOffer::Intro { .. } => "Skip intro",
            SkipOffer::Outro { last: true } => "Skip credits",
            SkipOffer::Outro { last: false } => "Next episode",
        }
    }
}

/// `skipOffer`: what to offer at `pos` of a title `len` long. `last` is true for a movie or
/// the last episode.
pub fn skip_offer(m: &Marks, pos: f64, len: f64, last: bool) -> Option<SkipOffer> {
    if let Some((is, ie)) = m.intro {
        if pos >= is && pos < ie {
            return Some(SkipOffer::Intro { to: ie });
        }
    }
    if let Some(oe) = m.outro {
        if pos >= len - oe && pos < len {
            return Some(SkipOffer::Outro { last });
        }
    }
    None
}

/// What a favourite is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FavouriteKind {
    Channel,
    Movie,
    Series,
}

impl FavouriteKind {
    fn name(self) -> &'static str {
        match self {
            FavouriteKind::Channel => "channel",
            FavouriteKind::Movie => "movie",
            FavouriteKind::Series => "series",
        }
    }
}

/// Everything a library holds about the viewer, for Settings › Export and Import (version 3).
/// Keys are the catalogue's stable keys; nothing here is a login, an address or a stream link.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LibraryData {
    #[serde(default)]
    pub positions: Vec<SavedPosition>,
    #[serde(default)]
    pub last_episodes: Vec<SavedLastEpisode>,
    #[serde(default)]
    pub marks: Vec<SavedMarks>,
    #[serde(default)]
    pub favourites: Vec<SavedFavourite>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPosition {
    pub key: String,
    pub pos: f64,
    pub len: f64,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedLastEpisode {
    pub series_key: String,
    pub season: i64,
    pub episode: i64,
    pub next_season: Option<i64>,
    pub next_episode: Option<i64>,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedMarks {
    /// "series:<key>" or "movie:<key>"
    pub owner: String,
    pub intro_start: Option<f64>,
    pub intro_end: Option<f64>,
    pub outro: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedFavourite {
    /// "channel", "movie" or "series" (movies and series are My list)
    pub kind: String,
    pub key: String,
    pub at: i64,
}

/// What a merge adds or changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergeCount {
    /// movies and series added to My list
    pub my_list: usize,
    pub channels: usize,
    /// watch positions added or moved on (a newer one wins)
    pub positions: usize,
    /// titles that get skip marks (only where they had none)
    pub marks: usize,
}

impl MergeCount {
    pub fn is_empty(&self) -> bool {
        *self == MergeCount::default()
    }
}

#[cfg(feature = "storage")]
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS positions(key TEXT PRIMARY KEY, pos REAL NOT NULL, len REAL NOT NULL, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS last_episode(series_key TEXT PRIMARY KEY, season INTEGER NOT NULL, episode INTEGER NOT NULL, next_season INTEGER, next_episode INTEGER, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS marks(owner TEXT PRIMARY KEY, intro_start REAL, intro_end REAL, outro REAL, at INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS favourites(kind TEXT NOT NULL, key TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(kind, key));
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL, at INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS recent_channels(key TEXT PRIMARY KEY, version TEXT NOT NULL, at INTEGER NOT NULL, seq INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS removed(kind TEXT NOT NULL, key TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(kind, key));
";

#[cfg(feature = "storage")]
/// Tables that gained a change time for sync; older libraries get it added, as time 0.
const TIMED_TABLES: [&str; 2] = ["marks", "settings"];

#[cfg(feature = "storage")]
/// The viewer's library store.
pub struct Library {
    conn: Connection,
}

#[cfg(feature = "storage")]
/// Who owns skip marks: a series key or a movie key.
fn owner(kind: FavouriteKind, key: &str) -> String {
    format!("{}:{key}", kind.name())
}

#[cfg(feature = "storage")]
impl Library {
    pub fn open(path: &Path) -> Result<Self, Error> {
        Self::init(Connection::open(path)?)
    }
    pub fn open_in_memory() -> Result<Self, Error> {
        Self::init(Connection::open_in_memory()?)
    }
    fn init(conn: Connection) -> Result<Self, Error> {
        conn.execute_batch(SCHEMA)?;
        for table in TIMED_TABLES {
            let has = conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name='at'"))?.exists([])?;
            if !has {
                conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN at INTEGER NOT NULL DEFAULT 0"))?;
            }
        }
        Ok(Library { conn })
    }

    /// Notes that something was removed at `at`, for sync. Time 0 (the untimed calls) notes
    /// nothing.
    fn note_removed(&self, kind: &str, key: &str, at: i64) -> Result<(), Error> {
        if at > 0 {
            self.conn.execute(
                "INSERT INTO removed VALUES(?1,?2,?3) ON CONFLICT(kind, key) DO UPDATE SET at=max(removed.at, excluded.at)",
                params![kind, key, at],
            )?;
        }
        Ok(())
    }

    // ------------------------------------------------ positions

    /// `savePos`: saves where the viewer is. For an episode it also becomes the series'
    /// last-watched episode; `next` is the episode to offer once this one is finished.
    pub fn save_position(&self, item: &WatchItem, pos: f64, len: f64, at: i64, next: Option<NextEpisode>) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO positions VALUES(?1,?2,?3,?4) ON CONFLICT(key) DO UPDATE SET pos=?2, len=?3, at=?4",
            params![item.db_key(), pos.floor().max(0.0), len, at],
        )?;
        if let WatchItem::Episode { series_key, season, episode } = item {
            self.conn.execute(
                "INSERT INTO last_episode VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(series_key) DO UPDATE SET season=?2, episode=?3, next_season=?4, next_episode=?5, at=?6",
                params![series_key, season, episode, next.as_ref().map(|n| n.season), next.as_ref().map(|n| n.episode), at],
            )?;
        }
        Ok(())
    }

    pub fn position(&self, item: &WatchItem) -> Result<Option<Position>, Error> {
        Ok(self
            .conn
            .query_row("SELECT pos,len,at FROM positions WHERE key=?1", [item.db_key()], |r| Ok(Position { pos: r.get(0)?, len: r.get(1)?, at: r.get(2)? }))
            .optional()?)
    }

    /// Every saved position, most recently watched first.
    pub fn history(&self) -> Result<Vec<(WatchItem, Position)>, Error> {
        let mut st = self.conn.prepare("SELECT key,pos,len,at FROM positions ORDER BY at DESC")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, Position { pos: r.get(1)?, len: r.get(2)?, at: r.get(3)? })))?;
        let mut out = Vec::new();
        for row in rows {
            let (k, p) = row?;
            if let Some(item) = WatchItem::from_db_key(&k) {
                out.push((item, p));
            }
        }
        Ok(out)
    }

    /// Where playback should start: 0 for new or finished titles, else 5 seconds before the
    /// saved position.
    pub fn start_position(&self, item: &WatchItem) -> Result<f64, Error> {
        Ok(self.position(item)?.map(|p| p.start()).unwrap_or(0.0))
    }

    /// Whole percent watched (0 when never played).
    pub fn percent(&self, item: &WatchItem) -> Result<u32, Error> {
        Ok(self.position(item)?.map(|p| p.percent()).unwrap_or(0))
    }

    /// The series' last-watched episode: (season, episode).
    pub fn last_episode(&self, series_key: &str) -> Result<Option<(i64, i64)>, Error> {
        Ok(self
            .conn
            .query_row("SELECT season,episode FROM last_episode WHERE series_key=?1", [series_key], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    /// Movie keys with a saved position (for search ranking).
    pub fn started_movies(&self) -> Result<Vec<String>, Error> {
        let mut st = self.conn.prepare("SELECT substr(key, 7) FROM positions WHERE key LIKE 'movie:%' AND pos > 0")?;
        let v = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }
    /// Series keys with a last-watched episode (for search ranking).
    pub fn started_series(&self) -> Result<Vec<String>, Error> {
        let mut st = self.conn.prepare("SELECT series_key FROM last_episode")?;
        let v = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// `continueList`: most recently watched first. Started, unfinished movies and the last
    /// episode of each series appear; finished titles drop out, except that a finished
    /// episode with a known next episode offers that next episode.
    pub fn continue_watching(&self) -> Result<Vec<ContinueEntry>, Error> {
        let mut out: Vec<ContinueEntry> = Vec::new();
        let entry = |item: WatchItem, p: Position| ContinueEntry {
            item,
            start: p.start(),
            pos: p.pos,
            len: p.len,
            percent: p.percent(),
            left: (p.len - p.pos).max(0.0),
            at: p.at,
            up_next: false,
        };
        let mut st = self.conn.prepare("SELECT substr(key, 7), pos, len, at FROM positions WHERE key LIKE 'movie:%'")?;
        let movies: Vec<(String, Position)> =
            st.query_map([], |r| Ok((r.get(0)?, Position { pos: r.get(1)?, len: r.get(2)?, at: r.get(3)? })))?.collect::<Result<_, _>>()?;
        for (key, p) in movies {
            if p.pos > 0.0 && p.percent() < 95 {
                out.push(entry(WatchItem::Movie { key }, p));
            }
        }
        let mut st = self.conn.prepare("SELECT series_key, season, episode, next_season, next_episode, at FROM last_episode")?;
        type Last = (String, i64, i64, Option<i64>, Option<i64>, i64);
        let lasts: Vec<Last> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<Result<_, _>>()?;
        for (sk, se, ep, ns, ne, at) in lasts {
            let item = WatchItem::episode(&sk, se, ep);
            let Some(p) = self.position(&item)? else { continue };
            if p.pos > 0.0 && p.percent() < 95 {
                out.push(entry(item, p));
            } else if p.percent() >= 95 {
                if let (Some(ns), Some(ne)) = (ns, ne) {
                    let next = WatchItem::episode(&sk, ns, ne);
                    let np = self.position(&next)?;
                    out.push(ContinueEntry {
                        item: next,
                        start: np.map(|x| x.start()).unwrap_or(0.0),
                        pos: np.map(|x| x.pos).unwrap_or(0.0),
                        len: np.map(|x| x.len).unwrap_or(0.0),
                        percent: np.map(|x| x.percent()).unwrap_or(0),
                        left: np.map(|x| (x.len - x.pos).max(0.0)).unwrap_or(0.0),
                        at,
                        up_next: true,
                    });
                }
            }
        }
        out.sort_by(|a, b| b.at.cmp(&a.at));
        Ok(out)
    }

    /// Forgets a title's position (and, for a series, its last episode).
    pub fn forget(&self, item: &WatchItem) -> Result<(), Error> {
        self.forget_at(item, 0)
    }
    /// [`Library::forget`] at `at`, noted for sync.
    pub fn forget_at(&self, item: &WatchItem, at: i64) -> Result<(), Error> {
        self.conn.execute("DELETE FROM positions WHERE key=?1", [item.db_key()])?;
        self.note_removed(removed::POSITION, &item.db_key(), at)?;
        if let WatchItem::Episode { series_key, season, episode } = item {
            let n = self.conn.execute("DELETE FROM last_episode WHERE series_key=?1 AND season=?2 AND episode=?3", params![series_key, season, episode])?;
            if n > 0 {
                self.note_removed(removed::LAST_EPISODE, series_key, at)?;
            }
        }
        Ok(())
    }

    /// "Clear watch history": forgets every saved position, every series' last episode and
    /// the recently watched channels.
    pub fn clear_positions(&self) -> Result<(), Error> {
        self.clear_positions_at(0)
    }
    /// [`Library::clear_positions`] at `at`, noted for sync.
    pub fn clear_positions_at(&self, at: i64) -> Result<(), Error> {
        self.conn.execute_batch("DELETE FROM positions; DELETE FROM last_episode; DELETE FROM recent_channels;")?;
        self.note_removed(removed::HISTORY, "", at)
    }

    // ------------------------------------------------ recently watched channels

    /// A live channel (by its merge key) was played in `version` (its label, "FHD"; "" for
    /// the default): it moves to the front of the recent channels, which keep the newest
    /// [`RECENT_CHANNELS_MAX`].
    pub fn note_channel(&self, key: &str, version: &str, at: i64) -> Result<(), Error> {
        let seq: i64 = self.conn.query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM recent_channels", [], |r| r.get(0))?;
        self.conn.execute(
            "INSERT INTO recent_channels VALUES(?1,?2,?3,?4) ON CONFLICT(key) DO UPDATE SET version=?2, at=?3, seq=?4",
            params![key, version, at, seq],
        )?;
        self.conn.execute(
            "DELETE FROM recent_channels WHERE key NOT IN (SELECT key FROM recent_channels ORDER BY seq DESC LIMIT ?1)",
            [RECENT_CHANNELS_MAX as i64],
        )?;
        Ok(())
    }

    /// The recently watched channels, newest first: (key, version label).
    pub fn recent_channels(&self) -> Result<Vec<(String, String)>, Error> {
        let mut st = self.conn.prepare("SELECT key, version FROM recent_channels ORDER BY seq DESC")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Removes one channel from the recent channels.
    pub fn forget_channel(&self, key: &str) -> Result<(), Error> {
        self.conn.execute("DELETE FROM recent_channels WHERE key=?1", [key])?;
        Ok(())
    }

    // ------------------------------------------------ settings

    /// A stored setting, or `None` when it was never set.
    pub fn setting(&self, key: &str) -> Result<Option<String>, Error> {
        Ok(self.conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
    }
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), Error> {
        self.set_setting_at(key, value, 0)
    }
    /// [`Library::set_setting`], changed at `at`.
    pub fn set_setting_at(&self, key: &str, value: &str, at: i64) -> Result<(), Error> {
        self.conn.execute("INSERT INTO settings(key,value,at) VALUES(?1,?2,?3) ON CONFLICT(key) DO UPDATE SET value=?2, at=?3", params![key, value, at])?;
        Ok(())
    }

    // ------------------------------------------------ skip marks

    /// Skip marks of a series (`FavouriteKind::Series`) or movie (`FavouriteKind::Movie`).
    pub fn marks(&self, kind: FavouriteKind, key: &str) -> Result<Marks, Error> {
        Ok(self
            .conn
            .query_row("SELECT intro_start,intro_end,outro FROM marks WHERE owner=?1", [owner(kind, key)], |r| {
                let (a, b, o): (Option<f64>, Option<f64>, Option<f64>) = (r.get(0)?, r.get(1)?, r.get(2)?);
                Ok(Marks { intro: a.zip(b), outro: o })
            })
            .optional()?
            .unwrap_or_default())
    }
    /// Marks the intro (start and end, seconds from the beginning). The end must be after the start.
    pub fn set_intro(&self, kind: FavouriteKind, key: &str, start: f64, end: f64) -> Result<(), Error> {
        self.set_intro_at(kind, key, start, end, 0)
    }
    /// [`Library::set_intro`], changed at `at`.
    pub fn set_intro_at(&self, kind: FavouriteKind, key: &str, start: f64, end: f64, at: i64) -> Result<(), Error> {
        if end <= start {
            return Err(Error::Invalid("The end must be after the start".into()));
        }
        self.conn.execute(
            "INSERT INTO marks(owner,intro_start,intro_end,at) VALUES(?1,?2,?3,?4) ON CONFLICT(owner) DO UPDATE SET intro_start=?2, intro_end=?3, at=?4",
            params![owner(kind, key), start, end, at],
        )?;
        Ok(())
    }
    /// Marks the outro at `pos` of a title `len` long: stored as the length back from the end.
    pub fn set_outro(&self, kind: FavouriteKind, key: &str, pos: f64, len: f64) -> Result<(), Error> {
        self.set_outro_at(kind, key, pos, len, 0)
    }
    /// [`Library::set_outro`], changed at `at`.
    pub fn set_outro_at(&self, kind: FavouriteKind, key: &str, pos: f64, len: f64, at: i64) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO marks(owner,outro,at) VALUES(?1,?2,?3) ON CONFLICT(owner) DO UPDATE SET outro=?2, at=?3",
            params![owner(kind, key), (len - pos).max(0.0), at],
        )?;
        Ok(())
    }
    pub fn clear_marks(&self, kind: FavouriteKind, key: &str) -> Result<(), Error> {
        self.clear_marks_at(kind, key, 0)
    }
    /// [`Library::clear_marks`] at `at`, noted for sync.
    pub fn clear_marks_at(&self, kind: FavouriteKind, key: &str, at: i64) -> Result<(), Error> {
        self.conn.execute("DELETE FROM marks WHERE owner=?1", [owner(kind, key)])?;
        self.note_removed(removed::MARKS, &owner(kind, key), at)
    }
    /// "Clear skip marks": removes the marks of every series and movie.
    pub fn clear_all_marks(&self) -> Result<(), Error> {
        self.clear_all_marks_at(0)
    }
    /// [`Library::clear_all_marks`] at `at`, noted for sync.
    pub fn clear_all_marks_at(&self, at: i64) -> Result<(), Error> {
        self.conn.execute("DELETE FROM marks", [])?;
        self.note_removed(removed::ALL_MARKS, "", at)
    }

    // ------------------------------------------------ export and import

    /// Every stored setting, by key.
    pub fn settings_all(&self) -> Result<Vec<(String, String)>, Error> {
        let mut st = self.conn.prepare("SELECT key, value FROM settings ORDER BY key")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Everything about the viewer: positions, last episodes, skip marks and favourites.
    pub fn export_data(&self) -> Result<LibraryData, Error> {
        let c = &self.conn;
        let positions = c
            .prepare("SELECT key,pos,len,at FROM positions ORDER BY key")?
            .query_map([], |r| Ok(SavedPosition { key: r.get(0)?, pos: r.get(1)?, len: r.get(2)?, at: r.get(3)? }))?
            .collect::<Result<_, _>>()?;
        let last_episodes = c
            .prepare("SELECT series_key,season,episode,next_season,next_episode,at FROM last_episode ORDER BY series_key")?
            .query_map([], |r| Ok(SavedLastEpisode { series_key: r.get(0)?, season: r.get(1)?, episode: r.get(2)?, next_season: r.get(3)?, next_episode: r.get(4)?, at: r.get(5)? }))?
            .collect::<Result<_, _>>()?;
        let marks = c
            .prepare("SELECT owner,intro_start,intro_end,outro FROM marks ORDER BY owner")?
            .query_map([], |r| Ok(SavedMarks { owner: r.get(0)?, intro_start: r.get(1)?, intro_end: r.get(2)?, outro: r.get(3)? }))?
            .collect::<Result<_, _>>()?;
        let favourites = c
            .prepare("SELECT kind,key,at FROM favourites ORDER BY kind, at, rowid")?
            .query_map([], |r| Ok(SavedFavourite { kind: r.get(0)?, key: r.get(1)?, at: r.get(2)? }))?
            .collect::<Result<_, _>>()?;
        Ok(LibraryData { positions, last_episodes, marks, favourites })
    }

    /// What `merge_data` would add, without changing anything.
    pub fn merge_preview(&self, d: &LibraryData) -> Result<MergeCount, Error> {
        self.conn.execute_batch("SAVEPOINT preview")?;
        let r = self.merge_inner(d);
        self.conn.execute_batch("ROLLBACK TO preview; RELEASE preview")?;
        r
    }

    /// Adds an exported library to this one: favourites are added (never removed), a position
    /// or last episode replaces the stored one only when it is newer, skip marks go only to
    /// titles that have none. Returns what changed.
    pub fn merge_data(&self, d: &LibraryData) -> Result<MergeCount, Error> {
        self.conn.execute_batch("SAVEPOINT merge")?;
        match self.merge_inner(d) {
            Ok(n) => {
                self.conn.execute_batch("RELEASE merge")?;
                Ok(n)
            }
            Err(e) => {
                self.conn.execute_batch("ROLLBACK TO merge; RELEASE merge")?;
                Err(e)
            }
        }
    }

    fn merge_inner(&self, d: &LibraryData) -> Result<MergeCount, Error> {
        let c = &self.conn;
        let mut n = MergeCount::default();
        for p in &d.positions {
            n.positions += c.execute(
                "INSERT INTO positions VALUES(?1,?2,?3,?4) ON CONFLICT(key) DO UPDATE SET pos=?2, len=?3, at=?4 WHERE excluded.at > positions.at",
                params![p.key, p.pos.max(0.0), p.len.max(0.0), p.at],
            )?;
        }
        for e in &d.last_episodes {
            c.execute(
                "INSERT INTO last_episode VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(series_key) DO UPDATE SET season=?2, episode=?3, next_season=?4, next_episode=?5, at=?6 WHERE excluded.at > last_episode.at",
                params![e.series_key, e.season, e.episode, e.next_season, e.next_episode, e.at],
            )?;
        }
        for m in &d.marks {
            let ok_owner = m.owner.starts_with("series:") || m.owner.starts_with("movie:");
            let ok_intro = match (m.intro_start, m.intro_end) {
                (Some(a), Some(b)) => b > a,
                (None, None) => true,
                _ => false,
            };
            if ok_owner && ok_intro && (m.intro_start.is_some() || m.outro.is_some()) {
                n.marks += c.execute("INSERT OR IGNORE INTO marks(owner,intro_start,intro_end,outro) VALUES(?1,?2,?3,?4)", params![m.owner, m.intro_start, m.intro_end, m.outro])?;
            }
        }
        for f in &d.favourites {
            if !["channel", "movie", "series"].contains(&f.kind.as_str()) {
                continue;
            }
            let added = c.execute("INSERT OR IGNORE INTO favourites VALUES(?1,?2,?3)", params![f.kind, f.key, f.at])?;
            if f.kind == "channel" {
                n.channels += added;
            } else {
                n.my_list += added;
            }
        }
        Ok(n)
    }

    // ------------------------------------------------ account sync

    /// Everything this library syncs: the export's data, skip marks and the known settings
    /// with their change times, and the removals.
    pub fn export_sync(&self) -> Result<SyncData, Error> {
        let d = self.export_data()?;
        let c = &self.conn;
        let marks = c
            .prepare("SELECT owner,intro_start,intro_end,outro,at FROM marks")?
            .query_map([], |r| Ok(SyncMarks { owner: r.get(0)?, intro_start: r.get(1)?, intro_end: r.get(2)?, outro: r.get(3)?, at: r.get(4)? }))?
            .collect::<Result<_, _>>()?;
        let settings: Vec<SyncSetting> = c
            .prepare("SELECT key,value,at FROM settings")?
            .query_map([], |r| Ok(SyncSetting { key: r.get(0)?, value: r.get(1)?, at: r.get(2)? }))?
            .collect::<Result<_, _>>()?;
        let removed = c
            .prepare("SELECT kind,key,at FROM removed")?
            .query_map([], |r| Ok(Removed { kind: r.get(0)?, key: r.get(1)?, at: r.get(2)? }))?
            .collect::<Result<_, _>>()?;
        let mut s = SyncData {
            positions: d.positions,
            last_episodes: d.last_episodes,
            marks,
            favourites: d.favourites,
            settings: settings.into_iter().filter(|s| crate::backup::known(&s.key, &s.value)).collect(),
            removed,
        };
        sync::normalize(&mut s);
        Ok(s)
    }

    /// Joins another device's data into this library (see [`sync::merge`]).
    pub fn merge_sync(&self, remote: &SyncData) -> Result<SyncResult, Error> {
        let local = self.export_sync()?;
        let merged = sync::merge(&local, remote);
        let r = sync::result(&local, remote, &merged);
        if r.local_changed {
            self.conn.execute_batch("SAVEPOINT sync")?;
            match self.apply_sync(&local, &merged) {
                Ok(()) => self.conn.execute_batch("RELEASE sync")?,
                Err(e) => {
                    self.conn.execute_batch("ROLLBACK TO sync; RELEASE sync")?;
                    return Err(e);
                }
            }
        }
        Ok(r)
    }

    /// Makes this library hold `merged`, given that it held `local`.
    fn apply_sync(&self, local: &SyncData, merged: &SyncData) -> Result<(), Error> {
        let c = &self.conn;
        let keep: HashSet<&str> = merged.positions.iter().map(|p| p.key.as_str()).collect();
        for p in local.positions.iter().filter(|p| !keep.contains(p.key.as_str())) {
            c.execute("DELETE FROM positions WHERE key=?1", [&p.key])?;
        }
        for p in &merged.positions {
            c.execute(
                "INSERT INTO positions VALUES(?1,?2,?3,?4) ON CONFLICT(key) DO UPDATE SET pos=?2, len=?3, at=?4",
                params![p.key, p.pos.max(0.0), p.len.max(0.0), p.at],
            )?;
        }
        let keep: HashSet<&str> = merged.last_episodes.iter().map(|e| e.series_key.as_str()).collect();
        for e in local.last_episodes.iter().filter(|e| !keep.contains(e.series_key.as_str())) {
            c.execute("DELETE FROM last_episode WHERE series_key=?1", [&e.series_key])?;
        }
        for e in &merged.last_episodes {
            c.execute(
                "INSERT INTO last_episode VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(series_key) DO UPDATE SET season=?2, episode=?3, next_season=?4, next_episode=?5, at=?6",
                params![e.series_key, e.season, e.episode, e.next_season, e.next_episode, e.at],
            )?;
        }
        let keep: HashSet<&str> = merged.marks.iter().map(|m| m.owner.as_str()).collect();
        for m in local.marks.iter().filter(|m| !keep.contains(m.owner.as_str())) {
            c.execute("DELETE FROM marks WHERE owner=?1", [&m.owner])?;
        }
        for m in &merged.marks {
            c.execute(
                "INSERT INTO marks(owner,intro_start,intro_end,outro,at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(owner) DO UPDATE SET intro_start=?2, intro_end=?3, outro=?4, at=?5",
                params![m.owner, m.intro_start, m.intro_end, m.outro, m.at],
            )?;
        }
        let keep: HashSet<(&str, &str)> = merged.favourites.iter().map(|f| (f.kind.as_str(), f.key.as_str())).collect();
        for f in local.favourites.iter().filter(|f| !keep.contains(&(f.kind.as_str(), f.key.as_str()))) {
            c.execute("DELETE FROM favourites WHERE kind=?1 AND key=?2", params![f.kind, f.key])?;
        }
        for f in &merged.favourites {
            c.execute("INSERT INTO favourites VALUES(?1,?2,?3) ON CONFLICT(kind, key) DO UPDATE SET at=?3", params![f.kind, f.key, f.at])?;
        }
        for s in &merged.settings {
            c.execute("INSERT INTO settings(key,value,at) VALUES(?1,?2,?3) ON CONFLICT(key) DO UPDATE SET value=?2, at=?3", params![s.key, s.value, s.at])?;
        }
        c.execute("DELETE FROM removed", [])?;
        for r in &merged.removed {
            c.execute("INSERT INTO removed VALUES(?1,?2,?3)", params![r.kind, r.key, r.at])?;
        }
        Ok(())
    }

    // ------------------------------------------------ favourites

    pub fn set_favourite(&self, kind: FavouriteKind, key: &str, on: bool, at: i64) -> Result<(), Error> {
        if on {
            self.conn.execute("INSERT OR IGNORE INTO favourites VALUES(?1,?2,?3)", params![kind.name(), key, at])?;
        } else {
            self.conn.execute("DELETE FROM favourites WHERE kind=?1 AND key=?2", params![kind.name(), key])?;
            self.note_removed(kind.name(), key, at)?;
        }
        Ok(())
    }
    pub fn is_favourite(&self, kind: FavouriteKind, key: &str) -> Result<bool, Error> {
        Ok(self.conn.query_row("SELECT 1 FROM favourites WHERE kind=?1 AND key=?2", params![kind.name(), key], |_| Ok(())).optional()?.is_some())
    }
    /// Keys in the order they were added.
    pub fn favourites(&self, kind: FavouriteKind) -> Result<Vec<String>, Error> {
        let mut st = self.conn.prepare("SELECT key FROM favourites WHERE kind=?1 ORDER BY at, rowid")?;
        let v = st.query_map([kind.name()], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Keys with the time each was added (Unix milliseconds as passed in), oldest first.
    pub fn favourites_with_time(&self, kind: FavouriteKind) -> Result<Vec<(String, i64)>, Error> {
        let mut st = self.conn.prepare("SELECT key, at FROM favourites WHERE kind=?1 ORDER BY at, rowid")?;
        let v = st.query_map([kind.name()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// The search context: favourite channels and started titles.
    pub fn search_context(&self) -> Result<crate::search::SearchContext, Error> {
        Ok(crate::search::SearchContext {
            favourite_channels: self.favourites(FavouriteKind::Channel)?.into_iter().collect(),
            started_movies: self.started_movies()?.into_iter().collect(),
            started_series: self.started_series()?.into_iter().collect(),
        })
    }
}

// ------------------------------------------------------------------ in memory

/// The same library kept in memory, for builds without SQLite (the TV's WebAssembly). Its
/// answers are the SQLite store's for the same calls (a test runs both side by side); it
/// turns into bytes to save and loads from them again. Order of first saving is kept, as
/// SQLite's row order is.
#[derive(Clone, Debug, Default)]
pub struct MemLibrary {
    seq: u64,
    /// db key -> (order, position)
    positions: HashMap<String, (u64, Position)>,
    /// series key -> (order, last episode)
    lasts: HashMap<String, (u64, SavedLastEpisode)>,
    /// owner ("series:<key>") -> marks
    marks: BTreeMap<String, SavedMarks>,
    /// (kind, key, at), in the order added
    favourites: Vec<(FavouriteKind, String, i64)>,
    settings: BTreeMap<String, String>,
    /// recently watched channels, newest first: (key, version label)
    recent: Vec<(String, String)>,
    /// owner -> when its marks last changed (absent: 0)
    marks_at: BTreeMap<String, i64>,
    /// setting -> when it last changed (absent: 0)
    settings_at: BTreeMap<String, i64>,
    /// (kind, key) -> when it was removed, for sync
    removed: BTreeMap<(String, String), i64>,
}

/// What `MemLibrary::to_bytes` writes.
#[derive(Serialize, Deserialize)]
struct MemSaved {
    format: String,
    version: i64,
    /// in the order first saved
    library: LibraryData,
    settings: Vec<(String, String)>,
    /// recently watched channels, newest first: (key, version label); absent in libraries
    /// saved before it
    #[serde(default)]
    recent_channels: Vec<(String, String)>,
    /// for sync: when marks and settings last changed, and what was removed; absent in
    /// libraries saved before them, and left out while empty
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks_at: Vec<(String, i64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    settings_at: Vec<(String, i64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    removed: Vec<Removed>,
}

const MEM_FORMAT: &str = "IPTViewer library";

fn kind_of_name(s: &str) -> Option<FavouriteKind> {
    match s {
        "channel" => Some(FavouriteKind::Channel),
        "movie" => Some(FavouriteKind::Movie),
        "series" => Some(FavouriteKind::Series),
        _ => None,
    }
}

impl MemLibrary {
    pub fn new() -> Self {
        Self::default()
    }

    fn next(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    /// See [`Library::note_removed`].
    fn note_removed(&mut self, kind: &str, key: &str, at: i64) {
        if at > 0 {
            let e = self.removed.entry((kind.to_string(), key.to_string())).or_insert(at);
            *e = (*e).max(at);
        }
    }

    /// Keeps a change time; 0 is kept as absent.
    fn put_at(map: &mut BTreeMap<String, i64>, key: &str, at: i64) {
        if at > 0 {
            map.insert(key.to_string(), at);
        } else {
            map.remove(key);
        }
    }

    // ------------------------------------------------ positions

    /// See [`Library::save_position`].
    pub fn save_position(&mut self, item: &WatchItem, pos: f64, len: f64, at: i64, next: Option<NextEpisode>) {
        let p = Position { pos: pos.floor().max(0.0), len, at };
        self.put_position(item.db_key(), p);
        if let WatchItem::Episode { series_key, season, episode } = item {
            let e = SavedLastEpisode {
                series_key: series_key.clone(),
                season: *season,
                episode: *episode,
                next_season: next.as_ref().map(|n| n.season),
                next_episode: next.as_ref().map(|n| n.episode),
                at,
            };
            self.put_last(e);
        }
    }

    fn put_position(&mut self, key: String, p: Position) {
        let seq = match self.positions.get(&key) {
            Some((s, _)) => *s,
            None => self.next(),
        };
        self.positions.insert(key, (seq, p));
    }

    fn put_last(&mut self, e: SavedLastEpisode) {
        let seq = match self.lasts.get(&e.series_key) {
            Some((s, _)) => *s,
            None => self.next(),
        };
        self.lasts.insert(e.series_key.clone(), (seq, e));
    }

    pub fn position(&self, item: &WatchItem) -> Option<Position> {
        self.positions.get(&item.db_key()).map(|x| x.1)
    }

    /// Positions in the order first saved.
    fn positions_in_order(&self) -> Vec<(&String, &Position)> {
        let mut v: Vec<(&String, &(u64, Position))> = self.positions.iter().collect();
        v.sort_by_key(|x| x.1 .0);
        v.into_iter().map(|(k, (_, p))| (k, p)).collect()
    }

    fn lasts_in_order(&self) -> Vec<&SavedLastEpisode> {
        let mut v: Vec<&(u64, SavedLastEpisode)> = self.lasts.values().collect();
        v.sort_by_key(|x| x.0);
        v.into_iter().map(|x| &x.1).collect()
    }

    /// Every saved position, most recently watched first.
    pub fn history(&self) -> Vec<(WatchItem, Position)> {
        let mut v: Vec<(WatchItem, Position)> = self.positions_in_order().into_iter().filter_map(|(k, p)| Some((WatchItem::from_db_key(k)?, *p))).collect();
        v.sort_by(|a, b| b.1.at.cmp(&a.1.at));
        v
    }

    pub fn start_position(&self, item: &WatchItem) -> f64 {
        self.position(item).map(|p| p.start()).unwrap_or(0.0)
    }

    pub fn percent(&self, item: &WatchItem) -> u32 {
        self.position(item).map(|p| p.percent()).unwrap_or(0)
    }

    pub fn last_episode(&self, series_key: &str) -> Option<(i64, i64)> {
        self.lasts.get(series_key).map(|(_, e)| (e.season, e.episode))
    }

    pub fn started_movies(&self) -> Vec<String> {
        self.positions_in_order().into_iter().filter(|(_, p)| p.pos > 0.0).filter_map(|(k, _)| k.strip_prefix("movie:").map(|s| s.to_string())).collect()
    }

    pub fn started_series(&self) -> Vec<String> {
        self.lasts_in_order().into_iter().map(|e| e.series_key.clone()).collect()
    }

    /// See [`Library::continue_watching`].
    pub fn continue_watching(&self) -> Vec<ContinueEntry> {
        let entry = |item: WatchItem, p: Position, up_next: bool, at: i64| ContinueEntry {
            item,
            start: p.start(),
            pos: p.pos,
            len: p.len,
            percent: p.percent(),
            left: (p.len - p.pos).max(0.0),
            at,
            up_next,
        };
        let mut out = Vec::new();
        for (k, p) in self.positions_in_order() {
            if let Some(key) = k.strip_prefix("movie:") {
                if p.pos > 0.0 && p.percent() < 95 {
                    out.push(entry(WatchItem::movie(key), *p, false, p.at));
                }
            }
        }
        for e in self.lasts_in_order() {
            let item = WatchItem::episode(&e.series_key, e.season, e.episode);
            let Some(p) = self.position(&item) else { continue };
            if p.pos > 0.0 && p.percent() < 95 {
                out.push(entry(item, p, false, p.at));
            } else if p.percent() >= 95 {
                if let (Some(ns), Some(ne)) = (e.next_season, e.next_episode) {
                    let next = WatchItem::episode(&e.series_key, ns, ne);
                    let np = self.position(&next).unwrap_or(Position { pos: 0.0, len: 0.0, at: 0 });
                    out.push(entry(next, np, true, e.at));
                }
            }
        }
        out.sort_by(|a, b| b.at.cmp(&a.at));
        out
    }

    pub fn forget(&mut self, item: &WatchItem) {
        self.forget_at(item, 0);
    }
    /// See [`Library::forget_at`].
    pub fn forget_at(&mut self, item: &WatchItem, at: i64) {
        self.positions.remove(&item.db_key());
        self.note_removed(removed::POSITION, &item.db_key(), at);
        if let WatchItem::Episode { series_key, season, episode } = item {
            if self.lasts.get(series_key).is_some_and(|(_, e)| e.season == *season && e.episode == *episode) {
                self.lasts.remove(series_key);
                self.note_removed(removed::LAST_EPISODE, series_key, at);
            }
        }
    }

    pub fn clear_positions(&mut self) {
        self.clear_positions_at(0);
    }
    /// See [`Library::clear_positions_at`].
    pub fn clear_positions_at(&mut self, at: i64) {
        self.positions.clear();
        self.lasts.clear();
        self.recent.clear();
        self.note_removed(removed::HISTORY, "", at);
    }

    // ------------------------------------------------ recently watched channels

    /// See [`Library::note_channel`].
    pub fn note_channel(&mut self, key: &str, version: &str, _at: i64) {
        self.recent.retain(|(k, _)| k != key);
        self.recent.insert(0, (key.to_string(), version.to_string()));
        self.recent.truncate(RECENT_CHANNELS_MAX);
    }
    /// See [`Library::recent_channels`].
    pub fn recent_channels(&self) -> Vec<(String, String)> {
        self.recent.clone()
    }
    /// See [`Library::forget_channel`].
    pub fn forget_channel(&mut self, key: &str) {
        self.recent.retain(|(k, _)| k != key);
    }

    // ------------------------------------------------ settings

    pub fn setting(&self, key: &str) -> Option<String> {
        self.settings.get(key).cloned()
    }
    pub fn set_setting(&mut self, key: &str, value: &str) {
        self.set_setting_at(key, value, 0);
    }
    /// See [`Library::set_setting_at`].
    pub fn set_setting_at(&mut self, key: &str, value: &str, at: i64) {
        self.settings.insert(key.to_string(), value.to_string());
        Self::put_at(&mut self.settings_at, key, at);
    }
    /// Every stored setting, by key.
    pub fn settings_all(&self) -> Vec<(String, String)> {
        self.settings.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    // ------------------------------------------------ skip marks

    fn owner(kind: FavouriteKind, key: &str) -> String {
        format!("{}:{key}", kind.name())
    }
    pub fn marks(&self, kind: FavouriteKind, key: &str) -> Marks {
        self.marks.get(&Self::owner(kind, key)).map(|m| Marks { intro: m.intro_start.zip(m.intro_end), outro: m.outro }).unwrap_or_default()
    }
    pub fn set_intro(&mut self, kind: FavouriteKind, key: &str, start: f64, end: f64) -> Result<(), Error> {
        self.set_intro_at(kind, key, start, end, 0)
    }
    /// See [`Library::set_intro_at`].
    pub fn set_intro_at(&mut self, kind: FavouriteKind, key: &str, start: f64, end: f64, at: i64) -> Result<(), Error> {
        if end <= start {
            return Err(Error::Invalid("The end must be after the start".into()));
        }
        let owner = Self::owner(kind, key);
        let m = self.marks.entry(owner.clone()).or_insert(SavedMarks { owner: owner.clone(), intro_start: None, intro_end: None, outro: None });
        m.intro_start = Some(start);
        m.intro_end = Some(end);
        Self::put_at(&mut self.marks_at, &owner, at);
        Ok(())
    }
    pub fn set_outro(&mut self, kind: FavouriteKind, key: &str, pos: f64, len: f64) {
        self.set_outro_at(kind, key, pos, len, 0);
    }
    /// See [`Library::set_outro_at`].
    pub fn set_outro_at(&mut self, kind: FavouriteKind, key: &str, pos: f64, len: f64, at: i64) {
        let owner = Self::owner(kind, key);
        let m = self.marks.entry(owner.clone()).or_insert(SavedMarks { owner: owner.clone(), intro_start: None, intro_end: None, outro: None });
        m.outro = Some((len - pos).max(0.0));
        Self::put_at(&mut self.marks_at, &owner, at);
    }
    pub fn clear_marks(&mut self, kind: FavouriteKind, key: &str) {
        self.clear_marks_at(kind, key, 0);
    }
    /// See [`Library::clear_marks_at`].
    pub fn clear_marks_at(&mut self, kind: FavouriteKind, key: &str, at: i64) {
        let owner = Self::owner(kind, key);
        self.marks.remove(&owner);
        self.marks_at.remove(&owner);
        self.note_removed(removed::MARKS, &owner, at);
    }
    pub fn clear_all_marks(&mut self) {
        self.clear_all_marks_at(0);
    }
    /// See [`Library::clear_all_marks_at`].
    pub fn clear_all_marks_at(&mut self, at: i64) {
        self.marks.clear();
        self.marks_at.clear();
        self.note_removed(removed::ALL_MARKS, "", at);
    }

    // ------------------------------------------------ favourites

    pub fn set_favourite(&mut self, kind: FavouriteKind, key: &str, on: bool, at: i64) {
        let has = self.is_favourite(kind, key);
        if on && !has {
            self.favourites.push((kind, key.to_string(), at));
        } else if !on {
            self.favourites.retain(|(k, x, _)| !(*k == kind && x == key));
            self.note_removed(kind.name(), key, at);
        }
    }
    pub fn is_favourite(&self, kind: FavouriteKind, key: &str) -> bool {
        self.favourites.iter().any(|(k, x, _)| *k == kind && x == key)
    }
    /// Keys with the time each was added, oldest first.
    pub fn favourites_with_time(&self, kind: FavouriteKind) -> Vec<(String, i64)> {
        let mut v: Vec<(String, i64)> = self.favourites.iter().filter(|(k, _, _)| *k == kind).map(|(_, x, at)| (x.clone(), *at)).collect();
        // stable: the order added breaks a tie, as SQLite's row order does
        v.sort_by_key(|x| x.1);
        v
    }
    pub fn favourites(&self, kind: FavouriteKind) -> Vec<String> {
        self.favourites_with_time(kind).into_iter().map(|x| x.0).collect()
    }

    pub fn search_context(&self) -> crate::search::SearchContext {
        crate::search::SearchContext {
            favourite_channels: self.favourites(FavouriteKind::Channel).into_iter().collect(),
            started_movies: self.started_movies().into_iter().collect(),
            started_series: self.started_series().into_iter().collect(),
        }
    }

    // ------------------------------------------------ export and import

    /// Everything about the viewer, in the same order as [`Library::export_data`].
    pub fn export_data(&self) -> LibraryData {
        let mut positions: Vec<SavedPosition> = self.positions.iter().map(|(k, (_, p))| SavedPosition { key: k.clone(), pos: p.pos, len: p.len, at: p.at }).collect();
        positions.sort_by(|a, b| a.key.cmp(&b.key));
        let mut last_episodes: Vec<SavedLastEpisode> = self.lasts.values().map(|x| x.1.clone()).collect();
        last_episodes.sort_by(|a, b| a.series_key.cmp(&b.series_key));
        let marks = self.marks.values().cloned().collect();
        let mut favourites: Vec<SavedFavourite> = self.favourites.iter().map(|(k, x, at)| SavedFavourite { kind: k.name().into(), key: x.clone(), at: *at }).collect();
        favourites.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.at.cmp(&b.at)));
        LibraryData { positions, last_episodes, marks, favourites }
    }

    /// What `merge_data` would add, without changing anything.
    pub fn merge_preview(&self, d: &LibraryData) -> MergeCount {
        self.clone().merge_data(d)
    }

    /// See [`Library::merge_data`].
    pub fn merge_data(&mut self, d: &LibraryData) -> MergeCount {
        let mut n = MergeCount::default();
        for p in &d.positions {
            let newer = self.positions.get(&p.key).is_none_or(|(_, old)| p.at > old.at);
            if newer {
                self.put_position(p.key.clone(), Position { pos: p.pos.max(0.0), len: p.len.max(0.0), at: p.at });
                n.positions += 1;
            }
        }
        for e in &d.last_episodes {
            if self.lasts.get(&e.series_key).is_none_or(|(_, old)| e.at > old.at) {
                self.put_last(e.clone());
            }
        }
        for m in &d.marks {
            let ok_owner = m.owner.starts_with("series:") || m.owner.starts_with("movie:");
            let ok_intro = match (m.intro_start, m.intro_end) {
                (Some(a), Some(b)) => b > a,
                (None, None) => true,
                _ => false,
            };
            if ok_owner && ok_intro && (m.intro_start.is_some() || m.outro.is_some()) && !self.marks.contains_key(&m.owner) {
                self.marks.insert(m.owner.clone(), m.clone());
                n.marks += 1;
            }
        }
        for f in &d.favourites {
            let Some(kind) = kind_of_name(&f.kind) else { continue };
            if self.is_favourite(kind, &f.key) {
                continue;
            }
            self.favourites.push((kind, f.key.clone(), f.at));
            if kind == FavouriteKind::Channel {
                n.channels += 1;
            } else {
                n.my_list += 1;
            }
        }
        n
    }

    // ------------------------------------------------ account sync

    fn removed_list(&self) -> Vec<Removed> {
        self.removed.iter().map(|((kind, key), at)| Removed { kind: kind.clone(), key: key.clone(), at: *at }).collect()
    }

    /// See [`Library::export_sync`].
    pub fn export_sync(&self) -> SyncData {
        let d = self.export_data();
        let marks = d
            .marks
            .into_iter()
            .map(|m| {
                let at = self.marks_at.get(&m.owner).copied().unwrap_or(0);
                SyncMarks { owner: m.owner, intro_start: m.intro_start, intro_end: m.intro_end, outro: m.outro, at }
            })
            .collect();
        let settings = self
            .settings
            .iter()
            .filter(|(k, v)| crate::backup::known(k, v))
            .map(|(k, v)| SyncSetting { key: k.clone(), value: v.clone(), at: self.settings_at.get(k).copied().unwrap_or(0) })
            .collect();
        let mut s = SyncData { positions: d.positions, last_episodes: d.last_episodes, marks, favourites: d.favourites, settings, removed: self.removed_list() };
        sync::normalize(&mut s);
        s
    }

    /// See [`Library::merge_sync`].
    pub fn merge_sync(&mut self, remote: &SyncData) -> SyncResult {
        let local = self.export_sync();
        let merged = sync::merge(&local, remote);
        let r = sync::result(&local, remote, &merged);
        if r.local_changed {
            self.apply_sync(&merged);
        }
        r
    }

    /// Makes this library hold `merged`, keeping the order things were first saved in.
    fn apply_sync(&mut self, merged: &SyncData) {
        let keep: HashSet<&str> = merged.positions.iter().map(|p| p.key.as_str()).collect();
        self.positions.retain(|k, _| keep.contains(k.as_str()));
        for p in &merged.positions {
            self.put_position(p.key.clone(), Position { pos: p.pos, len: p.len, at: p.at });
        }
        let keep: HashSet<&str> = merged.last_episodes.iter().map(|e| e.series_key.as_str()).collect();
        self.lasts.retain(|k, _| keep.contains(k.as_str()));
        for e in &merged.last_episodes {
            self.put_last(e.clone());
        }
        self.marks = merged
            .marks
            .iter()
            .map(|m| (m.owner.clone(), SavedMarks { owner: m.owner.clone(), intro_start: m.intro_start, intro_end: m.intro_end, outro: m.outro }))
            .collect();
        self.marks_at.clear();
        for m in &merged.marks {
            Self::put_at(&mut self.marks_at, &m.owner, m.at);
        }
        let wanted: HashMap<(FavouriteKind, &str), i64> =
            merged.favourites.iter().filter_map(|f| Some(((kind_of_name(&f.kind)?, f.key.as_str()), f.at))).collect();
        self.favourites.retain(|(k, x, _)| wanted.contains_key(&(*k, x.as_str())));
        for (k, x, at) in self.favourites.iter_mut() {
            *at = wanted[&(*k, x.as_str())];
        }
        for f in &merged.favourites {
            if let Some(kind) = kind_of_name(&f.kind) {
                if !self.is_favourite(kind, &f.key) {
                    self.favourites.push((kind, f.key.clone(), f.at));
                }
            }
        }
        for s in &merged.settings {
            self.set_setting_at(&s.key, &s.value, s.at);
        }
        self.removed = merged.removed.iter().map(|r| ((r.kind.clone(), r.key.clone()), r.at)).collect();
    }

    // ------------------------------------------------ saving

    /// The whole library as bytes to save (JSON text; no login, address or stream link).
    pub fn to_bytes(&self) -> Vec<u8> {
        let positions = self.positions_in_order().into_iter().map(|(k, p)| SavedPosition { key: k.clone(), pos: p.pos, len: p.len, at: p.at }).collect();
        let last_episodes = self.lasts_in_order().into_iter().cloned().collect();
        let marks = self.marks.values().cloned().collect();
        let favourites = self.favourites.iter().map(|(k, x, at)| SavedFavourite { kind: k.name().into(), key: x.clone(), at: *at }).collect();
        let saved = MemSaved {
            format: MEM_FORMAT.into(),
            version: 1,
            library: LibraryData { positions, last_episodes, marks, favourites },
            settings: self.settings_all(),
            recent_channels: self.recent.clone(),
            marks_at: self.marks_at.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            settings_at: self.settings_at.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            removed: self.removed_list(),
        };
        serde_json::to_vec(&saved).unwrap_or_default()
    }

    /// A library from `to_bytes`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let s: MemSaved = serde_json::from_slice(bytes).map_err(|e| Error::Parse(format!("saved library: {e}")))?;
        if s.format != MEM_FORMAT {
            return Err(Error::Parse("saved library: unknown format".into()));
        }
        let mut lib = MemLibrary::new();
        for p in s.library.positions {
            lib.put_position(p.key, Position { pos: p.pos, len: p.len, at: p.at });
        }
        for e in s.library.last_episodes {
            lib.put_last(e);
        }
        for m in s.library.marks {
            lib.marks.insert(m.owner.clone(), m);
        }
        for f in s.library.favourites {
            if let Some(kind) = kind_of_name(&f.kind) {
                lib.favourites.push((kind, f.key, f.at));
            }
        }
        lib.settings = s.settings.into_iter().collect();
        lib.recent = s.recent_channels;
        lib.recent.truncate(RECENT_CHANNELS_MAX);
        lib.marks_at = s.marks_at.into_iter().filter(|(k, at)| *at > 0 && lib.marks.contains_key(k)).collect();
        lib.settings_at = s.settings_at.into_iter().filter(|(k, at)| *at > 0 && lib.settings.contains_key(k)).collect();
        for r in s.removed {
            lib.note_removed(&r.kind, &r.key, r.at);
        }
        Ok(lib)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(m: &mut MemLibrary) {
        let a = WatchItem::movie("film a");
        let b = WatchItem::movie("film b");
        m.save_position(&a, 600.7, 6000.0, 1000, None);
        m.save_position(&b, 5900.0, 6000.0, 1001, None);
        m.save_position(&WatchItem::episode("show:x", 1, 2), 2400.0, 2500.0, 1002, Some(NextEpisode { season: 1, episode: 3 }));
        m.save_position(&WatchItem::episode("other", 2, 5), 100.0, 2500.0, 1003, Some(NextEpisode { season: 2, episode: 6 }));
        m.save_position(&a, 900.0, 6000.0, 1004, None);
        m.set_favourite(FavouriteKind::Movie, "film a", true, 5);
        m.set_favourite(FavouriteKind::Series, "show:x", true, 7);
        m.set_favourite(FavouriteKind::Channel, "bein 1", true, 6);
        m.set_favourite(FavouriteKind::Movie, "film c", true, 5);
        m.set_favourite(FavouriteKind::Movie, "film a", true, 9);
        m.set_intro(FavouriteKind::Series, "show:x", 10.0, 70.0).unwrap();
        m.set_outro(FavouriteKind::Series, "show:x", 2300.0, 2500.0);
        m.set_outro(FavouriteKind::Movie, "film b", 5800.0, 6000.0);
        m.set_setting("audio", "English");
    }

    #[test]
    fn saves_and_loads() {
        let mut m = MemLibrary::new();
        steps(&mut m);
        let back = MemLibrary::from_bytes(&m.to_bytes()).unwrap();
        assert_eq!(back.export_data(), m.export_data());
        assert_eq!(back.continue_watching(), m.continue_watching());
        assert_eq!(back.history(), m.history());
        assert_eq!(back.settings_all(), m.settings_all());
        assert_eq!(back.to_bytes(), m.to_bytes());
        assert!(MemLibrary::from_bytes(b"{}").is_err());
    }

    /// Recent channels: newest first, a replayed channel moves to the front, at most 10,
    /// saved with the library, and cleared with the watch history; SQLite agrees.
    #[test]
    fn recent_channels() {
        let mut m = MemLibrary::new();
        for i in 0..12 {
            m.note_channel(&format!("ch{i}"), "", i);
        }
        m.note_channel("ch5", "SD", 20);
        let want: Vec<(String, String)> = ["ch5", "ch11", "ch10", "ch9", "ch8", "ch7", "ch6", "ch4", "ch3", "ch2"]
            .iter()
            .map(|s| (s.to_string(), if *s == "ch5" { "SD".to_string() } else { String::new() }))
            .collect();
        assert_eq!(m.recent_channels(), want);
        m.forget_channel("ch11");
        assert_eq!(m.recent_channels().len(), 9);
        let back = MemLibrary::from_bytes(&m.to_bytes()).unwrap();
        assert_eq!(back.recent_channels(), m.recent_channels());
        #[cfg(feature = "storage")]
        {
            let db = Library::open_in_memory().unwrap();
            for i in 0..12 {
                db.note_channel(&format!("ch{i}"), "", i).unwrap();
            }
            db.note_channel("ch5", "SD", 20).unwrap();
            assert_eq!(db.recent_channels().unwrap(), want);
            db.forget_channel("ch11").unwrap();
            assert_eq!(db.recent_channels().unwrap(), m.recent_channels());
            db.clear_positions().unwrap();
            assert!(db.recent_channels().unwrap().is_empty());
        }
        m.clear_positions();
        assert!(m.recent_channels().is_empty());
    }

    /// The same calls on the SQLite store and the memory store give the same answers.
    #[cfg(feature = "storage")]
    #[test]
    fn memory_matches_sqlite() {
        let db = Library::open_in_memory().unwrap();
        let mut m = MemLibrary::new();
        steps(&mut m);
        // the same steps on SQLite
        let a = WatchItem::movie("film a");
        let b = WatchItem::movie("film b");
        db.save_position(&a, 600.7, 6000.0, 1000, None).unwrap();
        db.save_position(&b, 5900.0, 6000.0, 1001, None).unwrap();
        db.save_position(&WatchItem::episode("show:x", 1, 2), 2400.0, 2500.0, 1002, Some(NextEpisode { season: 1, episode: 3 })).unwrap();
        db.save_position(&WatchItem::episode("other", 2, 5), 100.0, 2500.0, 1003, Some(NextEpisode { season: 2, episode: 6 })).unwrap();
        db.save_position(&a, 900.0, 6000.0, 1004, None).unwrap();
        db.set_favourite(FavouriteKind::Movie, "film a", true, 5).unwrap();
        db.set_favourite(FavouriteKind::Series, "show:x", true, 7).unwrap();
        db.set_favourite(FavouriteKind::Channel, "bein 1", true, 6).unwrap();
        db.set_favourite(FavouriteKind::Movie, "film c", true, 5).unwrap();
        db.set_favourite(FavouriteKind::Movie, "film a", true, 9).unwrap();
        db.set_intro(FavouriteKind::Series, "show:x", 10.0, 70.0).unwrap();
        db.set_outro(FavouriteKind::Series, "show:x", 2300.0, 2500.0).unwrap();
        db.set_outro(FavouriteKind::Movie, "film b", 5800.0, 6000.0).unwrap();
        db.set_setting("audio", "English").unwrap();

        let same = |db: &Library, m: &MemLibrary| {
            assert_eq!(db.continue_watching().unwrap(), m.continue_watching());
            assert_eq!(db.history().unwrap(), m.history());
            assert_eq!(db.export_data().unwrap(), m.export_data());
            assert_eq!(db.settings_all().unwrap(), m.settings_all());
            for k in [FavouriteKind::Movie, FavouriteKind::Series, FavouriteKind::Channel] {
                assert_eq!(db.favourites_with_time(k).unwrap(), m.favourites_with_time(k));
            }
            let mut s1 = db.started_movies().unwrap();
            let mut s2 = m.started_movies();
            s1.sort();
            s2.sort();
            assert_eq!(s1, s2);
            for it in [WatchItem::movie("film a"), WatchItem::movie("film b"), WatchItem::episode("show:x", 1, 2), WatchItem::movie("none")] {
                assert_eq!(db.start_position(&it).unwrap(), m.start_position(&it));
                assert_eq!(db.percent(&it).unwrap(), m.percent(&it));
            }
            assert_eq!(db.last_episode("show:x").unwrap(), m.last_episode("show:x"));
            assert_eq!(db.marks(FavouriteKind::Series, "show:x").unwrap(), m.marks(FavouriteKind::Series, "show:x"));
            assert_eq!(db.export_sync().unwrap(), m.export_sync());
        };
        same(&db, &m);
        assert!(m.set_intro(FavouriteKind::Movie, "x", 5.0, 5.0).is_err());

        // a merge from another library: newer positions win, marks only where none
        let mut other = MemLibrary::new();
        other.save_position(&a, 50.0, 6000.0, 999, None);
        other.save_position(&b, 3000.0, 6000.0, 2000, None);
        other.save_position(&WatchItem::movie("film d"), 30.0, 6000.0, 2001, None);
        other.set_favourite(FavouriteKind::Movie, "film d", true, 11);
        other.set_favourite(FavouriteKind::Movie, "film a", true, 1);
        other.set_intro(FavouriteKind::Series, "show:x", 1.0, 2.0).unwrap();
        other.set_intro(FavouriteKind::Movie, "film d", 1.0, 2.0).unwrap();
        let d = other.export_data();
        assert_eq!(db.merge_preview(&d).unwrap(), m.merge_preview(&d));
        same(&db, &m);
        assert_eq!(db.merge_data(&d).unwrap(), m.merge_data(&d));
        same(&db, &m);

        // forgetting and clearing
        db.forget(&WatchItem::episode("show:x", 1, 2)).unwrap();
        m.forget(&WatchItem::episode("show:x", 1, 2));
        db.set_favourite(FavouriteKind::Movie, "film a", false, 0).unwrap();
        m.set_favourite(FavouriteKind::Movie, "film a", false, 0);
        db.clear_marks(FavouriteKind::Movie, "film b").unwrap();
        m.clear_marks(FavouriteKind::Movie, "film b");
        same(&db, &m);
        db.clear_positions().unwrap();
        m.clear_positions();
        db.clear_all_marks().unwrap();
        m.clear_all_marks();
        same(&db, &m);
    }

    // ------------------------------------------------ account sync

    /// One device, on either store, so the same story runs on both.
    enum Dev {
        Mem(MemLibrary),
        #[cfg(feature = "storage")]
        Db(Library),
    }

    impl Dev {
        fn save(&mut self, movie: &str, pos: f64, at: i64) {
            let it = WatchItem::movie(movie);
            match self {
                Dev::Mem(m) => m.save_position(&it, pos, 6000.0, at, None),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.save_position(&it, pos, 6000.0, at, None).unwrap(),
            }
        }
        fn forget(&mut self, movie: &str, at: i64) {
            let it = WatchItem::movie(movie);
            match self {
                Dev::Mem(m) => m.forget_at(&it, at),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.forget_at(&it, at).unwrap(),
            }
        }
        fn clear_history(&mut self, at: i64) {
            match self {
                Dev::Mem(m) => m.clear_positions_at(at),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.clear_positions_at(at).unwrap(),
            }
        }
        fn fav(&mut self, kind: FavouriteKind, key: &str, on: bool, at: i64) {
            match self {
                Dev::Mem(m) => m.set_favourite(kind, key, on, at),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.set_favourite(kind, key, on, at).unwrap(),
            }
        }
        fn setting(&mut self, k: &str, v: &str, at: i64) {
            match self {
                Dev::Mem(m) => m.set_setting_at(k, v, at),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.set_setting_at(k, v, at).unwrap(),
            }
        }
        fn intro(&mut self, series: &str, start: f64, end: f64, at: i64) {
            match self {
                Dev::Mem(m) => m.set_intro_at(FavouriteKind::Series, series, start, end, at).unwrap(),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.set_intro_at(FavouriteKind::Series, series, start, end, at).unwrap(),
            }
        }
        fn clear_marks(&mut self, series: &str, at: i64) {
            match self {
                Dev::Mem(m) => m.clear_marks_at(FavouriteKind::Series, series, at),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.clear_marks_at(FavouriteKind::Series, series, at).unwrap(),
            }
        }
        fn export(&self) -> SyncData {
            match self {
                Dev::Mem(m) => m.export_sync(),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.export_sync().unwrap(),
            }
        }
        fn merge(&mut self, remote: &SyncData) -> SyncResult {
            match self {
                Dev::Mem(m) => m.merge_sync(remote),
                #[cfg(feature = "storage")]
                Dev::Db(d) => d.merge_sync(remote).unwrap(),
            }
        }
        /// Survives saving and opening again (the memory store's bytes).
        fn reopen(self) -> Self {
            match self {
                Dev::Mem(m) => Dev::Mem(MemLibrary::from_bytes(&m.to_bytes()).unwrap()),
                #[cfg(feature = "storage")]
                d => d,
            }
        }
        fn positions(&self) -> Vec<String> {
            self.export().positions.into_iter().map(|p| p.key).collect()
        }
        fn favourites(&self) -> Vec<String> {
            self.export().favourites.into_iter().map(|f| format!("{}:{}", f.kind, f.key)).collect()
        }
        fn setting_value(&self, k: &str) -> Option<String> {
            self.export().settings.into_iter().find(|s| s.key == k).map(|s| s.value)
        }
        fn intro_of(&self, series: &str) -> Option<(f64, f64)> {
            let owner = format!("series:{series}");
            self.export().marks.into_iter().find(|m| m.owner == owner).and_then(|m| m.intro_start.zip(m.intro_end))
        }
    }

    /// Both devices send and merge, as two sync rounds would; afterwards they agree.
    fn sync_both(a: &mut Dev, b: &mut Dev) {
        a.merge(&b.export());
        b.merge(&a.export());
        assert_eq!(a.export(), b.export());
        assert_eq!(a.merge(&b.export()), SyncResult::default());
    }

    /// The story of two devices; returns what they hold at each step.
    fn story(new: fn() -> Dev) -> Vec<SyncData> {
        let mut out = vec![];
        let (mut a, mut b) = (new(), new());

        a.save("film a", 100.0, 10);
        a.fav(FavouriteKind::Movie, "x", true, 11);
        a.setting("audio", "English", 12);
        a.intro("s", 1.0, 2.0, 13);
        b.save("film a", 50.0, 5);
        b.fav(FavouriteKind::Channel, "c", true, 6);
        b.setting("audio", "Arabic", 20);
        b.setting("bogus", "x", 21);
        let r = b.merge(&a.export());
        assert!(r.local_changed && r.remote_behind);
        sync_both(&mut a, &mut b);
        assert_eq!(a.export().positions[0].pos, 100.0, "the newer position wins");
        assert_eq!(a.favourites(), vec!["channel:c", "movie:x"]);
        assert_eq!(a.setting_value("audio").as_deref(), Some("Arabic"), "the newer setting wins");
        assert_eq!(a.setting_value("bogus"), None, "unknown settings stay on the device");
        assert_eq!(b.intro_of("s"), Some((1.0, 2.0)));
        out.push(a.export());

        // a removal reaches the other device
        a.fav(FavouriteKind::Movie, "x", false, 30);
        sync_both(&mut a, &mut b);
        assert_eq!(b.favourites(), vec!["channel:c"]);

        // adding it again after the removal wins
        b.fav(FavouriteKind::Movie, "x", true, 40);
        sync_both(&mut a, &mut b);
        assert_eq!(a.favourites(), vec!["channel:c", "movie:x"]);
        out.push(a.export());

        // an older removal does not delete a newer item
        b.save("film b", 10.0, 60);
        a.forget("film b", 55);
        a = a.reopen();
        sync_both(&mut a, &mut b);
        assert_eq!(a.positions(), vec!["movie:film a", "movie:film b"]);

        // clearing the history clears the other device, but keeps what it watched after
        b.save("film c", 10.0, 70);
        a.clear_history(80);
        b.save("film d", 10.0, 90);
        b = b.reopen();
        sync_both(&mut a, &mut b);
        assert_eq!(a.positions(), vec!["movie:film d"]);
        out.push(a.export());

        // newer skip marks win both ways, and clearing them reaches the other device
        b.intro("s", 5.0, 9.0, 100);
        sync_both(&mut a, &mut b);
        assert_eq!(a.intro_of("s"), Some((5.0, 9.0)));
        a.clear_marks("s", 110);
        sync_both(&mut a, &mut b);
        assert_eq!(b.intro_of("s"), None);

        // a newer setting goes the other way too
        a.setting("subs", "English", 120);
        sync_both(&mut a, &mut b);
        assert_eq!(b.setting_value("subs").as_deref(), Some("English"));
        out.push(a.export());
        out
    }

    #[test]
    fn sync_between_devices() {
        let mem = story(|| Dev::Mem(MemLibrary::new()));
        #[cfg(feature = "storage")]
        assert_eq!(story(|| Dev::Db(Library::open_in_memory().unwrap())), mem, "SQLite and memory agree");
        // sync data travels as text
        let last = mem.last().unwrap();
        assert_eq!(&sync::read(&sync::write(last).unwrap()).unwrap(), last);
    }

    /// Libraries saved before sync still open, with time 0 for what they hold, and untimed
    /// calls save the same bytes as before.
    #[test]
    fn older_libraries_open() {
        let old = r#"{"format":"IPTViewer library","version":1,"library":{"marks":[{"owner":"series:s","intro_start":1.0,"intro_end":2.0,"outro":null}]},"settings":[["audio","English"]]}"#;
        let m = MemLibrary::from_bytes(old.as_bytes()).unwrap();
        let s = m.export_sync();
        assert_eq!(s.settings, vec![SyncSetting { key: "audio".into(), value: "English".into(), at: 0 }]);
        assert_eq!(s.marks[0].at, 0);
        let mut plain = MemLibrary::new();
        steps(&mut plain);
        plain.forget(&WatchItem::movie("film a"));
        plain.clear_marks(FavouriteKind::Movie, "film b");
        let text = String::from_utf8(plain.to_bytes()).unwrap();
        assert!(!text.contains("marks_at") && !text.contains("settings_at") && !text.contains("removed"));

        #[cfg(feature = "storage")]
        {
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch(
                "CREATE TABLE marks(owner TEXT PRIMARY KEY, intro_start REAL, intro_end REAL, outro REAL);
                 CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO marks VALUES('series:s', 1.0, 2.0, NULL);
                 INSERT INTO settings VALUES('audio', 'English');",
            )
            .unwrap();
            let db = Library::init(conn).unwrap();
            assert_eq!(db.export_sync().unwrap(), s);
            db.set_setting_at("audio", "Arabic", 5).unwrap();
            assert_eq!(db.export_sync().unwrap().settings[0].at, 5);
        }
    }
}
