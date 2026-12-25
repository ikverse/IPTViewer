//! Makes the title database that is packed into every app (`core/src/files.rs` has the format).
//! Make it anew only when wanted: the release builds take the one that is there, however old,
//! and the apps ask the services about the titles a provider added after it.
//!
//! - `wikidata.gz`: every movie and series Wikidata knows. Public domain (CC0).
//! - `tvmaze.gz`: every series TVmaze knows. CC BY-SA 4.0, credit TVmaze.com, so it is a file
//!   of its own (`THIRD-PARTY.md` has the credit).
//! - `files.json`: when each was made, how big it is and its checksum. A new checksum tells the
//!   app that a new version brought a new database.
//!
//! From the `core` folder:
//! cargo run --release --example details-files [-- <folder> [wikidata] [tvmaze]]
//!
//! The folder is `title-database/` in the project when none is given (never committed: 18 MB).
//! Without a name after the folder it makes both, in about six minutes. A file much
//! smaller than the one already in the folder is not written: a half answer must not replace a
//! good file. Nothing about any user or provider is read or sent.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use iptviewer_core::ask::tvmaze_show;
use iptviewer_core::details::{countries, genres, is_series, languages, Found};
use iptviewer_core::files::{end_line, line_of, Sum, HEAD};
use iptviewer_core::ratings::imdb_number;
use serde_json::{json, Value};

const AGENT: &str = "title-details-files/1.0";
/// Wikidata's data on a server made for whole-database questions (University of Freiburg).
/// Wikidata's own server stops every question after a minute.
const WIKIDATA: &str = "https://qlever.dev/api/wikidata";
const PREFIXES: &str = "PREFIX wd: <http://www.wikidata.org/entity/> PREFIX wdt: <http://www.wikidata.org/prop/direct/> \
    PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#> PREFIX skos: <http://www.w3.org/2004/02/skos/core#> ";
/// The languages whose names are kept: "mul" is Wikidata's name for all languages, "arz" is
/// Egyptian Arabic.
const NAMES: [&str; 9] = ["en", "mul", "ar", "arz", "fr", "tr", "es", "de", "it"];
/// Names kept for one title at most (some have dozens of other names).
const NAMES_MAX: usize = 24;
/// A new file must hold at least this share of the old one's titles.
const LEAST: f64 = 0.9;

type Res<T> = Result<T, String>;

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(300))).http_status_as_error(false).tls_config(tls).user_agent(AGENT).build().into()
}

/// Runs `f` up to four times, waiting longer each time.
fn patiently<T>(what: &str, mut f: impl FnMut() -> Res<T>) -> Res<T> {
    let mut last = String::new();
    for wait in [0, 5, 20, 60] {
        std::thread::sleep(Duration::from_secs(wait));
        match f() {
            Ok(v) => return Ok(v),
            Err(e) => {
                eprintln!("  {what}: {e}");
                last = e;
            }
        }
    }
    Err(format!("{what}: {last}"))
}

/// The rows of a question's answer, each cell as its plain text ("Q11424", a name, a date).
fn ask(agent: &ureq::Agent, what: &str, query: &str) -> Res<Vec<Vec<String>>> {
    let t = Instant::now();
    let text = patiently(what, || {
        let full = format!("{PREFIXES}{query}");
        let mut a = agent.post(WIKIDATA).header("Accept", "text/tab-separated-values").send_form([("query", full.as_str())]).map_err(|e| e.to_string())?;
        if a.status() != 200 {
            return Err(format!("status {}", a.status()));
        }
        a.body_mut().with_config().limit(2 << 30).read_to_string().map_err(|e| e.to_string())
    })?;
    let mut lines = text.lines();
    let wide = lines.next().unwrap_or("").split('\t').count();
    let rows: Vec<Vec<String>> = lines.map(|l| l.split('\t').map(plain).collect::<Vec<_>>()).filter(|r| r.len() == wide).collect();
    println!("  {what}: {} rows, {:.1} s", rows.len(), t.elapsed().as_secs_f64());
    Ok(rows)
}

/// `<http://www.wikidata.org/entity/Q1>` -> `Q1`; `"Name"@en` -> `Name`.
fn plain(cell: &str) -> String {
    if let Some(iri) = cell.strip_prefix('<') {
        return iri.trim_end_matches('>').rsplit('/').next().unwrap_or("").to_string();
    }
    let Some(rest) = cell.strip_prefix('"') else { return cell.to_string() };
    let inner = rest.rfind('"').map_or(rest, |i| &rest[..i]);
    if !inner.contains('\\') {
        return inner.to_string();
    }
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('t' | 'n' | 'r') => out.push(' '),
                Some(c) => out.push(c),
                None => {}
            },
            (c, _) => out.push(c),
        }
    }
    out
}

fn number(q: &str) -> Option<u32> {
    q.strip_prefix('Q')?.parse().ok()
}

/// What is gathered of one title before its line is written.
#[derive(Default)]
struct Work {
    names: Vec<String>,
    imdb: u32,
    year: i32,
    kinds: Vec<u32>,
    countries: Vec<u32>,
    languages: Vec<u32>,
    genres: Vec<u32>,
}

fn wikidata(agent: &ureq::Agent) -> Res<Vec<(Found, Vec<String>)>> {
    // the kinds that are a movie or a series, told by their names as the apps tell them
    let kinds = ask(
        agent,
        "kinds",
        "SELECT ?k ?l WHERE { { SELECT DISTINCT ?k WHERE { ?i wdt:P31 ?k . { ?i wdt:P345 ?x } UNION { ?i wdt:P495 ?x } } } ?k rdfs:label ?l . FILTER(LANG(?l)=\"en\") }",
    )?;
    let right: Vec<&str> = kinds.iter().filter(|r| is_series(&r[1]).is_some()).map(|r| r[0].as_str()).collect();
    println!("  {} of {} kinds are a movie or a series", right.len(), kinds.len());
    if right.len() < 50 {
        return Err("too few kinds: not a whole answer".into());
    }
    let titles = format!(
        "{{ SELECT DISTINCT ?i WHERE {{ VALUES ?k {{ {} }} ?i wdt:P31 ?k . {{ ?i wdt:P345 ?x }} UNION {{ ?i wdt:P495 ?x }} }} }}",
        right.iter().map(|k| format!("wd:{k}")).collect::<Vec<_>>().join(" ")
    );
    let mut works: HashMap<u32, Work> = HashMap::new();
    for r in ask(agent, "titles", &format!("SELECT ?i WHERE {titles}"))? {
        if let Some(n) = number(&r[0]) {
            works.insert(n, Work::default());
        }
    }
    for r in ask(agent, "IMDb numbers", &format!("SELECT ?i ?v WHERE {{ {titles} ?i wdt:P345 ?v }}"))? {
        if let (Some(w), Some(n)) = (number(&r[0]).and_then(|n| works.get_mut(&n)), imdb_number(&r[1])) {
            w.imdb = if w.imdb == 0 { n } else { w.imdb.min(n) };
        }
    }
    for (what, p) in [("first shown", "P577"), ("first episode", "P580")] {
        for r in ask(agent, what, &format!("SELECT ?i ?v WHERE {{ {titles} ?i wdt:{p} ?v }}"))? {
            let year = r[1].get(..4).and_then(|y| y.parse().ok()).filter(|y: &i32| (1870..2100).contains(y));
            if let (Some(w), Some(y)) = (number(&r[0]).and_then(|n| works.get_mut(&n)), year) {
                w.year = if w.year == 0 { y } else { w.year.min(y) };
            }
        }
    }
    let mut things: HashSet<u32> = HashSet::new();
    let lists: [(&str, &str, fn(&mut Work) -> &mut Vec<u32>); 4] =
        [("kind", "P31", |w| &mut w.kinds), ("country", "P495", |w| &mut w.countries), ("language", "P364", |w| &mut w.languages), ("genre", "P136", |w| &mut w.genres)];
    for (what, p, list) in lists {
        for r in ask(agent, what, &format!("SELECT ?i ?v WHERE {{ {titles} ?i wdt:{p} ?v }}"))? {
            if let (Some(w), Some(v)) = (number(&r[0]).and_then(|n| works.get_mut(&n)), number(&r[1])) {
                things.insert(v);
                let l = list(w);
                if !l.contains(&v) {
                    l.push(v);
                }
            }
        }
    }
    // the names of those kinds, countries, languages and genres
    let mut called: HashMap<u32, String> = HashMap::new();
    for (p, what) in [("P31", "names of kinds"), ("P495", "names of countries"), ("P364", "names of languages"), ("P136", "names of genres")] {
        let q = format!("SELECT ?v ?l WHERE {{ {{ SELECT DISTINCT ?v WHERE {{ {titles} ?i wdt:{p} ?v }} }} ?v rdfs:label ?l . FILTER(LANG(?l)=\"en\") }}");
        for r in ask(agent, what, &q)? {
            if let Some(n) = number(&r[0]).filter(|n| things.contains(n)) {
                called.insert(n, r[1].clone());
            }
        }
    }
    // the titles' own names: first their main ones, then what else they are called
    let mut name = |rows: Vec<Vec<String>>| {
        for r in rows {
            if let Some(w) = number(&r[0]).and_then(|n| works.get_mut(&n)) {
                if w.names.len() < NAMES_MAX && !w.names.contains(&r[1]) {
                    w.names.push(r[1].clone());
                }
            }
        }
    };
    for l in NAMES {
        name(ask(agent, &format!("names in {l}"), &format!("SELECT ?i ?v WHERE {{ {titles} ?i rdfs:label ?v . FILTER(LANG(?v)=\"{l}\") }}"))?);
    }
    name(ask(agent, "original names", &format!("SELECT ?i ?v WHERE {{ {titles} ?i wdt:P1476 ?v }}"))?);
    for l in NAMES {
        name(ask(agent, &format!("other names in {l}"), &format!("SELECT ?i ?v WHERE {{ {titles} ?i skos:altLabel ?v . FILTER(LANG(?v)=\"{l}\") }}"))?);
    }

    let words = |l: &[u32]| l.iter().filter_map(|n| called.get(n).map(String::as_str)).collect::<Vec<_>>().join("|");
    // the same words for the same numbers: each list is worked out once
    let mut known: [HashMap<Vec<u32>, Vec<String>>; 2] = Default::default();
    let mut out = vec![];
    for (item, w) in works {
        let Some(series) = is_series(&words(&w.kinds)) else { continue };
        let countries = known[0].entry(w.countries.clone()).or_insert_with(|| countries(&words(&w.countries))).clone();
        let both: Vec<u32> = w.genres.iter().chain(&w.kinds).copied().collect();
        // an "animated film" or "anime television series" says its genre in its kind
        let genres = known[1].entry(both.clone()).or_insert_with(|| genres(&words(&both))).clone();
        let languages = languages(&words(&w.languages), &countries);
        out.push((Found { item, tvmaze: 0, imdb: w.imdb, series, year: w.year, countries, languages, genres }, w.names));
    }
    Ok(out)
}

/// TVmaze allows 20 questions in 10 seconds; its list is about 400 pages.
fn tvmaze(agent: &ureq::Agent) -> Res<Vec<(Found, Vec<String>)>> {
    let mut out = vec![];
    let mut page = 0;
    loop {
        let t = Instant::now();
        let shows = patiently(&format!("page {page}"), || {
            let mut a = agent.get(format!("https://api.tvmaze.com/shows?page={page}")).call().map_err(|e| e.to_string())?;
            match a.status().as_u16() {
                200 => {
                    let text = a.body_mut().read_to_string().map_err(|e| e.to_string())?;
                    serde_json::from_str::<Vec<Value>>(&text).map(Some).map_err(|e| e.to_string())
                }
                404 => Ok(None),
                s => Err(format!("status {s}")),
            }
        })?;
        let Some(shows) = shows else { break };
        out.extend(shows.iter().filter_map(tvmaze_show));
        page += 1;
        if page % 50 == 0 {
            println!("  {page} pages, {} series", out.len());
        }
        std::thread::sleep(Duration::from_millis(560).saturating_sub(t.elapsed()));
    }
    Ok(out)
}

/// Days since 1970 as a date: 20812 -> 2026-12-25.
fn date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{}-{m:02}-{d:02}", yoe + era * 400 + (m <= 2) as i64)
}

fn write(folder: &Path, name: &str, mut titles: Vec<(Found, Vec<String>)>, about: &mut BTreeMap<String, Value>) -> Res<()> {
    // titles of one kind, country, language and genre together: that packs a tenth smaller
    // than any other order tried; and the same data always gives the same file
    titles.sort_by(|(a, _), (b, _)| {
        let key = |f: &Found| (f.series, f.countries.join("|"), f.languages.join("|"), f.genres.join("|"), f.year, f.imdb, f.item, f.tvmaze);
        key(a).cmp(&key(b))
    });
    let lines: Vec<String> = titles.iter().filter_map(|(f, names)| line_of(f, names)).collect();
    let before = about.get(name).and_then(|a| a["titles"].as_u64()).unwrap_or(0);
    if (lines.len() as f64) < before as f64 * LEAST {
        return Err(format!("{name}: only {} titles, {before} before: the old file stays", lines.len()));
    }
    let text = format!("{HEAD}\n{}\n{}\n", lines.join("\n"), end_line(lines.len()));
    let mut gz = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    gz.extend(miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 9));
    gz.extend(Sum::of(text.as_bytes()).number().to_le_bytes());
    gz.extend((text.len() as u32).to_le_bytes());
    std::fs::write(folder.join(format!("{name}.gz")), &gz).map_err(|e| e.to_string())?;
    let has = |is: fn(&Found) -> bool| titles.iter().filter(|(f, _)| is(f)).count() * 100 / titles.len().max(1);
    println!(
        "{name}.gz: {} titles, {:.1} MB ({:.1} MB unpacked); genre {}%, country {}%, language {}%, year {}%, IMDb number {}%",
        lines.len(),
        gz.len() as f64 / 1e6,
        text.len() as f64 / 1e6,
        has(|f| !f.genres.is_empty()),
        has(|f| !f.countries.is_empty()),
        has(|f| !f.languages.is_empty()),
        has(|f| f.year != 0),
        has(|f| f.imdb != 0),
    );
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    about.insert(name.into(), json!({ "made": date(secs / 86_400), "titles": lines.len(), "bytes": gz.len(), "sum": Sum::of(&gz).text() }));
    Ok(())
}

fn run() -> Res<()> {
    let mut args = std::env::args().skip(1);
    let folder = args.next().unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../title-database").into());
    let folder = Path::new(&folder);
    let only: Vec<String> = args.collect();
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let list = folder.join("files.json");
    let mut about: BTreeMap<String, Value> = std::fs::read(&list).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let agent = agent();
    let mut failed = vec![];
    let sources: [(&str, fn(&ureq::Agent) -> Res<Vec<(Found, Vec<String>)>>); 2] = [("wikidata", wikidata), ("tvmaze", tvmaze)];
    for (name, get) in sources {
        if !only.is_empty() && !only.iter().any(|o| o == name) {
            continue;
        }
        let t = Instant::now();
        println!("{name}:");
        // one source failing leaves its old file and still renews the other
        match get(&agent).and_then(|titles| write(folder, name, titles, &mut about)) {
            Ok(()) => println!("  done in {:.0} s", t.elapsed().as_secs_f64()),
            Err(e) => failed.push(e),
        }
    }
    std::fs::write(&list, serde_json::to_vec_pretty(&about).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
