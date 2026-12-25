//! How many of a provider's titles the details files know, and how many get an IMDb rating.
//!
//! cargo run --release --example details-report -- <files folder> <lists folder or catalogue.db> ... [--show 200]
//!
//! The files folder holds what `tools/details-files.rs` made, and IMDb's ratings file
//! (`title.ratings.tsv.gz`). Nothing is sent or downloaded. Titles are printed only with
//! `--show`, which picks that many of the found ones, spread evenly.

use std::path::Path;
use std::time::Instant;

use iptviewer_core::art::is_arabic;
use iptviewer_core::details::Found;
use iptviewer_core::files::{hint_key, Scan, Source};
use iptviewer_core::ratings::{Rating, RatingsReader};
use iptviewer_core::{Catalog, CatalogueStore, ProviderLists, Title};
use std::collections::HashMap;

/// The app reads the files in pieces of this size.
const PIECE: usize = 256 * 1024;

fn pct(n: usize, of: usize) -> String {
    if of == 0 { "-".into() } else { format!("{n} ({:.0}%)", n as f64 * 100.0 / of as f64) }
}

fn main() {
    let (mut paths, mut show) = (vec![], 0usize);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--show" => show = args.next().and_then(|n| n.parse().ok()).unwrap_or(200),
            "--near" => {}
            "--from" => drop(args.next()),
            _ => paths.push(a),
        }
    }
    if paths.len() < 2 {
        eprintln!("Give the files folder, then a provider's lists.");
        std::process::exit(2);
    }
    let files = Path::new(&paths[0]);
    let read = |n: &str| std::fs::read(files.join(n)).unwrap_or_else(|_| panic!("{n} is not in the files folder"));
    let (wikidata, tvmaze, imdb) = (read("wikidata.gz"), std::fs::read(files.join("tvmaze.gz")).ok(), read("title.ratings.tsv.gz"));
    for p in &paths[1..] {
        let p = Path::new(p);
        let cat = if p.is_dir() {
            Catalog::build(&ProviderLists::from_dir(p).expect("the six lists"))
        } else {
            CatalogueStore::open(p).expect("the catalogue").load().expect("the catalogue").expect("a saved catalogue")
        };
        report(&cat, &wikidata, tvmaze.as_deref(), &imdb, show);
    }
}

fn report(cat: &Catalog, wikidata: &[u8], tvmaze: Option<&[u8]>, imdb: &[u8], show: usize) {
    let t = Instant::now();
    let mut s = Scan::new(cat, |_| true);
    println!("\n{} titles; names made ready in {} ms", s.len(), t.elapsed().as_millis());
    for (source, file) in [(Source::Wikidata, Some(wikidata)), (Source::TvMaze, tvmaze)] {
        let Some(file) = file else { continue };
        let t = Instant::now();
        s.open(source);
        for p in file.chunks(PIECE) {
            s.feed(p).expect("a details file");
        }
        let n = s.close().expect("a whole details file");
        println!("{source:?}: {n} titles read in {} ms", t.elapsed().as_millis());
    }
    let r = Instant::now();
    let mut rr = RatingsReader::new(s.imdb_numbers());
    for p in imdb.chunks(PIECE) {
        rr.feed(p).expect("the ratings file");
    }
    let rated = rr.finish().expect("the whole ratings file");
    println!("ratings: {} read in {} ms", rated.len(), r.elapsed().as_millis());
    let rating = |n: u32| -> Option<Rating> { rated.binary_search_by_key(&n, |r| r.0).ok().map(|i| rated[i].1) };
    let found: HashMap<&str, (&Found, bool)> = s.results(|n| rating(n).map_or(0, |r| r.votes)).filter_map(|h| Some((h.key, (h.found?, h.near)))).collect();
    println!("found under a name written a little differently: {}", found.values().filter(|f| f.1).count());
    println!("everything: {} ms", t.elapsed().as_millis());

    let all: Vec<(&Title, bool, Option<&Found>)> = [(&cat.movies, false), (&cat.series, true)]
        .into_iter()
        .flat_map(|(l, series)| l.iter().map(move |t| (t, series)))
        .map(|(t, series)| (t, series, found.get(hint_key(t, series).as_str()).map(|f| f.0)))
        .collect();
    let near: Vec<&(&Title, bool, Option<&Found>)> = all.iter().filter(|a| found.get(hint_key(a.0, a.1).as_str()).is_some_and(|f| f.1)).collect();
    type Row<'a> = (&'a Title, bool, Option<&'a Found>);
    let groups: [(&str, fn(&Row) -> bool); 7] = [
        ("all", |_| true),
        ("movies", |a| !a.1),
        ("series", |a| a.1),
        ("movies, Arabic", |a| !a.1 && is_arabic(&a.0.title)),
        ("movies, other", |a| !a.1 && !is_arabic(&a.0.title)),
        ("series, Arabic", |a| a.1 && is_arabic(&a.0.title)),
        ("series, other", |a| a.1 && !is_arabic(&a.0.title)),
    ];
    println!("\n{:<16}{:>8}{:>14}{:>14} | {:>12}{:>14} | {:>12}{:>14} | {:>12}{:>14}", "", "titles", "found", "rating", "genre was", "is now", "year was", "is now", "country was", "is now");
    for (name, is) in groups {
        let g: Vec<&Row> = all.iter().filter(|a| is(a)).collect();
        let n = |f: &dyn Fn(&Row) -> bool| pct(g.iter().filter(|a| f(a)).count(), g.len());
        println!(
            "{name:<16}{:>8}{:>14}{:>14} | {:>12}{:>14} | {:>12}{:>14} | {:>12}{:>14}",
            g.len(),
            n(&|a| a.2.is_some()),
            n(&|a| a.2.is_some_and(|f| rating(f.imdb).is_some())),
            n(&|a| !a.0.tags.genre.is_empty()),
            n(&|a| !a.0.tags.genre.is_empty() || a.2.is_some_and(|f| !f.genres.is_empty())),
            n(&|a| !a.0.tags.year.is_empty()),
            n(&|a| !a.0.tags.year.is_empty() || a.2.is_some_and(|f| f.year != 0)),
            n(&|a| !a.0.tags.country.is_empty()),
            n(&|a| !a.0.tags.country.is_empty() || a.2.is_some_and(|f| !f.countries.is_empty())),
        );
    }
    let comedy = |now: bool| all.iter().filter(|a| a.0.tags.genre.iter().any(|g| g == "Comedy") || (now && a.0.tags.genre.is_empty() && a.2.is_some_and(|f| f.genres.iter().any(|g| g == "Comedy")))).count();
    println!("comedy: {} before, {} now", comedy(false), comedy(true));

    if show > 0 {
        // with a seed after --show: other titles each time; "near" shows only the near names
        let hits: Vec<&Row> = if std::env::args().any(|a| a == "--near") { near } else { all.iter().filter(|a| a.2.is_some()).collect() };
        let show = show.min(hits.len());
        for i in 0..show {
            let skip: usize = std::env::args().skip_while(|a| a != "--from").nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
            let (t, series, Some(f)) = hits[(i * hits.len() / show + skip) % hits.len()] else { continue };
            let r = rating(f.imdb).map_or("-".into(), |r| format!("{} {}", r.label(), r.votes_label()));
            println!("{} {} [{}] {:?} {:?} => tt{:07} {} {:?} {:?} {:?} {r}", if *series { "S" } else { "M" }, t.title, t.tags.year.join(","), t.tags.language, t.categories, f.imdb, f.year, f.countries, f.languages, f.genres);
        }
    }
}
