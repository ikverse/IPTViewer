//! The name and tag rules on the real provider lists in `sample/` (provider 1) and
//! `sample/provider2/`. Each test is skipped (passes with a note) when its folder is absent.
//! Nothing from the lists is copied here: only counts.

use std::collections::HashMap;
use std::path::PathBuf;

use iptviewer_core::tags::{key_of, norm, strip_season, Facet, Tagged, Title};
use iptviewer_core::words::words;
use iptviewer_core::{Catalog, ProviderLists};

fn load(folder: &str) -> Option<Catalog> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sample").join(folder);
    if !dir.join("get_vod_streams.json").exists() {
        println!("SKIPPED: sample/{folder} not present");
        return None;
    }
    Some(Catalog::build(&ProviderLists::from_dir(&dir).unwrap()))
}

fn count<T: Tagged>(items: &[T], f: Facet) -> usize {
    items.iter().filter(|i| !i.tags().get(f).is_empty()).count()
}
fn untagged<T: Tagged>(items: &[T]) -> usize {
    items.iter().filter(|i| i.tags().is_empty()).count()
}
fn share<T: Tagged>(items: &[T], f: Facet) -> f64 {
    count(items, f) as f64 / items.len().max(1) as f64
}
/// Series that still appear once per season or part.
fn season_splits(series: &[Title]) -> usize {
    let mut by: HashMap<String, usize> = HashMap::new();
    for s in series {
        *by.entry(key_of(&strip_season(&s.title))).or_insert(0) += 1;
    }
    by.values().filter(|n| **n > 1).count()
}
/// Merged titles whose copies name different years.
fn mixed_years(list: &[Title]) -> usize {
    list.iter()
        .filter(|t| {
            let mut y: Vec<&str> = t.copies.iter().map(|c| c.year.as_str()).filter(|y| !y.is_empty()).collect();
            y.sort();
            y.dedup();
            y.len() > 1
        })
        .count()
}
/// Names whose letters `norm` mostly drops (so search cannot find them).
fn unreadable<'a>(names: impl Iterator<Item = &'a str>) -> usize {
    names
        .filter(|t| {
            let letters = t.chars().filter(|c| c.is_alphabetic()).count();
            letters > 0 && norm(t).chars().filter(|c| c.is_alphabetic()).count() * 2 < letters
        })
        .count()
}
fn common_checks(cat: &Catalog) {
    assert_eq!(mixed_years(&cat.movies), 0, "movies merged across different years");
    let names = cat.movies.iter().map(|t| t.title.as_str()).chain(cat.series.iter().map(|t| t.title.as_str())).chain(cat.channels.iter().map(|c| c.name.as_str()));
    assert_eq!(unreadable(names), 0, "names search cannot read");
    for t in cat.movies.iter().chain(cat.series.iter()) {
        for a in &t.tags.actor {
            assert!(words().lookup(&norm(a)).is_empty(), "a word from the word file read as an actor: {a}");
        }
    }
    assert!(cat.channels.iter().all(|c| !c.name.contains("( )") && !c.name.contains("()")), "empty brackets left in channel names");
}

/// Provider 1 must stay at least as good as the batch 1 rules. Movies and channels: every
/// count is at least what batch 1 gave. Series: 36 entries joined (seasons and yearly
/// shows), so a count may fall by at most that many.
#[test]
fn provider1_no_worse() {
    let Some(cat) = load("") else { return };
    common_checks(&cat);
    // batch 1: movies 17116 entries, 62 untagged; series 6487, 1 untagged; channels 1341, 113 untagged
    let movies_before = [(Facet::Language, 15350), (Facet::Country, 160), (Facet::Year, 4496), (Facet::Genre, 7640), (Facet::Quality, 1463), (Facet::Collection, 4144), (Facet::Actor, 603), (Facet::Audio, 1979)];
    for (f, n) in movies_before {
        assert!(count(&cat.movies, f) >= n, "movies {f:?}: {} < {n}", count(&cat.movies, f));
    }
    assert!(untagged(&cat.movies) <= 62);
    let joined = 6487 - cat.series.len();
    assert!(joined <= 40, "series joined: {joined}");
    let series_before = [(Facet::Language, 5796), (Facet::Country, 1081), (Facet::Year, 3672), (Facet::Genre, 1524), (Facet::Quality, 347), (Facet::Collection, 1614), (Facet::Audio, 469)];
    for (f, n) in series_before {
        assert!(count(&cat.series, f) + joined >= n, "series {f:?}: {} + {joined} < {n}", count(&cat.series, f));
    }
    assert!(untagged(&cat.series) <= 1);
    assert_eq!(cat.channels.len(), 1341);
    for (f, n) in [(Facet::Country, 841), (Facet::Genre, 307), (Facet::Quality, 441)] {
        assert!(count(&cat.channels, f) >= n, "channels {f:?}: {} < {n}", count(&cat.channels, f));
    }
    assert!(untagged(&cat.channels) <= 113);
    assert!(season_splits(&cat.series) <= 7, "season splits: {}", season_splits(&cat.series));
    // the 27 bracket codes batch 1 had as a fixed list are now learned from the lists
    for c in ["D", "C", "T", "V", "K", "CL", "S", "G", "RO", "IN", "F", "DOC", "OL", "AS", "W", "ST", "AC", "NET", "DO", "TOP", "IM", "HO", "CR", "WA", "AD"] {
        assert!(cat.habits.codes.contains(c), "code {c} not learned");
    }
}

/// Provider 2: minimum coverage. Before the generic rules: 6624 of 26559 titles had no tag,
/// 22% of movies had a language, 32% of channels a country, 88 series split by season.
#[test]
fn provider2_minimum_coverage() {
    let Some(cat) = load("provider2") else { return };
    common_checks(&cat);
    let titles = cat.movies.len() + cat.series.len();
    let none = untagged(&cat.movies) + untagged(&cat.series);
    assert!((none as f64) < titles as f64 * 0.05, "untagged titles: {none}/{titles}");
    assert!(share(&cat.movies, Facet::Language) >= 0.45, "movies with a language");
    assert!(share(&cat.series, Facet::Language) >= 0.70, "series with a language");
    assert!(share(&cat.series, Facet::Genre) >= 0.80, "series with a genre (provider field)");
    assert!(share(&cat.series, Facet::Year) >= 0.80, "series with a year (release date)");
    assert!(share(&cat.channels, Facet::Country) >= 0.75, "channels with a country");
    assert!(season_splits(&cat.series) <= 10, "season splits: {}", season_splits(&cat.series));
    let prefixed = cat
        .channels
        .iter()
        .filter(|c| {
            let b = c.name.as_bytes();
            let n = b.iter().take_while(|x| x.is_ascii_alphabetic()).count();
            (2..=4).contains(&n) && b.get(n) == Some(&b':')
        })
        .count();
    assert!(prefixed < cat.channels.len() / 50, "channel names still starting with a code: {prefixed}");
    let rated = cat.movies.iter().chain(cat.series.iter()).filter(|t| t.rating.is_some()).count();
    assert!(rated * 2 > titles, "ratings kept");
    assert!(cat.series.iter().filter(|t| !t.cast.is_empty()).count() * 2 > cat.series.len(), "cast kept");
    assert!(cat.channels.iter().filter(|c| !c.logo.is_empty()).count() * 3 > cat.channels.len(), "logos kept");
}
