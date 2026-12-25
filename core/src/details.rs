//! The year, country, language, genres and IMDb number of movies and series, looked up by name
//! in Wikidata (public-domain data, no key), for what the provider leaves out.
//!
//! No network here: [`query`] makes one question about up to [`BATCH`] names, the device sends
//! it to [`ENDPOINT`] (POST, form field `query`, asking for JSON), [`read_answer`] reads the
//! answer and [`pick`] chooses the right title among those that share a name. Countries,
//! languages and genres come out in the app's own words (`shared/words.json`).
//!
//! [`Book`] is what a device keeps between starts, one per provider: which titles were asked
//! about, what was found and their IMDb ratings. It says what to ask next and fills in a
//! catalogue. What the provider gives always stays; a wrong detail is worse than a missing
//! one, so a doubtful match is left out.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::art::is_arabic;
use crate::catalogue::Catalog;
use crate::ratings::{imdb_number, Rating};
use crate::tags::{add, key_of, norm, Title};
use crate::words::{words, Meaning};

/// Where the questions go.
pub const ENDPOINT: &str = "https://query.wikidata.org/sparql";
/// Names in one question.
pub const BATCH: usize = 100;

/// One title Wikidata knows under a name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// Wikidata's number: 47703 is Q47703
    #[serde(rename = "q")]
    pub item: u32,
    /// IMDb's number: 68646 is tt0068646; 0 when Wikidata has none (many Arabic series), and
    /// the title then has no rating
    #[serde(rename = "i", default, skip_serializing_if = "is_zero")]
    pub imdb: u32,
    #[serde(rename = "s", default, skip_serializing_if = "std::ops::Not::not")]
    pub series: bool,
    /// the first year it was shown, 0 when not known
    #[serde(rename = "y", default)]
    pub year: i32,
    #[serde(rename = "c", default, skip_serializing_if = "Vec::is_empty")]
    pub countries: Vec<String>,
    #[serde(rename = "l", default, skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    #[serde(rename = "g", default, skip_serializing_if = "Vec::is_empty")]
    pub genres: Vec<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// What Wikidata knows, by the name's key ([`key_of`]).
pub type Answers = HashMap<String, Vec<Found>>;

/// Words English titles write small, except at the start.
const SMALL: [&str; 19] = ["a", "an", "and", "as", "at", "but", "by", "for", "from", "in", "into", "nor", "of", "on", "or", "the", "to", "vs", "with"];

/// Wrestling, fights and matches: a new one every week, none of them a title to look up.
fn is_event(name: &str) -> bool {
    let n = format!(" {} ", norm(name));
    [" wwe ", " aew ", " ufc ", " ضد "].iter().any(|w| n.contains(w))
}

/// The names one provider's title goes by: itself without web codes and a date at its end, and
/// each half of a name in two scripts ("Shahmaran - شاهماران"). None for a sports event.
pub fn names_of(title: &str) -> Vec<String> {
    if is_event(title) {
        return vec![];
    }
    let t = title.replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\"").replace("''", "'").replace('\u{2019}', "'").replace('_', " ");
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = vec![t.clone()];
    // "Name 2019": the year may be the name's own ("Blade Runner 2049"), so both are asked
    if let Some((rest, y)) = t.rsplit_once(' ') {
        if y.len() == 4 && y.parse().is_ok_and(|y: i32| (1900..2100).contains(&y)) {
            add(&mut out, rest);
        }
    }
    let latin = |w: &str| w.chars().any(|c| c.is_alphabetic()) && !is_arabic(w);
    let words: Vec<&str> = t.split(' ').filter(|w| w.chars().any(|c| c.is_alphanumeric())).collect();
    if words.iter().any(|w| is_arabic(w)) && words.iter().any(|w| latin(w)) {
        for arabic in [false, true] {
            let half: Vec<&str> = words.iter().copied().filter(|w| if arabic { is_arabic(w) } else { latin(w) }).collect();
            add(&mut out, &half.join(" "));
        }
    }
    out
}

/// What Wikidata knows under any of a title's names, no title twice.
pub fn found_for(known: &Answers, title: &str) -> Vec<Found> {
    let mut out: Vec<Found> = vec![];
    for n in names_of(title) {
        for f in known.get(&key_of(&n)).into_iter().flatten() {
            if !out.iter().any(|x| x.item == f.item) {
                out.push(f.clone());
            }
        }
    }
    out
}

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

/// Reads the answer to [`query`]. `None` when it is not one (the service was busy): the names
/// are then asked again later, not taken as unknown.
pub fn read_answer(answer: &Value) -> Option<Answers> {
    let rows = answer.get("results")?.get("bindings")?.as_array()?;
    let mut order: Vec<&str> = vec![];
    let mut facts: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    for r in rows {
        let text = |k: &str| r.get(k).and_then(|v| v.get("value")).and_then(|v| v.as_str()).unwrap_or("");
        let f = text("f").rsplit('/').next().unwrap_or("");
        facts.entry(f).or_insert_with(|| {
            order.push(f);
            HashMap::new()
        }).insert(text("p"), text("vs"));
    }
    let mut out = Answers::new();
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
            imdb,
            series,
            year: text("year").split('|').filter_map(|y| y.parse().ok()).min().unwrap_or(0),
            languages: languages(&named("lang"), &countries),
            // an "animated film" or "anime television series" says its genre in its kind
            genres: genres(&format!("{}|{}", named("genre"), named("kind"))),
            countries,
        };
        for name in text("name").split('|') {
            let list = out.entry(key_of(name)).or_default();
            if !list.iter().any(|x| x.item == item) {
                list.push(f.clone());
            }
        }
    }
    Some(out)
}

/// Whether the kinds Wikidata gives ("film|animated film") are a series'; `None` for what is
/// neither a movie nor a series (an episode, a season, a video game).
fn is_series(kinds: &str) -> Option<bool> {
    let mut movie = false;
    for k in kinds.split('|').map(|k| k.to_lowercase()) {
        let has = |w: &str| k.contains(w);
        if has("episode") || has("season") || has("video game") || has("film series") || has("franchise") || has("character") {
            continue;
        }
        if has("series") || has("miniseries") || has("television program") || has("television show") || has("telenovela") || has("soap opera") || has("sitcom") {
            return Some(true);
        }
        movie |= has("film") || has("movie") || has("television special");
    }
    movie.then_some(false)
}

fn countries(field: &str) -> Vec<String> {
    let mut out = vec![];
    for c in field.split('|').filter(|c| !c.is_empty()) {
        // states of the past, and names the word file does not hold
        let name = match c {
            "United States" | "United States of America" => "USA",
            "United Kingdom" => "UK",
            "United Arab Emirates" => "UAE",
            "People's Republic of China" => "China",
            "Türkiye" => "Turkey",
            "State of Palestine" => "Palestine",
            "United Arab Republic" => "Egypt",
            "West Germany" | "German Democratic Republic" | "East Germany" | "Nazi Germany" => "Germany",
            "Kingdom of the Netherlands" => "Netherlands",
            "Czechia" => "Czech Republic",
            "Bosnia and Herzegovina" => "Bosnia",
            "British Raj" | "Dominion of India" => "India",
            "Kingdom of Italy" => "Italy",
            c => c,
        };
        if words().is_country(name) {
            add(&mut out, name);
            continue;
        }
        if let Some((Meaning::Country(n), _)) = words().lookup(&norm(name)).iter().find(|(m, _)| matches!(m, Meaning::Country(_))) {
            add(&mut out, n);
        }
    }
    out
}

const ARAB: [&str; 18] = [
    "Egypt", "Saudi Arabia", "UAE", "Kuwait", "Qatar", "Bahrain", "Oman", "Yemen", "Iraq", "Syria", "Lebanon", "Jordan", "Palestine", "Sudan", "Libya", "Tunisia", "Algeria",
    "Morocco",
];

/// The original language. Wikidata also lists languages only heard in a title (Inception:
/// Japanese, French, English), in no order: of several, those spoken in its countries.
fn languages(field: &str, countries: &[String]) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for l in field.split('|').filter(|l| !l.is_empty()) {
        let low = l.to_lowercase();
        let name = if low.contains("arabic") {
            "Arabic"
        } else if low.contains("english") {
            "English"
        } else if low.contains("chinese") || low.contains("mandarin") || low.contains("cantonese") {
            "Chinese"
        } else if low.contains("persian") {
            "Persian"
        } else if low.contains("kurdish") {
            "Kurdish"
        } else if low.contains("sign language") || low == "silent film" || low == "no linguistic content" {
            continue;
        } else {
            l
        };
        add(&mut all, name);
    }
    if all.len() < 2 {
        return all;
    }
    let of = |l: &str| -> bool {
        let any = |cs: &[&str]| countries.iter().any(|c| cs.contains(&c.as_str()));
        match l {
            "Arabic" => any(&ARAB),
            "English" => any(&["USA", "UK", "Canada", "Australia", "Ireland"]),
            "Korean" => any(&["South Korea"]),
            "French" => any(&["France", "Belgium"]),
            "German" => any(&["Germany", "Austria"]),
            "Spanish" => any(&["Spain", "Mexico", "Argentina", "Chile", "Colombia", "Peru", "Ecuador", "Uruguay", "Bolivia"]),
            "Portuguese" => any(&["Portugal", "Brazil"]),
            "Chinese" => any(&["China", "Hong Kong"]),
            l => words().lookup(&norm(l)).iter().any(|(m, _)| matches!(m, Meaning::Language { country: Some(c), .. } if countries.contains(c))),
        }
    };
    let spoken: Vec<String> = all.iter().filter(|l| of(l)).cloned().collect();
    // none of them: it cannot be told which is the main one
    if spoken.is_empty() && all.len() > 2 { vec![] } else if spoken.is_empty() { all } else { spoken }
}

/// "crime film|science fiction film" -> Crime, Sci-fi.
fn genres(field: &str) -> Vec<String> {
    let plain: Vec<String> = field
        .split('|')
        .map(|g| {
            // what it is is not its genre: "television" and "film" are words of the word file
            let g = g.to_lowercase().replace("children's", "kids");
            g.split(' ').filter(|w| !matches!(*w, "film" | "films" | "movie" | "television" | "tv" | "series" | "show" | "program")).collect::<Vec<_>>().join(" ")
        })
        .filter(|g| !g.is_empty())
        .collect();
    let mut out = words().genres_in_field(&plain.join("|"));
    out.retain(|g| !matches!(g.as_str(), "TV show" | "Movies" | "Radio" | "News"));
    // Wikidata often gives every shade of a genre: the first ones are enough
    out.truncate(4);
    out
}

/// What is known of a provider's entry before looking it up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub series: bool,
    pub year: Option<i32>,
    /// the name is in Arabic letters
    pub arabic: bool,
    /// the name is given in two scripts ("Kağıt Ev - بيت من ورق"): one half alone can be
    /// another title's name, so more must agree
    pub two_scripts: bool,
    /// the languages the provider gives (not the guessed ones)
    pub languages: Vec<String>,
}

impl Entry {
    pub fn of(t: &Title, series: bool) -> Entry {
        let latin = t.title.chars().any(|c| c.is_alphabetic() && !is_arabic(c.encode_utf8(&mut [0; 4])));
        let arabic = is_arabic(&t.title);
        Entry {
            series,
            year: t.tags.year.first().and_then(|y| y.parse().ok()),
            arabic,
            two_scripts: arabic && latin,
            languages: if t.language_guessed { vec![] } else { t.tags.language.clone() },
        }
    }

    /// Whether a found title's language goes against the provider's.
    fn contradicts(&self, f: &Found) -> bool {
        // "Asian" is any of several, and the provider calls every Indian film Hindi
        let open = |l: &String| l == "Asian" || (l == "Hindi" && f.countries.iter().any(|c| c == "India"));
        !self.languages.is_empty() && !f.languages.is_empty() && !self.languages.iter().any(|l| open(l) || f.languages.contains(l))
    }
}

/// Of several titles of one name, the best known is taken when it has this many times the
/// votes of the next ...
const CLEAR_TIMES: u64 = 10;
/// ... and at least this many.
const CLEAR_VOTES: u32 = 10_000;

/// The titles an entry can mean among those that share its name: none, one (that is the
/// match), or several, of which only [`best_known`] can tell. A movie must be from the
/// entry's year or the one beside it; a series may have started earlier (the provider gives
/// the year of a later season). Under an Arabic name an Arabic work comes before a foreign
/// one whose translated name is the same.
pub fn candidates<'a>(found: &'a [Found], e: &Entry) -> Vec<&'a Found> {
    let mut same: Vec<&Found> = found.iter().filter(|f| f.series == e.series).collect();
    if e.two_scripts {
        same.retain(|f| !e.contradicts(f));
    }
    let dated = |keep: &dyn Fn(i32) -> bool| -> Vec<&'a Found> { same.iter().copied().filter(|f| f.year != 0 && keep(f.year)).collect() };
    let mut list = match e.year {
        Some(y) => {
            let mut l = dated(&|x| (x - y).abs() <= 1);
            if l.is_empty() && !e.two_scripts {
                if e.series {
                    l = dated(&|x| x < y);
                }
                l.extend(same.iter().copied().filter(|f| f.year == 0));
            }
            l
        }
        None if e.two_scripts => vec![],
        None => same,
    };
    let home = |f: &Found| f.languages.iter().any(|l| l == "Arabic") || f.countries.iter().any(|c| ARAB.contains(&c.as_str()));
    if e.arabic && list.iter().any(|f| home(f)) {
        list.retain(|f| home(f));
    }
    list
}

/// The one far better known than the others, if there is one. `votes`: how many people rated
/// an IMDb number.
pub fn best_known<'a>(list: &[&'a Found], votes: impl Fn(u32) -> u32) -> Option<&'a Found> {
    let mut v: Vec<(u32, &Found)> = list.iter().map(|f| (if f.imdb == 0 { 0 } else { votes(f.imdb) }, *f)).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    let (first, next) = (v.first()?, v.get(1).map_or(0, |x| x.0));
    (first.0 >= CLEAR_VOTES && first.0 as u64 >= next as u64 * CLEAR_TIMES).then_some(first.1)
}

/// The title an entry means, or `None` when there is none or it is doubtful.
pub fn pick<'a>(found: &'a [Found], e: &Entry, votes: impl Fn(u32) -> u32) -> Option<&'a Found> {
    match candidates(found, e)[..] {
        [] => None,
        [one] => Some(one),
        ref several => best_known(several, votes),
    }
}

// ---------------------------------------------------------------- what a device keeps

/// A title not found is asked about again after this long.
const AGAIN_AFTER: i64 = 30 * 86_400;
/// IMDb's ratings file is fetched again after this long.
const RATINGS_AFTER: i64 = 7 * 86_400;
/// Titles of one name kept until the ratings tell which is meant.
const WAITING_MAX: usize = 40;

const FORMAT: &str = "IPTViewer details";
const VERSION: i64 = 1;

/// One title asked about.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Line {
    /// when it was asked about (Unix seconds)
    #[serde(rename = "t")]
    at: i64,
    #[serde(rename = "f", default, skip_serializing_if = "Option::is_none")]
    found: Option<Found>,
    #[serde(rename = "r", default, skip_serializing_if = "Option::is_none")]
    rating: Option<Rating>,
    /// several share the name: the ratings decide
    #[serde(rename = "w", default, skip_serializing_if = "Vec::is_empty")]
    waiting: Vec<Found>,
}

/// One question to send, and the titles it is about.
#[derive(Clone, Debug, Default)]
pub struct Question {
    /// the SPARQL text
    pub query: String,
    titles: Vec<(String, String, Entry)>,
}

/// What a device knows about one provider's titles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Book {
    format: String,
    version: i64,
    /// when the ratings were read (Unix seconds), 0 before the first time
    #[serde(default)]
    ratings_at: i64,
    #[serde(default)]
    titles: HashMap<String, Line>,
}

fn line_key(t: &Title, series: bool) -> String {
    format!("{}:{}", if series { "series" } else { "movie" }, t.key)
}

impl Book {
    /// The saved text; anything else counts as an empty book.
    pub fn from_text(text: &str) -> Book {
        serde_json::from_str::<Book>(text).ok().filter(|b| b.format == FORMAT && b.version == VERSION).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        let head = serde_json::json!({ "format": FORMAT, "version": VERSION, "ratings_at": self.ratings_at }).to_string();
        // written around the titles, which are not copied first (they are a few megabytes)
        let titles = serde_json::to_string(&self.titles).unwrap_or_else(|_| "{}".into());
        format!("{},\"titles\":{titles}}}", &head[..head.len() - 1])
    }

    /// The next question about this catalogue; `None` when every title was asked about.
    pub fn next(&mut self, cat: &Catalog, now: i64) -> Option<Question> {
        let mut q = Question::default();
        'all: for (list, series) in [(&cat.movies, false), (&cat.series, true)] {
            for t in list {
                let key = line_key(t, series);
                if self.titles.get(&key).is_some_and(|l| l.found.is_some() || !l.waiting.is_empty() || now - l.at < AGAIN_AFTER) {
                    continue;
                }
                if names_of(&t.title).is_empty() {
                    // a sports event: never asked about
                    self.titles.insert(key, Line { at: now, ..Default::default() });
                    continue;
                }
                q.titles.push((key, t.title.clone(), Entry::of(t, series)));
                if q.titles.len() == BATCH {
                    break 'all;
                }
            }
        }
        if q.titles.is_empty() {
            return None;
        }
        q.query = query(&q.titles.iter().map(|t| t.1.as_str()).collect::<Vec<_>>());
        Some(q)
    }

    /// Takes the answer to a question in. False when it is not one: ask again later.
    pub fn read(&mut self, q: &Question, answer: &str, now: i64) -> bool {
        let Some(known) = serde_json::from_str(answer).ok().and_then(|v| read_answer(&v)) else { return false };
        for (key, title, entry) in &q.titles {
            let found = found_for(&known, title);
            let mut l = Line { at: now, ..Default::default() };
            match candidates(&found, entry)[..] {
                [] => {}
                [one] => l.found = Some(one.clone()),
                ref several => l.waiting = several.iter().take(WAITING_MAX).map(|f| (*f).clone()).collect(),
            }
            self.titles.insert(key.clone(), l);
        }
        true
    }

    /// The IMDb numbers to read from the ratings file, when it is time to fetch it.
    pub fn ratings_wanted(&self, now: i64) -> Option<Vec<u32>> {
        if now - self.ratings_at < RATINGS_AFTER {
            return None;
        }
        let v: Vec<u32> = self.titles.values().flat_map(|l| l.found.iter().chain(&l.waiting)).map(|f| f.imdb).filter(|n| *n != 0).collect();
        (!v.is_empty()).then_some(v)
    }

    /// Takes the ratings read (sorted by IMDb number), and settles which title is meant where
    /// several share a name.
    pub fn take_ratings(&mut self, ratings: &[(u32, Rating)], now: i64) {
        let of = |n: u32| ratings.binary_search_by_key(&n, |r| r.0).ok().map(|i| ratings[i].1);
        for l in self.titles.values_mut() {
            if !l.waiting.is_empty() {
                l.found = best_known(&l.waiting.iter().collect::<Vec<_>>(), |n| of(n).map_or(0, |r| r.votes)).cloned();
                l.waiting = vec![];
            }
            l.rating = l.found.as_ref().filter(|f| f.imdb != 0).and_then(|f| of(f.imdb));
        }
        self.ratings_at = now;
    }

    /// A title's IMDb rating.
    pub fn rating(&self, t: &Title, series: bool) -> Option<Rating> {
        self.titles.get(&line_key(t, series))?.rating
    }

    /// Puts the IMDb ratings on the titles and fills in what the provider left out: the empty
    /// fields, and a language that was only a guess. The titles' keys stay, so watch positions and lists do too.
    pub fn fill(&self, cat: &mut Catalog) {
        for (list, series) in [(&mut cat.movies, false), (&mut cat.series, true)] {
            for t in list {
                let Some(l) = self.titles.get(&line_key(t, series)) else { continue };
                t.imdb = l.rating;
                let Some(f) = l.found.as_ref() else { continue };
                if t.tags.year.is_empty() && f.year != 0 {
                    t.tags.year = vec![f.year.to_string()];
                }
                if t.tags.country.is_empty() {
                    t.tags.country = f.countries.clone();
                }
                if t.tags.genre.is_empty() {
                    t.tags.genre = f.genres.clone();
                }
                if !f.languages.is_empty() && (t.language_guessed || t.tags.language.is_empty()) {
                    t.tags.language = f.languages.clone();
                    t.language_guessed = false;
                }
            }
        }
    }

    /// How many titles were asked about, and how many were found.
    pub fn counts(&self) -> (usize, usize) {
        (self.titles.len(), self.titles.values().filter(|l| l.found.is_some()).count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(name: &str, imdb: &str, year: &str, kind: &str, country: &str, lang: &str, genre: &str) -> Vec<Value> {
        let v = |s: &str| json!({ "value": s });
        // the made-up item has the IMDb number's digits, or the name's length when it has none
        let item = format!("http://www.wikidata.org/entity/Q{}", imdb.get(2..).unwrap_or(&name.len().to_string()));
        // each thing's made-up number is made from its name
        let q = |x: &str| format!("Q9{}", x.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)));
        let line = |f: &str, p: &str, x: &str| json!({ "f": v(f), "p": v(p), "vs": v(x) });
        let mut out: Vec<Value> = [("name", name), ("imdb", imdb), ("year", year)].iter().filter(|(_, x)| !x.is_empty()).map(|(p, x)| line(&item, p, x)).collect();
        for (p, xs) in [("kind", kind), ("country", country), ("lang", lang), ("genre", genre)] {
            let xs: Vec<&str> = xs.split('|').filter(|x| !x.is_empty()).collect();
            if !xs.is_empty() {
                out.push(line(&item, p, &xs.iter().map(|x| q(x)).collect::<Vec<_>>().join("|")));
                out.extend(xs.iter().map(|x| line(&format!("http://www.wikidata.org/entity/{}", q(x)), "label", x)));
            }
        }
        out
    }

    #[test]
    fn question_asks_each_spelling() {
        let q = query(&["Lord Of The \"Rings\" & Co", "الفيل الأزرق"]);
        assert!(q.contains(r#""Lord of the \"Rings\" & Co"@en"#));
        assert!(q.contains(r#""Lord of the \"Rings\" and Co"@mul"#));
        assert!(q.contains("\"الفيل الأزرق\"@ar \"الفيل الأزرق\"@arz"));
        assert!(!q.contains("\"الفيل الأزرق\"@en"));
        for (given, full) in [("عسل اسود", "عسل أسود"), ("اللمبى", "اللمبي"), ("الايدى الناعمه", "الأيدي الناعمة"), ("اشاعة حب", "إشاعة حب")] {
            assert!(spellings(given).contains(&full.to_string()), "{given}");
            assert_eq!(key_of(given), key_of(full), "the answer finds its way back");
        }
        assert!(spellings("احمد ابو علي في الاسكندرية الى اخر الايام").len() <= ARABIC_MAX);
        assert!(spellings("LORD OF WAR").contains(&"Lord of War".to_string()));
        assert_eq!(spellings("Alien: The Return"), ["Alien: The Return"], "a capital after a colon stays");
    }

    #[test]
    fn names_without_what_is_not_theirs() {
        assert_eq!(names_of("Remarriage &amp; Desires"), ["Remarriage & Desires"]);
        assert_eq!(names_of("You''re My Brother"), ["You're My Brother"]);
        assert_eq!(names_of("Follow Me 2019"), ["Follow Me 2019", "Follow Me"]);
        assert_eq!(names_of("Shahmaran - شاهماران"), ["Shahmaran - شاهماران", "Shahmaran", "شاهماران"]);
        assert_eq!(names_of("الفيل الأزرق"), ["الفيل الأزرق"]);
        assert!(names_of("WWE Monday Night Raw 2025 09 01").is_empty());
        assert!(names_of("المغرب ضد فرنسا").is_empty());
        let known = Answers::from([(key_of("Follow Me"), vec![Found { item: 7, ..Default::default() }])]);
        assert_eq!(found_for(&known, "Follow Me 2019").len(), 1);
    }

    #[test]
    fn answer_in_the_apps_words() {
        let rows = [
            row("Made Up", "tt0000012", "2011|2010", "film", "United States|United Kingdom", "Japanese|French|English", "science fiction film|heist film|drama film"),
            row("Made Up", "tt0000013", "2012", "television series episode", "", "", ""),
            row("فيلم", "tt0000014", "1965", "film", "United Arab Republic", "Egyptian Arabic", "drama film"),
            row("Show", "tt0000015", "", "anime television series", "Japan", "Japanese", ""),
            row("Other", "nm0000016", "2010", "film", "", "", ""),
            row("No Rating", "", "2015", "television series", "Egypt", "", "drama television series"),
        ];
        let a = json!({ "results": { "bindings": rows.concat() } });
        let r = read_answer(&a).unwrap();
        assert_eq!(r.len(), 4, "no episodes, no people");
        let none = &r[&key_of("No Rating")][0];
        assert_eq!((none.imdb, none.item, none.year), (0, 9, 2015), "kept without an IMDb number");
        assert_eq!(
            r[&key_of("Made Up")],
            [Found { item: 12, imdb: 12, series: false, year: 2010, countries: vec!["USA".into(), "UK".into()], languages: vec!["English".into()], genres: vec!["Sci-fi".into(), "Drama".into()] }]
        );
        assert_eq!((r[&key_of("فيلم")][0].countries.clone(), r[&key_of("فيلم")][0].languages.clone()), (vec!["Egypt".to_string()], vec!["Arabic".to_string()]));
        let show = &r[&key_of("Show")][0];
        assert!(show.series && show.year == 0);
        assert_eq!(show.genres, ["Anime"]);
        assert!(read_answer(&json!({ "error": "busy" })).is_none());
    }

    fn f(imdb: u32, series: bool, year: i32) -> Found {
        Found { item: imdb, imdb, series, year, ..Default::default() }
    }

    #[test]
    fn picks_only_what_is_sure() {
        let l = [f(1, false, 2010), f(2, false, 2013), f(3, true, 2008), f(4, true, 2019)];
        let few = |n: u32| if n == 1 { 100 } else { 5 };
        let many = |n: u32| if n == 1 { 200_000 } else { 9_000 };
        let got = |e: &Entry, votes: &dyn Fn(u32) -> u32| pick(&l, e, votes).map(|f| f.imdb);
        let movie = |year| Entry { year, ..Default::default() };
        let show = |year| Entry { series: true, year, ..Default::default() };
        assert_eq!(got(&movie(Some(2014)), &few), Some(2), "the year agrees");
        assert_eq!(got(&movie(Some(1990)), &many), None, "another film of that name");
        assert_eq!(got(&movie(None), &few), None, "too few votes to tell");
        assert_eq!(got(&movie(None), &many), Some(1), "far better known");
        assert_eq!(got(&movie(None), &|n| if n == 1 { 200_000 } else { 30_000 }), None, "the other is known too");
        assert_eq!(got(&show(Some(2012)), &few), Some(3), "a later season");
        assert_eq!(got(&show(Some(2000)), &many), None);
        assert_eq!(pick(&l[..1], &movie(None), few).map(|f| f.imdb), Some(1), "the only one");
        // an Arabic name: the Arabic film
        let two = [f(1, false, 1999), Found { countries: vec!["Egypt".into()], ..f(9, false, 2007) }];
        assert_eq!(pick(&two, &Entry { arabic: true, ..Default::default() }, many).map(|f| f.imdb), Some(9));
        // a name in two scripts: the year must agree, and the language not be another
        let turkish = |year| Entry { series: true, year, arabic: true, two_scripts: true, languages: vec!["Turkish".into()] };
        let l = [Found { languages: vec!["English".into()], ..f(5, true, 2013) }];
        assert_eq!(pick(&l, &turkish(Some(2021)), few), None);
        assert_eq!(pick(&l, &turkish(None), few), None);
        assert_eq!(pick(&l, &turkish(Some(2013)), few), None);
        assert!(pick(&[Found { languages: vec!["Turkish".into()], ..f(6, true, 2021) }], &turkish(Some(2021)), few).is_some());
    }

    #[test]
    fn book_asks_keeps_and_fills() {
        let title = |name: &str| Title { key: key_of(name), title: name.into(), language_guessed: true, tags: crate::Tags { language: vec!["English".into()], ..Default::default() }, ..Default::default() };
        let mut own = title("Own Details");
        own.language_guessed = false;
        own.tags.year = vec!["2010".into()];
        own.tags.genre = vec!["Comedy".into()];
        let mut cat = Catalog { movies: vec![title("Le Film"), own, title("Shared Name"), title("Nobody Knows"), title("WWE Raw 2025")], series: vec![title("Show")], ..Default::default() };
        let mut book = Book::default();
        let q = book.next(&cat, 1000).unwrap();
        assert_eq!(q.titles.len(), 5, "the wrestling is not asked about");
        assert!(!book.read(&q, "<html>busy</html>", 1000));
        assert!(book.next(&cat, 1000).is_some(), "asked again");
        let rows = [
            row("Le Film", "tt0000011", "2001", "film", "France", "French", "drama film"),
            row("Own Details", "tt0000012", "2011", "film", "Spain", "Spanish", "drama film"),
            row("Shared Name", "tt0000013", "1990", "film", "Italy", "", ""),
            row("Shared Name", "tt0000014", "2004", "film", "Japan", "", ""),
            row("Show", "", "2015", "television series", "Egypt", "Arabic", "drama television series"),
        ];
        assert!(book.read(&q, &json!({ "results": { "bindings": rows.concat() } }).to_string(), 1000));
        assert!(book.next(&cat, 2000).is_none(), "nothing is left to ask");
        let mut wanted = book.ratings_wanted(RATINGS_AFTER + 1).unwrap();
        wanted.sort();
        assert_eq!(wanted, [11, 12, 13, 14]);
        let r = |tenths, votes| Rating { tenths, votes };
        book.take_ratings(&[(11, r(75, 900)), (13, r(60, 12)), (14, r(81, 50_000))], RATINGS_AFTER + 1);
        assert!(book.ratings_wanted(RATINGS_AFTER + 2).is_none());

        let mut book = Book::from_text(&book.to_text());
        assert_eq!(book.counts(), (6, 4));
        book.fill(&mut cat);
        let m = |i: usize| &cat.movies[i];
        assert_eq!((m(0).tags.year[0].as_str(), m(0).tags.language[0].as_str(), m(0).tags.genre[0].as_str()), ("2001", "French", "Drama"));
        assert_eq!((m(1).tags.year[0].as_str(), m(1).tags.language[0].as_str(), m(1).tags.genre[0].as_str()), ("2010", "English", "Comedy"), "the provider's own stay");
        assert_eq!(m(1).tags.country, ["Spain"]);
        assert_eq!(m(2).tags.country, ["Japan"], "the far better known");
        assert!(m(3).tags.year.is_empty());
        assert_eq!(cat.series[0].tags.country, ["Egypt"]);
        assert_eq!((book.rating(m(0), false), book.rating(m(1), false), book.rating(&cat.series[0], true)), (Some(r(75, 900)), None, None));
        // a month later only what was not found is asked again
        let q = book.next(&cat, 1001 + AGAIN_AFTER).unwrap();
        assert_eq!(q.titles.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["Nobody Knows"]);
        assert_eq!(Book::from_text("{}"), Book::default());
    }
}
