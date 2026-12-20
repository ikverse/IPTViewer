//! The shared word file (`shared/words.json`), built into the program.
//!
//! Every word is stored normalised (see [`crate::tags::norm`]), so lookups compare normalised
//! tokens. Multi-word entries ("box office", "رسوم متحركة") are matched as phrases, longest
//! first. One phrase may mean several things ("حركة ومغامرة" is Action and Adventure).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::Deserialize;

use crate::tags::norm;

/// The word file as shipped.
pub const WORDS_JSON: &str = include_str!("../../shared/words.json");

/// Where a genre applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    All,
    Titles,
    Channels,
}

/// What a word means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// A language; `country` is what it means in a channel category ("TURKY CHANNELS").
    Language { name: String, country: Option<String> },
    Country(String),
    Genre { name: String, scope: Scope },
    Collection(String),
    Audio(String),
    Quality(String),
    /// "Movies", "Series" or "Channels".
    Type(String),
    /// A generic word that is never part of an actor's name.
    NotActor,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    short: Vec<String>,
    #[serde(default)]
    codes: Vec<String>,
    #[serde(default)]
    country: Option<String>,
    #[serde(default, rename = "for")]
    scope: Option<Scope>,
}

#[derive(Deserialize)]
struct Script {
    language: String,
    ranges: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    languages: Vec<Entry>,
    countries: Vec<Entry>,
    genres: Vec<Entry>,
    collections: Vec<Entry>,
    audio: Vec<Entry>,
    qualities: Vec<Entry>,
    types: Vec<Entry>,
    not_actor: Vec<String>,
    scripts: Vec<Script>,
}

/// The loaded word file.
pub struct Words {
    /// normalised phrase -> meanings, with whether the phrase is also understood in search
    phrases: HashMap<String, Vec<(Meaning, bool)>>,
    longest: usize,
    /// upper-case channel prefix code -> country
    codes: HashMap<String, String>,
    scripts: Vec<(String, Vec<(u32, u32)>)>,
    countries: HashSet<String>,
}

/// The word file, read once.
pub fn words() -> &'static Words {
    static W: LazyLock<Words> = LazyLock::new(|| Words::parse(WORDS_JSON).expect("shared/words.json is valid"));
    &W
}

impl Words {
    /// Reads a word file in the shared format.
    pub fn parse(json: &str) -> Result<Words, String> {
        let f: File = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut w = Words { phrases: HashMap::new(), longest: 1, codes: HashMap::new(), scripts: Vec::new(), countries: HashSet::new() };
        let put = |w: &mut Words, text: &str, m: Meaning, search: bool| {
            let p = norm(text);
            if p.is_empty() {
                return;
            }
            w.longest = w.longest.max(p.split(' ').count());
            let list = w.phrases.entry(p).or_default();
            if !list.iter().any(|(x, _)| *x == m) {
                list.push((m, search));
            }
        };
        for e in &f.languages {
            let m = Meaning::Language { name: e.name.clone(), country: e.country.clone() };
            e.words.iter().for_each(|x| put(&mut w, x, m.clone(), true));
            e.short.iter().for_each(|x| put(&mut w, x, m.clone(), false));
        }
        for e in &f.countries {
            let m = Meaning::Country(e.name.clone());
            w.countries.insert(e.name.clone());
            e.words.iter().for_each(|x| put(&mut w, x, m.clone(), true));
            e.short.iter().for_each(|x| put(&mut w, x, m.clone(), false));
            for c in &e.codes {
                w.codes.insert(c.to_uppercase(), e.name.clone());
            }
        }
        for e in &f.genres {
            let m = Meaning::Genre { name: e.name.clone(), scope: e.scope.unwrap_or(Scope::All) };
            let search = e.scope != Some(Scope::Channels);
            e.words.iter().for_each(|x| put(&mut w, x, m.clone(), search));
            e.short.iter().for_each(|x| put(&mut w, x, m.clone(), false));
        }
        for (list, mk) in [
            (&f.collections, Meaning::Collection as fn(String) -> Meaning),
            (&f.audio, Meaning::Audio as fn(String) -> Meaning),
            (&f.qualities, Meaning::Quality as fn(String) -> Meaning),
            (&f.types, Meaning::Type as fn(String) -> Meaning),
        ] {
            for e in list {
                let m = mk(e.name.clone());
                e.words.iter().for_each(|x| put(&mut w, x, m.clone(), true));
                e.short.iter().for_each(|x| put(&mut w, x, m.clone(), false));
            }
        }
        for x in &f.not_actor {
            put(&mut w, x, Meaning::NotActor, false);
        }
        for s in &f.scripts {
            let mut ranges = Vec::new();
            for r in &s.ranges {
                let (a, b) = r.split_once('-').ok_or(format!("bad range {r}"))?;
                let a = u32::from_str_radix(a.trim(), 16).map_err(|e| e.to_string())?;
                let b = u32::from_str_radix(b.trim(), 16).map_err(|e| e.to_string())?;
                ranges.push((a, b));
            }
            w.scripts.push((s.language.clone(), ranges));
        }
        Ok(w)
    }

    /// The meanings of a normalised phrase.
    pub fn lookup(&self, phrase: &str) -> &[(Meaning, bool)] {
        self.phrases.get(phrase).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Splits normalised tokens into known phrases (longest first) and unknown tokens.
    /// Returns, in order, `(token range, meanings)`; meanings are empty for unknown tokens.
    pub fn scan<'a>(&'a self, tokens: &[&str]) -> Vec<(std::ops::Range<usize>, &'a [(Meaning, bool)])> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            let mut hit = None;
            for n in (1..=self.longest.min(tokens.len() - i)).rev() {
                let p = tokens[i..i + n].join(" ");
                if let Some(m) = self.phrases.get(&p) {
                    hit = Some((n, m.as_slice()));
                    break;
                }
            }
            match hit {
                Some((n, m)) => {
                    out.push((i..i + n, m));
                    i += n;
                }
                None => {
                    out.push((i..i + 1, &[][..]));
                    i += 1;
                }
            }
        }
        out
    }

    /// The country a channel-name prefix code stands for ("UK" -> "UK", "DE" -> "Germany").
    pub fn country_of_code(&self, code: &str) -> Option<&str> {
        self.codes.get(&code.to_uppercase()).map(|s| s.as_str())
    }

    /// Whether a name is a country in the file.
    pub fn is_country(&self, name: &str) -> bool {
        self.countries.contains(name)
    }

    /// The language a title's script shows: the script with the most letters (Latin is not
    /// counted). Ties go to the script listed first in the file.
    pub fn script_language(&self, text: &str) -> Option<&str> {
        let mut best: Option<(&str, usize)> = None;
        for (lang, ranges) in &self.scripts {
            let n = text
                .chars()
                .filter(|c| c.is_alphabetic() && ranges.iter().any(|(a, b)| (*a..=*b).contains(&(*c as u32))))
                .count();
            if n > 0 && best.is_none_or(|(_, m)| n > m) {
                best = Some((lang, n));
            }
        }
        best.map(|b| b.0)
    }

    /// Words understood in search: normalised word -> meaning (not the short forms, not
    /// channel-only genres). Type words win over a genre spelled the same.
    pub fn search_words(&self) -> HashMap<String, Meaning> {
        let mut out = HashMap::new();
        for (p, ms) in &self.phrases {
            if p.contains(' ') {
                continue;
            }
            let pick = ms
                .iter()
                .filter(|(m, s)| *s && !matches!(m, Meaning::NotActor))
                .map(|(m, _)| m)
                .min_by_key(|m| match m {
                    Meaning::Type(_) => 0,
                    Meaning::Language { .. } => 1,
                    Meaning::Country(_) => 2,
                    Meaning::Genre { .. } => 3,
                    _ => 4,
                });
            if let Some(m) = pick {
                out.insert(p.clone(), m.clone());
            }
        }
        out
    }

    /// Multi-word phrases understood in search (normalised phrase -> meaning).
    pub fn search_phrases(&self) -> Vec<(String, Meaning)> {
        let mut out: Vec<(String, Meaning)> = self
            .phrases
            .iter()
            .filter(|(p, _)| p.contains(' '))
            .filter_map(|(p, ms)| ms.iter().find(|(m, s)| *s && !matches!(m, Meaning::NotActor | Meaning::Type(_))).map(|(m, _)| (p.clone(), m.clone())))
            .collect();
        out.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        out
    }

    /// Genres named in a provider genre field ("Drama / كوميديا", "Action & Adventure").
    pub fn genres_in_field(&self, field: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for part in field.split(['/', ',', ';', '،', '|']) {
            let n = norm(part);
            let toks: Vec<&str> = n.split(' ').filter(|t| !t.is_empty()).collect();
            for (_, ms) in self.scan(&toks) {
                for (m, _) in ms {
                    if let Meaning::Genre { name, scope } = m {
                        if *scope != Scope::Channels {
                            crate::tags::add(&mut out, name);
                        }
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_reads() {
        let w = words();
        assert!(matches!(w.lookup("turky")[0].0, Meaning::Language { .. }));
        assert_eq!(w.country_of_code("de"), Some("Germany"));
        assert_eq!(w.country_of_code("AR"), None, "AR usually means Arabic in channel lists");
        assert_eq!(w.genres_in_field("حركة ومغامرة / Sci-Fi & Fantasy"), ["Action", "Adventure", "Sci-fi", "Fantasy"]);
        assert_eq!(w.genres_in_field("دراما"), ["Drama"]);
        assert_eq!(w.script_language("Время"), Some("Russian"));
        assert_eq!(w.script_language("東京物語"), Some("Chinese"));
        assert_eq!(w.script_language("となりのトトロ"), Some("Japanese"));
        assert_eq!(w.script_language("기생충"), Some("Korean"));
        assert_eq!(w.script_language("Batman"), None);
    }
}
