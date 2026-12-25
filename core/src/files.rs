//! The title database packed inside every app: two files with every movie and series Wikidata
//! and TVmaze know, made by `tools/details-files.rs` before a release. A device looks its
//! titles up in them itself.
//!
//! A file is a gzip of text. Its first line is [`HEAD`], then one line per title, and the last
//! line says how many there were, so that a file cut short is never taken for a whole one. A
//! title's line holds, split by tabs:
//!
//! `names  m|s  number  IMDb number  year  countries  languages  genres`
//!
//! Names are keys ([`key_of`]); names, countries, languages and genres are split by `|` and
//! already in the app's own words. Beside the files, `files.json` says when each was made and
//! its checksum, by which a device sees that a new version of the app brought new ones.
//!
//! [`Scan`] looks a catalogue's titles up as the files are read, in pieces. A name is also found
//! when it is written a little differently ([`forms_of`], and the slips [`Scan`] knows), but
//! only when nothing has the name as it stands and only one title is that near.
//!
//! The database cannot know what came out after it was made. So Wikidata and TVmaze are asked
//! (`ask.rs`) about each title the provider added since, once a day at most and the newest
//! [`ASK_MOST`] first; those answers and the database are then looked through together, so a
//! new film is not taken for an old one of its name. Nothing is asked about older titles.
//!
//! [`Store`] is what a device keeps, once for all its providers: each movie or series it found,
//! with its IMDb rating, and which one each name means. A provider's catalogue is filled in
//! from it ([`Store::fill`]), and only names it does not hold yet are looked up.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use crate::art::is_arabic;
use crate::ask;
use crate::catalogue::Catalog;
use crate::details::{candidates, choose, dated_name, names_of, Entry, Found};
use crate::ratings::{Lines, Rating, RatingsReader, RATINGS_URL};
use crate::tags::{add, key_of, Title};
use crate::Error;

/// The first line of a details file; another version is not read.
pub const HEAD: &str = "IPTViewer details file 1";
/// Titles of one name kept until the ratings tell which is meant.
const SAME_NAME_MAX: usize = 60;
/// Titles of nearly the name kept.
const NEAR_MAX: usize = 12;

/// Which details file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Wikidata,
    /// series only
    TvMaze,
}

impl Source {
    /// In the order they are read: TVmaze's fills in what Wikidata's leaves out.
    pub const ALL: [Source; 2] = [Source::Wikidata, Source::TvMaze];

    pub fn name(self) -> &'static str {
        match self {
            Source::Wikidata => "wikidata",
            Source::TvMaze => "tvmaze",
        }
    }

    pub fn of(name: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// A title's line, without the line end. `None` without a usable name.
pub fn line_of(f: &Found, names: &[String]) -> Option<String> {
    let mut keys: Vec<String> = names.iter().map(|n| key_of(n)).filter(|k| !k.is_empty()).collect();
    keys.sort_unstable();
    keys.dedup();
    if keys.is_empty() {
        return None;
    }
    let number = |n: u32| if n == 0 { String::new() } else { n.to_string() };
    let year = if f.year == 0 { String::new() } else { f.year.to_string() };
    let id = if f.tvmaze != 0 { f.tvmaze } else { f.item };
    let kind = if f.series { "s" } else { "m" };
    Some([&keys.join("|"), kind, &number(id), &number(f.imdb), &year, &f.countries.join("|"), &f.languages.join("|"), &f.genres.join("|")].join("\t"))
}

/// The checksum of a file that comes in pieces (CRC-32): `files.json` gives each file's.
#[derive(Clone)]
pub struct Sum {
    table: [u32; 256],
    c: u32,
}

impl Default for Sum {
    fn default() -> Sum {
        Sum { table: std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 })), c: !0 }
    }
}

impl Sum {
    pub fn feed(&mut self, piece: &[u8]) {
        self.c = piece.iter().fold(self.c, |c, b| self.table[((c ^ *b as u32) & 255) as usize] ^ (c >> 8));
    }

    pub fn number(&self) -> u32 {
        !self.c
    }

    /// As `files.json` writes it.
    pub fn text(&self) -> String {
        format!("{:08x}", self.number())
    }

    pub fn of(bytes: &[u8]) -> Sum {
        let mut s = Sum::default();
        s.feed(bytes);
        s
    }
}

/// The last line of a file with this many titles.
pub fn end_line(titles: usize) -> String {
    format!("end\t{titles}")
}

fn read_details<'a>(mut parts: impl Iterator<Item = &'a str>, source: Source) -> Option<Found> {
    let series = parts.next()? == "s";
    let mut number = || parts.next().map(|n| n.parse::<u32>().unwrap_or(0));
    let (id, imdb, year) = (number()?, number()?, number()? as i32);
    let mut list = || parts.next().map(|l| l.split('|').filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>());
    let (countries, languages, genres) = (list()?, list()?, list()?);
    let (item, tvmaze) = if source == Source::TvMaze { (0, id) } else { (id, 0) };
    Some(Found { item, tvmaze, imdb, series, year, countries, languages, genres })
}

// ---------------------------------------------------------------- names written differently

/// An accent, an Arabic vowel mark or the line that stretches an Arabic word.
fn is_mark(c: char) -> bool {
    c == '\u{0640}' || is_combining_mark(c)
}

/// A key without its marks: "vitória" -> "vitoria", "باب الحـارة" without the stretching line.
fn markless(key: &str) -> String {
    if key.is_ascii() { key.to_string() } else { key.nfd().filter(|c| !is_mark(*c)).collect() }
}

/// A letter that is easily left out or put in: a vowel or an "h", and the Arabic long vowels,
/// hamza and final "h".
fn is_weak(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'h' | 'ا' | 'و' | 'ي' | 'ء' | 'ه')
}

/// A key without marks, with a doubled letter once: "magaadu" -> "magadu".
fn base(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    let mut last = None;
    for c in key.nfd().filter(|c| !is_mark(*c)) {
        if last != Some(c) {
            out.push(c);
        }
        last = Some(c);
    }
    out
}

/// One number for all the keys that differ only in marks, weak letters and doubled letters.
fn skeleton(key: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut last = None;
    let mut take = |c: char| {
        if !is_weak(c) && last != Some(c) {
            h = (h ^ c as u64).wrapping_mul(0x0100_0000_01b3);
            last = Some(c);
        }
    };
    if key.is_ascii() {
        key.bytes().for_each(|b| take(b as char));
    } else {
        key.nfd().filter(|c| !is_mark(*c)).for_each(&mut take);
    }
    h
}

/// Whether every letter of `short` is in `long`, in that order.
fn within(short: &str, long: &str) -> bool {
    let mut l = long.chars();
    short.chars().all(|c| l.any(|x| x == c))
}

const ROMAN: [(&str, &str); 7] = [("ii", "2"), ("iii", "3"), ("iv", "4"), ("v", "5"), ("vi", "6"), ("vii", "7"), ("viii", "8")];

/// The keys of a name written another way. First the sure ways: "3" for "III", without "part"
/// before a number, without a doubled last letter ("Fighterr") or a lone last letter, and
/// without marks. Then with or without "the", which is often another title.
pub fn forms_of(name: &str) -> (Vec<String>, Vec<String>) {
    let low = name.to_lowercase();
    let words: Vec<&str> = low.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty()).collect();
    let own = key_of(name);
    let (mut out, mut article): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let put = |out: &mut Vec<String>, words: &[&str]| {
        let k = key_of(&words.join(" "));
        if !k.is_empty() && k != own {
            add(out, &k);
        }
    };
    let number = |w: &str| w.bytes().all(|b| b.is_ascii_digit()) || ROMAN.iter().any(|r| r.0 == w);
    if words.len() > 1 {
        match words[0] {
            "the" | "a" | "an" => put(&mut article, &words[1..]),
            _ if !is_arabic(name) => put(&mut article, &[&["the"][..], &words[..]].concat()),
            _ => {}
        }
        let other = |w: &str| ROMAN.iter().find_map(|(r, d)| if *r == w { Some(*d) } else if *d == w { Some(*r) } else { None });
        if words[1..].iter().any(|w| other(w).is_some()) {
            let swapped: Vec<&str> = words.iter().enumerate().map(|(i, w)| if i == 0 { w } else { other(w).unwrap_or(w) }).collect();
            put(&mut out, &swapped);
        }
        let parts: Vec<&str> = words.iter().enumerate().filter(|(i, w)| !(matches!(**w, "part" | "chapter" | "vol" | "volume") && words.get(i + 1).is_some_and(|n| number(n)))).map(|x| *x.1).collect();
        put(&mut out, &parts);
    }
    if words.len() > 2 && words[words.len() - 1].chars().count() == 1 && words[words.len() - 1].chars().all(char::is_alphabetic) {
        put(&mut out, &words[..words.len() - 1]);
    }
    let mut end = own.chars().rev();
    if let (Some(a), Some(b)) = (end.next(), end.next()) {
        if a == b && a.is_alphabetic() && own.chars().count() >= 5 {
            add(&mut out, &own[..own.len() - a.len_utf8()]);
        }
    }
    let plain = markless(&own);
    if plain != own {
        add(&mut out, &plain);
    }
    article.retain(|k| !out.contains(k));
    (out, article)
}

/// How a near name differs, the surest first: written another way, with or without "the", a
/// weak letter more or less, the last letter.
const WRITTEN: usize = 0;
const ARTICLE: usize = 1;
const WEAK: usize = 2;
const LAST: usize = 3;
/// Not a near name: the name without the year at its end.
const UNDATED: usize = 4;
/// From here on a near name is often another title's: without a year that agrees it counts
/// only when the name is long or the title well known.
const UNSURE: usize = ARTICLE;
const KNOWN_VOTES: u32 = 1_000;

/// A name long enough that a near one is hardly another title's.
fn long_name(letters: usize, arabic: bool) -> bool {
    letters >= if arabic { 12 } else { 14 }
}

/// A name is long enough for a weak letter to be a slip and not another word.
fn long_enough(base: &str, arabic: bool) -> bool {
    base.chars().count() >= if arabic { 7 } else { 9 }
}

/// A name is long enough for its last letter to be cut.
const CUT_LEAST: usize = 10;

// ---------------------------------------------------------------- the look-up

/// One of the catalogue's titles, looked for in the files.
struct Wanted {
    key: String,
    title: String,
    entry: Entry,
    /// the titles that have its name
    found: Vec<Found>,
    /// the titles that have its name without the year at its end, and that year
    found_undated: Vec<Found>,
    year_in_name: Option<i32>,
    /// the titles that nearly have it, by how
    near: [Vec<Found>; 4],
    /// its name is long ([`long_name`])
    long: bool,
}

/// A name of a wanted title, for the slips of weak letters.
struct Skeleton {
    title: u32,
    base: String,
    arabic: bool,
}

/// What a look-up says about one title.
pub struct Hit<'a> {
    /// its [`hint_key`]
    pub key: &'a str,
    pub found: Option<&'a Found>,
    /// found under a name written a little differently
    pub near: bool,
    /// several titles have the name and none is far better known
    pub several: bool,
}

/// Looks a list of titles up in the details files, which it takes in pieces.
pub struct Scan {
    wanted: Vec<Wanted>,
    index: Index,
    reading: Option<Reading>,
}

/// Where a name of the database leads.
#[derive(Default)]
struct Index {
    /// the titles that go by a name, by the name's key
    names: HashMap<String, Vec<u32>>,
    /// by a name without the year at its end
    undated: HashMap<String, Vec<u32>>,
    /// by a name written another way, and how ([`WRITTEN`] or [`ARTICLE`])
    forms: HashMap<String, Vec<(u32, usize)>>,
    /// by a long name without its last letter
    cuts: HashMap<String, Vec<u32>>,
    skeletons: HashMap<u64, Vec<Skeleton>>,
}

struct Reading {
    source: Source,
    lines: Lines,
    /// the first line was right
    known: bool,
    titles: usize,
    /// what the last line says
    said: Option<usize>,
}

/// How a title is called in what a device keeps: its kind and name, and what else tells it
/// from another of that name. The same for every provider that lists it the same way.
pub fn hint_key(t: &Title, series: bool) -> String {
    t.details_key.clone().unwrap_or_else(|| hint_key_of(&t.key, &Entry::of(t, series)))
}

/// What the provider gives for a title, also after it was filled in (its [`hint_key`] says).
fn entry_of(t: &Title, series: bool) -> Entry {
    let mut e = Entry::of(t, series);
    if let Some(k) = &t.details_key {
        let mut hint = k.rsplitn(3, '|');
        e.languages = hint.next().unwrap_or("").split(',').filter(|l| !l.is_empty()).map(String::from).collect();
        e.year = hint.next().and_then(|y| y.parse().ok());
    }
    e
}

fn hint_key_of(key: &str, e: &Entry) -> String {
    format!("{}:{key}|{}", if e.series { "series" } else { "movie" }, e.hint())
}

fn put(map: &mut HashMap<String, Vec<u32>>, key: String, n: u32) {
    let l = map.entry(key).or_default();
    if l.last() != Some(&n) {
        l.push(n);
    }
}

impl Index {
    /// One title of the database or of an answer: gives it to every wanted title it may be.
    /// `keys`: its names, split by `|`. `newer`: what is known of it already gives way.
    fn line(&self, keys: &str, read: impl Fn() -> Option<Found>, wanted: &mut [Wanted], newer: bool) {
        // the details are read only for a title that is wanted
        let mut details: Option<Option<Found>> = None;
        let mut hit = |list: &[u32], how: Option<usize>| {
            // `how`: a near name and its kind; UNDATED: the name without its year
            let Some(f) = details.get_or_insert_with(&read) else { return };
            for n in list {
                let w = &mut wanted[*n as usize];
                if w.entry.series != f.series {
                    continue;
                }
                match how {
                    None => take(&mut w.found, f, SAME_NAME_MAX, newer),
                    Some(UNDATED) => take(&mut w.found_undated, f, SAME_NAME_MAX, newer),
                    Some(how) => take(&mut w.near[how], f, NEAR_MAX, newer),
                }
            }
        };
        for k in keys.split('|') {
            if let Some(l) = self.names.get(k) {
                hit(l, None);
            }
            if let Some(l) = self.undated.get(k) {
                hit(l, Some(UNDATED));
            }
            if let Some(l) = self.forms.get(k) {
                for (n, how) in l {
                    hit(&[*n], Some(*how));
                }
            }
            // the provider's name has a letter more at its end, or one less
            if let Some(l) = self.cuts.get(k) {
                hit(l, Some(LAST));
            }
            if k.len() > CUT_LEAST {
                let last = k.chars().last().filter(|c| c.is_alphabetic());
                let short = last.map(|c| &k[..k.len() - c.len_utf8()]).filter(|s| s.chars().count() >= CUT_LEAST);
                if let Some(l) = short.and_then(|s| self.names.get(s)) {
                    hit(l, Some(LAST));
                }
            }
            if !k.is_ascii() {
                let plain = markless(k);
                if plain != k {
                    if let Some(l) = self.names.get(&plain) {
                        hit(l, Some(WRITTEN));
                    }
                    for (n, how) in self.forms.get(&plain).into_iter().flatten() {
                        hit(&[*n], Some(*how));
                    }
                }
            }
            if let Some(l) = self.skeletons.get(&skeleton(k)) {
                let b = base(k);
                for s in l {
                    let (short, long) = if s.base.len() <= b.len() { (&s.base, &b) } else { (&b, &s.base) };
                    let more = long.chars().count() - short.chars().count();
                    // an Arabic word with another ending is another word ("السكر", "السكرية")
                            // (a hamza left off the end is the same word: "حوا", "حواء")
                    let ending = s.arabic && more > 0 && long.starts_with(short.as_str()) && &long[short.len()..] != "ء";
                    if more <= 2 && !ending && k != s.base && within(short, long) {
                        hit(&[s.title], Some(WEAK));
                    }
                }
            }
        }
    }
}

impl Scan {
    /// A look-up of the catalogue's titles that `wants` says are wanted, by their
    /// [`hint_key`]. A sports event has no name to look up and is never found.
    pub fn new(cat: &Catalog, mut wants: impl FnMut(&str) -> bool) -> Scan {
        let (mut wanted, mut s) = (vec![], Index::default());
        let mut seen: HashSet<String> = HashSet::new();
        for (list, series) in [(&cat.movies, false), (&cat.series, true)] {
            for t in list {
                let key = hint_key(t, series);
                if !wants(&key) || !seen.insert(key.clone()) {
                    continue;
                }
                let entry = entry_of(t, series);
                let n = wanted.len() as u32;
                let names = names_of(&t.title);
                let keys: Vec<String> = names.iter().map(|n| key_of(n)).filter(|k| !k.is_empty()).collect();
                for (name, k) in names.iter().zip(&keys) {
                    let (written, article) = forms_of(name);
                    for (how, list) in [(WRITTEN, written), (ARTICLE, article)] {
                        for f in list.into_iter().filter(|f| !keys.contains(f)) {
                            let l = s.forms.entry(f).or_default();
                            if !l.iter().any(|x| x.0 == n) {
                                l.push((n, how));
                            }
                        }
                    }
                    let b = base(k);
                    let arabic = is_arabic(k);
                    if long_enough(&b, arabic) {
                        s.skeletons.entry(skeleton(k)).or_default().push(Skeleton { title: n, base: b, arabic });
                    }
                    if let Some(last) = k.chars().last().filter(|c| c.is_alphabetic() && k.chars().count() >= CUT_LEAST) {
                        put(&mut s.cuts, k[..k.len() - last.len_utf8()].to_string(), n);
                    }
                }
                let long = keys.first().is_some_and(|k| long_name(k.chars().count(), is_arabic(k)));
                // "Death Race 2050" is that film before it is "Death Race" of 2050
                let year_in_name = dated_name(&t.title).map(|d| d.1);
                for (i, k) in keys.into_iter().enumerate() {
                    put(if i > 0 && year_in_name.is_some() { &mut s.undated } else { &mut s.names }, k, n);
                }
                wanted.push(Wanted { key, title: t.title.clone(), entry, found: vec![], found_undated: vec![], year_in_name, near: Default::default(), long });
            }
        }
        Scan { wanted, index: s, reading: None }
    }

    /// How many titles are looked up.
    pub fn len(&self) -> usize {
        self.wanted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.wanted.is_empty()
    }

    /// Starts on a file.
    pub fn open(&mut self, source: Source) {
        self.reading = Some(Reading { source, lines: Lines::new(), known: false, titles: 0, said: None });
    }

    /// The next piece of the file, of any size.
    pub fn feed(&mut self, piece: &[u8]) -> Result<(), Error> {
        let Some(r) = &mut self.reading else { return Ok(()) };
        let (index, wanted) = (&self.index, &mut self.wanted);
        let (source, known, titles, said) = (r.source, &mut r.known, &mut r.titles, &mut r.said);
        r.lines.feed(piece, &mut |line| {
            let Ok(line) = std::str::from_utf8(line) else { return };
            if !*known {
                // a wrong first line: nothing after it is read, and `close` says so
                *known = *titles == 0 && line == HEAD;
                *titles += !*known as usize;
                return;
            }
            let mut parts = line.split('\t');
            let keys = parts.next().unwrap_or("");
            if keys == "end" && line.matches('\t').count() == 1 {
                *said = parts.next().and_then(|n| n.parse().ok());
                return;
            }
            *titles += 1;
            index.line(keys, || read_details(parts.clone(), source), wanted, false);
        })
    }

    /// The end of the file: an error when it was damaged, cut short or not a details file.
    pub fn close(&mut self) -> Result<usize, Error> {
        let r = self.reading.take();
        match r {
            Some(r) if r.known && r.lines.ended() && r.said == Some(r.titles) => Ok(r.titles),
            _ => Err(Error::Parse("the details file is damaged or incomplete".into())),
        }
    }

    /// Takes titles in that a service named in its answer, beside the database's.
    fn tell(&mut self, titles: &[(Found, Vec<String>)]) {
        for (f, names) in titles {
            let keys = names.iter().map(|n| key_of(n)).filter(|k| !k.is_empty()).collect::<Vec<_>>().join("|");
            self.index.line(&keys, || Some(f.clone()), &mut self.wanted, true);
        }
    }

    /// The IMDb numbers of everything that may be meant, for the ratings file.
    pub fn imdb_numbers(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.wanted.iter().flat_map(|w| w.found.iter().chain(&w.found_undated).chain(w.near.iter().flatten())).map(|f| f.imdb).filter(|n| *n != 0).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// What each title is. `votes`: how many people rated an IMDb number.
    pub fn results(&self, votes: impl Fn(u32) -> u32) -> impl Iterator<Item = Hit<'_>> {
        self.wanted.iter().map(move |w| {
            let mut hit = Hit { key: &w.key, found: None, near: false, several: false };
            // the year at the name's end is the title's year, unless the provider gives one
            let undated = Entry { year: w.entry.year.or(w.year_in_name), ..w.entry.clone() };
            let (found, entry) = if w.found.is_empty() { (&w.found_undated, &undated) } else { (&w.found, &w.entry) };
            if !found.is_empty() {
                match candidates(found, entry)[..] {
                    [] => {}
                    [one] => hit.found = Some(one),
                    ref several => {
                        hit.found = choose(several, entry, &votes);
                        hit.several = hit.found.is_none();
                    }
                }
                return hit;
            }
            // nothing has the name as it stands: the nearest way of writing it that something
            // has, when only one title has it and nothing known speaks against it
            if let Some((how, list)) = w.near.iter().enumerate().find(|l| !l.1.is_empty()) {
                let mut c = candidates(list, &w.entry);
                c.retain(|f| w.entry.near_fits(f));
                // the year agrees (not merely unknown), the name is long (but with or without
                // "the" it is another title's however long), or the title is well known
                let sure = |f: &Found| how < UNSURE || (w.long && how != ARTICLE) || if w.entry.year.is_some() { f.year != 0 } else { f.imdb != 0 && votes(f.imdb) >= KNOWN_VOTES };
                if let [one] = c[..] {
                    if sure(one) {
                        hit.found = Some(one);
                        hit.near = true;
                    }
                }
            }
            hit
        })
    }
}

/// The name to look for at TVmaze: without a year at its end, in Latin letters.
fn tvmaze_name(title: &str) -> Option<String> {
    let title = dated_name(title).map_or(title.to_string(), |d| d.0);
    names_of(&title).into_iter().find(|n| !is_arabic(n) && n.chars().any(char::is_alphabetic))
}

/// Adds a title that shares the name. TVmaze's entry for a series Wikidata knows too (the same
/// IMDb number, or the same year where one has no number) only fills in what is missing. What is `newer`
/// takes the place of the same title.
fn take(list: &mut Vec<Found>, f: &Found, most: usize, newer: bool) {
    let same = |x: &Found| {
        if x.imdb != 0 && f.imdb != 0 { x.imdb == f.imdb } else { f.tvmaze != 0 && x.tvmaze == 0 && x.year != 0 && x.year == f.year }
    };
    if let Some(x) = list.iter_mut().find(|x| (x.item, x.tvmaze) == (f.item, f.tvmaze)) {
        if newer {
            let old = std::mem::replace(x, f.clone());
            for (to, from) in [(&mut x.countries, old.countries), (&mut x.languages, old.languages), (&mut x.genres, old.genres)] {
                if to.is_empty() {
                    *to = from;
                }
            }
            (x.imdb, x.year) = (if x.imdb == 0 { old.imdb } else { x.imdb }, if x.year == 0 { old.year } else { x.year });
        }
        return;
    }
    if let Some(x) = list.iter_mut().find(|x| same(x)) {
        for (to, from) in [(&mut x.countries, &f.countries), (&mut x.languages, &f.languages), (&mut x.genres, &f.genres)] {
            if to.is_empty() {
                to.clone_from(from);
            }
        }
        if x.imdb == 0 {
            x.imdb = f.imdb;
        }
        if x.year == 0 {
            x.year = f.year;
        }
        return;
    }
    if list.len() < most {
        list.push(f.clone());
    }
}

// ---------------------------------------------------------------- what a device keeps

const DAY: i64 = 86_400;
/// IMDb's ratings are read again after this long.
const RATINGS_AFTER: i64 = 7 * DAY;
/// A slow device (a TV) reads the database for a few new titles once a day ...
const SLOW_AFTER: i64 = DAY;
/// ... and at once for this many (a new provider).
const SLOW_MANY: usize = 50;
/// The services are asked once a day, about this many titles at most: a provider that lists
/// everything as new is worked through day by day.
pub const ASK_MOST: usize = 300;
const ASK_AFTER: i64 = DAY;
/// When they could not be reached.
const ASK_RETRY: i64 = 3600;
/// Of those, this many series at most are looked for at TVmaze, one question each.
const TVMAZE_MOST: usize = 60;
/// A title nobody knew is asked about again after a week, then every month for half a year.
const AGAIN_FIRST: i64 = 7 * DAY;
const AGAIN: i64 = 30 * DAY;
const AGAIN_UNTIL: i64 = 180 * DAY;
/// After IMDb's file could not be read it is tried again after this long.
const RATINGS_AGAIN: i64 = DAY;

const FORMAT: &str = "IPTViewer details";
const VERSION: i64 = 2;
/// Goes up when the rules that tell which title is meant change: every title is then looked
/// up again.
const RULES: i64 = 1;

/// Not known, as far as the files read go.
const NONE: &str = "";
/// Several titles have the name: IMDb's ratings, which could not be read, will tell.
const WAITING: &str = "?";

/// One movie or series, kept once however many providers list it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Work {
    #[serde(rename = "f")]
    found: Found,
    #[serde(rename = "r", default, skip_serializing_if = "Option::is_none")]
    rating: Option<Rating>,
}

fn work_id(f: &Found) -> String {
    if f.item != 0 { format!("q{}", f.item) } else { format!("v{}", f.tvmaze) }
}

/// What a device knows about movies and series, for all its providers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    format: String,
    version: i64,
    #[serde(default)]
    rules: i64,
    /// each file read, and which one it was (`sum` of `files.json`)
    #[serde(default)]
    files: BTreeMap<String, String>,
    /// when something was last read (Unix seconds)
    #[serde(default)]
    checked_at: i64,
    /// when titles were last looked up
    #[serde(default)]
    scanned_at: i64,
    /// when the ratings were last read, 0 before the first time
    #[serde(default)]
    ratings_at: i64,
    /// IMDb's file could not be read the last time
    #[serde(default)]
    ratings_failed: bool,
    #[serde(default)]
    works: HashMap<String, Work>,
    /// which work a title is, by its [`hint_key`]; [`NONE`] or [`WAITING`] when it is none
    #[serde(default)]
    names: HashMap<String, String>,
    /// the titles Wikidata and TVmaze were asked about: the first time and the last
    #[serde(default)]
    asked: HashMap<String, (i64, i64)>,
    /// when they were last asked
    #[serde(default)]
    asked_at: i64,
}

/// The packed `files.json`.
struct Edition {
    sums: BTreeMap<String, String>,
    /// what the provider added from here on is newer than the database (Unix seconds)
    made: i64,
}

impl Edition {
    fn read(list: &str) -> Result<Edition, Error> {
        let v: Value = serde_json::from_str(list).map_err(|_| Error::Parse("the list of the title database could not be read".into()))?;
        let (mut sums, mut made) = (BTreeMap::new(), 0);
        for s in Source::ALL {
            if let Some(sum) = v[s.name()]["sum"].as_str() {
                sums.insert(s.name().to_string(), sum.to_string());
                let day = v[s.name()]["made"].as_str().and_then(unix_day).unwrap_or(0);
                made = if made == 0 { day } else { day.min(made) };
            }
        }
        if sums.is_empty() { Err(Error::Parse("the title database is empty".into())) } else { Ok(Edition { sums, made }) }
    }
}

/// "2026-12-25" as Unix seconds.
fn unix_day(date: &str) -> Option<i64> {
    let n: Vec<i64> = date.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d] = n[..] else { return None };
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    Some((365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468) * DAY)
}

/// A question to a service, about titles newer than the database.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub url: String,
    /// given: sent as the form field `query` (POST), asking for `application/sparql-results+json`
    pub query: Option<String>,
    /// how many seconds to leave the service alone before it
    pub pause: u32,
}

/// How much is known, for Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub titles: usize,
    pub found: usize,
    pub rated: usize,
    /// when IMDb's ratings were read, 0 when never
    pub ratings_at: i64,
    pub ratings_failed: bool,
}

/// What the look-up is doing, for Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doing {
    #[default]
    Nothing,
    Reading,
    /// the last try failed; it is tried again by itself
    Failed,
}

/// Settings › About: the words after "Movie and series details" and after "IMDb ratings".
pub fn status_lines(c: &Counts, doing: Doing) -> (String, String) {
    let thousands = |n: usize| {
        let d = n.to_string();
        d.char_indices().fold(String::new(), |s, (i, ch)| if i > 0 && (d.len() - i) % 3 == 0 { s + "," + &ch.to_string() } else { s + &ch.to_string() })
    };
    let of = |n: usize| format!("{} of {} titles", thousands(n), thousands(c.titles));
    let none = |failed: bool| if doing == Doing::Reading { "Looking up…" } else if failed { "Couldn't download" } else { "Not yet" }.to_string();
    (
        if c.found > 0 { of(c.found) } else { none(doing == Doing::Failed) },
        if c.rated > 0 { of(c.rated) } else { none(doing == Doing::Failed || c.ratings_failed) },
    )
}

/// What is read in one go: the database if titles are looked up, the answers about new ones,
/// then IMDb's ratings.
pub struct Job {
    scan: Option<Scan>,
    /// the files to read, in this order
    files: Vec<Source>,
    read: Vec<Source>,
    sums: BTreeMap<String, String>,
    wants_ratings: bool,
    reader: Option<RatingsReader>,
    ratings: Option<Vec<(u32, Rating)>>,
    open: Option<Source>,
    sum: Sum,
    /// the database is another than the last time
    changed: bool,
    /// the titles still to ask about, by their place in the scan: at Wikidata, and at TVmaze
    ask: VecDeque<usize>,
    ask_tvmaze: Option<VecDeque<usize>>,
    /// the ones the question given out is about
    asking: Vec<usize>,
    answered: HashSet<usize>,
    asks: bool,
    ask_failed: bool,
}

impl Job {
    /// The next question to send, after the files: `None` when there is none (any more). Its
    /// answer goes to [`Job::answer`] before the next is asked for.
    pub fn question(&mut self) -> Option<Question> {
        let scan = self.scan.as_ref()?;
        if !self.asks || self.ask_failed {
            return None;
        }
        self.asking.clear();
        if !self.ask.is_empty() {
            let pause = if self.answered.is_empty() { 0 } else { 5 };
            self.asking = self.ask.drain(..self.ask.len().min(ask::BATCH)).collect();
            let titles: Vec<&str> = self.asking.iter().map(|i| scan.wanted[*i].title.as_str()).collect();
            return Some(Question { url: ask::WIKIDATA.into(), query: Some(ask::query(&titles)), pause });
        }
        let left = self.ask_tvmaze.get_or_insert_with(|| {
            // series nobody knows yet, by a name in Latin letters: TVmaze has few others
            let mut v: Vec<usize> = self.answered.iter().copied().filter(|i| {
                let w = &scan.wanted[*i];
                w.entry.series && w.found.is_empty() && w.found_undated.is_empty() && tvmaze_name(&w.title).is_some()
            }).collect();
            v.sort_unstable();
            v.truncate(TVMAZE_MOST);
            v.into()
        });
        let i = left.pop_front()?;
        self.asking.push(i);
        Some(Question { url: ask::tvmaze_url(ask::TVMAZE, &tvmaze_name(&scan.wanted[i].title)?), query: None, pause: 1 })
    }

    /// The answer to the last [`Job::question`]; `None` or something else than an answer: the
    /// service cannot be reached now, and the rest is asked an hour later.
    pub fn answer(&mut self, text: Option<&str>) {
        let v = text.and_then(|t| serde_json::from_str::<Value>(t).ok());
        let wikidata = self.ask_tvmaze.is_none();
        let titles = v.and_then(|v| if wikidata { ask::read_wikidata(&v) } else { ask::read_tvmaze(&v) });
        match (titles, &mut self.scan) {
            (Some(titles), Some(scan)) => {
                scan.tell(&titles);
                self.answered.extend(self.asking.drain(..));
            }
            _ => {
                // a series only half asked about is asked about again
                for i in self.asking.drain(..).chain(self.ask_tvmaze.take().into_iter().flatten()) {
                    self.answered.remove(&i);
                }
                self.ask_failed = true;
            }
        }
    }

    /// The details files to read, in this order; none when no title is looked up.
    pub fn files(&self) -> &[Source] {
        &self.files
    }

    /// Whether IMDb's file ([`RATINGS_URL`]) is to be read, after the files and the answers.
    pub fn wants_ratings(&self) -> bool {
        self.wants_ratings
    }

    /// Starts on a file: a details file by its name, or "ratings".
    pub fn open(&mut self, what: &str, store: &Store) -> Result<(), Error> {
        self.open = None;
        self.reader = None;
        match (Source::of(what), &mut self.scan) {
            (Some(s), Some(scan)) if self.files.contains(&s) => {
                scan.open(s);
                self.open = Some(s);
                self.sum = Sum::default();
            }
            (None, scan) if what == "ratings" && self.wants_ratings => {
                let mut wanted: Vec<u32> = store.works.values().map(|w| w.found.imdb).filter(|n| *n != 0).collect();
                wanted.extend(scan.iter().flat_map(|s| s.imdb_numbers()));
                self.reader = Some(RatingsReader::new(wanted));
            }
            _ => return Err(Error::Invalid(format!("{what} is not wanted"))),
        }
        Ok(())
    }

    /// The next piece of the open file, of any size.
    pub fn feed(&mut self, piece: &[u8]) -> Result<(), Error> {
        match (&mut self.reader, &mut self.scan) {
            (Some(r), _) => r.feed(piece),
            (None, Some(s)) if self.open.is_some() => {
                self.sum.feed(piece);
                s.feed(piece)
            }
            _ => Err(Error::Invalid("no file is open".into())),
        }
    }

    /// The end of the open file: an error when it was damaged or cut short.
    pub fn close(&mut self) -> Result<(), Error> {
        if let Some(r) = self.reader.take() {
            self.ratings = Some(r.finish()?);
            return Ok(());
        }
        match (self.open.take(), &mut self.scan) {
            (Some(s), Some(scan)) => {
                scan.close()?;
                if self.sum.text() != self.sums[s.name()] {
                    return Err(Error::Parse("the title database is not the one its list names".into()));
                }
                self.read.push(s);
                Ok(())
            }
            _ => Err(Error::Invalid("no file is open".into())),
        }
    }
}

impl Store {
    /// The saved text; anything else counts as nothing known. Kept under older rules, the
    /// works stay and every title is looked up again.
    pub fn from_text(text: &str) -> Store {
        let mut s = serde_json::from_str::<Store>(text).ok().filter(|b| b.format == FORMAT && b.version == VERSION).unwrap_or_default();
        if s.rules != RULES {
            s.names.clear();
            s.rules = RULES;
        }
        s
    }

    pub fn to_text(&self) -> String {
        let s = Store { format: FORMAT.into(), version: VERSION, rules: RULES, ..self.clone() };
        serde_json::to_string(&s).unwrap_or_default()
    }

    fn titles(cat: &Catalog) -> impl Iterator<Item = (&Title, bool)> {
        cat.movies.iter().map(|t| (t, false)).chain(cat.series.iter().map(|t| (t, true)))
    }

    /// Whether a title is to be looked up in the database. `ratings`: IMDb's file is read too.
    fn wanted(&self, key: &str, changed: bool, ratings: bool) -> bool {
        match self.names.get(key).map(String::as_str) {
            _ if changed => true,
            None => true,
            Some(WAITING) => ratings && !self.ratings_failed,
            Some(_) => false,
        }
    }

    /// Whether the services are to be asked about a title the provider added after the
    /// database was made: once, and again when nobody knew it.
    fn asks_about(&self, key: &str, now: i64) -> bool {
        match self.asked.get(key) {
            None => true,
            Some((first, last)) => {
                let wait = if first == last { AGAIN_FIRST } else { AGAIN };
                self.names.get(key).is_none_or(|n| n == NONE) && now - last >= wait && now - first < AGAIN_UNTIL
            }
        }
    }

    /// The titles to ask about now, the newest first.
    fn asks(&self, cat: &Catalog, made: i64, now: i64) -> Vec<String> {
        if made == 0 || now - self.asked_at < ASK_AFTER {
            return vec![];
        }
        let mut v: Vec<(i64, String)> = Store::titles(cat)
            .filter(|(t, _)| t.added >= made)
            .map(|(t, series)| (t.added, t, hint_key(t, series)))
            .filter(|(_, t, key)| self.asks_about(key, now) && !names_of(&t.title).is_empty())
            .map(|(added, _, key)| (added, key))
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        v.dedup_by(|a, b| a.1 == b.1);
        v.truncate(ASK_MOST);
        v.into_iter().map(|x| x.1).collect()
    }

    fn ratings_due(&self, now: i64) -> bool {
        now - self.ratings_at >= RATINGS_AFTER
    }

    /// Whether there is something to do now: titles never looked up, another database (a new
    /// version of the app), new titles to ask about, or the weekly ratings. `list`: the packed
    /// `files.json`. `slow`: a TV, which reads the database at most once a day for a few new
    /// titles, and does not keep IMDb's file.
    pub fn due(&self, cat: &Catalog, list: &str, now: i64, slow: bool) -> bool {
        let Ok(e) = Edition::read(list) else { return false };
        if cat.movies.is_empty() && cat.series.is_empty() {
            return false;
        }
        if e.sums != self.files || (now - self.checked_at >= RATINGS_AGAIN && (self.ratings_failed || self.ratings_due(now))) {
            return true;
        }
        let new = Store::titles(cat).filter(|(t, series)| self.wanted(&hint_key(t, *series), false, !slow)).count();
        new > 0 && (!slow || new >= SLOW_MANY || now - self.scanned_at >= SLOW_AFTER) || !self.asks(cat, e.made, now).is_empty()
    }

    /// What to read now, and what to ask.
    pub fn begin(&self, cat: &Catalog, list: &str, now: i64, slow: bool) -> Result<Job, Error> {
        let Edition { sums, made } = Edition::read(list)?;
        let changed = sums != self.files;
        let stale = self.ratings_failed || self.ratings_due(now);
        let mut keys: HashSet<String> = Store::titles(cat).map(|(t, series)| hint_key(t, series)).filter(|k| self.wanted(k, changed, !slow || stale)).collect();
        // many at once (the first time): what the database knows shows first, the questions
        // come right after
        let asks = if keys.len() > ASK_MOST { vec![] } else { self.asks(cat, made, now) };
        keys.extend(asks.iter().cloned());
        let scan = (!keys.is_empty()).then(|| Scan::new(cat, |k| keys.contains(k)));
        let mut ask = VecDeque::new();
        if let Some(s) = &scan {
            let at: HashMap<&str, usize> = s.wanted.iter().enumerate().map(|(i, w)| (w.key.as_str(), i)).collect();
            ask.extend(asks.iter().filter_map(|k| at.get(k.as_str()).copied()));
        }
        let files = if scan.is_some() { Source::ALL.into_iter().filter(|s| sums.contains_key(s.name())).collect() } else { vec![] };
        let wants_ratings = stale || (scan.is_some() && !slow);
        Ok(Job {
            scan,
            files,
            read: vec![],
            sums,
            wants_ratings,
            reader: None,
            ratings: None,
            open: None,
            sum: Sum::default(),
            changed,
            asks: !ask.is_empty(),
            ask,
            ask_tvmaze: None,
            asking: vec![],
            answered: HashSet::new(),
            ask_failed: false,
        })
    }

    /// Takes in what a job read. An error, and nothing taken, when a details file is missing;
    /// without IMDb's file the titles still get their details. True when a title's details or
    /// rating changed: the catalogue is then filled in again. The store is saved either way.
    pub fn finish(&mut self, job: Job, now: i64) -> Result<bool, Error> {
        if job.read != job.files {
            return Err(Error::Invalid("not every details file was read".into()));
        }
        let ratings = job.ratings;
        let of = |n: u32| ratings.as_ref().and_then(|r| r.binary_search_by_key(&n, |x| x.0).ok().map(|i| r[i].1));
        let mut changed = false;
        if let Some(scan) = &job.scan {
            // without IMDb's file, the ratings read before tell
            let known: HashMap<u32, u32> = if ratings.is_some() { HashMap::new() } else { self.works.values().filter_map(|w| Some((w.found.imdb, w.rating?.votes))).collect() };
            if job.changed {
                // another provider's titles that nothing was known of are looked up again when
                // it is opened
                self.names.retain(|_, id| !matches!(id.as_str(), NONE | WAITING));
            }
            for (i, hit) in scan.results(|n| of(n).map(|r| r.votes).or_else(|| known.get(&n).copied()).unwrap_or(0)).enumerate() {
                let old = self.names.get(hit.key).filter(|id| self.works.contains_key(*id)).cloned();
                let id = match (hit.found, old) {
                    (Some(f), _) => {
                        let id = work_id(f);
                        let w = self.works.entry(id.clone()).or_default();
                        changed |= w.found != *f;
                        w.found = f.clone();
                        id
                    }
                    // it cannot be told now, or a service knew it and the new database does not
                    (None, Some(old)) if (hit.several && ratings.is_none()) || (!job.answered.contains(&i) && self.asked.contains_key(hit.key)) => old,
                    (None, _) if hit.several && ratings.is_none() => WAITING.to_string(),
                    (None, _) => NONE.to_string(),
                };
                changed |= self.names.insert(hit.key.to_string(), id.clone()).is_none_or(|old| old != id);
            }
            for i in &job.answered {
                let a = self.asked.entry(scan.wanted[*i].key.clone()).or_insert((now, now));
                a.1 = now;
            }
            if job.changed {
                let used: HashSet<&String> = self.names.values().collect();
                self.works.retain(|id, _| used.contains(id));
            }
            self.files = job.sums;
            self.scanned_at = now;
        }
        if job.asks {
            self.asked_at = if job.ask_failed { now - ASK_AFTER + ASK_RETRY } else { now };
        }
        if ratings.is_some() {
            for w in self.works.values_mut() {
                let r = if w.found.imdb == 0 { None } else { of(w.found.imdb) };
                changed |= w.rating != r;
                w.rating = r;
            }
            self.ratings_at = now;
        }
        if job.wants_ratings {
            self.ratings_failed = ratings.is_none();
        }
        self.checked_at = now;
        Ok(changed)
    }

    fn work(&self, t: &Title, series: bool) -> Option<&Work> {
        self.works.get(self.names.get(&hint_key(t, series))?)
    }

    /// The IMDb rating known for a title, in the catalogue already or not.
    pub fn rating(&self, t: &Title, series: bool) -> Option<Rating> {
        self.work(t, series)?.rating
    }

    /// Puts the IMDb ratings on the titles and fills in what the provider left out: the empty
    /// fields, and a language that was only a guess. The titles' keys stay, so watch positions
    /// and lists do too.
    pub fn fill(&self, cat: &mut Catalog) {
        for (list, series) in [(&mut cat.movies, false), (&mut cat.series, true)] {
            for t in list {
                let key = hint_key(t, series);
                let work = self.names.get(&key).and_then(|id| self.works.get(id));
                if t.details_key.is_some() {
                    // filled in before, maybe with another title's: only the provider's own stays
                    for (field, filled) in [&mut t.tags.year, &mut t.tags.country, &mut t.tags.genre].into_iter().zip(t.details_filled) {
                        if filled {
                            field.clear();
                        }
                    }
                    t.imdb = None;
                }
                let Some(w) = work else { continue };
                let f = &w.found;
                t.details_key = Some(key);
                t.imdb = w.rating;
                t.details_filled = [t.tags.year.is_empty(), t.tags.country.is_empty(), t.tags.genre.is_empty(), t.details_filled[3]];
                if t.details_filled[0] && f.year != 0 {
                    t.tags.year = vec![f.year.to_string()];
                }
                if t.details_filled[1] {
                    t.tags.country = f.countries.clone();
                }
                if t.details_filled[2] {
                    t.tags.genre = f.genres.clone();
                }
                if !f.languages.is_empty() && (t.language_guessed || t.tags.language.is_empty() || t.details_filled[3]) {
                    t.tags.language = f.languages.clone();
                    t.language_guessed = false;
                    t.details_filled[3] = true;
                }
            }
        }
    }

    /// Whether something is known about a catalogue's titles that [`Store::fill`] has not put in.
    pub fn unfilled(&self, cat: &Catalog) -> bool {
        Store::titles(cat).any(|(t, series)| t.details_key.is_none() && self.work(t, series).is_some())
    }

    /// How many of a catalogue's titles are known and rated.
    pub fn counts(&self, cat: &Catalog) -> Counts {
        let mut c = Counts { ratings_at: self.ratings_at, ratings_failed: self.ratings_failed, ..Default::default() };
        for (t, series) in Store::titles(cat) {
            c.titles += 1;
            if let Some(w) = self.work(t, series) {
                c.found += 1;
                c.rated += w.rating.is_some() as usize;
            }
        }
        c
    }

    /// Where IMDb's ratings file is.
    pub fn ratings_url() -> &'static str {
        RATINGS_URL
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Tags;

    /// A gzip of `text`.
    pub(crate) fn gzip(text: &str) -> Vec<u8> {
        let mut v = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
        v.extend(miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6));
        v.extend_from_slice(&[0; 8]); // checksum and size, not read
        v
    }

    /// A details file of these titles: (names, series, number, IMDb number, year, country, genre).
    pub(crate) fn file(source: Source, titles: &[(&str, bool, u32, u32, i32, &str, &str)]) -> Vec<u8> {
        let list = |s: &str| if s.is_empty() { vec![] } else { vec![s.to_string()] };
        let mut text = format!("{HEAD}\n");
        for (names, series, id, imdb, year, country, genre) in titles {
            let (item, tvmaze) = if source == Source::TvMaze { (0, *id) } else { (*id, 0) };
            let f = Found { item, tvmaze, imdb: *imdb, series: *series, year: *year, countries: list(country), languages: vec![], genres: list(genre) };
            text.push_str(&line_of(&f, &names.split('|').map(String::from).collect::<Vec<_>>()).unwrap());
            text.push('\n');
        }
        text.push_str(&end_line(titles.len()));
        text.push('\n');
        gzip(&text)
    }

    pub(crate) fn ratings(list: &[(u32, &str, u32)]) -> Vec<u8> {
        let mut t = String::from("tconst\taverageRating\tnumVotes\n");
        for (n, rating, votes) in list {
            t.push_str(&format!("tt{n:07}\t{rating}\t{votes}\n"));
        }
        gzip(&t)
    }

    fn title(name: &str) -> Title {
        Title { key: key_of(name), title: name.into(), language_guessed: true, tags: Tags { language: vec!["English".into()], ..Default::default() }, ..Default::default() }
    }

    fn dated(name: &str, year: &str) -> Title {
        let mut t = title(name);
        t.tags.year = vec![year.into()];
        t
    }

    fn scan(cat: &Catalog, files: &[(Source, &[u8])]) -> Scan {
        let mut s = Scan::new(cat, |_| true);
        for (source, file) in files {
            s.open(*source);
            for p in file.chunks(7) {
                s.feed(p).unwrap();
            }
            s.close().unwrap();
        }
        s
    }

    fn found(s: &Scan, votes: impl Fn(u32) -> u32) -> Vec<(u32, bool)> {
        s.results(votes).map(|h| (h.found.map_or(0, |f| f.item + f.tvmaze), h.near)).collect()
    }

    #[test]
    fn finds_by_any_name_of_the_right_kind() {
        let cat = Catalog { movies: vec![title("Le Film"), title("Shared Name"), dated("Shared Name", "2004"), title("Nobody Knows"), title("WWE Raw 2025")], series: vec![title("Le Film"), title("Show")], ..Default::default() };
        let w = file(
            Source::Wikidata,
            &[("Le Film|The Film", false, 1, 11, 2001, "France", "Drama"), ("Shared Name", false, 2, 12, 1990, "Italy", ""), ("Shared Name", false, 3, 13, 2004, "Japan", ""), ("Show", true, 4, 0, 2015, "", "")],
        );
        let t = file(Source::TvMaze, &[("Show", true, 9, 14, 2015, "Egypt", "Drama"), ("Le Film", true, 8, 0, 2020, "", "Comedy")]);
        let s = scan(&cat, &[(Source::Wikidata, &w), (Source::TvMaze, &t)]);
        assert_eq!(s.len(), 7);
        assert_eq!(s.imdb_numbers(), [11, 12, 13, 14]);
        let few = found(&s, |_| 0);
        assert_eq!(few, [(1, false), (0, false), (3, false), (0, false), (0, false), (8, false), (4, false)], "a movie is not a series; the year tells");
        assert_eq!(found(&s, |n| if n == 12 { 500_000 } else { 9 })[1], (2, false), "the far better known");
        let hits: Vec<Hit> = s.results(|_| 0).collect();
        assert!(hits[1].several && !hits[3].several);
        let show = hits[6].found.unwrap();
        assert_eq!((show.imdb, show.countries.join(""), show.genres.join("")), (14, "Egypt".into(), "Drama".into()), "TVmaze fills in what Wikidata leaves out");
    }

    #[test]
    fn finds_a_name_written_a_little_differently() {
        let names = ["Fighterr", "The Protege", "The Night Crawlers Return", "Rocky III", "Django Unchaine", "Hunting Grounds", "Bahubali 2 The Conclusion", "باب الحـارة", "اه من حوا", "Okka Magadu", "Double Kill", "Saw 5", "Boot", "Twins", "Haunted Trail", "Green Rush"];
        let mut movies: Vec<Title> = names.iter().map(|n| title(n)).collect();
        movies[5] = dated("Hunting Grounds", "2025");
        movies[8] = dated("اه من حوا", "1962");
        movies[9] = dated("Okka Magadu", "2008");
        let cat = Catalog { movies, ..Default::default() };
        let w = file(
            Source::Wikidata,
            &[
                ("Fighter", false, 1, 0, 2024, "", ""),
                ("Protege", false, 2, 2, 2021, "", ""),
                ("Night Crawlers Return", false, 3, 3, 0, "", ""),
                ("Rocky 3", false, 4, 0, 1982, "", ""),
                ("Django Unchained", false, 5, 5, 2012, "", ""),
                ("Hunting Ground", false, 6, 0, 2025, "", ""),
                ("Bāhubali 2: The Conclusion", false, 7, 0, 2017, "", ""),
                ("باب الحارة", false, 8, 0, 2006, "", ""),
                ("اه من حواء", false, 9, 0, 1962, "", ""),
                ("Okka Magaadu", false, 10, 0, 2008, "", ""),
                ("Double Bill", false, 11, 0, 2003, "", ""),
                ("Saw 6", false, 12, 0, 2009, "", ""),
                ("Bot", false, 13, 0, 2000, "", ""),
                ("Twin", false, 14, 0, 2000, "", ""),
                ("Haunted Trails", false, 15, 15, 1950, "", ""),
                ("The Green Rush", false, 16, 0, 2020, "", ""),
            ],
        );
        let s = scan(&cat, &[(Source::Wikidata, &w)]);
        // the well known: "Protege" and "Django Unchained"; hardly anyone rated "Haunted Trails"
        let got = found(&s, |n| if n == 15 { 23 } else { 50_000 });
        for (i, name) in names.iter().enumerate().take(10) {
            assert_eq!(got[i], (i as u32 + 1, true), "{name}");
        }
        for (i, name) in names.iter().enumerate().skip(10) {
            assert_eq!(got[i], (0, false), "{name} may be another title");
        }
    }

    #[test]
    fn a_near_name_must_be_the_only_one_and_agree() {
        let cat = Catalog { movies: vec![title("Fighterr"), dated("Last Sentinell", "2023"), title("Scoop"), title("Scoopp")], ..Default::default() };
        let w = file(
            Source::Wikidata,
            &[("Fighter", false, 1, 0, 2010, "", ""), ("Fighter", false, 2, 0, 2024, "", ""), ("Last Sentinel", false, 3, 0, 1990, "", ""), ("Scoop", false, 4, 0, 2024, "", "")],
        );
        let s = scan(&cat, &[(Source::Wikidata, &w)]);
        assert_eq!(found(&s, |_| 0), [(0, false), (0, false), (4, false), (4, true)], "two are that near; another year; the name itself first");
    }

    #[test]
    fn a_year_in_the_name_is_the_names_own_first() {
        let cat = Catalog { movies: vec![title("Death Race 2050"), title("Follow Me 2019"), title("Caught in Time 2020")], ..Default::default() };
        let w = file(
            Source::Wikidata,
            &[
                ("Death Race", false, 1, 1, 2008, "", ""),
                ("Death Race 2050", false, 2, 2, 2017, "", ""),
                ("Follow Me", false, 3, 3, 2020, "", ""),
                ("Follow Me", false, 4, 4, 1989, "", ""),
                ("Caught in Time", false, 5, 5, 2001, "", ""),
            ],
        );
        let s = scan(&cat, &[(Source::Wikidata, &w)]);
        // everyone knows the films that are not meant
        assert_eq!(found(&s, |n| if n == 1 || n == 4 { 900_000 } else { 9 }), [(2, false), (3, false), (0, false)], "the whole name; then the year tells; another year");
    }

    #[test]
    fn a_near_name_must_fit_its_shelf_and_age() {
        let on = |name: &str, language: &str, year: &str| {
            let mut t = title(name);
            t.language_guessed = false;
            t.tags.language = vec![language.into()];
            t.tags.year = if year.is_empty() { vec![] } else { vec![year.into()] };
            t
        };
        let cat = Catalog {
            movies: vec![on("Necropoliss", "English", "2026"), on("Never Changee", "English", "2026"), on("The Wedding of the Century", "English", "")],
            series: vec![on("Young Justice L", "Asian", "2026"), on("صائد الغليـلان", "Arabic", ""), on("Old Showw", "English", "2026"), on("New Showw", "English", "2026")],
            ..Default::default()
        };
        let w = file(
            Source::Wikidata,
            &[
                ("Necropolis", false, 1, 91_617, 0, "", ""),
                ("Never Change", false, 2, 37_899_019, 0, "", ""),
                ("Wedding of the Century", false, 3, 13_328_808, 2021, "Finland", ""),
                ("Young Justice", true, 4, 1_641_384, 2010, "USA", "Animation"),
                ("صائد الغليلان", true, 5, 1_734_135, 2016, "USA", "Kids"),
                ("Old Show", true, 6, 0, 2012, "USA", ""),
                ("New Show", true, 7, 0, 2020, "USA", ""),
            ],
        );
        let s = scan(&cat, &[(Source::Wikidata, &w)]);
        let got: Vec<u32> = found(&s, |_| 0).into_iter().map(|x| x.0).collect();
        assert_eq!(got, [0, 2, 0, 0, 5, 0, 7], "too old by its IMDb number; new; only \"the\" differs; another country's; a dubbed cartoon; started long before; a later season");
    }

    #[test]
    fn a_damaged_file_is_an_error() {
        let cat = Catalog { movies: vec![title("Le Film")], ..Default::default() };
        let whole = file(Source::Wikidata, &[("Le Film", false, 1, 11, 2001, "", "")]);
        let mut s = Scan::new(&cat, |_| true);
        for wrong in [&whole[..whole.len() - 12], &gzip("another file\nend\t0\n")[..], &gzip(&format!("{HEAD}\nx\tm\t1\t\t\t\t\t\nend\t5\n"))[..], b"<html>"] {
            s.open(Source::Wikidata);
            assert!(s.feed(wrong).is_err() || s.close().is_err());
        }
        s.open(Source::Wikidata);
        s.feed(&whole).unwrap();
        assert_eq!(s.close().unwrap(), 1);
    }

    fn list(w: &[u8], t: &[u8]) -> String {
        format!(r#"{{"wikidata":{{"sum":"{}","made":"2026-12-25"}},"tvmaze":{{"sum":"{}"}}}}"#, Sum::of(w).text(), Sum::of(t).text())
    }

    fn run(store: &mut Store, cat: &Catalog, list: &str, files: &[(&str, &[u8])], now: i64) -> (Vec<&'static str>, bool) {
        let mut job = store.begin(cat, list, now, false).unwrap();
        let mut asked: Vec<&str> = job.files().iter().map(|s| s.name()).collect();
        if job.wants_ratings() {
            asked.push("ratings");
        }
        for what in &asked {
            let Some(file) = files.iter().find(|f| f.0 == *what) else { continue };
            job.open(what, store).unwrap();
            job.feed(file.1).unwrap();
            job.close().unwrap();
        }
        let changed = store.finish(job, now).unwrap();
        (asked, changed)
    }

    #[test]
    fn a_device_keeps_each_title_once_and_looks_up_only_what_is_new() {
        let day = 86_400;
        let w = file(Source::Wikidata, &[("Le Film", false, 1, 11, 2001, "France", "Drama"), ("Shared Name", false, 2, 12, 1990, "Italy", ""), ("Shared Name", false, 3, 13, 2004, "Japan", "")]);
        let t = file(Source::TvMaze, &[("Show", true, 9, 14, 2015, "Egypt", "Comedy")]);
        let r = ratings(&[(11, "7.5", 900), (12, "6.0", 12), (13, "8.1", 50_000), (14, "8.8", 2_100_000)]);
        let files: [(&str, &[u8]); 3] = [("wikidata", &w), ("tvmaze", &t), ("ratings", &r)];
        let mut own = title("Le Film");
        own.tags.genre = vec!["Comedy".into()];
        let mut one = Catalog { movies: vec![own, title("Shared Name"), title("Nobody Knows")], series: vec![title("Show")], ..Default::default() };
        let mut store = Store::default();
        let l = &list(&w, &t);
        assert!(!store.due(&Catalog::default(), l, 1000, false) && store.due(&one, l, 1000, true));
        assert_eq!(run(&mut store, &one, &list(&w, &t), &files, 1000), (vec!["wikidata", "tvmaze", "ratings"], true));
        assert!(!store.due(&one, l, 1000 + day, false));

        let mut store = Store::from_text(&store.to_text());
        store.fill(&mut one);
        let m = |i: usize| &one.movies[i];
        assert_eq!((m(0).tags.year[0].as_str(), m(0).tags.country[0].as_str(), m(0).tags.genre[0].as_str()), ("2001", "France", "Comedy"), "the provider's own stay");
        assert_eq!((m(0).imdb.map(|r| r.label()), m(1).tags.country[0].as_str()), (Some("7.5".into()), "Japan"), "the far better known");
        assert!(m(2).tags.year.is_empty() && m(2).imdb.is_none());
        assert_eq!((one.series[0].tags.genre[0].as_str(), one.series[0].imdb.map(|r| r.votes_label())), ("Comedy", Some("2.1M".into())));
        let c = store.counts(&one);
        assert_eq!((c.titles, c.found, c.rated, c.ratings_at, c.ratings_failed), (4, 3, 3, 1000, false));

        // another provider lists two of them too: nothing is kept twice, only its new title is looked up
        let two = Catalog { movies: vec![title("Le Film"), title("New One")], series: vec![title("Show")], ..Default::default() };
        let works = store.works.len();
        assert!(store.due(&two, l, 2000, false) && !store.due(&two, l, 2000, true), "a TV waits a day for one title");
        assert!(store.due(&two, l, 1000 + day, true));
        let job = store.begin(&two, l, 2000, true).unwrap();
        assert_eq!((job.scan.as_ref().unwrap().len(), job.wants_ratings()), (1, false), "nor does it read IMDb's file for it");
        assert_eq!(run(&mut store, &two, &list(&w, &t), &files, 2000).0, ["wikidata", "tvmaze", "ratings"]);
        assert_eq!((store.works.len(), store.counts(&two).found), (works, 2));

        // a week later: only the ratings are read
        assert!(!store.due(&one, l, 2000 + 6 * day, false) && store.due(&one, l, 2000 + 7 * day, false));
        assert_eq!(run(&mut store, &one, &list(&w, &t), &files, 2000 + 7 * day), (vec!["ratings"], false));
        // a new version of the app with another database: every title is looked up again
        let w2 = file(Source::Wikidata, &[("Nobody Knows", false, 5, 0, 2020, "Spain", "")]);
        let files2: [(&str, &[u8]); 3] = [("wikidata", &w2), ("tvmaze", &t), ("ratings", &r)];
        let job = store.begin(&one, &list(&w2, &t), 2000 + 14 * day, true).unwrap();
        assert_eq!(job.scan.as_ref().unwrap().len(), 4);
        assert!(run(&mut store, &one, &list(&w2, &t), &files2, 2000 + 14 * day).1);
        assert_eq!((store.counts(&one).found, store.works.len()), (2, 2), "what it no longer holds is forgotten");
        store.fill(&mut one);
        let m = |i: usize| &one.movies[i];
        assert!(m(0).tags.year.is_empty() && m(0).imdb.is_none() && m(0).tags.genre == ["Comedy"], "what was filled in before goes, the provider's own stays");
        assert_eq!((m(2).tags.year.concat(), one.series[0].tags.country.concat()), ("2020".into(), "Egypt".into()));
    }

    fn answer(rows: &[(&str, &str, &str)]) -> String {
        let row = |(f, p, vs): &(&str, &str, &str)| format!(r#"{{"f":{{"value":"x/{f}"}},"p":{{"value":"{p}"}},"vs":{{"value":"{vs}"}}}}"#);
        format!(r#"{{"results":{{"bindings":[{}]}}}}"#, rows.iter().map(row).collect::<Vec<_>>().join(","))
    }

    #[test]
    fn only_what_the_provider_added_since_is_asked_about() {
        assert_eq!((unix_day("1970-01-01"), unix_day("2026-12-25"), unix_day("soon")), (Some(0), Some(1_798_156_800), None));
        let made = 1_798_156_800;
        let w = file(Source::Wikidata, &[("Old Film", false, 1, 11, 2001, "France", "Drama"), ("Twice", false, 2, 12, 1990, "Italy", "War")]);
        let r = ratings(&[(11, "7.5", 900), (12, "6.0", 12), (21, "8.0", 20_000)]);
        let l = &format!(r#"{{"wikidata":{{"sum":"{}","made":"2026-12-25"}}}}"#, Sum::of(&w).text());
        let since = |mut t: Title, days: i64| {
            t.added = made + days * DAY;
            t
        };
        let mut cat = Catalog {
            movies: vec![since(title("Old Film"), -1), since(title("Unknown Before"), -1), since(title("Twice"), 1), since(title("Brand New"), 2), since(title("Nobody Knows"), 3)],
            series: vec![since(title("New Show"), 4), since(title("مسلسل"), 4)],
            ..Default::default()
        };
        let mut store = Store::default();
        let now = made + 10 * DAY;
        // reads the files, asks, and gives each question's answer
        let go = |store: &mut Store, cat: &Catalog, now: i64, slow: bool, answers: &mut dyn FnMut(&Question) -> Option<String>| {
            assert!(store.due(cat, l, now, slow));
            let mut job = store.begin(cat, l, now, slow).unwrap();
            let read = |job: &mut Job, what: &str, f: &[u8]| {
                job.open(what, store).unwrap();
                job.feed(f).unwrap();
                job.close().unwrap();
            };
            if !job.files().is_empty() {
                read(&mut job, "wikidata", &w);
            }
            let mut n = 0;
            while let Some(q) = job.question() {
                n += 1;
                job.answer(answers(&q).as_deref());
            }
            if job.wants_ratings() {
                read(&mut job, "ratings", &r);
            }
            (store.finish(job, now).unwrap(), n)
        };
        // no connection: the database still tells, and the questions wait an hour
        assert_eq!(go(&mut store, &cat, now, false, &mut |_| None), (true, 1));
        store.fill(&mut cat);
        assert_eq!((cat.movies[0].tags.year.concat(), cat.movies[2].tags.year.concat()), ("2001".into(), "1990".into()));
        assert!(!store.due(&cat, l, now + 1800, false));
        // then they are asked, about the five new ones only
        let mut asked = vec![];
        let mut good = |q: &Question| {
            asked.push(q.clone());
            Some(match &q.query {
                Some(_) => answer(&[
                    ("Q20", "name", "Twice"), ("Q20", "imdb", "tt0000021"), ("Q20", "year", "2026"), ("Q20", "kind", "Q9"), ("Q20", "country", "Q79"),
                    ("Q22", "name", "Brand New"), ("Q22", "year", "2026"), ("Q22", "kind", "Q9"), ("Q22", "genre", "Q8"),
                    ("Q9", "label", "film"), ("Q79", "label", "Egypt"), ("Q8", "label", "comedy film"),
                ]),
                None => r#"[{"show":{"id":5,"name":"New Show","premiered":"2026-11-01","genres":["Drama"]}},{"show":{"id":6,"name":"New Shows"}}]"#.into(),
            })
        };
        let now = now + 3600;
        assert_eq!(go(&mut store, &cat, now, false, &mut good), (true, 2), "one to Wikidata, and one to TVmaze: it has no Arabic names");
        let q = asked[0].query.as_ref().unwrap();
        assert!(["Twice", "Brand New", "Nobody Knows", "New Show", "مسلسل"].iter().all(|n| q.contains(&format!("\"{n}\""))));
        assert!(!q.contains("Old Film") && !q.contains("Unknown Before"), "not what the database had its chance with");
        assert!(asked[1].url.ends_with("/search/shows?q=New%20Show"));
        store = Store::from_text(&store.to_text());
        store.fill(&mut cat);
        let m = &cat.movies;
        assert_eq!((m[2].tags.year.concat(), m[2].tags.country.concat(), m[2].tags.genre.len(), m[2].imdb.map(|r| r.votes)), ("2026".into(), "Egypt".into(), 0, Some(20_000)), "the new film, not the old one of its name, and nothing of the old one's stays");
        assert_eq!((m[3].tags.genre.concat(), cat.series[0].tags.year.concat()), ("Comedy".into(), "2026".into()));
        // nothing more, until the two nobody knew are asked about after a week, then after a month
        assert!(!store.due(&cat, l, now + 6 * DAY, false));
        store.ratings_at = now + 1000 * DAY;
        for (days, due) in [(6, false), (7, true)] {
            assert_eq!(store.due(&cat, l, now + days * DAY, true), due);
        }
        assert_eq!(go(&mut store, &cat, now + 7 * DAY, true, &mut |_| Some(answer(&[]))), (false, 1));
        assert!(!store.due(&cat, l, now + 20 * DAY, true) && store.due(&cat, l, now + 37 * DAY, true) && !store.due(&cat, l, now + 181 * DAY, true));

        // a provider that lists everything as new: the newest first, so many a day
        let many = Catalog { movies: (0..700).map(|i| since(title(&format!("Film {i:03} x")), 1 + i)).collect(), ..Default::default() };
        let mut store = Store::default();
        assert_eq!(go(&mut store, &many, now, true, &mut |_| unreachable!()).1, 0, "the database first");
        let mut first = String::new();
        assert_eq!(go(&mut store, &many, now, true, &mut |q| {
            first += q.query.as_ref().unwrap();
            Some(answer(&[]))
        }), (false, 3));
        assert!(first.contains("Film 699 x") && first.contains("Film 400 x") && !first.contains("Film 399 x"));
        assert!(!store.due(&many, l, now + 1000, true) && store.due(&many, l, now + DAY, true));
    }

    #[test]
    fn what_a_service_found_outlives_a_new_database() {
        let w = file(Source::Wikidata, &[("Old Film", false, 1, 11, 2001, "", "")]);
        let l = |w: &[u8]| format!(r#"{{"wikidata":{{"sum":"{}","made":"2026-12-25"}}}}"#, Sum::of(w).text());
        let mut new = title("Brand New");
        new.added = 1_798_156_800 + DAY;
        let cat = Catalog { movies: vec![new, title("Old Film")], ..Default::default() };
        let mut store = Store::default();
        let mut go = |w: &[u8], now: i64| {
            let mut job = store.begin(&cat, &l(w), now, true).unwrap();
            job.open("wikidata", &store).unwrap();
            job.feed(w).unwrap();
            job.close().unwrap();
            while job.question().is_some() {
                job.answer(Some(&answer(&[("Q22", "name", "Brand New"), ("Q22", "year", "2026"), ("Q22", "kind", "Q9"), ("Q9", "label", "film")])));
            }
            store.finish(job, now).unwrap();
            store.counts(&cat).found
        };
        assert_eq!(go(&w, 1_798_156_800 + 2 * DAY), 2);
        assert_eq!(go(&file(Source::Wikidata, &[("Another", false, 7, 0, 1999, "", "")]), 1_798_156_800 + 3 * DAY), 1, "the one a service knew stays");
    }

    #[test]
    fn without_the_ratings_the_details_still_come() {
        let w = file(Source::Wikidata, &[("Le Film", false, 1, 11, 2001, "France", "Drama"), ("Shared Name", false, 2, 12, 1990, "Italy", ""), ("Shared Name", false, 3, 13, 2004, "Japan", "")]);
        let r = ratings(&[(11, "7.5", 900), (13, "8.1", 50_000)]);
        let cat = Catalog { movies: vec![title("Le Film"), title("Shared Name")], ..Default::default() };
        let mut store = Store::default();
        // a file is missing: nothing is taken
        let job = store.begin(&cat, &list(&w, b""), 1000, false).unwrap();
        assert!(store.finish(job, 1000).is_err() && store.counts(&cat).found == 0);
        assert!(store.begin(&cat, "<html>", 1000, false).is_err() && !store.due(&cat, "<html>", 1000, false));
        // nor is a file that is not the one the list names
        let mut job = store.begin(&cat, &list(b"newer", b""), 1000, false).unwrap();
        job.open("wikidata", &store).unwrap();
        job.feed(&w).unwrap();
        assert!(job.close().is_err());
        assert_eq!(status_lines(&store.counts(&cat), Doing::Reading), ("Looking up…".into(), "Looking up…".into()));
        let only_w = &format!(r#"{{"wikidata":{{"sum":"{}"}}}}"#, Sum::of(&w).text());
        assert!(run(&mut store, &cat, only_w, &[("wikidata", &w)], 1000).1);
        let c = store.counts(&cat);
        assert_eq!((c.found, c.rated, c.ratings_failed), (1, 0, true));
        assert_eq!(status_lines(&c, Doing::Nothing), ("1 of 2 titles".into(), "Couldn't download".into()));
        assert_eq!(status_lines(&Counts { titles: 23_734, found: 1_200_000, ..c }, Doing::Failed).0, "1,200,000 of 23,734 titles");
        // a day later the ratings are tried again, and then the title they tell
        assert!(!store.due(&cat, only_w, 2000, false) && store.due(&cat, only_w, 1000 + 86_400, false));
        assert_eq!(run(&mut store, &cat, only_w, &[("wikidata", &w), ("ratings", &r)], 90_000).0, ["ratings"]);
        assert!(store.due(&cat, only_w, 90_001, false));
        assert_eq!(run(&mut store, &cat, only_w, &[("wikidata", &w), ("ratings", &r)], 90_001).0, ["wikidata", "ratings"]);
        let c = store.counts(&cat);
        assert_eq!((c.found, c.rated, c.ratings_failed), (2, 2, false));
    }
}
