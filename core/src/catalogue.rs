//! The local catalogue: the provider's lists and the merged channels, movies and series with
//! their tags, kept in SQLite (bundled). A sync replaces everything in one transaction.

use std::collections::HashMap;
#[cfg(feature = "storage")]
use std::path::Path;

#[cfg(feature = "storage")]
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::learn::{learn, Habits};
use crate::tags::{build_channels, build_titles, channel_shelves, Channel, Row, Title};
use crate::xtream::{Category, ProviderLists};
// used only by the SQLite store
#[cfg(feature = "storage")]
use crate::tags::{ChannelVersion, Copy, Facet};
#[cfg(feature = "storage")]
use crate::xtream::{LiveStream, Series, VodStream};
#[cfg(feature = "storage")]
use crate::Error;

/// Everything the screens show, after the rules have merged copies and read the tags.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    pub channels: Vec<Channel>,
    pub movies: Vec<Title>,
    pub series: Vec<Title>,
    /// Live TV shelves in first-seen order ("beIN Sport", "Egypt Channels", …).
    pub shelves: Vec<String>,
    /// Unix seconds of the sync this came from.
    pub last_synced: Option<i64>,
    /// What was learned about the provider's naming habits (bracket codes, channel prefixes).
    #[serde(default)]
    pub habits: Habits,
}

fn names(cats: &[Category]) -> HashMap<&str, String> {
    cats.iter().map(|c| (c.id.as_str(), c.name.trim().to_string())).collect()
}

/// The rows the rules read, in list order. Items with an empty name are skipped, names and
/// category names are trimmed (as in the mockup); an unknown category reads as "".
pub fn live_rows(lists: &ProviderLists) -> Vec<Row> {
    let n = names(&lists.live_categories);
    lists
        .live_streams
        .iter()
        .filter(|s| !s.name.is_empty())
        .map(|s| Row {
            category: n.get(s.category_id.as_str()).cloned().unwrap_or_default(),
            raw: s.name.trim().to_string(),
            image: s.icon.clone(),
            stream_id: s.stream_id,
            extension: String::new(),
            epg_channel_id: s.epg_channel_id.clone(),
            ..Default::default()
        })
        .collect()
}
pub fn movie_rows(lists: &ProviderLists) -> Vec<Row> {
    let n = names(&lists.vod_categories);
    lists
        .vod_streams
        .iter()
        .filter(|s| !s.name.is_empty())
        .map(|s| Row {
            category: n.get(s.category_id.as_str()).cloned().unwrap_or_default(),
            raw: s.name.trim().to_string(),
            image: s.icon.clone(),
            stream_id: s.stream_id,
            extension: s.extension.clone(),
            epg_channel_id: String::new(),
            rating: Some(s.rating).filter(|r| *r > 0.0),
            added: s.added,
            ..Default::default()
        })
        .collect()
}
pub fn series_rows(lists: &ProviderLists) -> Vec<Row> {
    let n = names(&lists.series_categories);
    lists
        .series
        .iter()
        .filter(|s| !s.name.is_empty())
        .map(|s| Row {
            category: n.get(s.category_id.as_str()).cloned().unwrap_or_default(),
            raw: s.name.trim().to_string(),
            image: s.cover.clone(),
            stream_id: s.series_id,
            extension: String::new(),
            epg_channel_id: String::new(),
            genre: s.genre.clone(),
            release_date: s.release_date.clone(),
            rating: Some(s.rating).filter(|r| *r > 0.0),
            cast: s.cast.clone(),
            plot: s.plot.clone(),
            added: s.last_modified,
        })
        .collect()
}

impl Catalog {
    /// Runs the rules over the six lists.
    /// Learns the provider's habits from the lists first, then reads every name with them.
    pub fn build(lists: &ProviderLists) -> Catalog {
        let (live, movies, series) = (live_rows(lists), movie_rows(lists), series_rows(lists));
        let habits = learn(&movies, &series, &live);
        let channels = build_channels(&live, &habits);
        Catalog {
            shelves: channel_shelves(&channels),
            channels,
            movies: build_titles(&movies, &habits, false),
            series: build_titles(&series, &habits, true),
            last_synced: None,
            habits,
        }
    }
    pub fn movie_by_key(&self, key: &str) -> Option<&Title> {
        self.movies.iter().find(|t| t.key == key)
    }
    pub fn series_by_key(&self, key: &str) -> Option<&Title> {
        self.series.iter().find(|t| t.key == key)
    }
    pub fn channel_by_key(&self, key: &str) -> Option<&Channel> {
        self.channels.iter().find(|c| c.key == key)
    }
}

#[cfg(feature = "storage")]
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS categories(kind TEXT NOT NULL, pos INTEGER NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, parent_id INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS live_streams(pos INTEGER PRIMARY KEY, stream_id INTEGER, num INTEGER, name TEXT, category_id TEXT, icon TEXT, epg_channel_id TEXT, tv_archive INTEGER, tv_archive_duration INTEGER);
CREATE TABLE IF NOT EXISTS vod_streams(pos INTEGER PRIMARY KEY, stream_id INTEGER, num INTEGER, name TEXT, category_id TEXT, icon TEXT, extension TEXT, added INTEGER, rating REAL);
CREATE TABLE IF NOT EXISTS series(pos INTEGER PRIMARY KEY, series_id INTEGER, num INTEGER, name TEXT, category_id TEXT, cover TEXT, plot TEXT, cast_ TEXT, genre TEXT, release_date TEXT, rating REAL, last_modified INTEGER);
CREATE TABLE IF NOT EXISTS channels(idx INTEGER PRIMARY KEY, key TEXT NOT NULL, name TEXT NOT NULL, shelf TEXT NOT NULL, color TEXT NOT NULL, logo TEXT NOT NULL, raws TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS channel_versions(channel_idx INTEGER NOT NULL, pos INTEGER NOT NULL, label TEXT NOT NULL, quality TEXT NOT NULL, rate REAL NOT NULL, stream_id INTEGER NOT NULL, raw TEXT NOT NULL, epg_channel_id TEXT NOT NULL, PRIMARY KEY(channel_idx, pos));
CREATE TABLE IF NOT EXISTS titles(kind TEXT NOT NULL, idx INTEGER NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL, poster TEXT NOT NULL, color TEXT NOT NULL, categories TEXT NOT NULL, raws TEXT NOT NULL, PRIMARY KEY(kind, idx));
CREATE TABLE IF NOT EXISTS title_copies(kind TEXT NOT NULL, title_idx INTEGER NOT NULL, pos INTEGER NOT NULL, stream_id INTEGER NOT NULL, raw TEXT NOT NULL, category TEXT NOT NULL, extension TEXT NOT NULL, quality TEXT NOT NULL, PRIMARY KEY(kind, title_idx, pos));
CREATE TABLE IF NOT EXISTS tags(kind TEXT NOT NULL, idx INTEGER NOT NULL, facet TEXT NOT NULL, pos INTEGER NOT NULL, value TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS tags_value ON tags(kind, facet, value);
";

#[cfg(feature = "storage")]
const TABLES: [&str; 10] =
    ["categories", "live_streams", "vod_streams", "series", "channels", "channel_versions", "titles", "title_copies", "tags", "meta"];

#[cfg(feature = "storage")]
/// The SQLite store.
pub struct CatalogueStore {
    conn: Connection,
}

#[cfg(feature = "storage")]
fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("serialisable")
}
#[cfg(feature = "storage")]
fn unjson<T: for<'de> Deserialize<'de> + Default>(s: &str) -> T {
    serde_json::from_str(s).unwrap_or_default()
}

#[cfg(feature = "storage")]
impl CatalogueStore {
    pub fn open(path: &Path) -> Result<Self, Error> {
        Self::init(Connection::open(path)?)
    }
    pub fn open_in_memory() -> Result<Self, Error> {
        Self::init(Connection::open_in_memory()?)
    }
    fn init(conn: Connection) -> Result<Self, Error> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
        conn.execute_batch(SCHEMA)?;
        // databases written before titles kept the provider's rating, cast and plot
        for (table, column, decl) in [
            ("titles", "rating", "REAL"),
            ("titles", "cast_", "TEXT NOT NULL DEFAULT ''"),
            ("titles", "plot", "TEXT NOT NULL DEFAULT ''"),
            ("title_copies", "year", "TEXT NOT NULL DEFAULT ''"),
            ("titles", "added", "INTEGER NOT NULL DEFAULT 0"),
            ("titles", "language_guessed", "INTEGER NOT NULL DEFAULT 0"),
        ] {
            let has: bool = conn.query_row(&format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name=?1"), [column], |r| r.get::<_, i64>(0))? > 0;
            if !has {
                conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))?;
            }
        }
        Ok(CatalogueStore { conn })
    }

    /// Unix seconds of the last completed sync.
    pub fn last_synced(&self) -> Result<Option<i64>, Error> {
        let v: Option<String> =
            self.conn.query_row("SELECT value FROM meta WHERE key='last_synced'", [], |r| r.get(0)).map(Some).or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                e => Err(e),
            })?;
        Ok(v.and_then(|s| s.parse().ok()))
    }

    /// Full replace: stores the six lists and the catalogue built from them, in one
    /// transaction, and returns that catalogue.
    pub fn replace_all(&mut self, lists: &ProviderLists, now: i64) -> Result<Catalog, Error> {
        let mut cat = Catalog::build(lists);
        cat.last_synced = Some(now);
        let tx = self.conn.transaction()?;
        for t in TABLES {
            tx.execute(&format!("DELETE FROM {t}"), [])?;
        }
        {
            let mut st = tx.prepare("INSERT INTO categories VALUES(?1,?2,?3,?4,?5)")?;
            for (kind, list) in [("live", &lists.live_categories), ("movie", &lists.vod_categories), ("series", &lists.series_categories)] {
                for (i, c) in list.iter().enumerate() {
                    st.execute(params![kind, i as i64, c.id, c.name, c.parent_id])?;
                }
            }
            let mut st = tx.prepare("INSERT INTO live_streams VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?;
            for (i, s) in lists.live_streams.iter().enumerate() {
                st.execute(params![i as i64, s.stream_id, s.num, s.name, s.category_id, s.icon, s.epg_channel_id, s.tv_archive, s.tv_archive_duration])?;
            }
            let mut st = tx.prepare("INSERT INTO vod_streams VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?;
            for (i, s) in lists.vod_streams.iter().enumerate() {
                st.execute(params![i as i64, s.stream_id, s.num, s.name, s.category_id, s.icon, s.extension, s.added, s.rating])?;
            }
            let mut st = tx.prepare("INSERT INTO series VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)")?;
            for (i, s) in lists.series.iter().enumerate() {
                st.execute(params![
                    i as i64, s.series_id, s.num, s.name, s.category_id, s.cover, s.plot, s.cast, s.genre, s.release_date, s.rating, s.last_modified
                ])?;
            }
            let mut ch = tx.prepare("INSERT INTO channels VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
            let mut ver = tx.prepare("INSERT INTO channel_versions VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")?;
            let mut tag = tx.prepare("INSERT INTO tags VALUES(?1,?2,?3,?4,?5)")?;
            let mut put_tags = |kind: &str, idx: usize, t: &crate::tags::Tags| -> Result<(), Error> {
                for f in Facet::ALL {
                    for (p, v) in t.get(f).iter().enumerate() {
                        tag.execute(params![kind, idx as i64, f.name(), p as i64, v])?;
                    }
                }
                Ok(())
            };
            for c in &cat.channels {
                ch.execute(params![c.index as i64, c.key, c.name, c.shelf, c.color, c.logo, json(&c.raws)])?;
                for (p, v) in c.versions.iter().enumerate() {
                    ver.execute(params![c.index as i64, p as i64, v.label, v.quality, v.rate, v.stream_id, v.raw, v.epg_channel_id])?;
                }
                put_tags("live", c.index, &c.tags)?;
            }
            let mut ti = tx.prepare(
                "INSERT INTO titles(kind,idx,key,title,poster,color,categories,raws,rating,cast_,plot,added,language_guessed) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            )?;
            let mut cp = tx.prepare(
                "INSERT INTO title_copies(kind,title_idx,pos,stream_id,raw,category,extension,quality,year) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )?;
            for (kind, list) in [("movie", &cat.movies), ("series", &cat.series)] {
                for t in list {
                    ti.execute(params![
                        kind,
                        t.index as i64,
                        t.key,
                        t.title,
                        t.poster,
                        t.color,
                        json(&t.categories),
                        json(&t.raws),
                        t.rating,
                        t.cast,
                        t.plot,
                        t.added,
                        t.language_guessed
                    ])?;
                    for (p, c) in t.copies.iter().enumerate() {
                        cp.execute(params![kind, t.index as i64, p as i64, c.stream_id, c.raw, c.category, c.extension, json(&c.quality), c.year])?;
                    }
                    put_tags(kind, t.index, &t.tags)?;
                }
            }
        }
        tx.execute("INSERT INTO meta VALUES('last_synced', ?1)", params![now.to_string()])?;
        tx.execute("INSERT INTO meta VALUES('habits', ?1)", params![json(&cat.habits)])?;
        tx.commit()?;
        Ok(cat)
    }

    /// Loads the stored catalogue; `None` before the first sync.
    pub fn load(&self) -> Result<Option<Catalog>, Error> {
        let Some(last) = self.last_synced()? else { return Ok(None) };
        let mut cat = Catalog { last_synced: Some(last), ..Default::default() };
        let mut st = self.conn.prepare("SELECT idx,key,name,shelf,color,logo,raws FROM channels ORDER BY idx")?;
        cat.channels = st
            .query_map([], |r| {
                let idx: i64 = r.get(0)?;
                Ok(Channel {
                    index: idx as usize,
                    number: idx as usize + 1,
                    key: r.get(1)?,
                    name: r.get(2)?,
                    shelf: r.get(3)?,
                    color: r.get(4)?,
                    logo: r.get(5)?,
                    raws: unjson(&r.get::<_, String>(6)?),
                    ..Default::default()
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut st = self.conn.prepare("SELECT channel_idx,label,quality,rate,stream_id,raw,epg_channel_id FROM channel_versions ORDER BY channel_idx,pos")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let i: i64 = r.get(0)?;
            if let Some(c) = cat.channels.get_mut(i as usize) {
                c.versions.push(ChannelVersion {
                    label: r.get(1)?,
                    quality: r.get(2)?,
                    rate: r.get(3)?,
                    stream_id: r.get(4)?,
                    raw: r.get(5)?,
                    epg_channel_id: r.get(6)?,
                });
            }
        }
        for kind in ["movie", "series"] {
            let mut st = self.conn.prepare("SELECT idx,key,title,poster,color,categories,raws,rating,cast_,plot,added,language_guessed FROM titles WHERE kind=?1 ORDER BY idx")?;
            let list: Vec<Title> = st
                .query_map([kind], |r| {
                    Ok(Title {
                        index: r.get::<_, i64>(0)? as usize,
                        key: r.get(1)?,
                        title: r.get(2)?,
                        poster: r.get(3)?,
                        color: r.get(4)?,
                        categories: unjson(&r.get::<_, String>(5)?),
                        raws: unjson(&r.get::<_, String>(6)?),
                        rating: r.get(7)?,
                        cast: r.get(8)?,
                        plot: r.get(9)?,
                        added: r.get(10)?,
                        language_guessed: r.get(11)?,
                        ..Default::default()
                    })
                })?
                .collect::<Result<_, _>>()?;
            if kind == "movie" { cat.movies = list } else { cat.series = list }
        }
        let mut st = self.conn.prepare("SELECT kind,title_idx,stream_id,raw,category,extension,quality,year FROM title_copies ORDER BY kind,title_idx,pos")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let kind: String = r.get(0)?;
            let i: i64 = r.get(1)?;
            let list = if kind == "movie" { &mut cat.movies } else { &mut cat.series };
            if let Some(t) = list.get_mut(i as usize) {
                t.copies.push(Copy {
                    stream_id: r.get(2)?,
                    raw: r.get(3)?,
                    category: r.get(4)?,
                    extension: r.get(5)?,
                    quality: unjson(&r.get::<_, String>(6)?),
                    year: r.get(7)?,
                });
            }
        }
        let mut st = self.conn.prepare("SELECT kind,idx,facet,value FROM tags ORDER BY kind,idx,facet,pos")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let kind: String = r.get(0)?;
            let i = r.get::<_, i64>(1)? as usize;
            let Some(f) = Facet::from_name(&r.get::<_, String>(2)?) else { continue };
            let v: String = r.get(3)?;
            let tags = match kind.as_str() {
                "live" => cat.channels.get_mut(i).map(|c| &mut c.tags),
                "movie" => cat.movies.get_mut(i).map(|t| &mut t.tags),
                _ => cat.series.get_mut(i).map(|t| &mut t.tags),
            };
            if let Some(t) = tags {
                t.get_mut(f).push(v);
            }
        }
        cat.shelves = channel_shelves(&cat.channels);
        let habits: Option<String> =
            self.conn.query_row("SELECT value FROM meta WHERE key='habits'", [], |r| r.get(0)).map(Some).or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                e => Err(e),
            })?;
        cat.habits = habits.map(|h| unjson(&h)).unwrap_or_default();
        Ok(Some(cat))
    }

    /// The provider lists as last stored (to rebuild the catalogue after a rule change
    /// without asking the provider again).
    pub fn load_lists(&self) -> Result<ProviderLists, Error> {
        let mut l = ProviderLists::default();
        let mut st = self.conn.prepare("SELECT kind,id,name,parent_id FROM categories ORDER BY kind,pos")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let kind: String = r.get(0)?;
            let c = Category { id: r.get(1)?, name: r.get(2)?, parent_id: r.get(3)? };
            match kind.as_str() {
                "live" => l.live_categories.push(c),
                "movie" => l.vod_categories.push(c),
                _ => l.series_categories.push(c),
            }
        }
        let mut st = self.conn.prepare("SELECT stream_id,num,name,category_id,icon,epg_channel_id,tv_archive,tv_archive_duration FROM live_streams ORDER BY pos")?;
        l.live_streams = st
            .query_map([], |r| {
                Ok(LiveStream {
                    stream_id: r.get(0)?,
                    num: r.get(1)?,
                    name: r.get(2)?,
                    category_id: r.get(3)?,
                    icon: r.get(4)?,
                    epg_channel_id: r.get(5)?,
                    tv_archive: r.get(6)?,
                    tv_archive_duration: r.get(7)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut st = self.conn.prepare("SELECT stream_id,num,name,category_id,icon,extension,added,rating FROM vod_streams ORDER BY pos")?;
        l.vod_streams = st
            .query_map([], |r| {
                Ok(VodStream {
                    stream_id: r.get(0)?,
                    num: r.get(1)?,
                    name: r.get(2)?,
                    category_id: r.get(3)?,
                    icon: r.get(4)?,
                    extension: r.get(5)?,
                    added: r.get(6)?,
                    rating: r.get(7)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut st = self.conn.prepare("SELECT series_id,num,name,category_id,cover,plot,cast_,genre,release_date,rating,last_modified FROM series ORDER BY pos")?;
        l.series = st
            .query_map([], |r| {
                Ok(Series {
                    series_id: r.get(0)?,
                    num: r.get(1)?,
                    name: r.get(2)?,
                    category_id: r.get(3)?,
                    cover: r.get(4)?,
                    plot: r.get(5)?,
                    cast: r.get(6)?,
                    genre: r.get(7)?,
                    release_date: r.get(8)?,
                    rating: r.get(9)?,
                    last_modified: r.get(10)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(l)
    }
}
