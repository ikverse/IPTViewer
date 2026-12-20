//! What the name and tag rules make of one provider's lists.
//!
//! cargo run -p iptviewer-core --release --example provider-report -- <folder with the six lists>
//!
//! Prints counts, coverage per facet for movies, series and channels, titles with no tag,
//! merges across different years, series split by season or part, titles search cannot
//! read, top values per facet, which of the provider's own fields are filled and how long
//! searches take (the queries of `shared/search-cases.json` and a few more).
//! Titles themselves are never printed, so the output can be shared.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::LazyLock;

use fancy_regex::Regex;
use iptviewer_core::tags::{facet_values, norm, Facet, Tagged, Title};
use iptviewer_core::{Catalog, ProviderLists, SearchContext, SearchIndex};

/// Season or part words at the end of a series name (an independent check, so the report
/// also measures what the rules leave).
static SEASON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\s*[-–:|/(\[]*\s*(\bS\d{1,2}(\s*[-–]\s*S?\d{1,2})?|\bseason\s*\d+(\s*[-–]\s*\d+)?|\bpart\s*\d+|الموسم\s*\S+|الجزء\s*\S+|\bم\s*\d+(\s*[-–]\s*\d+)?|\bج\s*\d+)\s*[)\]]*)+\s*$").unwrap()
});

fn pct(n: usize, of: usize) -> String {
    if of == 0 { "-".into() } else { format!("{:.0}%", n as f64 * 100.0 / of as f64) }
}

fn coverage<T: Tagged>(name: &str, items: &[T]) {
    let n = items.len();
    let mut line = format!("  {name:<9}");
    for f in Facet::ALL {
        let c = items.iter().filter(|i| !i.tags().get(f).is_empty()).count();
        line.push_str(&format!(" {:>10}", format!("{}={}", &f.name()[..3], pct(c, n))));
    }
    let none = items.iter().filter(|i| Facet::ALL.iter().all(|f| i.tags().get(*f).is_empty())).count();
    println!("{line}   no tag: {none}/{n}");
}

fn tops<T: Tagged>(name: &str, items: &[T]) {
    for f in Facet::ALL {
        let v = facet_values(items, f, &[]);
        if v.is_empty() {
            continue;
        }
        let shown: Vec<String> = v.iter().take(10).map(|o| format!("{}({})", o.value, o.count)).collect();
        println!("  {name} {:<10} [{} values] {}", f.name(), v.len(), shown.join(", "));
    }
}

/// Letters of a title that search cannot see (norm drops them).
fn unreadable(t: &str) -> bool {
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    let kept = norm(t).chars().filter(|c| c.is_alphabetic()).count();
    letters > 0 && kept * 2 < letters
}

fn copy_years(t: &Title) -> Vec<String> {
    let mut y: Vec<String> = t.copies.iter().map(|c| c.year.clone()).filter(|y| !y.is_empty()).collect();
    y.sort();
    y.dedup();
    y
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("usage: provider-report <folder>"));
    let t = std::time::Instant::now();
    let lists = ProviderLists::from_dir(&dir).expect("six lists in the folder");
    let cat = Catalog::build(&lists);
    let ms = t.elapsed().as_millis();

    println!("== provider report: {} ==", dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
    println!(
        "rows: live {} movies {} series {} | categories: live {} movies {} series {} | read and merged in {ms} ms",
        lists.live_streams.len(), lists.vod_streams.len(), lists.series.len(),
        lists.live_categories.len(), lists.vod_categories.len(), lists.series_categories.len()
    );
    println!("after merging: channels {} movies {} series {}", cat.channels.len(), cat.movies.len(), cat.series.len());

    println!("coverage (share of entries with at least one value):");
    coverage("movies", &cat.movies);
    coverage("series", &cat.series);
    coverage("channels", &cat.channels);
    let all = cat.movies.len() + cat.series.len();
    let none = cat.movies.iter().chain(cat.series.iter()).filter(|i| Facet::ALL.iter().all(|f| i.tags.get(*f).is_empty())).count();
    println!("titles (movies + series) with no tag at all: {none}/{all}");

    let mixed_m = cat.movies.iter().filter(|t| copy_years(t).len() > 1).count();
    let mixed_s = cat.series.iter().filter(|t| copy_years(t).len() > 1).count();
    println!("merged titles whose copies name different years: movies {mixed_m}, series {mixed_s} (a series' yearly seasons join)");

    let mut by_base: HashMap<String, usize> = HashMap::new();
    for s in &cat.series {
        let base = SEASON.replace(&s.title, "").to_string();
        let k = iptviewer_core::tags::key_of(&base);
        if !k.is_empty() {
            *by_base.entry(k).or_insert(0) += 1;
        }
    }
    let split = by_base.values().filter(|n| **n > 1).count();
    let parts: usize = by_base.values().filter(|n| **n > 1).sum();
    println!("series split by season or part: {split} series in {parts} entries");
    let with_season_words = cat.series.iter().filter(|s| SEASON.is_match(&s.title).unwrap_or(false)).count();
    println!("series names still carrying season or part words: {with_season_words}");

    let ur_m = cat.movies.iter().filter(|t| unreadable(&t.title)).count();
    let ur_s = cat.series.iter().filter(|t| unreadable(&t.title)).count();
    let ur_c = cat.channels.iter().filter(|t| unreadable(&t.name)).count();
    println!("names search cannot read (most letters dropped by norm): movies {ur_m}, series {ur_s}, channels {ur_c}");

    let prefixed = cat.channels.iter().filter(|c| {
        let b = c.name.as_bytes();
        let n = b.iter().take_while(|x| x.is_ascii_alphabetic()).count();
        (2..=4).contains(&n) && b.get(n) == Some(&b':')
    }).count();
    let empty_brackets = cat.channels.iter().filter(|c| c.name.contains("( )") || c.name.contains("()") || c.name.contains("[ ]")).count();
    println!("channel names still starting with a code and colon: {prefixed}; with empty brackets: {empty_brackets}");
    let logos = cat.channels.iter().filter(|c| !c.logo.is_empty()).count();
    println!("channels with a logo: {logos}/{}", cat.channels.len());

    println!("provider fields filled (rows):");
    let v = &lists.vod_streams;
    let s = &lists.series;
    let l = &lists.live_streams;
    println!("  movies   rating {}/{}", v.iter().filter(|x| x.rating > 0.0).count(), v.len());
    println!(
        "  series   genre {} releaseDate {} cast {} plot {} rating {} (of {})",
        s.iter().filter(|x| !x.genre.trim().is_empty()).count(),
        s.iter().filter(|x| !x.release_date.trim().is_empty()).count(),
        s.iter().filter(|x| !x.cast.trim().is_empty()).count(),
        s.iter().filter(|x| !x.plot.trim().is_empty()).count(),
        s.iter().filter(|x| x.rating > 0.0).count(),
        s.len()
    );
    println!(
        "  live     logo {} epg id {} catch-up {} (of {})",
        l.iter().filter(|x| !x.icon.trim().is_empty()).count(),
        l.iter().filter(|x| !x.epg_channel_id.trim().is_empty()).count(),
        l.iter().filter(|x| x.tv_archive).count(),
        l.len()
    );
    let rated = cat.movies.iter().chain(cat.series.iter()).filter(|t| t.rating.is_some()).count();
    let cast = cat.series.iter().filter(|t| !t.cast.is_empty()).count();
    let plot = cat.series.iter().filter(|t| !t.plot.is_empty()).count();
    println!("  kept on merged titles: rating {rated}, series cast {cast}, series plot {plot}");

    let t = std::time::Instant::now();
    let index = SearchIndex::new(&cat);
    let built = t.elapsed().as_millis();
    let cases: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/search-cases.json")).unwrap_or_default(),
    )
    .unwrap_or_default();
    let mut queries: Vec<String> = cases["cases"].as_array().map(|a| a.iter().filter_map(|c| c["query"].as_str().map(String::from)).collect()).unwrap_or_default();
    queries.extend(["a", "the", "sport", "english action 2024", "drama", "kids", "news", "comedy series", "اكشن", "مسلسل", "1"].map(String::from));
    let ctx = SearchContext::default();
    let (mut worst, mut worst_q, mut total) = (0.0f64, String::new(), 0.0f64);
    for q in &queries {
        // the best of three runs, so a busy machine does not count
        let ms = (0..3)
            .map(|_| {
                let t = std::time::Instant::now();
                std::hint::black_box(index.search(&cat, q, &ctx));
                t.elapsed().as_secs_f64() * 1000.0
            })
            .fold(f64::INFINITY, f64::min);
        total += ms;
        if ms > worst {
            worst = ms;
            worst_q = q.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect();
        }
    }
    println!("search: index built in {built} ms; {} queries, average {:.2} ms, worst {worst:.2} ms ({worst_q:?})", queries.len(), total / queries.len().max(1) as f64);

    println!("top values:");
    tops("movies  ", &cat.movies);
    tops("series  ", &cat.series);
    tops("channels", &cat.channels);

    let mut cats: BTreeMap<&str, usize> = BTreeMap::new();
    for t in cat.movies.iter().chain(cat.series.iter()) {
        if Facet::ALL.iter().all(|f| t.tags.get(*f).is_empty()) {
            for c in &t.categories {
                *cats.entry(c.as_str()).or_insert(0) += 1;
            }
        }
    }
    let mut cats: Vec<(&str, usize)> = cats.into_iter().collect();
    cats.sort_by(|a, b| b.1.cmp(&a.1));
    println!(
        "categories holding the most untagged titles: {}",
        cats.iter().take(12).map(|(c, n)| format!("{c} ({n})")).collect::<Vec<_>>().join(" ¦ ")
    );
}
