//! What the screens show, decided once for every app (moved from the PC's screen code on
//! 2026-12-15): Home's rows and banner, the rows worked out from what was watched, the
//! "Try a search" suggestions, the filter rows with their "Other" value, and the detail
//! page's lines (play button, episode rows, "More …").
//!
//! The rules work on anything that has tags, a date, a rating and a poster ([`RuleItem`]),
//! so the PC's screen titles and the core's own [`Title`] both fit.

use std::collections::{HashMap, HashSet};

use crate::labels::when;
use crate::ratings::Rating;
use crate::tags::{Facet, Tags, Title, QUALS};
use crate::xtream::{Episode, SeriesInfo};

/// The filter value "Other": titles with no value for that filter. Kept as a private marker
/// so a provider value really called "Other" stays its own value.
pub const OTHER: &str = "\u{1}Other";

/// A filter value as the screens show it.
pub fn shown(v: &str) -> &str {
    if v == OTHER { "Other" } else { v }
}

/// Titles in one Home catalogue row, at most.
pub const HOME_ROW_MAX: usize = 60;
/// Movies an actor needs to take a turn as Home's actor of the day.
pub const ACTOR_MIN: usize = 12;
/// Days before Ramadan that Home's Ramadan row appears, and days after it that it stays.
const RAMADAN_BEFORE: i64 = 14;
const RAMADAN_AFTER: i64 = 30;
/// Movies the banner turns through, at most.
pub const BANNER_MAX: usize = 5;

/// Anything carrying the eight filters' values.
pub trait TagSource {
    fn values(&self, f: Facet) -> &[String];
    /// Does it carry this value? [`OTHER`] means it carries none for this facet.
    fn has(&self, f: Facet, v: &str) -> bool {
        if v == OTHER {
            return self.values(f).is_empty();
        }
        self.values(f).iter().any(|x| x == v)
    }
}

impl TagSource for Tags {
    fn values(&self, f: Facet) -> &[String] {
        self.get(f)
    }
}

/// A movie or series as the rules see it.
pub trait RuleItem: TagSource {
    /// Whatever the caller knows it by; only compared for equality.
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    /// When the provider added it (Unix seconds), 0 when it sends none.
    fn added(&self) -> i64;
    /// The provider's rating out of 10.
    fn rating(&self) -> Option<f64>;
    /// The IMDb rating, when it is known.
    fn imdb(&self) -> Option<Rating>;
    fn has_poster(&self) -> bool;
}

impl TagSource for Title {
    fn values(&self, f: Facet) -> &[String] {
        self.tags.get(f)
    }
}

impl RuleItem for Title {
    fn id(&self) -> &str {
        &self.key
    }
    fn title(&self) -> &str {
        &self.title
    }
    fn added(&self) -> i64 {
        self.added
    }
    fn rating(&self) -> Option<f64> {
        self.rating
    }
    fn imdb(&self) -> Option<Rating> {
        self.imdb
    }
    fn has_poster(&self) -> bool {
        !self.poster.trim().is_empty()
    }
}

/// Does it carry every one of these (facet, value) pairs?
pub fn matches<T: TagSource + ?Sized>(t: &T, filters: &[(Facet, String)]) -> bool {
    filters.iter().all(|(k, v)| t.has(*k, v))
}

// ---------------------------------------------------------------------------------------
// Filters
// ---------------------------------------------------------------------------------------

/// One filter's values with counts, among the items `rest` (the other chosen filters)
/// leaves. Years newest first, qualities best first, the rest by count then name; the
/// items with no value for it last, as [`OTHER`].
pub fn filter_values<'a, T: TagSource + ?Sized + 'a>(pool: impl IntoIterator<Item = &'a T>, facet: Facet, rest: &[(Facet, String)]) -> Vec<(String, usize)> {
    let mut count: Vec<(String, usize)> = vec![];
    let mut at: HashMap<&str, usize> = HashMap::new();
    let mut none = 0;
    for t in pool.into_iter().filter(|t| matches(*t, rest)) {
        if t.values(facet).is_empty() {
            none += 1;
        }
        for v in t.values(facet) {
            if let Some(&i) = at.get(v.as_str()) {
                count[i].1 += 1;
                continue;
            }
            at.insert(v.as_str(), count.len());
            count.push((v.clone(), 1));
        }
    }
    match facet {
        Facet::Year => count.sort_by(|a, b| b.0.cmp(&a.0)),
        Facet::Quality => count.sort_by_key(|c| QUALS.iter().position(|q| *q == c.0).unwrap_or(9)),
        _ => count.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0))),
    }
    if none > 0 {
        count.push((OTHER.to_string(), none));
    }
    count
}

/// The filters worth offering on a list: those with two or more choices, "Other" (items
/// with no value) counting as one. In the eight filters' order.
pub fn usable_filters<'a, T: TagSource + ?Sized + 'a>(pool: impl IntoIterator<Item = &'a T> + Clone) -> Vec<Facet> {
    Facet::ALL
        .into_iter()
        .filter(|f| {
            let mut c: HashSet<&String> = HashSet::new();
            let mut none = false;
            for t in pool.clone() {
                let vs = t.values(*f);
                none |= vs.is_empty();
                c.extend(vs.iter());
                if c.len() + none as usize > 1 {
                    return true;
                }
            }
            false
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Home
// ---------------------------------------------------------------------------------------

/// How a Home row orders its titles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowOrder {
    /// the provider's list order
    List,
    /// newest first by the added date; when the provider sends no dates at all, only the
    /// titles of its "Recently added" category, in list order
    Newest,
    /// highest IMDb rating first (of titles with [`IMDB_VOTES_MIN`] votes), then the others by
    /// the provider's rating; titles without either are left out
    TopRated,
}

/// The votes an IMDb rating needs to count in the Top rated row: a handful of votes says little.
pub const IMDB_VOTES_MIN: u32 = 1_000;

/// One poster row on Home: titles carrying every one of `filters`.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeRow {
    pub title: String,
    pub series: bool,
    /// all of which a title must have
    pub filters: Vec<(Facet, String)>,
    /// none of which a title may have
    pub without: Vec<(Facet, String)>,
    /// leave out the banner's first movie
    pub skip_hero: bool,
    pub order: RowOrder,
    /// any one of these years (none: any year)
    pub years: Vec<String>,
    /// a suggestion: shown after My list and the rows from what was watched, not before
    pub suggested: bool,
}

impl HomeRow {
    pub fn new(title: &str, series: bool, filters: &[(Facet, &str)], skip_hero: bool) -> Self {
        HomeRow {
            title: title.into(),
            series,
            filters: filters.iter().map(|(a, b)| (*a, b.to_string())).collect(),
            without: vec![],
            skip_hero,
            order: RowOrder::List,
            years: vec![],
            suggested: false,
        }
    }
    pub fn newest(mut self) -> Self {
        self.order = RowOrder::Newest;
        self
    }
    /// Highest rated first, from these years only.
    pub fn top_rated(mut self, years: &[&str]) -> Self {
        self.order = RowOrder::TopRated;
        self.years = years.iter().map(|y| y.to_string()).collect();
        self
    }
    pub fn without(mut self, pairs: &[(Facet, &str)]) -> Self {
        self.without = pairs.iter().map(|(a, b)| (*a, b.to_string())).collect();
        self
    }
    pub fn suggested(mut self) -> Self {
        self.suggested = true;
        self
    }
}

/// Weekly wrestling and sports shows: kept out of the banner and the movie rows.
const SHOWS: [(Facet, &str); 2] = [(Facet::Genre, "Wrestling"), (Facet::Genre, "Sports")];

/// The first day of Ramadan in a Hijri year and the day after its last, in days since
/// 1970-01-01. Worked out with the tabular Islamic calendar, so it can be a day or so off the
/// announced dates.
fn ramadan(hijri: i64) -> (i64, i64) {
    // the first day of a month: 1 Muharram of year 1 is day -492148
    let first = |month: i64| -492_148 + (hijri - 1) * 354 + (3 + 11 * hijri).div_euclid(30) + (59 * (month - 1) + 1) / 2;
    (first(9), first(10))
}

/// The year of the Ramadan whose season `day` (days since 1970-01-01, local) falls in: from
/// two weeks before it to 30 days after it. `None` for the rest of the year.
pub fn ramadan_season(day: i64) -> Option<i64> {
    // 30 Hijri years are 10631 days
    let about = (day + 492_148) * 30 / 10_631 + 1;
    (about - 1..=about + 1).map(ramadan).find(|(from, to)| (from - RAMADAN_BEFORE..to + RAMADAN_AFTER).contains(&day)).map(|(from, to)| when((from + to) / 2 * 86400).year)
}

/// Home's catalogue rows on `day` (days since 1970-01-01, local), in order: the recently added
/// Arabic and English movies and series, then the suggestions (Ramadan in its season, Top
/// rated this year and last). The screens put
/// Continue watching first, My list and the rows from what was watched after the first four,
/// and leave out empty rows.
pub fn home_rows(day: i64) -> Vec<HomeRow> {
    let this = when(day * 86400).year;
    let (year, last) = (this.to_string(), (this - 1).to_string());
    let mut rows = vec![
        HomeRow::new("Recently added Arabic movies", false, &[(Facet::Language, "Arabic")], true).newest().without(&SHOWS),
        HomeRow::new("Recently added English movies", false, &[(Facet::Language, "English")], true).newest().without(&SHOWS),
        HomeRow::new("Recently added Arabic series", true, &[(Facet::Language, "Arabic")], false).newest(),
        HomeRow::new("Recently added English series", true, &[(Facet::Language, "English")], false).newest(),
    ];
    if let Some(y) = ramadan_season(day) {
        let name = format!("Ramadan {y}");
        rows.push(HomeRow::new(&name, true, &[(Facet::Collection, &name)], false).suggested());
    }
    rows.push(HomeRow::new("Top rated", false, &[], false).top_rated(&[&year, &last]).suggested());
    rows
}

/// The titles of one Home row from `pool` (the movies or the series), at most
/// [`HOME_ROW_MAX`]. `hero`: the id of the banner's first movie.
pub fn row_titles<'a, T: RuleItem>(r: &HomeRow, pool: &'a [T], hero: &str) -> Vec<&'a T> {
    let mut list: Vec<&T> = pool
        .iter()
        .filter(|it| {
            matches(*it, &r.filters)
                && !r.without.iter().any(|(k, v)| it.has(*k, v))
                && (r.years.is_empty() || r.years.iter().any(|y| it.has(Facet::Year, y)))
                && !(r.skip_hero && it.id() == hero)
        })
        .collect();
    match r.order {
        RowOrder::List => {}
        RowOrder::Newest => {
            if pool.iter().any(|t| t.added() > 0) {
                list.sort_by(|a, b| b.added().cmp(&a.added()));
            } else {
                list.retain(|t| t.has(Facet::Collection, "Recently added"));
            }
        }
        RowOrder::TopRated => {
            let imdb = |t: &T| t.imdb().filter(|r| r.votes >= IMDB_VOTES_MIN).map(|r| (r.tenths, r.votes));
            list.retain(|t| imdb(t).is_some() || t.rating().is_some());
            list.sort_by(|a, b| match (imdb(b), imdb(a)) {
                (None, None) => b.rating().partial_cmp(&a.rating()).unwrap_or(std::cmp::Ordering::Equal),
                (y, x) => y.cmp(&x),
            });
        }
    }
    list.truncate(HOME_ROW_MAX);
    list
}

/// The banner's movies, at most [`BANNER_MAX`]: the newest with a poster when the provider
/// sends dates, else those with a poster in its "Recently added" category, else the first
/// movie. Wrestling and sports shows are left out.
pub fn banner<T: RuleItem>(movies: &[T]) -> Vec<&T> {
    let fits = |m: &&T| m.has_poster() && !SHOWS.iter().any(|(k, v)| m.has(*k, v));
    let mut v: Vec<&T> = if movies.iter().any(|m| m.added() > 0) {
        let mut v: Vec<&T> = movies.iter().filter(fits).collect();
        // stable: the first of the newest wins a tie
        v.sort_by(|a, b| b.added().cmp(&a.added()));
        v
    } else {
        movies.iter().filter(|m| m.has(Facet::Collection, "Recently added")).filter(fits).collect()
    };
    v.truncate(BANNER_MAX);
    if v.is_empty() {
        v.extend(movies.first());
    }
    v
}

/// Home's worked-out rows: "Because you watched X" (titles sharing an actor or a genre with
/// the last title finished) and the actor of the day's row: the actors with [`ACTOR_MIN`]
/// movies or more take turns by name, one each `day` (days since 1970-01-01, local); when
/// none has that many, the actor with the most movies.
///
/// `watched`: (id, finished) pairs, most recent first, each title once. `find` gives the
/// item an id names and whether it is a series.
pub fn watched_rows<'a, T: RuleItem>(movies: &'a [T], series: &'a [T], watched: &[(String, bool)], day: i64, find: impl Fn(&str) -> Option<(&'a T, bool)>) -> Vec<(String, Vec<&'a T>)> {
    let finished: HashSet<&str> = watched.iter().filter(|(_, f)| *f).map(|(id, _)| id.as_str()).collect();
    let newest = |a: &&T, b: &&T| b.added().cmp(&a.added());
    let mut out = vec![];
    if let Some((x, is_series)) = watched.iter().find(|(_, f)| *f).and_then(|(id, _)| find(id)) {
        let pool = if is_series { series } else { movies };
        let (actors, genres, langs) = (x.values(Facet::Actor), x.values(Facet::Genre), x.values(Facet::Language));
        let shared = |mine: &[String], theirs: &[String]| theirs.iter().filter(|v| mine.contains(v)).count();
        let mut scored: Vec<(usize, &T)> = pool
            .iter()
            .filter(|it| it.id() != x.id() && !finished.contains(it.id()))
            .filter_map(|it| {
                let (a, g) = (shared(actors, it.values(Facet::Actor)), shared(genres, it.values(Facet::Genre)));
                (a + g > 0).then(|| (a * 3 + g * 2 + shared(langs, it.values(Facet::Language)).min(1), it))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(newest(&a.1, &b.1)));
        let list: Vec<&T> = scored.into_iter().map(|(_, it)| it).take(HOME_ROW_MAX).collect();
        if !list.is_empty() {
            out.push((format!("Because you watched {}", x.title()), list));
        }
    }
    let of = |name: &str| -> Vec<&'a T> {
        let mut v: Vec<&T> = movies.iter().filter(|m| m.has(Facet::Actor, name)).collect();
        v.sort_by(newest);
        v.truncate(HOME_ROW_MAX);
        v
    };
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for m in movies {
        for a in m.values(Facet::Actor) {
            *counts.entry(a.as_str()).or_default() += 1;
        }
    }
    let mut turns: Vec<&str> = counts.iter().filter(|(_, n)| **n >= ACTOR_MIN).map(|(a, _)| *a).collect();
    turns.sort_unstable();
    let actor = if turns.is_empty() {
        // the first name alphabetically on a tie, so it does not wander
        counts.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|(a, _)| a.to_string())
    } else {
        Some(turns[day.rem_euclid(turns.len() as i64) as usize].to_string())
    };
    if let Some(a) = actor {
        out.push((a.clone(), of(&a)));
    }
    out
}

// ---------------------------------------------------------------------------------------
// Watch state
// ---------------------------------------------------------------------------------------

/// A length of time as the screens write it: "1:02:03" or "2:03".
pub fn fmt_time(s: i64) -> String {
    let s = s.max(0);
    let (h, m, x) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{x:02}") } else { format!("{m}:{x:02}") }
}

/// The caption under a Continue watching tile: "S1 E2 · 12:34 left" or "1:02:03 left".
pub fn continue_sub(series: bool, se: u32, ep: u32, left: i64) -> String {
    let label = if series { format!("S{se} E{ep} · ") } else { String::new() };
    format!("{label}{} left", fmt_time(left))
}

/// The caption under a "Continue watching live TV" tile, after its LIVE badge: the
/// channel's number and category, as Live TV's preview shows them ("7 · Nile Sports").
pub fn recent_channel_sub(number: usize, shelf: &str) -> String {
    match (number, shelf.is_empty()) {
        (0, _) => shelf.to_string(),
        (n, true) => n.to_string(),
        (n, false) => format!("{n} · {shelf}"),
    }
}

/// Continue watching shows only what was begun: an up-next episode appears once started.
pub fn continue_shown(e: &crate::library::ContinueEntry) -> bool {
    e.pos > 0.0
}

/// (title id, finished) pairs, most recent first, folded to one per title: finished when any
/// of its entries is. For Home's rows worked out from what was watched.
pub fn watched_once(items: impl Iterator<Item = (String, bool)>) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for (id, fin) in items {
        match out.iter_mut().find(|(x, _)| *x == id) {
            Some(e) => e.1 |= fin,
            None => out.push((id, fin)),
        }
    }
    out
}

/// My list: movies and series together, newest first; each list is (key, when added) in the
/// order added (the later added wins a tie). Gives (is it a series, key).
pub fn my_list_order(movies: Vec<(String, i64)>, series: Vec<(String, i64)>) -> Vec<(bool, String)> {
    let mut all: Vec<(i64, usize, bool, String)> = vec![];
    for (is_series, list) in [(false, movies), (true, series)] {
        for (n, (key, at)) in list.into_iter().enumerate() {
            all.push((at, n, is_series, key));
        }
    }
    all.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    all.into_iter().map(|x| (x.2, x.3)).collect()
}

/// The episode after (se, ep), counting seasons and episodes from 1 in the provider's order;
/// `seasons` holds the episodes in each season. `None` after the last.
pub fn next_of(seasons: &[u32], se: u32, ep: u32) -> Option<(u32, u32)> {
    let n = seasons.get(se.checked_sub(1)? as usize).copied().unwrap_or(0);
    if ep < n {
        Some((se, ep + 1))
    } else if (se as usize) < seasons.len() {
        Some((se + 1, 1))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------

/// The settings and their choices; the first choice is the default. `textsize` is the
/// screens' text size (Medium = the mockup's sizes); Enter goes Medium, Large, Small. `matches`
/// turns Live TV › Matches and its downloads on and off.
pub const SETTINGS: &[(&str, &[&str])] = &[("autoskip", &["Off", "On"]), ("audio", &["Arabic", "English", "Original"]), ("subs", &["Off", "Arabic", "English"]), ("textsize", &["Medium", "Large", "Small"]), ("matches", &["On", "Off"])];

/// A setting's value: the stored one, else its default ("" for an unknown setting).
pub fn setting_or_default(key: &str, stored: Option<String>) -> String {
    stored.unwrap_or_else(|| SETTINGS.iter().find(|s| s.0 == key).map(|s| s.1[0].to_string()).unwrap_or_default())
}

/// The choice after `current` (round to the first), or `None` for an unknown setting.
pub fn next_choice(key: &str, current: &str) -> Option<String> {
    let list = SETTINGS.iter().find(|s| s.0 == key)?.1;
    let i = list.iter().position(|x| *x == current).unwrap_or(0);
    Some(list[(i + 1) % list.len()].to_string())
}

// ---------------------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------------------

/// The "Try a search" suggestions, with `year` in place of 2026.
pub fn suggestions(year: i32) -> Vec<String> {
    let y = year.to_string();
    ["bein 1", "ramadan 2026 egypt", "arabic comedy movies", "tom cruise", "مسلسلات تركي مدبلج", "english horror 2026", "egypt channels", "BEIN SPORT 1 H265 FHD 4M"]
        .iter()
        .map(|s| s.replace("2026", &y))
        .collect()
}

// ---------------------------------------------------------------- the detail page

/// The tag a movie's "More …" row is chosen by: its first actor, else collection, genre or
/// language.
pub fn similar_by<T: TagSource + ?Sized>(t: &T) -> Option<Facet> {
    [Facet::Actor, Facet::Collection, Facet::Genre, Facet::Language].into_iter().find(|f| !t.values(*f).is_empty())
}

/// Movies in the "More …" row, at most.
pub const MORE_MAX: usize = 4;

/// A movie's "More …" row: its title ("More Adel Emam") and up to four other movies sharing
/// that tag, in list order. `None` when the movie has none of those tags.
pub fn more_like<'a, T: RuleItem>(it: &T, movies: &'a [T]) -> Option<(String, Vec<&'a T>)> {
    let f = similar_by(it)?;
    let v = it.values(f)[0].clone();
    let list = movies.iter().filter(|x| x.id() != it.id() && x.has(f, &v)).take(MORE_MAX).collect();
    Some((format!("More {v}"), list))
}

/// A channel's versions line: "5 versions" when more than three, else the labels without
/// "Standard" ("FHD · HD").
pub fn versions_line(labels: &[String]) -> String {
    if labels.len() > 3 { format!("{} versions", labels.len()) } else { labels.iter().filter(|v| *v != "Standard").cloned().collect::<Vec<_>>().join(" · ") }
}

/// "Listed as: A  /  B  /  C  /  D  / …": the first four raw names.
pub fn listed_as(raws: &[String]) -> String {
    let mut s = raws.iter().take(4).cloned().collect::<Vec<_>>().join("  /  ");
    if raws.len() > 4 {
        s += "  / …";
    }
    format!("Listed as: {s}")
}

/// "Provider category: A, B".
pub fn provider_category(categories: &[String]) -> String {
    format!("Provider category: {}", categories.join(", "))
}

/// The line above the title: "Movie", "Series · Drama · Comedy".
pub fn detail_kicker(series: bool, genres: &[String]) -> String {
    let g = genres.join(" · ");
    format!("{}{}", if series { "Series" } else { "Movie" }, if g.is_empty() { String::new() } else { format!(" · {g}") })
}

/// The episode a series' play button plays: the one last watched, or the next one in that
/// season once it is finished (95%); the first episode when nothing was watched.
/// `last` is (season, episode, percent); `episodes_in` gives a season's episode count.
pub fn resume_episode(last: Option<(u32, u32, f32)>, episodes_in: impl Fn(u32) -> u32) -> (u32, u32) {
    let Some((rs, re, rp)) = last else { return (1, 1) };
    if rp >= 95.0 && re < episodes_in(rs) { (rs, re + 1) } else { (rs, re) }
}

/// The play button: "Play", "Resume from 12:34", "Play S1 E4", "Resume S1 E4 from 12:34".
/// `episode` is the series episode it plays (none for a movie); `from` where it starts.
pub fn play_label(episode: Option<(u32, u32)>, from: i64) -> String {
    match (episode, from > 0) {
        (Some((s, e)), true) => format!("Resume S{s} E{e} from {}", fmt_time(from)),
        (Some((s, e)), false) => format!("Play S{s} E{e}"),
        (None, true) => format!("Resume from {}", fmt_time(from)),
        (None, false) => "Play".into(),
    }
}

/// An episode row's state: "Watched" (95%), "26:34 left" once started, else its length when
/// known, else nothing. `saved` is the saved (position, length).
pub fn episode_state(pct: f32, saved: Option<(i64, i64)>, len: i64) -> String {
    if pct >= 95.0 {
        "Watched".to_string()
    } else if let (true, Some(w)) = (pct > 0.0, saved) {
        format!("{} left", fmt_time(w.1 - w.0))
    } else if len > 0 {
        fmt_time(len)
    } else {
        String::new()
    }
}

/// An episode row's name: its own name, or "Episode n" when it has none.
pub fn episode_title(name: Option<&str>, e: u32) -> String {
    name.filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| format!("Episode {e}"))
}

/// A series' episodes grouped by season, in the provider's order: `[season - 1][episode - 1]`.
pub fn seasons(info: &SeriesInfo) -> Vec<Vec<Episode>> {
    let mut out: Vec<Vec<Episode>> = Vec::new();
    let mut last: Option<i64> = None;
    for e in &info.episodes {
        if last != Some(e.season) {
            out.push(Vec::new());
            last = Some(e.season);
        }
        out.last_mut().unwrap().push(e.clone());
    }
    out
}

/// What the episode row shows as its name: the provider's episode title without the series
/// name and "S01E02" it often repeats; empty (the screens then show "Episode n") when nothing
/// else is left.
pub fn episode_name(series_title: &str, e: &Episode) -> String {
    let mut s = e.title.trim().to_string();
    let low = s.to_lowercase();
    let st = series_title.trim().to_lowercase();
    if !st.is_empty() && low.starts_with(&st) {
        if let Some(rest) = s.get(series_title.trim().len()..) {
            s = rest.to_string();
        }
    }
    let words: Vec<&str> = s.split_whitespace().filter(|w| !is_episode_code(w)).collect();
    let s = words.join(" ");
    let s = s.trim_matches(|c: char| c == '-' || c == '–' || c == ':' || c == '|' || c.is_whitespace()).to_string();
    if s.chars().any(|c| c.is_alphabetic()) { s } else { String::new() }
}

/// "S01E02", "s1e2", "E05", "-"
fn is_episode_code(w: &str) -> bool {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    if w.is_empty() {
        return true;
    }
    let b = w.as_bytes();
    let rest = match b[0] {
        b's' => {
            let digits = w[1..].chars().take_while(|c| c.is_ascii_digit()).count();
            if digits == 0 {
                return false;
            }
            &w[1 + digits..]
        }
        _ => w.as_str(),
    };
    rest.strip_prefix('e').is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up title: (id, title, added, rating, poster, tags).
    struct T {
        id: String,
        title: String,
        added: i64,
        rating: Option<f64>,
        imdb: Option<Rating>,
        poster: bool,
        tags: Tags,
    }
    impl TagSource for T {
        fn values(&self, f: Facet) -> &[String] {
            self.tags.get(f)
        }
    }
    impl RuleItem for T {
        fn id(&self) -> &str {
            &self.id
        }
        fn title(&self) -> &str {
            &self.title
        }
        fn added(&self) -> i64 {
            self.added
        }
        fn rating(&self) -> Option<f64> {
            self.rating
        }
        fn imdb(&self) -> Option<Rating> {
            self.imdb
        }
        fn has_poster(&self) -> bool {
            self.poster
        }
    }
    fn t(id: &str, added: i64, tags: &[(Facet, &str)]) -> T {
        let mut tg = Tags::default();
        for (f, v) in tags {
            tg.get_mut(*f).push(v.to_string());
        }
        T { id: id.into(), title: format!("Title {id}"), added, rating: None, imdb: None, poster: true, tags: tg }
    }
    fn ids<'a>(v: &[&'a T]) -> Vec<&'a str> {
        v.iter().map(|x| x.id.as_str()).collect()
    }

    #[test]
    fn filter_values_other_last_and_orders() {
        use Facet::*;
        let pool = [
            t("a", 0, &[(Language, "Arabic"), (Year, "2024"), (Quality, "HD")]),
            t("b", 0, &[(Language, "Arabic"), (Quality, "4K")]),
            t("c", 0, &[(Language, "English"), (Year, "2026"), (Quality, "HD")]),
            t("d", 0, &[(Year, "2025")]),
        ];
        let years = filter_values(pool.iter(), Year, &[]);
        assert_eq!(years, vec![("2026".into(), 1), ("2025".into(), 1), ("2024".into(), 1), (OTHER.into(), 1)]);
        let q = filter_values(pool.iter(), Quality, &[]);
        assert_eq!(q, vec![("4K".into(), 1), ("HD".into(), 2), (OTHER.into(), 1)]);
        let langs = filter_values(pool.iter(), Language, &[]);
        assert_eq!(langs, vec![("Arabic".into(), 2), ("English".into(), 1), (OTHER.into(), 1)]);
        // combined with another filter, and with Other chosen
        let y_ar = filter_values(pool.iter(), Year, &[(Language, "Arabic".into())]);
        assert_eq!(y_ar, vec![("2024".into(), 1), (OTHER.into(), 1)]);
        let l_noyear = filter_values(pool.iter(), Language, &[(Year, OTHER.into())]);
        assert_eq!(l_noyear, vec![("Arabic".into(), 1)]);
        assert_eq!(shown(OTHER), "Other");
        // offered when two or more choices; Audio has none at all, Country none either
        assert_eq!(usable_filters(pool.iter()), vec![Language, Year, Quality]);
    }

    #[test]
    fn banner_newest_with_poster_no_shows() {
        use Facet::*;
        let mut v: Vec<T> = (0..8).map(|i| t(&format!("m{i}"), 100 + i, &[])).collect();
        v[7].tags.genre.push("Wrestling".into());
        v[6].poster = false;
        let b = banner(&v);
        assert_eq!(ids(&b), vec!["m5", "m4", "m3", "m2", "m1"]);
        // no dates: the "Recently added" category, else the first movie
        let v = vec![t("x", 0, &[]), t("y", 0, &[(Collection, "Recently added")])];
        assert_eq!(ids(&banner(&v)), vec!["y"]);
        let v = vec![t("x", 0, &[]), t("y", 0, &[])];
        assert_eq!(ids(&banner(&v)), vec!["x"]);
    }

    #[test]
    fn home_rows_fill() {
        use Facet::*;
        let day = |y, m, d| crate::labels::days_from_civil(y, m, d);
        let rows = home_rows(day(2026, 3, 1));
        assert_eq!(rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), vec![
            "Recently added Arabic movies",
            "Recently added English movies",
            "Recently added Arabic series",
            "Recently added English series",
            "Ramadan 2026",
            "Top rated",
        ]);
        let movies = vec![
            t("m0", 5, &[(Language, "Arabic")]),
            t("m1", 9, &[(Language, "Arabic"), (Genre, "Sports")]),
            t("m2", 7, &[(Language, "Arabic")]),
            t("m3", 8, &[(Language, "Arabic")]),
        ];
        // newest first, no sports, the banner's first movie left out
        assert_eq!(ids(&row_titles(&rows[0], &movies, "m3")), vec!["m2", "m0"]);
        let mut rated = vec![t("a", 0, &[(Year, "2026")]), t("b", 0, &[(Year, "2025")]), t("c", 0, &[(Year, "2024")]), t("d", 0, &[(Year, "2026")])];
        rated[0].rating = Some(6.0);
        rated[1].rating = Some(8.0);
        rated[2].rating = Some(9.0);
        assert_eq!(ids(&row_titles(&rows[5], &rated, "")), vec!["b", "a"]);
        // IMDb's ratings come first; one from a few votes does not count
        rated[0].imdb = Some(Rating { tenths: 71, votes: 5_000 });
        rated[1].imdb = Some(Rating { tenths: 99, votes: 12 });
        rated[3].imdb = Some(Rating { tenths: 71, votes: 90_000 });
        assert_eq!(ids(&row_titles(&rows[5], &rated, "")), vec!["d", "a", "b"]);
        // out of season there is no Ramadan row
        assert!(home_rows(day(2026, 12, 22)).iter().all(|r| !r.title.starts_with("Ramadan")));
    }

    #[test]
    fn ramadan_row_in_season() {
        let on = |y, m, d| ramadan_season(crate::labels::days_from_civil(y, m, d));
        // Ramadan 2026: 18 February to 19 March
        assert_eq!((on(2026, 2, 3), on(2026, 2, 4)), (None, Some(2026)));
        assert_eq!((on(2026, 4, 18), on(2026, 4, 19)), (Some(2026), None));
        assert_eq!((on(2027, 1, 24), on(2027, 1, 25)), (None, Some(2027)));
        // over New Year: the year most of it is in
        assert_eq!((on(2030, 1, 20), on(2030, 12, 27), on(2031, 1, 10)), (Some(2030), Some(2031), Some(2031)));
    }

    #[test]
    fn actors_take_turns() {
        let list = |name: &str, n: usize| (0..n).map(|i| t(&format!("{name}{i}"), i as i64, &[(Facet::Actor, name)])).collect::<Vec<T>>();
        let movies: Vec<T> = [list("Cy", ACTOR_MIN), list("Ann", ACTOR_MIN + 9), list("Bob", ACTOR_MIN - 1)].into_iter().flatten().collect();
        let on = |day| watched_rows(&movies, &[], &[], day, |_| None)[0].0.clone();
        assert_eq!([on(0), on(1), on(2)], ["Ann", "Cy", "Ann"]);
    }

    #[test]
    fn rows_from_watching() {
        use Facet::*;
        let movies = vec![
            t("m0", 1, &[(Actor, "Sam Holloway"), (Genre, "Drama")]),
            t("m1", 2, &[(Actor, "Sam Holloway")]),
            t("m2", 3, &[(Genre, "Drama")]),
            t("m3", 4, &[(Genre, "Comedy"), (Actor, "Ann Lee")]),
        ];
        let series: Vec<T> = vec![];
        let watched = vec![("m0".to_string(), true)];
        let find = |id: &str| movies.iter().find(|m| m.id == id).map(|m| (m, false));
        let rows = watched_rows(&movies, &series, &watched, 0, find);
        assert_eq!(rows[0].0, "Because you watched Title m0");
        assert_eq!(ids(&rows[0].1), vec!["m1", "m2"]);
        assert_eq!(rows[1].0, "Sam Holloway");
        assert_eq!(ids(&rows[1].1), vec!["m1", "m0"]);
        // nobody has enough for a turn: the actor with the most movies
        let rows = watched_rows(&movies, &series, &[], 0, find);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "Sam Holloway");
    }

    #[test]
    fn watch_rules() {
        assert_eq!(fmt_time(3723), "1:02:03");
        assert_eq!(fmt_time(123), "2:03");
        assert_eq!(fmt_time(-5), "0:00");
        assert_eq!(continue_sub(true, 1, 4, 1594), "S1 E4 · 26:34 left");
        assert_eq!(continue_sub(false, 0, 0, 3723), "1:02:03 left");
        let w = watched_once([("s1", false), ("m2", true), ("s1", true)].into_iter().map(|(a, b)| (a.to_string(), b)));
        assert_eq!(w, vec![("s1".to_string(), true), ("m2".to_string(), true)]);
        let l = my_list_order(vec![("a".into(), 5), ("b".into(), 9)], vec![("x".into(), 7), ("y".into(), 5)]);
        assert_eq!(l, vec![(false, "b".to_string()), (true, "x".to_string()), (true, "y".to_string()), (false, "a".to_string())]);
        assert_eq!(next_of(&[3, 2], 1, 3), Some((2, 1)));
        assert_eq!(next_of(&[3, 2], 1, 1), Some((1, 2)));
        assert_eq!(next_of(&[3, 2], 2, 2), None);
        assert_eq!(next_of(&[3, 2], 0, 1), None);
        assert_eq!(setting_or_default("audio", None), "Arabic");
        assert_eq!(setting_or_default("audio", Some("English".into())), "English");
        assert_eq!(next_choice("subs", "English").as_deref(), Some("Off"));
        assert_eq!(next_choice("autoskip", "Off").as_deref(), Some("On"));
        assert_eq!(setting_or_default("textsize", None), "Medium");
        assert_eq!(next_choice("textsize", "Medium").as_deref(), Some("Large"));
        assert_eq!(next_choice("textsize", "Large").as_deref(), Some("Small"));
        assert_eq!(next_choice("textsize", "Small").as_deref(), Some("Medium"));
        assert_eq!(next_choice("nope", "x"), None);
    }

    #[test]
    fn suggestions_carry_the_year() {
        let s = suggestions(2027);
        assert_eq!(s.len(), 8);
        assert!(s.contains(&"english horror 2027".to_string()));
    }

    #[test]
    fn detail_page_lines() {
        let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(versions_line(&v(&["FHD", "Standard", "HD"])), "FHD · HD");
        assert_eq!(versions_line(&v(&["a", "b", "c", "d"])), "4 versions");
        assert_eq!(listed_as(&v(&["A", "B"])), "Listed as: A  /  B");
        assert_eq!(listed_as(&v(&["A", "B", "C", "D", "E"])), "Listed as: A  /  B  /  C  /  D  / …");
        assert_eq!(provider_category(&v(&["X", "Y"])), "Provider category: X, Y");
        assert_eq!(detail_kicker(true, &v(&["Drama", "Comedy"])), "Series · Drama · Comedy");
        assert_eq!(detail_kicker(false, &[]), "Movie");
        assert_eq!(play_label(None, 0), "Play");
        assert_eq!(play_label(None, 754), "Resume from 12:34");
        assert_eq!(play_label(Some((1, 4)), 0), "Play S1 E4");
        assert_eq!(play_label(Some((1, 4)), 754), "Resume S1 E4 from 12:34");
        assert_eq!(resume_episode(None, |_| 10), (1, 1));
        assert_eq!(resume_episode(Some((2, 3, 96.0)), |_| 10), (2, 4));
        assert_eq!(resume_episode(Some((2, 10, 96.0)), |_| 10), (2, 10));
        assert_eq!(resume_episode(Some((2, 3, 50.0)), |_| 10), (2, 3));
        assert_eq!(episode_state(97.0, Some((1, 2)), 0), "Watched");
        assert_eq!(episode_state(40.0, Some((600, 2194)), 2194), "26:34 left");
        assert_eq!(episode_state(0.0, None, 2400), "40:00");
        assert_eq!(episode_state(0.0, None, 0), "");
        assert_eq!(episode_title(Some(""), 3), "Episode 3");
        assert_eq!(episode_title(Some("Pilot"), 1), "Pilot");
    }

    #[test]
    fn more_like_and_episodes() {
        let mut a = Title { key: "a".into(), ..Default::default() };
        a.tags.genre = vec!["Drama".into()];
        let mut b = a.clone();
        b.key = "b".into();
        let mut c = a.clone();
        c.key = "c".into();
        c.tags.genre = vec!["Comedy".into()];
        let movies = vec![a.clone(), b, c];
        let (title, list) = more_like(&a, &movies).unwrap();
        assert_eq!(title, "More Drama");
        assert_eq!(list.iter().map(|t| t.key.as_str()).collect::<Vec<_>>(), vec!["b"]);
        assert!(more_like(&Title::default(), &movies).is_none());

        let ep = |season: i64, title: &str| Episode { season, title: title.into(), ..Default::default() };
        assert_eq!(episode_name("Made Up", &ep(1, "Made Up S01E02 - The Visit")), "The Visit");
        assert_eq!(episode_name("Made Up", &ep(1, "Made Up S01E02")), "");
        let info = SeriesInfo { episodes: vec![ep(1, "a"), ep(1, "b"), ep(2, "c")], ..Default::default() };
        assert_eq!(seasons(&info).iter().map(|s| s.len()).collect::<Vec<_>>(), vec![2, 1]);
    }
}
