//! How many of a provider's titles Wikidata finds by name, and how many get an IMDb rating.
//!
//! cargo run -p iptviewer-core --release --example details-report -- <folder> [<folder> ...] [--titles 500] [--show] [--keep <file>]
//!
//! Each folder holds a provider's six lists. Picks titles spread evenly over the lists, sends
//! their names (nothing else) to Wikidata, downloads IMDb's ratings file once into memory and
//! prints counts. Titles are printed only with `--show`. With `--keep` the answers are saved, and
//! read from that file the next time instead of asking again.

use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iptviewer_core::art::is_arabic;
use iptviewer_core::details::{self, best_known, candidates, pick, Answers, Entry, Found};
use iptviewer_core::ratings::{Rating, RatingsReader, RATINGS_URL};
use iptviewer_core::{Catalog, ProviderLists, Title};

/// Says what the program is, nothing about the user.
const AGENT: &str = "title-details-report/0.1";

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(90))).tls_config(tls).user_agent(AGENT).build().into()
}

fn ask(agent: &ureq::Agent, names: &[&str]) -> Result<Answers, String> {
    let form = [("query", details::query(names))];
    let text = agent
        .post(details::ENDPOINT)
        .header("Accept", "application/sparql-results+json")
        .send_form(form.iter().map(|(k, v)| (*k, v.as_str())))
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let v = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    details::read_answer(&v).ok_or_else(|| "not an answer".into())
}

fn ratings(agent: &ureq::Agent, wanted: Vec<u32>) -> Result<Vec<(u32, Rating)>, String> {
    let mut r = RatingsReader::new(wanted);
    let mut answer = agent.get(RATINGS_URL).call().map_err(|e| e.to_string())?;
    let mut body = answer.body_mut().as_reader();
    let mut buf = vec![0u8; 65536];
    loop {
        match body.read(&mut buf).map_err(|e| e.to_string())? {
            0 => break,
            n => r.feed(&buf[..n]).map_err(|e| e.to_string())?,
        }
    }
    r.finish().map_err(|e| e.to_string())
}

struct Asked<'a> {
    title: &'a Title,
    series: bool,
}

impl Asked<'_> {
    fn year(&self) -> Option<i32> {
        self.title.tags.year.first().and_then(|y| y.parse().ok())
    }
}

/// `n` titles spread evenly over the list.
fn spread(list: &[Title], n: usize, series: bool) -> Vec<Asked<'_>> {
    let n = n.min(list.len());
    (0..n).map(|i| Asked { title: &list[i * list.len() / n], series }).collect()
}

fn pct(n: usize, of: usize) -> String {
    if of == 0 { "-".into() } else { format!("{n}/{of} ({:.0}%)", n as f64 * 100.0 / of as f64) }
}

fn main() {
    let (mut folders, mut total, mut show, mut keep) = (vec![], 500usize, false, None::<PathBuf>);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--titles" => total = args.next().and_then(|n| n.parse().ok()).unwrap_or(total),
            "--show" => show = true,
            "--keep" => keep = args.next().map(PathBuf::from),
            _ => folders.push(PathBuf::from(a)),
        }
    }
    if folders.is_empty() {
        eprintln!("Give the folder with a provider's six lists.");
        std::process::exit(2);
    }
    let catalogs: Vec<Catalog> = folders.iter().map(|f| Catalog::build(&ProviderLists::from_dir(f).expect("the six lists"))).collect();
    let each = total / catalogs.len();
    let mut asked: Vec<Asked> = vec![];
    for c in &catalogs {
        let movies = each * c.movies.len() / (c.movies.len() + c.series.len()).max(1);
        asked.extend(spread(&c.movies, movies, false));
        asked.extend(spread(&c.series, each - movies, true));
    }
    println!("{} titles from {} provider(s)", asked.len(), catalogs.len());

    let agent = agent();
    let kept = keep.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Answers>(&b).ok());
    let asking = if kept.is_some() { &[][..] } else { &asked[..] };
    let mut known = kept.unwrap_or_default();
    for (i, batch) in asking.chunks(details::BATCH).enumerate() {
        let names: Vec<&str> = batch.iter().map(|a| a.title.title.as_str()).collect();
        let t = Instant::now();
        match ask(&agent, &names) {
            Ok(a) => {
                println!("  question {}: {} names, {:.1} s", i + 1, names.len(), t.elapsed().as_secs_f64());
                known.extend(a);
            }
            Err(e) => println!("  question {}: failed after {:.1} s: {e}", i + 1, t.elapsed().as_secs_f64()),
        }
        std::thread::sleep(Duration::from_secs(1));
    }

    if let Some(f) = keep.filter(|_| !asking.is_empty()) {
        std::fs::write(f, serde_json::to_vec(&known).expect("json")).expect("the file to keep the answers in");
    }

    let t = Instant::now();
    let rated = match ratings(&agent, known.values().flatten().map(|f| f.imdb).filter(|n| *n != 0).collect()) {
        Ok(r) => r,
        Err(e) => {
            println!("ratings file: {e}");
            vec![]
        }
    };
    println!("ratings file: {} ratings kept, {:.1} s with the download", rated.len(), t.elapsed().as_secs_f64());
    let rating = |n: u32| rated.binary_search_by_key(&n, |r| r.0).ok().map(|i| rated[i].1);
    let votes = |n: u32| rating(n).map_or(0, |r| r.votes);
    let of = |a: &Asked| -> Option<Found> {
        let l = details::found_for(&known, &a.title.title);
        pick(&l, &Entry::of(a.title, a.series), votes).cloned()
    };

    println!("\n{:<18} {:>16} {:>16} {:>16} {:>16}", "", "found", "with a rating", "year agrees", "country");
    let groups: [(&str, fn(&Asked) -> bool); 5] = [
        ("all", |_| true),
        ("movies, Arabic", |a| !a.series && is_arabic(&a.title.title)),
        ("movies, other", |a| !a.series && !is_arabic(&a.title.title)),
        ("series, Arabic", |a| a.series && is_arabic(&a.title.title)),
        ("series, other", |a| a.series && !is_arabic(&a.title.title)),
    ];
    for (name, is) in groups {
        let g: Vec<&Asked> = asked.iter().filter(|a| is(a)).collect();
        let hits: Vec<(Found, Option<i32>)> = g.iter().filter_map(|a| of(a).map(|f| (f, a.year()))).collect();
        println!(
            "{name:<18} {:>16} {:>16} {:>16} {:>16}",
            pct(hits.len(), g.len()),
            pct(hits.iter().filter(|h| rating(h.0.imdb).is_some()).count(), g.len()),
            pct(hits.iter().filter(|h| h.1.is_some_and(|y| h.0.year != 0 && (h.0.year - y).abs() <= 1)).count(), g.len()),
            pct(hits.iter().filter(|h| !h.0.countries.is_empty()).count(), g.len()),
        );
    }

    // how often a pick by name alone is right, told by the titles whose year is known
    let (mut same, mut checked) = ([0; 2], [0; 2]);
    for a in asked.iter().filter(|a| !a.series) {
        let Some(y) = a.year() else { continue };
        let l = details::found_for(&known, &a.title.title);
        let c = candidates(&l, &Entry { year: None, ..Entry::of(a.title, false) });
        let f = if c.len() == 1 { Some(c[0]) } else { best_known(&c, votes) };
        if let Some(f) = f.filter(|f| f.year != 0) {
            let i = (c.len() > 1) as usize;
            checked[i] += 1;
            same[i] += ((f.year - y).abs() <= 1) as usize;
        }
    }
    println!("\npicked by name alone, movies whose year is known, right year:");
    println!("  the only one of that name {}, one far better known {}", pct(same[0], checked[0]), pct(same[1], checked[1]));

    if show {
        for a in &asked {
            match of(a) {
                Some(f) => println!("+ {} [{}] -> tt{:07} {} {:?} {:?} {:?}", a.title.title, a.year().unwrap_or(0), f.imdb, f.year, f.countries, f.languages, f.genres),
                None => println!("- {} [{}] {}{}", a.title.title, a.year().unwrap_or(0), if a.series { "series" } else { "movie" }, if details::found_for(&known, &a.title.title).is_empty() { "" } else { " (name known)" }),
            }
        }
    }
}
