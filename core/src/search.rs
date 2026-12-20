//! Search: started as a port of the mockup's search (`search`, `plainSearch`, `score`,
//! `tokenScore`, `lev`, `WORDS`, `PHRASES` in `mockup/src/shared.js`); this is now the
//! reference. The words that name a tag come from the shared word file. Names in every
//! script are searchable; a title's cast (when the provider sends it) is searched too,
//! weighted below the name.
//!
//! Words that name a tag ("arabic", "مسلسلات", "2026", "tom cruise") become filters, the
//! rest is matched against names with typo tolerance, and a name that matches as typed
//! wins over reading its words as filters. Everything is in memory; names are normalised
//! once when the index is built.
//!
//! Left out on purpose: the mockup also searched its made-up guide programmes. The provider
//! sends no guide, so the app has none.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::catalogue::Catalog;
use crate::js::{len16, trim};
use crate::tags::{
    facet_values, is_norm_kept, is_year, norm, read_category, read_channel, read_title, CategoryTags, Facet,
    Tags, TitleRules,
};
use crate::words::{words, Meaning};

/// What a query word can mean.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Hit {
    Facet(Facet, String),
    Type(String),
}

/// Who is a favourite and what has been started: these push results up, as in the mockup.
#[derive(Clone, Debug, Default)]
pub struct SearchContext {
    /// Channel keys (`Channel::key`) marked as favourites.
    pub favourite_channels: HashSet<String>,
    /// Movie keys (`Title::key`) with a saved position.
    pub started_movies: HashSet<String>,
    /// Series keys with a last-watched episode.
    pub started_series: HashSet<String>,
}

/// Grouped results: indexes into `Catalog::channels`, `movies` and `series`, best first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    /// The tags the query was read as, in the order they were found ("Arabic", "Comedy",
    /// "Movies"). Empty when the query was searched as a plain name.
    pub tags: Vec<String>,
    /// The filters applied (empty for a plain name search).
    pub filters: Vec<(Facet, String)>,
    /// "Channels", "Movies" or "Series" when the query named a kind.
    pub kind: Option<String>,
    pub channels: Vec<usize>,
    pub movies: Vec<usize>,
    pub series: Vec<usize>,
}

impl SearchResult {
    pub fn total(&self) -> usize {
        self.channels.len() + self.movies.len() + self.series.len()
    }
}

/// A normalised name ready for scoring.
#[derive(Clone, Debug, Default)]
struct NormText {
    /// `norm(text)`; empty when the raw text was empty.
    tn: String,
    raw_empty: bool,
    /// Ids into the index's vocabulary.
    tokens: Vec<u32>,
    nospace: String,
}

/// Every distinct name word once, so a query scores each word once instead of once per title.
#[derive(Default)]
struct Vocab {
    ids: HashMap<String, u32>,
    words: Vec<(String, Vec<u16>)>,
}

impl NormText {
    fn new(text: &str, vocab: &mut Vocab) -> Self {
        let tn = norm(text);
        let tokens = tn
            .split(' ')
            .map(|t| {
                *vocab.ids.entry(t.to_string()).or_insert_with(|| {
                    vocab.words.push((t.to_string(), t.encode_utf16().collect()));
                    (vocab.words.len() - 1) as u32
                })
            })
            .collect();
        NormText { nospace: tn.replace(' ', ""), tn, raw_empty: text.is_empty(), tokens }
    }
}

struct QueryWord {
    s: String,
    u: Vec<u16>,
    digits: bool,
}

struct Query {
    qn: String,
    words: Vec<QueryWord>,
    sq: String,
    /// tokenScore per (query word, vocabulary word), NaN until computed.
    cache: Vec<Vec<Cell<f64>>>,
}

impl Query {
    fn new(qn: &str, vocab_len: usize) -> Self {
        let words = qn
            .split(' ')
            .map(|w| QueryWord {
                s: w.to_string(),
                u: w.encode_utf16().collect(),
                digits: !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()),
            })
            .collect::<Vec<_>>();
        let cache = words.iter().map(|_| vec![Cell::new(f64::NAN); vocab_len]).collect();
        Query { qn: qn.to_string(), words, sq: qn.replace(' ', ""), cache }
    }
}

/// `lev`: edit distance over UTF-16 units, giving up early when lengths differ by more than `max`.
/// The mockup only ever asks whether the distance is at most `max`, so this also stops as
/// soon as a whole row exceeds `max` (the distance can then only be larger) and answers
/// `max + 1`; every answer at or below `max` is exact.
fn lev(a: &[u16], b: &[u16], max: usize) -> usize {
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    const N: usize = 64;
    let (mut pa, mut ca) = ([0usize; N + 1], [0usize; N + 1]);
    let (mut pv, mut cv);
    let (prev, cur): (&mut [usize], &mut [usize]) = if b.len() <= N {
        (&mut pa[..=b.len()], &mut ca[..=b.len()])
    } else {
        pv = vec![0usize; b.len() + 1];
        cv = vec![0usize; b.len() + 1];
        (&mut pv[..], &mut cv[..])
    };
    let (mut prev, mut cur) = (prev, cur);
    for (j, p) in prev.iter_mut().enumerate() {
        *p = j;
    }
    for i in 1..=a.len() {
        cur[0] = i;
        let mut row_min = i;
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
            row_min = row_min.min(cur[j]);
        }
        if row_min > max {
            return max + 1;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// `tokenScore`.
fn token_score(q: &QueryWord, t: &(String, Vec<u16>)) -> f64 {
    if t.0 == q.s {
        return 3.0;
    }
    if q.digits {
        return 0.0; // numbers must match exactly: "1" is not "10"
    }
    if t.0.starts_with(&q.s) {
        return 2.0;
    }
    let ql = q.u.len();
    if ql >= 3 && t.0.contains(&q.s) {
        return 1.5;
    }
    if ql >= 5 {
        let max = if ql >= 8 { 2 } else { 1 };
        let tu = &t.1;
        let d = lev(&q.u, tu, max).min(lev(&q.u, &tu[..ql.min(tu.len())], max)).min(lev(&q.u, &tu[..(ql + 1).min(tu.len())], max));
        if d <= max {
            return 1.0;
        }
    }
    0.0
}

/// `score`.
fn score(q: &Query, vocab: &Vocab, text: &NormText) -> f64 {
    if text.raw_empty {
        return 0.0;
    }
    let mut sum = 0.0;
    for (wi, w) in q.words.iter().enumerate() {
        let cache = &q.cache[wi];
        let mut best: f64 = 0.0;
        for &t in &text.tokens {
            let c = &cache[t as usize];
            let mut v = c.get();
            if v.is_nan() {
                v = token_score(w, &vocab.words[t as usize]);
                c.set(v);
            }
            best = best.max(v);
        }
        if best == 0.0 {
            // "bein1" should still find "bein sports 1"
            return if len16(&q.sq) >= 3 && text.nospace.contains(&q.sq) { 1.5 * q.words.len() as f64 } else { 0.0 };
        }
        sum += best;
    }
    if text.tn == q.qn {
        sum += 5.0;
    } else if text.tn.starts_with(&q.qn) {
        sum += 2.0;
    }
    sum - text.tokens.len() as f64 * 0.05
}

/// `split`: "bein1" -> "bein 1".
fn split_digits(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 4);
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        out.push(c);
        let letter = c.is_alphabetic();
        if letter && cs.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
            out.push(' ');
            out.push(cs[i + 1]);
            i += 1;
        }
        i += 1;
    }
    out
}

fn hit_of(m: &Meaning) -> Option<Hit> {
    Some(match m {
        Meaning::Language { name, .. } => Hit::Facet(Facet::Language, name.clone()),
        Meaning::Country(c) => Hit::Facet(Facet::Country, c.clone()),
        Meaning::Genre { name, .. } => Hit::Facet(Facet::Genre, name.clone()),
        Meaning::Collection(c) => Hit::Facet(Facet::Collection, c.clone()),
        Meaning::Audio(a) => Hit::Facet(Facet::Audio, a.clone()),
        Meaning::Quality(q) => Hit::Facet(Facet::Quality, q.clone()),
        Meaning::Type(t) => Hit::Type(t.clone()),
        Meaning::NotActor => return None,
    })
}

/// `WORDS`, from the shared word file.
fn words_table() -> HashMap<String, Hit> {
    words().search_words().iter().filter_map(|(w, m)| hit_of(m).map(|h| (w.clone(), h))).collect()
}

/// The in-memory search index over one catalogue.
pub struct SearchIndex {
    words: HashMap<String, Hit>,
    /// `PHRASES`: (normalised phrase, facet, value), longest first.
    phrases: Vec<(String, Facet, String)>,
    empty_cat: CategoryTags,
    /// The provider's bracket codes, to clean a pasted provider name.
    codes: BTreeSet<String>,
    vocab: Vocab,
    channel_names: Vec<NormText>,
    channel_shelves: Vec<NormText>,
    movie_titles: Vec<NormText>,
    series_titles: Vec<NormText>,
    /// Cast per title (empty texts when the provider sends none).
    series_cast: Vec<NormText>,
    movie_cast: Vec<NormText>,
}

impl SearchIndex {
    /// Builds the index: normalises every name once and collects the multi-word phrases
    /// (actor names, countries, collections) the catalogue's own text produced.
    pub fn new(cat: &Catalog) -> Self {
        let mut phrases: Vec<(String, Facet, String)> = Vec::new();
        for f in [Facet::Actor, Facet::Country, Facet::Collection, Facet::Language, Facet::Genre] {
            let lists = [
                facet_values(&cat.movies, f, &[]),
                facet_values(&cat.series, f, &[]),
                facet_values(&cat.channels, f, &[]),
            ];
            for vals in lists {
                for o in vals {
                    let p = norm(&o.value);
                    let ramadan_year = p.strip_prefix("ramadan ").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
                    if !p.is_empty() && !ramadan_year && !phrases.iter().any(|x| x.0 == p) {
                        phrases.push((p, f, o.value));
                    }
                }
            }
        }
        // multi-word phrases from the word file ("sci fi", "box office", "رسوم متحركة")
        for (p, m) in words().search_phrases() {
            if let Some(Hit::Facet(f, v)) = hit_of(&m) {
                if !phrases.iter().any(|x| x.0 == p) {
                    phrases.push((p, f, v));
                }
            }
        }
        phrases.sort_by_key(|p| std::cmp::Reverse(len16(&p.0)));
        let mut vocab = Vocab::default();
        let channel_names = cat.channels.iter().map(|c| NormText::new(&c.name, &mut vocab)).collect();
        let channel_shelves = cat.channels.iter().map(|c| NormText::new(&c.shelf, &mut vocab)).collect();
        let movie_titles = cat.movies.iter().map(|t| NormText::new(&t.title, &mut vocab)).collect();
        let series_titles = cat.series.iter().map(|t| NormText::new(&t.title, &mut vocab)).collect();
        let series_cast = cat.series.iter().map(|t| NormText::new(&t.cast, &mut vocab)).collect();
        let movie_cast = cat.movies.iter().map(|t| NormText::new(&t.cast, &mut vocab)).collect();
        SearchIndex {
            words: words_table(),
            phrases,
            empty_cat: read_category(""),
            codes: cat.habits.codes.clone(),
            vocab,
            channel_names,
            channel_shelves,
            movie_titles,
            series_titles,
            series_cast,
            movie_cast,
        }
    }

    /// The multi-word phrases, longest first: (normalised phrase, facet, value).
    pub fn phrases(&self) -> &[(String, Facet, String)] {
        &self.phrases
    }

    fn ok(t: &Tags, f: &[(Facet, String)]) -> bool {
        f.iter().all(|(k, v)| {
            if v == "Ramadan" { t.collection.iter().any(|c| c.starts_with("Ramadan")) } else { t.has(*k, v) }
        })
    }

    fn top(mut arr: Vec<(usize, f64)>, limit: usize) -> Vec<usize> {
        arr.retain(|x| x.1 > 0.0);
        arr.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        arr.into_iter().take(limit).map(|x| x.0).collect()
    }

    /// `plainSearch`.
    fn plain(&self, cat: &Catalog, qn: &str, f: &[(Facet, String)], kind: Option<&str>, limit: usize, ctx: &SearchContext) -> SearchResult {
        let mut out = SearchResult::default();
        let q = Query::new(qn, self.vocab.words.len());
        let v = &self.vocab;
        let has_q = !qn.is_empty();
        if kind.is_none() || kind == Some("Channels") {
            let scored = cat
                .channels
                .iter()
                .enumerate()
                .filter(|(_, st)| Self::ok(&st.tags, f))
                .enumerate()
                .map(|(i, (ix, st))| {
                    let s = if has_q {
                        score(&q, v, &self.channel_names[ix]).max(score(&q, v, &self.channel_shelves[ix]) * 0.6)
                    } else {
                        1.0 - i as f64 * 0.0001
                    };
                    let fav = if ctx.favourite_channels.contains(&st.key) { 1.5 } else { 0.0 };
                    (ix, if s != 0.0 { s + fav } else { 0.0 })
                })
                .collect();
            out.channels = Self::top(scored, limit);
        }
        let vod = |list: &[crate::tags::Title], names: &[NormText], cast: &[NormText], started: &HashSet<String>| {
            let scored = list
                .iter()
                .enumerate()
                .filter(|(_, m)| Self::ok(&m.tags, f))
                .enumerate()
                .map(|(i, (ix, m))| {
                    let s = if has_q {
                        score(&q, v, &names[ix]).max(score(&q, v, &cast[ix]) * 0.5)
                    } else {
                        1.0 - i as f64 * 0.0001
                    };
                    let bonus = if started.contains(&m.key) { 1.0 } else { 0.0 };
                    (ix, if s != 0.0 { s + bonus } else { 0.0 })
                })
                .collect();
            Self::top(scored, limit)
        };
        if kind.is_none() || kind == Some("Movies") {
            out.movies = vod(&cat.movies, &self.movie_titles, &self.movie_cast, &ctx.started_movies);
        }
        if kind.is_none() || kind == Some("Series") {
            out.series = vod(&cat.series, &self.series_titles, &self.series_cast, &ctx.started_series);
        }
        out
    }

    /// `search`: one box for channels, movies and series.
    pub fn search(&self, cat: &Catalog, query: &str, ctx: &SearchContext) -> SearchResult {
        let mut q = norm(query);
        if q.is_empty() {
            return SearchResult::default();
        }
        // a pasted provider name ("BEIN SPORT 1 H265 FHD 4M", "[SD] Knight And Day") is cleaned like one
        let rules = TitleRules { codes: &self.codes, series: false };
        let pasted = norm(&read_channel(&read_title(query, &self.empty_cat, rules).title, "", false).name);
        // "arabic series 2026", "tom cruise action": words that name a tag become filters
        let mut f: Vec<(Facet, String)> = Vec::new();
        let mut tags: Vec<String> = Vec::new();
        let mut rest: Vec<String> = Vec::new();
        let mut kind: Option<String> = None;
        let has = |f: &Vec<(Facet, String)>, k: Facet| f.iter().any(|x| x.0 == k);
        for (p, facet, v) in &self.phrases {
            if p.contains(' ') {
                let padded = format!(" {q} ");
                let needle = format!(" {p} ");
                if padded.contains(&needle) && !has(&f, *facet) {
                    f.push((*facet, v.clone()));
                    tags.push(v.clone());
                    q = trim(&padded.replacen(&needle, " ", 1)).to_string();
                }
            }
        }
        for w in q.split(' ').filter(|w| !w.is_empty()) {
            let hit = self
                .words
                .get(w)
                .cloned()
                .or_else(|| self.phrases.iter().find(|x| x.0 == w).map(|x| Hit::Facet(x.1, x.2.clone())));
            match hit {
                Some(Hit::Type(v)) => {
                    tags.push(v.clone());
                    kind = Some(v);
                }
                Some(Hit::Facet(k, v)) if !has(&f, k) => {
                    f.push((k, v.clone()));
                    tags.push(v);
                }
                _ if is_year(w) && !has(&f, Facet::Year) => {
                    f.push((Facet::Year, w.to_string()));
                    tags.push(w.to_string());
                }
                _ => rest.push(w.to_string()),
            }
        }
        let typed = norm(query);
        let plain_q = if pasted.is_empty() { typed.clone() } else { pasted };
        let plain = self.plain(cat, &split_digits(&plain_q), &[], None, 6, ctx);
        if !tags.is_empty() {
            let limit = if rest.is_empty() { 12 } else { 6 };
            let mut r = self.plain(cat, &split_digits(&rest.join(" ")), &f, kind.as_deref(), limit, ctx);
            // a name that matches as typed wins over reading its words as filters ("Kids Club", "War Machine")
            let exact = plain.channels.iter().any(|&i| self.channel_names[i].tn == typed)
                || plain.movies.iter().any(|&i| self.movie_titles[i].tn == typed)
                || plain.series.iter().any(|&i| self.series_titles[i].tn == typed);
            if r.total() > 0 && !exact {
                r.tags = tags;
                r.filters = f;
                r.kind = kind;
                return r;
            }
        }
        plain
    }
}

/// Whether a character survives `norm` (letters and digits of every script); exported for UIs that
/// highlight matches.
pub fn is_search_char(c: char) -> bool {
    is_norm_kept(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lev_and_split() {
        let u = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        assert_eq!(lev(&u("imposible"), &u("impossible"), 2), 1);
        assert_eq!(lev(&u("abc"), &u("abcdef"), 1), 2);
        assert_eq!(split_digits("bein1 mbc2"), "bein 1 mbc 2");
    }
}
