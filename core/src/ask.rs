//! Questions about single titles, for what the provider added after the packaged database
//! (`files.rs`) was made: Wikidata is asked about up to [`BATCH`] names at once, and TVmaze
//! about a series Wikidata does not know.
//!
//! No network here: [`query`] is the text of a question, which the device sends to
//! [`WIKIDATA`] (POST, form field `query`, asking for JSON); [`tvmaze_url`] is the other's
//! address. The answers come out as the database's own titles, with their names.

use std::collections::HashMap;

use serde_json::Value;

use crate::art::is_arabic;
use crate::details::{countries, genres, is_series, languages, names_of, Found};
use crate::ratings::imdb_number;
use crate::tags::add;

pub use crate::art::tvmaze_url;

pub const WIKIDATA: &str = "https://query.wikidata.org/sparql";
pub const TVMAZE: &str = "https://api.tvmaze.com";
/// Titles in one question to Wikidata.
pub const BATCH: usize = 100;

/// Words English titles write small, except at the start.
const SMALL: [&str; 19] = ["a", "an", "and", "as", "at", "but", "by", "for", "from", "in", "into", "nor", "of", "on", "or", "the", "to", "vs", "with"];

/// Spellings of one Arabic name asked for at most.
const ARABIC_MAX: usize = 24;

/// The ways an Arabic word may be written in full: providers drop the hamza and mix the final
/// letters ("اسود" for "أسود", "اللمبى" for "اللمبي", "الناعمه" for "الناعمة").
fn arabic_word(word: &str) -> Vec<String> {
    let mut out = vec![word.to_string()];
    let cut = |w: &str| w.chars().take(w.chars().count() - 1).collect::<String>();
    let end = match word.chars().last() {
        Some('ى') => Some('ي'),
        Some('ي') => Some('ى'),
        Some('ه') if word.chars().count() > 3 => Some('ة'),
        _ => None,
    };
    if let Some(e) = end {
        out.push(format!("{}{e}", cut(word)));
    }
    for w in out.clone() {
        let (start, rest) = match (w.strip_prefix("الا"), w.strip_prefix('ا')) {
            (Some(r), _) if r.chars().count() > 1 => ("ال", r),
            (None, Some(r)) if !r.starts_with('ل') => ("", r),
            _ => continue,
        };
        out.extend(['أ', 'إ'].map(|h| format!("{start}{h}{rest}")));
    }
    out
}

fn arabic_spellings(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for w in name.split(' ') {
        let ways = arabic_word(w);
        // a long name: the later words stay as they are written
        let ways = if out.len() * ways.len() > ARABIC_MAX { &ways[..1] } else { &ways[..] };
        out = out.iter().flat_map(|o| ways.iter().map(move |w| if o.is_empty() { w.clone() } else { format!("{o} {w}") })).collect();
    }
    out
}

/// The spellings asked for one name. Wikidata compares letter by letter, and the provider's
/// names are often all capitals or have a capital on every word.
fn spellings(name: &str) -> Vec<String> {
    if is_arabic(name) {
        return arabic_spellings(name);
    }
    // all capitals: a capital on each word instead, as names are written
    let shouted = name.chars().filter(|c| c.is_alphabetic()).count() > 4 && !name.chars().any(char::is_lowercase);
    let name = &if shouted {
        let word = |w: &str| w.chars().enumerate().map(|(i, c)| if i == 0 { c.to_string() } else { c.to_lowercase().to_string() }).collect::<String>();
        name.split(' ').map(word).collect::<Vec<_>>().join(" ")
    } else {
        name.to_string()
    };
    let mut out = vec![name.to_string()];
    let mut after_break = true;
    let small: Vec<String> = name
        .split(' ')
        .map(|w| {
            let low = w.to_lowercase();
            let s = if !after_break && SMALL.contains(&low.as_str()) { low } else { w.to_string() };
            after_break = w.ends_with(':') || w == "-";
            s
        })
        .collect();
    add(&mut out, &small.join(" "));
    for v in out.clone() {
        if v.contains(" & ") {
            add(&mut out, &v.replace(" & ", " and "));
        }
    }
    out
}

/// The languages whose names are compared with a name in this script.
fn name_languages(name: &str) -> &'static [&'static str] {
    // "mul" is Wikidata's name for all languages; "arz" is Egyptian Arabic
    if is_arabic(name) { &["ar", "arz"] } else { &["en", "mul", "fr", "tr", "es", "de", "it"] }
}

fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The question about these titles: every work that has one of their names as its name or as
/// another name.
pub fn query<S: AsRef<str>>(titles: &[S]) -> String {
    let mut values = String::new();
    for n in titles.iter().flat_map(|t| names_of(t.as_ref())) {
        for s in spellings(&n) {
            for l in name_languages(&s) {
                values.push_str(&quoted(&s));
                values.push('@');
                values.push_str(l);
                values.push(' ');
            }
        }
    }
    // One row per title and kind of fact, with Wikidata's numbers for countries and the like,
    // and each number's English name once. (Asking for the names title by title, or for every
    // fact in one row, takes the service 18 s and more for a hundred famous names; this 4 s.)
    format!(
        "SELECT ?f ?p (GROUP_CONCAT(DISTINCT ?v;separator=\"|\") AS ?vs) \
         WITH {{ SELECT DISTINCT ?f ?name WHERE {{ VALUES ?name {{ {values}}} ?f rdfs:label|skos:altLabel ?name. \
         FILTER(EXISTS {{ ?f wdt:P345 [] }} || EXISTS {{ ?f wdt:P495 [] }}) }} }} AS %titles \
         WITH {{ SELECT ?f ?p ?x WHERE {{ INCLUDE %titles \
         VALUES (?w ?p) {{ (wdt:P31 \"kind\") (wdt:P495 \"country\") (wdt:P364 \"lang\") (wdt:P136 \"genre\") }} ?f ?w ?x }} }} AS %facts \
         WITH {{ SELECT DISTINCT ?x WHERE {{ INCLUDE %facts }} }} AS %things \
         WHERE {{ {{ INCLUDE %titles BIND(\"name\" AS ?p) BIND(STR(?name) AS ?v) }} \
         UNION {{ INCLUDE %titles ?f wdt:P345 ?v BIND(\"imdb\" AS ?p) }} \
         UNION {{ INCLUDE %titles ?f wdt:P577|wdt:P580 ?d BIND(STR(YEAR(?d)) AS ?v) BIND(\"year\" AS ?p) }} \
         UNION {{ INCLUDE %facts BIND(STRAFTER(STR(?x),\"entity/\") AS ?v) }} \
         UNION {{ INCLUDE %things ?x rdfs:label ?v FILTER(LANG(?v)=\"en\") BIND(?x AS ?f) BIND(\"label\" AS ?p) }} \
         }} GROUP BY ?f ?p"
    )
}

/// Reads the answer to [`query`]. `None` when it is not one (the service was busy): the titles
/// are then asked about again later, not taken as unknown.
pub fn read_wikidata(answer: &Value) -> Option<Vec<(Found, Vec<String>)>> {
    let rows = answer.get("results")?.get("bindings")?.as_array()?;
    let mut order: Vec<&str> = vec![];
    let mut facts: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    for r in rows {
        let text = |k: &str| r.get(k).and_then(|v| v.get("value")).and_then(|v| v.as_str()).unwrap_or("");
        let f = text("f").rsplit('/').next().unwrap_or("");
        facts
            .entry(f)
            .or_insert_with(|| {
                order.push(f);
                HashMap::new()
            })
            .insert(text("p"), text("vs"));
    }
    let mut out = vec![];
    for f in order {
        let text = |k: &str| facts[f].get(k).copied().unwrap_or("");
        // "Q30|Q145" -> "United States|United Kingdom"
        let named = |k: &str| text(k).split('|').filter_map(|q| facts.get(q)?.get("label").copied()).collect::<Vec<_>>().join("|");
        if text("name").is_empty() {
            continue;
        }
        let Some(item) = f.strip_prefix('Q').and_then(|q| q.parse().ok()) else { continue };
        let imdb = match text("imdb").split('|').next().unwrap_or("") {
            "" => 0,
            // a person's or a company's number: not a title
            id => match imdb_number(id) {
                Some(n) => n,
                None => continue,
            },
        };
        let Some(series) = is_series(&named("kind")) else { continue };
        let countries = countries(&named("country"));
        let f = Found {
            item,
            tvmaze: 0,
            imdb,
            series,
            year: text("year").split('|').filter_map(|y| y.parse().ok()).min().unwrap_or(0),
            languages: languages(&named("lang"), &countries),
            // an "animated film" or "anime television series" says its genre in its kind
            genres: genres(&format!("{}|{}", named("genre"), named("kind"))),
            countries,
        };
        out.push((f, text("name").split('|').map(String::from).collect()));
    }
    Some(out)
}

/// Reads TVmaze's answer about one name: every series it offers.
pub fn read_tvmaze(answer: &Value) -> Option<Vec<(Found, Vec<String>)>> {
    Some(answer.as_array()?.iter().filter_map(|x| tvmaze_show(&x["show"])).collect())
}

/// One series as TVmaze describes it.
pub fn tvmaze_show(s: &Value) -> Option<(Found, Vec<String>)> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let name = text(&s["name"]);
    let country = ["network", "webChannel"].iter().map(|k| text(&s[*k]["country"]["name"])).find(|c| !c.is_empty()).unwrap_or_default();
    let mut kinds: Vec<String> = s["genres"].as_array().into_iter().flatten().map(text).collect();
    // "Scripted" says nothing; "Reality", "Talk Show" or "Animation" do
    kinds.push(text(&s["type"]));
    let countries = countries(&country);
    let f = Found {
        item: 0,
        tvmaze: s["id"].as_u64()? as u32,
        imdb: s["externals"]["imdb"].as_str().and_then(imdb_number).unwrap_or(0),
        series: true,
        year: s["premiered"].as_str().and_then(|d| d.get(..4)?.parse().ok()).unwrap_or(0),
        languages: languages(&text(&s["language"]), &countries),
        genres: genres(&kinds.join("|")),
        countries,
    };
    (!name.is_empty()).then(|| (f, vec![name]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_question_holds_the_names_as_they_may_be_written() {
        let q = query(&["LORD OF THE RINGS", "اسود", "Say \"Hi\""]);
        for n in ["\"Lord of the Rings\"@en", "\"أسود\"@ar", "\"Say \\\"Hi\\\"\"@en"] {
            assert!(q.contains(n), "{n} is not in {q}");
        }
        assert!(query(&["A & B"]).contains("\"A and B\"@en"));
    }

    #[test]
    fn answers_become_the_databases_titles() {
        let row = |f: &str, p: &str, vs: &str| json!({ "f": { "value": format!("http://www.wikidata.org/entity/{f}") }, "p": { "value": p }, "vs": { "value": vs } });
        let a = json!({ "results": { "bindings": [
            row("Q5", "name", "Made Up|Made-Up"), row("Q5", "imdb", "tt0000077"), row("Q5", "year", "2027|2026"), row("Q5", "kind", "Q11424"), row("Q5", "country", "Q79"), row("Q5", "genre", "Q1"),
            row("Q6", "name", "Made Up"), row("Q6", "kind", "Q9"),
            row("Q11424", "label", "film"), row("Q79", "label", "Egypt"), row("Q1", "label", "comedy film"), row("Q9", "label", "video game")
        ] } });
        let got = read_wikidata(&a).unwrap();
        assert_eq!(got.len(), 1, "a game is no title");
        let (f, names) = &got[0];
        assert_eq!((f.item, f.imdb, f.year, f.series, f.countries.concat(), f.genres.concat()), (5, 77, 2026, false, "Egypt".into(), "Comedy".into()));
        assert_eq!(names, &["Made Up", "Made-Up"]);
        assert!(read_wikidata(&json!({ "error": "busy" })).is_none() && read_tvmaze(&json!({ "status": 429 })).is_none());
        let s = json!([{ "show": { "id": 3, "name": "Show", "premiered": "2026-05-01", "language": "Arabic", "genres": ["Drama"], "type": "Scripted", "externals": { "imdb": "tt0000088" } } }]);
        let got = read_tvmaze(&s).unwrap();
        assert_eq!((got[0].0.tvmaze, got[0].0.imdb, got[0].0.year, got[0].0.series, got[0].1.clone()), (3, 88, 2026, true, vec!["Show".to_string()]));
    }
}
