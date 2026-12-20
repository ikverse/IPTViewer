//! The ids the screens use, as the PC names them: "m12" (movie), "s3" (series), "st40"
//! (channel): the kind and the place in its list. Watch state, My list, favourites and marks
//! are kept under the catalogue's stable keys, so they survive every sync.

use std::collections::HashMap;

use iptviewer_core::Catalog;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Movie,
    Series,
    Live,
}

/// (kind, place in its list) of an id.
pub fn parse(id: &str) -> Option<(Kind, usize)> {
    if let Some(n) = id.strip_prefix("st") {
        return n.parse().ok().map(|n| (Kind::Live, n));
    }
    if let Some(n) = id.strip_prefix('m') {
        return n.parse().ok().map(|n| (Kind::Movie, n));
    }
    id.strip_prefix('s').and_then(|n| n.parse().ok()).map(|n| (Kind::Series, n))
}

/// A position key: "m12" for a movie, "s3:2:5" for season 2 episode 5 of series s3.
pub struct Pos {
    pub kind: Kind,
    pub index: usize,
    pub season: u32,
    pub episode: u32,
}

pub fn parse_pos(key: &str) -> Option<Pos> {
    let mut parts = key.split(':');
    let (kind, index) = parse(parts.next()?)?;
    match kind {
        Kind::Movie => parts.next().is_none().then_some(Pos { kind, index, season: 0, episode: 0 }),
        Kind::Series => {
            let season = parts.next()?.parse().ok()?;
            let episode = parts.next()?.parse().ok()?;
            (parts.next().is_none() && season > 0 && episode > 0).then_some(Pos { kind, index, season, episode })
        }
        Kind::Live => None,
    }
}

pub fn movie_id(i: usize) -> String {
    format!("m{i}")
}
pub fn series_id(i: usize) -> String {
    format!("s{i}")
}
pub fn channel_id(i: usize) -> String {
    format!("st{i}")
}
pub fn episode_key(series: usize, season: u32, episode: u32) -> String {
    format!("s{series}:{season}:{episode}")
}

/// Stable key -> place in its list.
#[derive(Default)]
pub struct Places {
    pub movies: HashMap<String, usize>,
    pub series: HashMap<String, usize>,
}

impl Places {
    pub fn new(cat: &Catalog) -> Places {
        Places {
            movies: cat.movies.iter().enumerate().map(|(i, t)| (t.key.clone(), i)).collect(),
            series: cat.series.iter().enumerate().map(|(i, t)| (t.key.clone(), i)).collect(),
        }
    }
}
