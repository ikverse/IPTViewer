//! A small stand-in for the search on the sample catalogue, enough to fill the grouped
//! result screen (Channels / Movies / Series, "Filters understood").
//! The real search, with the mockup's full word lists, typo tolerance and ranking, is the
//! core crate's job; the app will put its results into the same view models.

use crate::sample::{Catalogue, Station, Title};

pub struct Results<'a> {
    pub channels: Vec<&'a Station>,
    pub movies: Vec<&'a Title>,
    pub series: Vec<&'a Title>,
    pub tags: Vec<String>,
}

pub fn norm(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        let c = match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            _ => c,
        };
        if c.is_alphanumeric() {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// word -> (facet, value); "type" narrows the groups
const WORDS: &[(&str, &str, &str)] = &[
    ("english", "Language", "English"), ("arabic", "Language", "Arabic"), ("عربي", "Language", "Arabic"), ("turkish", "Language", "Turkish"),
    ("تركي", "Language", "Turkish"), ("hindi", "Language", "Hindi"), ("french", "Language", "French"), ("action", "Genre", "Action"),
    ("comedy", "Genre", "Comedy"), ("drama", "Genre", "Drama"), ("horror", "Genre", "Horror"), ("thriller", "Genre", "Thriller"),
    ("romance", "Genre", "Romance"), ("crime", "Genre", "Crime"), ("4k", "Quality", "4K"), ("fhd", "Quality", "FHD"), ("hd", "Quality", "HD"),
    ("sd", "Quality", "SD"), ("ramadan", "Collection", "Ramadan 2026"), ("رمضان", "Collection", "Ramadan 2026"), ("movies", "type", "movies"),
    ("movie", "type", "movies"), ("افلام", "type", "movies"), ("series", "type", "series"), ("مسلسلات", "type", "series"),
    ("channels", "type", "live"), ("قنوات", "type", "live"),
];

fn score(q: &[String], text: &str) -> f32 {
    let t = norm(text);
    let words: Vec<&str> = t.split(' ').collect();
    let mut total = 0.0;
    for w in q {
        let best = words.iter().map(|x| if *x == w { 1.0 } else if x.starts_with(w.as_str()) { 0.8 } else if x.contains(w.as_str()) { 0.5 } else { 0.0 }).fold(0.0, f32::max);
        if best == 0.0 {
            return 0.0;
        }
        total += best;
    }
    total / q.len().max(1) as f32
}

pub fn search<'a>(cat: &'a Catalogue, query: &str) -> Results<'a> {
    let mut filters: Vec<(&str, &str)> = Vec::new();
    let mut ty = "";
    let mut rest: Vec<String> = Vec::new();
    for w in norm(query).split(' ').filter(|w| !w.is_empty()) {
        if let Some((_, f, v)) = WORDS.iter().find(|(k, _, _)| norm(k) == w) {
            if *f == "type" { ty = v } else { filters.push((f, v)) }
        } else if w.len() == 4 && w.starts_with("20") && w.chars().all(|c| c.is_ascii_digit()) && rest.is_empty() && !filters.is_empty() {
            filters.push(("Year", Box::leak(w.to_string().into_boxed_str())));
        } else {
            rest.push(w.to_string());
        }
    }
    let ok = |t: &crate::sample::Tags| filters.iter().all(|(f, v)| t.has(f, v));
    let ranked = |list: &'a [Title], allowed: bool| -> Vec<&'a Title> {
        if !allowed {
            return vec![];
        }
        let mut v: Vec<(f32, &Title)> = list.iter().filter(|m| ok(&m.t)).map(|m| (if rest.is_empty() { 1.0 } else { score(&rest, &m.title) }, m)).filter(|x| x.0 > 0.0).collect();
        v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        v.into_iter().take(if rest.is_empty() { 12 } else { 6 }).map(|x| x.1).collect()
    };
    let any = filters.is_empty() && ty.is_empty();
    let mut channels = Vec::new();
    if (any || ty == "live") && !rest.is_empty() {
        let mut v: Vec<(f32, &Station)> = cat.stations.iter().map(|s| (score(&rest, &s.name).max(score(&rest, &s.cat) * 0.6), s)).filter(|x| x.0 > 0.0).collect();
        v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        channels = v.into_iter().take(6).map(|x| x.1).collect();
    }
    let movies = ranked(&cat.movies, any || ty == "movies" || (ty.is_empty() && !filters.is_empty()));
    let series = ranked(&cat.series, any || ty == "series" || (ty.is_empty() && !filters.is_empty()));
    let mut tags: Vec<String> = filters.iter().map(|x| x.1.to_string()).collect();
    if !ty.is_empty() {
        tags.insert(0, match ty { "movies" => "Movies", "series" => "Series", _ => "Channels" }.to_string());
    }
    Results { channels, movies, series, tags }
}
