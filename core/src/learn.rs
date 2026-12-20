//! Habits of one provider, learned from its lists at sync time.
//!
//! - **Bracket codes.** Some providers mark titles with short codes in brackets ("[AC]",
//!   "(D)", "[NET]") that are not part of the name. A bracketed word of 1–5 Latin letters
//!   that repeats across many movie and series names, and that is not a quality, year or
//!   audio word, is such a code and is removed from names.
//! - **Channel prefixes.** Some providers start channel names with a code ("US: CNN",
//!   "DE| ZDF"). Where most channels of a live category start with a code (the same one,
//!   or one per country in a mixed category), it is removed from the shown name; it is read as a country when the word file knows the code
//!   and the category gives no country.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::tags::{is_year, Row, BRACKET, PREFIX, QUALS};
use crate::words::{words, Meaning};

/// How often a bracketed word must appear before it is read as a code.
pub const MIN_CODE_COUNT: usize = 8;
/// How many channels of a category, at least, must share a prefix.
pub const MIN_PREFIXED: usize = 3;

/// What was learned about one provider.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Habits {
    /// Bracket codes, upper case ("AC", "NET").
    #[serde(default)]
    pub codes: BTreeSet<String>,
    /// Live categories whose channel names start with a code to remove.
    #[serde(default)]
    pub prefixed_categories: BTreeSet<String>,
}

fn is_code_word(v: &str) -> bool {
    let n = v.chars().count();
    (1..=5).contains(&n)
        && v.chars().all(|c| c.is_ascii_alphabetic())
        && !QUALS.contains(&v)
        && !is_year(v)
        && !words().lookup(&v.to_lowercase()).iter().any(|(m, _)| matches!(m, Meaning::Audio(_) | Meaning::Quality(_)))
}

/// Learns the habits from the movie, series and live rows.
pub fn learn(movies: &[Row], series: &[Row], live: &[Row]) -> Habits {
    let mut h = Habits::default();
    let mut count: HashMap<String, usize> = HashMap::new();
    for r in movies.iter().chain(series) {
        for c in BRACKET.captures_iter(&r.raw).flatten() {
            let v = c.get(1).map(|m| m.as_str().trim().to_uppercase()).unwrap_or_default();
            if is_code_word(&v) {
                *count.entry(v).or_insert(0) += 1;
            }
        }
    }
    h.codes = count.into_iter().filter(|(_, n)| *n >= MIN_CODE_COUNT).map(|(c, _)| c).collect();

    let mut by_cat: HashMap<&str, (usize, usize)> = HashMap::new();
    for r in live {
        let e = by_cat.entry(r.category.as_str()).or_default();
        e.0 += 1;
        if PREFIX.is_match(&r.raw).unwrap_or(false) {
            e.1 += 1;
        }
    }
    for (cat, (n, prefixed)) in by_cat {
        if prefixed >= MIN_PREFIXED && prefixed * 2 > n {
            h.prefixed_categories.insert(cat.to_string());
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns() {
        let row = |cat: &str, raw: &str| Row { category: cat.into(), raw: raw.into(), ..Default::default() };
        let movies: Vec<Row> = (0..9).map(|i| row("", &format!("[XY] Made Up {i}"))).chain([row("", "[SD] Other"), row("", "(2020) Other")]).collect();
        let live = vec![row("A", "ZZ: One"), row("A", "ZZ: Two"), row("A", "ZZ| Three"), row("A", "Four"), row("B", "QQ: One"), row("B", "Two"), row("B", "Three"), row("C", "AA: One"), row("C", "BB: Two"), row("C", "CC| Three")];
        let h = learn(&movies, &[], &live);
        assert_eq!(h.codes.iter().cloned().collect::<Vec<_>>(), ["XY"]);
        assert_eq!(h.prefixed_categories.iter().cloned().collect::<Vec<_>>(), ["A", "C"]);
    }
}
