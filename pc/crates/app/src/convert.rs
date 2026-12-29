//! The core catalogue turned into what the screens draw. The screens know titles by ids
//! ("m12", "s3", "st40": the kind and the position in its list); the core knows them by
//! merge keys, which stay the same across syncs. `Ids` maps between the two.
//!
//! Episodes: the screens count seasons and episodes from 1 by their place in the provider's
//! sorted list ("Season 2" is the second season the provider lists). Watch positions are
//! saved under those same numbers, so they always agree with what is shown.

use std::collections::{HashMap, HashSet};

use iptviewer_core::{Catalog, Episode};
use iptviewer_ui::sample::{Catalogue, HomeRow, Kind, Station, Tags, Title};
use slint::Image;

/// Title and channel ids <-> core keys.
#[derive(Clone, Default, Debug)]
pub struct Ids {
    movies: Vec<String>,
    series: Vec<String>,
    channels: Vec<String>,
    movie_ix: HashMap<String, usize>,
    series_ix: HashMap<String, usize>,
    channel_ix: HashMap<String, usize>,
}

impl Ids {
    pub fn new(cat: &Catalog) -> Ids {
        let movies: Vec<String> = cat.movies.iter().map(|t| t.key.clone()).collect();
        let series: Vec<String> = cat.series.iter().map(|t| t.key.clone()).collect();
        let channels: Vec<String> = cat.channels.iter().map(|c| c.key.clone()).collect();
        let ix = |v: &Vec<String>| v.iter().enumerate().map(|(i, k)| (k.clone(), i)).collect();
        Ids { movie_ix: ix(&movies), series_ix: ix(&series), channel_ix: ix(&channels), movies, series, channels }
    }

    /// (kind, position) of an id.
    pub fn parse(id: &str) -> Option<(Kind, usize)> {
        if let Some(n) = id.strip_prefix("st") {
            return n.parse().ok().map(|n| (Kind::Live, n));
        }
        if let Some(n) = id.strip_prefix('m') {
            return n.parse().ok().map(|n| (Kind::Movie, n));
        }
        id.strip_prefix('s').and_then(|n| n.parse().ok()).map(|n| (Kind::Series, n))
    }

    pub fn key(&self, id: &str) -> Option<&str> {
        let (k, i) = Self::parse(id)?;
        match k {
            Kind::Live => self.channels.get(i),
            Kind::Movie => self.movies.get(i),
            Kind::Series => self.series.get(i),
        }
        .map(|s| s.as_str())
    }

    pub fn movie_id(&self, key: &str) -> Option<String> {
        self.movie_ix.get(key).map(|i| format!("m{i}"))
    }
    pub fn series_id(&self, key: &str) -> Option<String> {
        self.series_ix.get(key).map(|i| format!("s{i}"))
    }
    pub fn channel_id(&self, key: &str) -> Option<String> {
        self.channel_ix.get(key).map(|i| format!("st{i}"))
    }
}

/// "#8A4B2A" -> 0x8A4B2A (grey when unreadable).
pub fn color(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x33304A)
}

fn tags(t: &iptviewer_core::Tags) -> Tags {
    // the screens' order is the mockup's FACETS order, which is also the core's
    Tags([
        t.language.clone(),
        t.country.clone(),
        t.year.clone(),
        t.genre.clone(),
        t.quality.clone(),
        t.collection.clone(),
        t.actor.clone(),
        t.audio.clone(),
    ])
}

/// Home's catalogue rows for today (recently added Arabic and English movies and series,
/// then the Ramadan and Top rated suggestions). Empty rows are left out by the screens. Home
/// differs from the mockup here, by the user's choice (2026-12-14).
pub fn home_rows(day: i64) -> Vec<HomeRow> {
    iptviewer_ui::sample::home_rows(day)
}

/// The "Try a search" suggestions, with this year in place of 2026 (the core's list).
pub fn suggestions(year: i32) -> Vec<String> {
    iptviewer_core::rules::suggestions(year)
}

/// The screens' catalogue, plus the poster address of each poster slot ("" when the
/// provider sends none: the app looks for one) and whose slot it is.
pub struct Converted {
    pub cat: Catalogue,
    pub poster_urls: Vec<String>,
    /// whose slot each one is
    pub poster_owner: Vec<Owner>,
}

/// Whose picture a poster slot holds: a movie or a series (index in the core list), or a
/// channel's logo. Only movies and series are looked up elsewhere when the provider has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Movie(usize),
    Series(usize),
    Channel,
}

/// `fav_channels`: keys of the favourite channels. `day`: today (days since 1970-01-01, local), for
/// the Home rows.
pub fn convert(cat: &Catalog, fav_channels: &HashSet<String>, day: i64) -> Converted {
    let mut poster_urls = Vec::new();
    let mut poster_owner = Vec::new();
    let stations = cat
        .channels
        .iter()
        .enumerate()
        .map(|(i, c)| {
            // a slot for the channel's logo, when the provider sends one
            let logo = c.logo.trim();
            let poster = if logo.is_empty() {
                None
            } else {
                poster_urls.push(logo.to_string());
                poster_owner.push(Owner::Channel);
                Some(poster_urls.len() - 1)
            };
            Station {
            id: format!("st{i}"),
            num: c.number as u32,
            name: c.name.clone(),
            color: color(&c.color),
            cat: c.shelf.clone(),
            variants: c.variants(),
            fav: fav_channels.contains(&c.key),
            poster,
            t: tags(&c.tags),
            }
        })
        .collect();
    let mut titles = |list: &[iptviewer_core::Title], kind: Kind, prefix: &str| -> Vec<Title> {
        list.iter()
            .enumerate()
            .map(|(i, t)| {
                poster_urls.push(t.poster.trim().to_string());
                poster_owner.push(if kind == Kind::Series { Owner::Series(i) } else { Owner::Movie(i) });
                let poster = Some(poster_urls.len() - 1);
                Title {
                    id: format!("{prefix}{i}"),
                    kind,
                    title: t.title.clone(),
                    color: color(&t.color),
                    poster,
                    t: tags(&t.tags),
                    cats: t.categories.clone(),
                    raws: t.raws.clone(),
                    seasons: vec![], // filled when the series page asks the provider
                    added: t.added,
                    rating: t.rating,
                    imdb: t.imdb,
                }
            })
            .collect()
    };
    let movies = titles(&cat.movies, Kind::Movie, "m");
    let series = titles(&cat.series, Kind::Series, "s");
    let posters = vec![Image::default(); poster_urls.len()];
    Converted {
        cat: Catalogue { stations, movies, series, categories: cat.shelves.clone(), posters, home_rows: home_rows(day), day, episode_names: HashMap::new() },
        poster_urls,
        poster_owner,
    }
}

/// What is looked up about the titles, in their order, for `Controller::set_details`.
pub fn details(list: &[iptviewer_core::Title]) -> Vec<(Tags, Option<iptviewer_core::ratings::Rating>)> {
    list.iter().map(|t| (tags(&t.tags), t.imdb)).collect()
}

/// Grouping episodes by season and their names are core rules, shared with the TV.
pub use iptviewer_core::rules::{episode_name, seasons};

/// Episodes per season and episode names, for `Controller::set_episodes`.
pub fn episode_lists(series_title: &str, seasons: &[Vec<Episode>]) -> (Vec<u32>, Vec<Vec<String>>) {
    (seasons.iter().map(|s| s.len() as u32).collect(), seasons.iter().map(|s| s.iter().map(|e| episode_name(series_title, e)).collect()).collect())
}
