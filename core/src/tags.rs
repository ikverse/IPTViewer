//! Name and tag rules, for any Xtream provider.
//!
//! Tags come first from the provider's own fields (a series' genre and release date), then
//! from the category name read in parts ("EN | 2026| اجنبي", "ADEL EMAM | عادل امام",
//! "RAMADAN 2026 EGYPT HD") and from the raw title ("HD الكينج", "[SD] Knight And Day",
//! "BEIN SPORT 1 H265 FHD 4M"). Which words mean what comes from the shared word file
//! (`shared/words.json`, see [`crate::words`]); habits of one provider (bracket codes,
//! channel prefixes) are learned from its lists (see [`crate::learn`]). Copies of one title
//! are merged into one entry carrying all their tags.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use fancy_regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::js::{self, ci, collapse_ws, is_match, len16, replace_str, replace_with, rx, trim, Gated};
use crate::learn::Habits;
use crate::ratings::Rating;
use crate::words::{words, Meaning, Scope};

// ---------------------------------------------------------------- facets and tags

/// The eight kinds of tag, in the mockup's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Facet {
    Language,
    Country,
    Year,
    Genre,
    Quality,
    Collection,
    Actor,
    Audio,
}

impl Facet {
    pub const ALL: [Facet; 8] = [
        Facet::Language,
        Facet::Country,
        Facet::Year,
        Facet::Genre,
        Facet::Quality,
        Facet::Collection,
        Facet::Actor,
        Facet::Audio,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Facet::Language => "Language",
            Facet::Country => "Country",
            Facet::Year => "Year",
            Facet::Genre => "Genre",
            Facet::Quality => "Quality",
            Facet::Collection => "Collection",
            Facet::Actor => "Actor",
            Facet::Audio => "Audio",
        }
    }
    pub fn from_name(s: &str) -> Option<Facet> {
        Facet::ALL.into_iter().find(|f| f.name() == s)
    }
}

/// The tags of one title, channel or category. Each list keeps first-seen order (except
/// Quality, which is sorted 4K, FHD, HD, SD, CAM, and Year, which holds at most one value).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tags {
    pub language: Vec<String>,
    pub country: Vec<String>,
    pub year: Vec<String>,
    pub genre: Vec<String>,
    pub quality: Vec<String>,
    pub collection: Vec<String>,
    pub actor: Vec<String>,
    pub audio: Vec<String>,
}

impl Tags {
    pub fn get(&self, f: Facet) -> &Vec<String> {
        match f {
            Facet::Language => &self.language,
            Facet::Country => &self.country,
            Facet::Year => &self.year,
            Facet::Genre => &self.genre,
            Facet::Quality => &self.quality,
            Facet::Collection => &self.collection,
            Facet::Actor => &self.actor,
            Facet::Audio => &self.audio,
        }
    }
    pub fn get_mut(&mut self, f: Facet) -> &mut Vec<String> {
        match f {
            Facet::Language => &mut self.language,
            Facet::Country => &mut self.country,
            Facet::Year => &mut self.year,
            Facet::Genre => &mut self.genre,
            Facet::Quality => &mut self.quality,
            Facet::Collection => &mut self.collection,
            Facet::Actor => &mut self.actor,
            Facet::Audio => &mut self.audio,
        }
    }
    pub fn has(&self, f: Facet, v: &str) -> bool {
        self.get(f).iter().any(|x| x == v)
    }
    pub fn is_empty(&self) -> bool {
        Facet::ALL.iter().all(|f| self.get(*f).is_empty())
    }
}

/// `add(arr, v)`: push a non-empty value once.
pub(crate) fn add(arr: &mut Vec<String>, v: &str) {
    if !v.is_empty() && !arr.iter().any(|x| x == v) {
        arr.push(v.to_string());
    }
}

pub const QUALS: [&str; 5] = ["4K", "FHD", "HD", "SD", "CAM"];

fn qual_index(q: &str) -> i32 {
    QUALS.iter().position(|x| *x == q).map(|i| i as i32).unwrap_or(-1)
}
/// `byQuality`.
pub fn by_quality(a: &str, b: &str) -> Ordering {
    qual_index(a).cmp(&qual_index(b))
}

const COLORS: [&str; 18] = [
    "#8A4B2A", "#4A3A1C", "#28303E", "#3A1F1F", "#1F3A5A", "#2A3A4A", "#6E3A1E", "#2F4A3A", "#5A2A3A",
    "#5A3A6A", "#1F3F6A", "#6A2A1F", "#1F6A4A", "#3A5A9A", "#4A4A1F", "#33304A", "#24402E", "#7A2E2E",
];

/// `hash`: 32-bit hash over code points (used for the tile colour).
pub fn hash(s: &str) -> u32 {
    let mut h: u32 = 7;
    for c in s.chars() {
        h = h.wrapping_mul(31).wrapping_add(c as u32);
    }
    h
}
/// The tile colour the mockup gives a key.
pub fn color_of(key: &str) -> &'static str {
    COLORS[(hash(key) as usize) % COLORS.len()]
}

// ---------------------------------------------------------------- small helpers

/// `YEAR = /^(19|20)\d\d$/`
pub(crate) fn is_year(w: &str) -> bool {
    let b = w.as_bytes();
    b.len() == 4 && (b.starts_with(b"19") || b.starts_with(b"20")) && b[2].is_ascii_digit() && b[3].is_ascii_digit()
}

/// The year of a provider date field ("2019-11-20", "2019").
pub fn year_of_date(s: &str) -> String {
    let y: String = s.trim().chars().take(4).collect();
    if is_year(&y) { y } else { String::new() }
}

fn is_arabic_letter(c: char) -> bool {
    ('\u{0600}'..='\u{06FF}').contains(&c) && c.is_alphabetic()
}
fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || (('\u{00C0}'..='\u{024F}').contains(&c) && c.is_alphabetic())
}

// ---------------------------------------------------------------- regexes

const NB: &str = "(?<![A-Za-z0-9])";
const NA: &str = "(?![A-Za-z0-9])";
// These four look before and after their match, which only the slow engine can do; each
// has a fast stand-in without the looks (see `Gated`).
static Q_RX: LazyLock<Gated> = LazyLock::new(|| {
    Gated::new(&format!("{NB}({}|{}|{}|{}|{}|{}){NA}", ci("4K"), ci("UHD"), ci("FHD"), ci("HD"), ci("SD"), ci("CAM")), &[NB, NA])
});
static CODEC_RX: LazyLock<Gated> = LazyLock::new(|| {
    Gated::new(&format!("{NB}({}\\+?|{}\\.?265|720{}?|1080{}?){NA}", ci("HEVC"), ci("H"), ci("P"), ci("P")), &[NB, NA])
});
static RATE_RX: LazyLock<Gated> = LazyLock::new(|| Gated::new(&format!("{NB}([0-9]+(?:/[0-9]+)?[mMkK]){NA}"), &[NB, NA]));
static TIER_RX: LazyLock<Gated> = LazyLock::new(|| {
    let w: Vec<String> = ["MINI", "LOW", "NANO", "HQ", "PURE", "POWER"].iter().map(|w| ci(w)).collect();
    Gated::new(&format!("{NB}({}){NA}", w.join("|")), &[NB, NA])
});
static CAT_TO_YEAR: LazyLock<Regex> = LazyLock::new(|| rx("TO[WS]+(19|20)[0-9][0-9]"));
static CAT_RANGE: LazyLock<Regex> = LazyLock::new(|| rx("(19|20)[0-9][0-9][WS]*-[WS]*(19|20)[0-9][0-9]"));
static CAT_DASH: LazyLock<Regex> = LazyLock::new(|| rx("[WS]+[-–][WS]+"));
pub(crate) static BRACKET: LazyLock<Regex> = LazyLock::new(|| rx(r"[\[(]([^\])]*)[\])]"));
static EMPTY_BRACKETS: LazyLock<Regex> = LazyLock::new(|| rx(r"[\[(][WS]*[\])]"));
static UNCLOSED_YEAR: LazyLock<Regex> = LazyLock::new(|| rx(r"[\[(][WS]*((?:19|20)[0-9][0-9])[WS]*$"));
static DUB_END: LazyLock<Regex> = LazyLock::new(|| rx("[WS\\-–\\\\/|]*(مدبلج|مترجم)[WS]*$"));
static SUB_LANG_END: LazyLock<Regex> = LazyLock::new(|| rx("(?:^|[WS])(FR|SP|IT|RU)[WS]*$"));
static YEAR_END: LazyLock<Regex> = LazyLock::new(|| rx("[WS]((?:19|20)[0-9][0-9])[WS]*$"));
static NOT_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}]+").unwrap());
/// Season or part words at the end of a series name: "S01-S04", "S3 - S6", "Season 2",
/// "Part 1", "الموسم الثاني", "الجزء 3", "م 1-2", "ج2".
const NOT_AFTER_ARABIC: &str = r"(?<![\x{0621}-\x{064A}])";
static SEASON_END: LazyLock<Gated> = LazyLock::new(|| {
    Gated::new(concat!(
        r"[WS\-–:|/\\(\[]*(?:",
        r"\b[sS][0-9]{1,2}(?:[WS]*[-–&][WS]*[sS]?[0-9]{1,2})?",
        r"|\b(?i:seasons?)[WS]*[0-9]{1,2}(?:[WS]*[-–&][WS]*[0-9]{1,2})?",
        r"|\b(?i:part)[WS]*[0-9]{1,2}",
        r"|(?:الموسم|الجزء|موسم|جزء)[WS]*(?:[0-9]{1,2}|[\x{0621}-\x{064A}]+(?:[WS]+عشر)?)",
        r"|(?<![\x{0621}-\x{064A}])[مج][WS]*[0-9]{1,2}(?:[WS]*[-–][WS]*[0-9]{1,2})?",
        r")[WS)\]]*$"
    ), &[NOT_AFTER_ARABIC, r"\b"])
});
/// A channel-name prefix code: "US: ", "DZ| ", "VIP AT: " (one short word may come first).
pub(crate) static PREFIX: LazyLock<Regex> = LazyLock::new(|| rx(r"^[WS]*(?:[A-Za-z]{2,4}[WS]+)?([A-Za-z]{2,4})[WS]*[:|][WS]*"));

// ---------------------------------------------------------------- norm and keyOf

fn fold_arabic_letters(c: char) -> char {
    match c {
        '\u{0623}' | '\u{0625}' | '\u{0622}' | '\u{0671}' => '\u{0627}', // أ إ آ ٱ -> ا
        '\u{0649}' => '\u{064A}',                                         // ى -> ي
        '\u{0629}' => '\u{0647}',                                         // ة -> ه
        c => c,
    }
}

/// The marks `norm` removes after NFD: Latin accents and Arabic vowel marks, exactly the
/// mockup's `[̀-ͯؐ-ًؚ-ٰٟـ]`.
fn is_norm_mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}')
}
/// The characters `norm` keeps: letters, combining marks and digits of every script.
pub(crate) fn is_norm_kept(c: char) -> bool {
    c.is_alphanumeric() || unicode_normalization::char::is_combining_mark(c)
}

/// `norm`: lower case, Arabic letter variants folded, accents and Arabic vowel marks removed,
/// Arabic-Indic digits as 0-9; everything that is not a letter, mark or digit (in any script)
/// becomes one space.
pub fn norm(s: &str) -> String {
    let lowered = s.to_lowercase();
    let folded: String = lowered
        .chars()
        .map(|c| match c {
            '\u{0624}' => '\u{0648}', // ؤ -> و
            '\u{0626}' => '\u{064A}', // ئ -> ي
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            c => fold_arabic_letters(c),
        })
        .collect();
    let mut out = String::with_capacity(folded.len());
    let mut gap = false;
    for c in folded.nfd().filter(|c| !is_norm_mark(*c)) {
        if is_norm_kept(c) {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    out
}

/// `keyOf`: the key two copies of one title share ("MBC 1" = "MBC1", "It's" = "Its");
/// works in any script.
pub fn key_of(s: &str) -> String {
    let folded: String = s.to_lowercase().chars().map(fold_arabic_letters).collect();
    replace_str(&NOT_KEY, &folded, true, "")
}

/// `titleCase`.
fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev: Option<char> = None;
    for c in s.to_lowercase().chars() {
        let starts = match prev {
            None => true,
            Some(p) => js::is_ws(p) || p == '&',
        };
        if starts && c.is_ascii_lowercase() {
            out.push(c.to_ascii_uppercase());
        } else {
            out.push(c);
        }
        prev = Some(c);
    }
    out
}

// ---------------------------------------------------------------- categories

/// What a category name says about the titles in it: their tags, and whether it is a
/// subtitled shelf (whose titles may end in a language code).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryTags {
    pub tags: Tags,
    pub sub: bool,
}

/// What a live category name says about its channels.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelCategory {
    pub country: Vec<String>,
    pub genre: Vec<String>,
}

/// A category name in parts: split on `|`, `||`, " - ", brackets, and where Latin and
/// Arabic text meet ("Tom Cruise-توم كروز", "Omar Khairat عمر خيرت"). Year ranges
/// ("2022-2023", "TO 2021") are removed first: they are not a year.
pub fn category_parts(cat: &str) -> Vec<String> {
    const SEP: char = '\u{1}';
    let text = cat.to_uppercase();
    let text = replace_str(&CAT_TO_YEAR, &text, true, " ");
    let text = replace_str(&CAT_RANGE, &text, true, " ");
    let text = replace_str(&CAT_DASH, &text, true, "\u{1}");
    let text: String = text.chars().map(|c| if matches!(c, '|' | '(' | ')' | '[' | ']') { SEP } else { c }).collect();
    // split where Latin and Arabic letters meet with only spaces or dashes between them
    let mut out = String::with_capacity(text.len() + 8);
    let mut last: Option<bool> = None; // Some(true) = Latin, Some(false) = Arabic
    let mut gap = String::new();
    for c in text.chars() {
        let script = if is_latin_letter(c) { Some(true) } else if is_arabic_letter(c) { Some(false) } else { None };
        match script {
            Some(s) => {
                if last.is_some_and(|l| l != s) && gap.chars().all(|g| js::is_ws(g) || g == '-' || g == '–') {
                    out.push(SEP);
                } else {
                    out.push_str(&gap);
                }
                gap.clear();
                out.push(c);
                last = Some(s);
            }
            None => {
                if c == SEP || c.is_ascii_digit() {
                    out.push_str(&gap);
                    gap.clear();
                    out.push(c);
                    if c == SEP {
                        last = None;
                    }
                } else {
                    gap.push(c);
                }
            }
        }
    }
    out.push_str(&gap);
    out.split(SEP).map(|p| trim(p).to_string()).filter(|p| !p.is_empty()).collect()
}

/// One category read in parts: every known word with what it means, unknown words, years.
struct CategoryRead {
    parts: Vec<PartRead>,
}
struct PartRead {
    tokens: Vec<String>,
    known: Vec<(std::ops::Range<usize>, Vec<Meaning>)>,
    latin: bool,
    arabic: bool,
}

fn read_parts(cat: &str) -> CategoryRead {
    let w = words();
    let parts = category_parts(cat)
        .into_iter()
        .map(|p| {
            let n = norm(&p);
            let tokens: Vec<String> = n.split(' ').filter(|t| !t.is_empty()).map(String::from).collect();
            let refs: Vec<&str> = tokens.iter().map(|s| s.as_str()).collect();
            let known = w
                .scan(&refs)
                .into_iter()
                .filter(|(_, m)| !m.is_empty())
                .map(|(r, m)| (r, m.iter().map(|x| x.0.clone()).collect()))
                .collect();
            PartRead { latin: p.chars().any(is_latin_letter), arabic: p.chars().any(is_arabic_letter), tokens, known }
        })
        .collect();
    CategoryRead { parts }
}

fn is_name_word(t: &str) -> bool {
    t.len() >= 2 && t.bytes().all(|b| b.is_ascii_lowercase())
}

/// The actor a category is a shelf of, if it reads as a person's name: "Name | الاسم",
/// "Name - الاسم", "Name (الاسم)" or "Name MOVIES". Any word from the word file (other
/// than the final "MOVIES") rules it out.
fn actor_of(r: &CategoryRead) -> Option<String> {
    let years = r.parts.iter().any(|p| p.tokens.iter().any(|t| is_year(t)));
    if years {
        return None;
    }
    let latin: Vec<&PartRead> = r.parts.iter().filter(|p| p.latin && !p.arabic).collect();
    let arabic: Vec<&PartRead> = r.parts.iter().filter(|p| p.arabic && !p.latin).collect();
    if latin.len() != 1 || latin.len() + arabic.len() != r.parts.len() || arabic.len() > 1 {
        return None;
    }
    if arabic.iter().any(|p| !p.known.is_empty()) {
        return None;
    }
    let p = latin[0];
    let mut name: &[String] = &p.tokens;
    let ends_in_movies = name.len() >= 2
        && p.known.len() == 1
        && p.known[0].0 == (name.len() - 1..name.len())
        && p.known[0].1.iter().any(|m| matches!(m, Meaning::Type(t) if t == "Movies"));
    if ends_in_movies {
        name = &name[..name.len() - 1];
    } else if !p.known.is_empty() || arabic.is_empty() {
        return None;
    }
    if name.is_empty() || name.len() > 4 || !name.iter().all(|t| is_name_word(t)) {
        return None;
    }
    Some(title_case(&name.join(" ")))
}

/// `readCategory`: the tags a category name gives the titles in it.
pub fn read_category(cat: &str) -> CategoryTags {
    let r = read_parts(cat);
    let mut t = Tags::default();
    let mut ramadan = false;
    let mut sub = false;
    for p in &r.parts {
        for (i, tok) in p.tokens.iter().enumerate() {
            if matches!(tok.as_str(), "sub" | "subs" | "subed" | "subbed" | "subtitled") {
                sub = true;
            }
            if is_year(tok) && !p.known.iter().any(|(rg, _)| rg.contains(&i)) {
                add(&mut t.year, tok);
            }
        }
        // in token order, so tags keep the order they are written in
        for (_, ms) in &p.known {
            for m in ms {
                match m {
                    Meaning::Language { name, .. } => add(&mut t.language, name),
                    Meaning::Country(c) => add(&mut t.country, c),
                    Meaning::Genre { name, scope } if *scope != Scope::Channels => add(&mut t.genre, name),
                    Meaning::Collection(c) if c == "Ramadan" => ramadan = true,
                    Meaning::Collection(c) => add(&mut t.collection, c),
                    Meaning::Audio(a) => add(&mut t.audio, a),
                    Meaning::Quality(q) => add(&mut t.quality, q),
                    _ => {}
                }
            }
        }
    }
    if ramadan {
        let v = match t.year.first() {
            Some(y) => format!("Ramadan {y}"),
            None => "Ramadan".to_string(),
        };
        add(&mut t.collection, &v);
        add(&mut t.language, "Arabic");
    }
    if let Some(a) = actor_of(&r) {
        add(&mut t.actor, &a);
    }
    CategoryTags { tags: t, sub }
}

/// The country and kind a live category name gives its channels ("Egypt - مصر",
/// "TURKY CHANNELS", "News Channels - الاخبار").
pub fn read_channel_category(cat: &str) -> ChannelCategory {
    let r = read_parts(cat);
    let mut c = ChannelCategory::default();
    for p in &r.parts {
        for (_, ms) in &p.known {
            for m in ms {
                match m {
                    Meaning::Country(n) => add(&mut c.country, n),
                    Meaning::Language { country: Some(n), .. } => add(&mut c.country, n),
                    Meaning::Genre { name, scope } if *scope != Scope::Titles => add(&mut c.genre, name),
                    _ => {}
                }
            }
        }
    }
    c
}

// ---------------------------------------------------------------- readTitle

/// What a raw title says: the clean title, qualities, a year and an audio tag.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleRead {
    pub title: String,
    pub q: Vec<String>,
    pub year: String,
    pub audio: String,
}

/// An abbreviation such as "G.I.", "E.T." or "U.S.A": single letters with dots between.
fn is_abbreviation(tok: &str) -> bool {
    let tok = tok.trim_end_matches([':', ',', ';', ')']);
    let segs: Vec<&str> = tok.split('.').collect();
    segs.len() >= 2 && segs.iter().all(|s| s.chars().count() <= 1) && segs.iter().filter(|s| !s.is_empty()).count() >= 2 && segs.iter().all(|s| s.chars().all(|c| c.is_alphabetic()))
}

/// Words written with a dot that keep it at the end of a title ("And Mrs.", "Pvt. Ltd.").
const DOTTED_WORDS: [&str; 14] = ["mr", "mrs", "ms", "dr", "jr", "sr", "st", "esq", "ltd", "inc", "co", "vs", "no", "vol"];

/// Dots used as spaces: "The.Whisper", "Avatar Fire and.Ash", "The.Blade.of.Wind.2020",
/// "Story.2.Goes", "واحد.صعيدي", a trailing "Inside Out."; dots used as apostrophes:
/// "Popper.s", "Don.t". Abbreviations ("G.I. Jane", "E.T.", "K.G.F:"), decimals ("2.5")
/// and dots in other scripts keep theirs.
fn clean_dots(s: &str) -> String {
    let arabic = |c: char| is_arabic_letter(c) && c != '\u{0640}';
    let toks: Vec<String> = s
        .split(' ')
        .map(|tok| {
            if !tok.contains('.') || is_abbreviation(tok) {
                return tok.to_string();
            }
            let cs: Vec<char> = tok.chars().collect();
            cs.iter()
                .enumerate()
                .map(|(i, &c)| {
                    if c != '.' || i == 0 || i + 1 >= cs.len() {
                        return c.to_string();
                    }
                    let (p, n) = (cs[i - 1], cs[i + 1]);
                    let after = cs.get(i + 2).copied();
                    if p.is_ascii_alphabetic() && matches!(n, 's' | 't') && after.is_none_or(|a| !a.is_alphanumeric()) {
                        return "'".into();
                    }
                    let before: String = cs[..i].iter().rev().take_while(|c| c.is_alphabetic()).collect::<String>().chars().rev().collect();
                    if DOTTED_WORDS.contains(&before.to_lowercase().as_str()) {
                        return c.to_string();
                    }
                    let latin = p.is_ascii_alphanumeric() && n.is_ascii_alphanumeric() && !(p.is_ascii_digit() && n.is_ascii_digit());
                    let arab = arabic(p) && arabic(n) && after.is_some_and(arabic);
                    if latin || arab { " ".into() } else { c.to_string() }
                })
                .collect()
        })
        .collect();
    let mut out = toks.join(" ");
    let last = out.split(' ').next_back().unwrap_or("").to_string();
    let word = last.trim_end_matches('.').to_lowercase();
    if out.ends_with('.')
        && !out.ends_with("..")
        && !is_abbreviation(&last)
        && !DOTTED_WORDS.contains(&word.as_str())
        && last.chars().filter(|c| c.is_alphabetic()).count() > 1
    {
        out.pop();
    }
    out
}

/// Removes season and part words from the end of a series name, so the seasons of one
/// series join.
pub fn strip_season(s: &str) -> String {
    let mut cur = s.to_string();
    loop {
        let next = replace_str(&SEASON_END, &cur, false, "");
        if next == cur || trim(&next).is_empty() {
            return cur;
        }
        cur = next;
    }
}

/// How titles are read: the provider's own bracket codes (learned from its lists) and
/// whether the titles are series (whose season words are removed).
#[derive(Clone, Copy, Debug)]
pub struct TitleRules<'a> {
    pub codes: &'a BTreeSet<String>,
    pub series: bool,
}

/// `readTitle`: "HD الكينج" -> الكينج + HD; "[SD] Knight And Day" -> Knight And Day + SD.
pub fn read_title(raw: &str, cat: &CategoryTags, rules: TitleRules) -> TitleRead {
    let w = words();
    let mut q: Vec<String> = Vec::new();
    let mut year = String::new();
    let mut audio = String::new();
    let mut s = replace_with(&BRACKET, raw, true, |c| {
        let inner = c.get(1).map(|m| m.as_str()).unwrap_or("");
        let v = trim(inner).to_uppercase();
        if QUALS.contains(&v.as_str()) {
            q.push(v);
            return " ".into();
        }
        if is_year(&v) {
            year = v;
            return " ".into();
        }
        let n = norm(inner);
        if let Some(a) = w.lookup(&n).iter().find_map(|(m, _)| if let Meaning::Audio(a) = m { Some(a.clone()) } else { None }) {
            audio = a;
            return " ".into();
        }
        if rules.codes.contains(&v) { " ".into() } else { format!(" {inner} ") }
    });
    // the provider sometimes forgets to close a bracket: "Zootopia ( 2016", "[ We Can Be Heroes"
    s = replace_with(&UNCLOSED_YEAR, &s, false, |c| {
        year = c.get(1).unwrap().as_str().to_string();
        " ".into()
    });
    s = s.chars().map(|c| if matches!(c, '[' | ']' | '(' | ')') { ' ' } else { c }).collect();
    s = replace_with(&Q_RX, &s, true, |c| {
        let a = c.get(1).unwrap().as_str().to_uppercase();
        q.push(if a == "UHD" { "4K".into() } else { a });
        " ".into()
    });
    s = replace_with(&CODEC_RX, &s, true, |c| {
        let a = c.get(1).unwrap().as_str();
        if a.starts_with("720") || a.starts_with("1080") {
            q.push(if a.starts_with("1080") { "FHD".into() } else { "HD".into() });
        }
        " ".into()
    });
    s = clean_dots(&collapse_ws(trim(&s)));
    if rules.series {
        s = strip_season(&s);
    }
    if s.contains("مدبلج") || s.contains("دبلجه") || s.contains("دبلجة") {
        audio = "Dubbed".into();
    } else if s.contains("مترجم") {
        audio = "Subtitled".into();
    }
    s = replace_str(&DUB_END, &s, false, " ");
    if rules.series {
        s = strip_season(&s);
    }
    if cat.sub {
        s = replace_str(&SUB_LANG_END, &s, false, " ");
    }
    // a bare year at the end is only a tag when it repeats the category's year or follows an
    // Arabic title; "Wonder Woman 1984" keeps its number
    if let Some(c) = YEAR_END.captures(&s).expect("regex runs") {
        let y = c.get(1).unwrap().as_str().to_string();
        let at = c.get(0).unwrap().start();
        if cat.tags.year.contains(&y) || !s.chars().any(|c| c.is_ascii_alphabetic()) {
            if year.is_empty() {
                year = y;
            }
            s.truncate(at);
        }
    }
    let lead = |c: char| js::is_ws(c) || matches!(c, '-' | '–' | ':' | '.' | '\\' | '/' | '|');
    let tail = |c: char| js::is_ws(c) || matches!(c, '-' | '–' | ':' | '\\' | '/' | '|');
    let s = s.trim_start_matches(lead).trim_end_matches(tail);
    TitleRead { title: collapse_ws(s), q, year, audio }
}

// ---------------------------------------------------------------- readChannel

/// One version of a live channel ("H265 FHD 4M", "MINI 512K", "Standard").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChannelRead {
    pub name: String,
    pub label: String,
    pub q: String,
    pub rate: f64,
    pub shelf: String,
    /// The prefix code removed from the name ("US" from "US: CNN"), "" when none.
    pub code: String,
}

/// `prettyCat`.
fn pretty_cat(c: &str) -> String {
    let words: Vec<&str> = if c.is_empty() { vec![""] } else { c.split(js::is_ws).collect() };
    words
        .iter()
        .map(|w| {
            if w.to_uppercase() == "BEIN" {
                "beIN".to_string()
            } else if len16(w) <= 3 || w.bytes().any(|b| b.is_ascii_digit()) {
                w.to_uppercase()
            } else {
                let mut it = w.chars();
                let first = it.next().unwrap();
                let head = if (first as u32) > 0xFFFF { first.to_string() } else { first.to_uppercase().collect() };
                head + &it.as_str().to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `parseFloat` of a run of ASCII digits.
fn parse_digits(s: &str) -> f64 {
    let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    d.parse::<f64>().unwrap_or(f64::NAN)
}

/// `readChannel`: "BEIN SPORT 1 H265 FHD 4M" -> "BEIN SPORT 1", version "H265 FHD 4M".
/// With `strip_prefix` (learned for the category), "US: CNN" -> "CNN", code "US".
pub fn read_channel(raw: &str, cat: &str, strip_prefix: bool) -> ChannelRead {
    let mut parts: Vec<String> = Vec::new();
    let mut q = String::new();
    let mut rate = 0.0;
    let mut code = String::new();
    let ladder = is_match(&RATE_RX, &format!("{raw} {cat}"));
    let mut s = raw.to_string();
    if strip_prefix {
        if let Some(c) = PREFIX.captures(raw).expect("regex runs") {
            code = c.get(1).unwrap().as_str().to_uppercase();
            s = raw[c.get(0).unwrap().end()..].to_string();
        }
    }
    s = replace_with(&CODEC_RX, &s, true, |c| {
        let a = c.get(1).unwrap().as_str();
        if a.starts_with("1080") || a.starts_with("720") {
            // "(1080p)" is a quality, not a codec
            q = if a.starts_with("1080") { "FHD".into() } else { "HD".into() };
            parts.push(q.clone());
        } else {
            parts.push("H265".into());
        }
        " ".into()
    });
    s = replace_with(&Q_RX, &s, true, |c| {
        let a = c.get(1).unwrap().as_str().to_uppercase();
        q = if a == "UHD" { "4K".into() } else { a };
        parts.push(q.clone());
        " ".into()
    });
    if ladder {
        s = replace_with(&TIER_RX, &s, true, |c| {
            parts.push(c.get(1).unwrap().as_str().to_uppercase());
            " ".into()
        });
    }
    s = replace_with(&RATE_RX, &s, true, |c| {
        let a = c.get(1).unwrap().as_str();
        let n = parse_digits(a.rsplit('/').next().unwrap());
        rate = if a.ends_with(['K', 'k']) { n / 1000.0 } else { n };
        parts.push(a.to_uppercase());
        " ".into()
    });
    s = replace_str(&EMPTY_BRACKETS, &s, true, " ");
    // the category name minus its version words is the shelf the channel belongs to
    let mut sh = replace_str(&CODEC_RX, cat, true, " ");
    sh = replace_str(&Q_RX, &sh, true, " ");
    sh = replace_str(&RATE_RX, &sh, true, " ");
    if ladder {
        sh = replace_str(&TIER_RX, &sh, true, " ");
    }
    let sh = collapse_ws(&sh);
    let label = if parts.is_empty() { "Standard".to_string() } else { parts.join(" ") };
    ChannelRead { name: trim(&collapse_ws(&s)).to_string(), label, q, rate, shelf: pretty_cat(trim(&sh)), code }
}

// ---------------------------------------------------------------- merged entries

/// One row of a provider list, ready for the rules.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// The category's name (trimmed), "" when the provider gave no known category.
    pub category: String,
    /// The provider's raw name (trimmed).
    pub raw: String,
    /// Poster or logo address, "" when none.
    pub image: String,
    /// `stream_id` for live and movies, `series_id` for series.
    pub stream_id: i64,
    /// Container extension for movies ("mkv", "mp4"), "" otherwise.
    pub extension: String,
    /// Guide id for live channels, "" otherwise.
    pub epg_channel_id: String,
    /// The provider's own genre field ("Drama / كوميديا"), "" when none.
    #[serde(default)]
    pub genre: String,
    /// The provider's release date ("2019-11-20"), "" when none.
    #[serde(default)]
    pub release_date: String,
    /// The provider's rating (out of 10), when it sends one above 0.
    #[serde(default)]
    pub rating: Option<f64>,
    #[serde(default)]
    pub cast: String,
    #[serde(default)]
    pub plot: String,
    /// When the provider added it (Unix seconds): `added` for movies, `last_modified` for
    /// series (which also moves on when an episode is added); 0 when it sends none.
    #[serde(default)]
    pub added: i64,
}

/// One provider copy of a movie or series.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Copy {
    pub stream_id: i64,
    pub raw: String,
    pub category: String,
    pub extension: String,
    /// Qualities read from this copy's raw name.
    pub quality: Vec<String>,
    /// The year this copy's name gives ("" when none).
    #[serde(default)]
    pub year: String,
}

/// A movie or series after merging every copy of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Title {
    /// Position in its list.
    pub index: usize,
    /// The merge key (`key_of(title)`, plus the year when one name covers titles of
    /// different years); stable across syncs, used for watch positions.
    pub key: String,
    pub title: String,
    pub poster: String,
    pub color: String,
    /// Category names of all copies, first-seen order.
    pub categories: Vec<String>,
    /// Raw names of all copies, first-seen order, no repeats.
    pub raws: Vec<String>,
    pub tags: Tags,
    pub copies: Vec<Copy>,
    /// The provider's rating out of 10, when it sends one.
    #[serde(default)]
    pub rating: Option<f64>,
    /// The provider's cast text (searchable, not a filter).
    #[serde(default)]
    pub cast: String,
    /// The provider's plot text (searchable, not a filter).
    #[serde(default)]
    pub plot: String,
    /// When the provider added it (Unix seconds), the newest of its copies; 0 when it sends
    /// none. For a series this is its `last_modified`, which a new episode moves on.
    #[serde(default)]
    pub added: i64,
    /// The language was read from the letters of the name or taken from its neighbours, not
    /// given by a category: one looked up (`crate::details`) replaces it.
    #[serde(default)]
    pub language_guessed: bool,
    /// The IMDb rating shown on its tiles. It comes from the device's own lookups
    /// (`crate::details`) each time the catalogue is loaded and is never saved with it.
    #[serde(skip)]
    pub imdb: Option<Rating>,
    /// How the title is called in the device's details ([`crate::files::hint_key`]), set when
    /// they are filled in: it is made from what the provider gives, which filling in changes.
    /// Never saved.
    #[serde(skip)]
    pub details_key: Option<String>,
    /// Which of its year, country, genre and language were filled in, not given by the provider.
    #[serde(skip)]
    pub details_filled: [bool; 4],
}

/// One playable version of a channel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChannelVersion {
    pub label: String,
    /// "4K", "FHD", "HD", "SD", "CAM" or "".
    pub quality: String,
    /// Bitrate in Mbit/s read from the name, 0 when none.
    pub rate: f64,
    pub stream_id: i64,
    pub raw: String,
    pub epg_channel_id: String,
}

/// A live channel after merging all its versions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub index: usize,
    /// Channel number shown in the list (index + 1).
    pub number: usize,
    /// The merge key; stable across syncs, used for favourites.
    pub key: String,
    pub name: String,
    /// The shelf (category without its version words), e.g. "beIN Sport".
    pub shelf: String,
    pub color: String,
    pub logo: String,
    /// Best first: by quality, then by bitrate.
    pub versions: Vec<ChannelVersion>,
    /// Every raw name, in list order (repeats kept).
    pub raws: Vec<String>,
    pub tags: Tags,
}

impl Channel {
    /// The version labels.
    pub fn variants(&self) -> Vec<String> {
        self.versions.iter().map(|v| v.label.clone()).collect()
    }
}

/// `buildTitles`: every copy of a title becomes one entry carrying the tags of all its
/// copies. Copies whose names give different years stay separate titles (a remake is not
/// the same film; for series only years in brackets count, "… 2025" is a yearly season);
/// copies without such a year join the first of them. The provider's own genre
/// and release date come first; names and categories fill what they leave empty.
pub fn build_titles(rows: &[Row], habits: &Habits, series: bool) -> Vec<Title> {
    let w = words();
    let rules = TitleRules { codes: &habits.codes, series };
    let mut memo: HashMap<String, CategoryTags> = HashMap::new();
    // pass 1: read every row and find names that cover more than one year
    let mut read: Vec<(usize, CategoryTags, TitleRead, String)> = Vec::new();
    let mut years: HashMap<String, Vec<String>> = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        let ct = memo.entry(row.category.clone()).or_insert_with(|| read_category(&row.category)).clone();
        let r = read_title(&row.raw, &ct, rules);
        let key = key_of(&r.title);
        if key.is_empty() {
            continue;
        }
        // a series' bare year ("… 2025") is a yearly season, not a remake
        let explicit = !r.year.is_empty() && (!series || row.raw.contains(&format!("({})", r.year)) || row.raw.contains(&format!("[{}]", r.year)));
        let ys = years.entry(key.clone()).or_default();
        if explicit && !ys.contains(&r.year) {
            ys.push(r.year.clone());
        }
        read.push((i, ct, r, key));
    }
    // pass 2: merge
    let mut list: Vec<Title> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut title_year: Vec<String> = Vec::new();
    let mut field_genres: Vec<Vec<String>> = Vec::new();
    let mut field_year: Vec<String> = Vec::new();
    for (i, ct, r, base) in read {
        let row = &rows[i];
        let ys = &years[&base];
        let key = if ys.len() > 1 { format!("{base}{}", if ys.contains(&r.year) { &r.year } else { &ys[0] }) } else { base };
        let ix = *by_key.entry(key.clone()).or_insert_with(|| {
            list.push(Title { index: list.len(), color: color_of(&key).to_string(), key: key.clone(), title: r.title.clone(), ..Default::default() });
            title_year.push(String::new());
            field_genres.push(Vec::new());
            field_year.push(String::new());
            list.len() - 1
        });
        let it = &mut list[ix];
        add(&mut it.categories, &row.category);
        add(&mut it.raws, &row.raw);
        if !row.image.is_empty() && it.poster.is_empty() {
            it.poster = row.image.clone();
        }
        for f in Facet::ALL {
            for v in ct.tags.get(f) {
                add(it.tags.get_mut(f), v);
            }
        }
        for v in &r.q {
            add(&mut it.tags.quality, v);
        }
        add(&mut it.tags.audio, &r.audio);
        if title_year[ix].is_empty() {
            title_year[ix] = r.year.clone();
        }
        for g in w.genres_in_field(&row.genre) {
            add(&mut field_genres[ix], &g);
        }
        if field_year[ix].is_empty() {
            field_year[ix] = year_of_date(&row.release_date);
        }
        if it.rating.is_none() {
            it.rating = row.rating.filter(|r| *r > 0.0);
        }
        it.added = it.added.max(row.added);
        if it.cast.is_empty() {
            it.cast = trim(&row.cast).to_string();
        }
        if it.plot.is_empty() {
            it.plot = trim(&row.plot).to_string();
        }
        it.copies.push(Copy {
            stream_id: row.stream_id,
            raw: row.raw.clone(),
            category: row.category.clone(),
            extension: row.extension.clone(),
            quality: r.q.clone(),
            year: r.year.clone(),
        });
    }
    for (((it, ty), fg), fy) in list.iter_mut().zip(title_year).zip(field_genres).zip(field_year) {
        let t = &mut it.tags;
        t.quality.sort_by(|a, b| by_quality(a, b));
        t.year = if !fy.is_empty() {
            vec![fy]
        } else if !ty.is_empty() {
            vec![ty]
        } else {
            let mut y = std::mem::take(&mut t.year);
            y.sort();
            y.pop().into_iter().collect()
        };
        if !fg.is_empty() {
            t.genre = fg;
        }
        if t.language.is_empty() {
            // the letters, or else the neighbours (`latin_languages`)
            it.language_guessed = true;
            if let Some(l) = w.script_language(&it.title) {
                t.language.push(l.to_string());
            }
        }
    }
    latin_languages(&mut list);
    list
}

/// A category speaks for a Latin-alphabet title when at least this many of its other
/// Latin-alphabet titles have a language ...
const LATIN_MAJORITY_MIN: usize = 5;
/// ... and at least this share of them (in percent) have the same one.
const LATIN_MAJORITY_PCT: usize = 80;

/// A name in the Latin alphabet: every letter is Latin, and there is at least one.
fn is_latin_name(s: &str) -> bool {
    let latin = |c: char| matches!(c as u32, 0x41..=0x5A | 0x61..=0x7A | 0xC0..=0x24F | 0x1E00..=0x1EFF) && c != '×' && c != '÷';
    let mut any = false;
    for c in s.chars().filter(|c| c.is_alphabetic()) {
        if !latin(c) {
            return false;
        }
        any = true;
    }
    any
}

/// Latin letters say nothing about a title's language (English, French and Turkish all use
/// them), so a Latin-alphabet title that its categories and name left without a language
/// takes the language most Latin-alphabet titles of one of its categories have (an actor
/// shelf of Hindi films: Hindi), else English. Titles in other scripts already have theirs.
fn latin_languages(list: &mut [Title]) {
    let mut per: HashMap<String, HashMap<String, usize>> = HashMap::new();
    for it in list.iter().filter(|it| is_latin_name(&it.title)) {
        if let Some(l) = it.tags.language.first() {
            for c in &it.categories {
                *per.entry(c.clone()).or_default().entry(l.clone()).or_default() += 1;
            }
        }
    }
    let major: HashMap<String, String> = per
        .into_iter()
        .filter_map(|(cat, n)| {
            let total: usize = n.values().sum();
            // the most titles; the first name alphabetically on a tie, so it does not wander
            let (l, m) = n.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))?;
            (total >= LATIN_MAJORITY_MIN && m * 100 >= total * LATIN_MAJORITY_PCT).then_some((cat, l))
        })
        .collect();
    for it in list.iter_mut().filter(|it| it.tags.language.is_empty() && is_latin_name(&it.title)) {
        let found: BTreeSet<&String> = it.categories.iter().filter_map(|c| major.get(c)).collect();
        // categories that disagree say nothing either
        let l = if found.len() == 1 { found.into_iter().next().unwrap().clone() } else { "English".to_string() };
        it.tags.language.push(l);
    }
}

/// The channel merge: "BEIN SPORT 1 H265 FHD 4M", "BEIN SPORT 1 MINI 512K" and eight more are
/// one channel with ten versions; "MBC 1" and "MBC1 HD" are one channel with two. Where the
/// provider puts a code before most names of a category ("US: CNN"), it is removed from the
/// shown name and read as the country when the category gives none.
pub fn build_channels(rows: &[Row], habits: &Habits) -> Vec<Channel> {
    let w = words();
    let mut memo: HashMap<String, ChannelCategory> = HashMap::new();
    let mut list: Vec<Channel> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for row in rows {
        let strip = habits.prefixed_categories.contains(&row.category);
        let c = read_channel(&row.raw, &row.category, strip);
        let name_key = key_of(&c.name);
        if name_key.is_empty() {
            continue;
        }
        let key = if c.code.is_empty() { name_key } else { format!("{}{name_key}", c.code.to_lowercase()) };
        let i = *by_key.entry(key.clone()).or_insert_with(|| {
            list.push(Channel { index: list.len(), color: color_of(&key).to_string(), key: key.clone(), name: c.name.clone(), shelf: c.shelf.clone(), ..Default::default() });
            list.len() - 1
        });
        let st = &mut list[i];
        if !st.versions.iter().any(|v| v.label == c.label) {
            st.versions.push(ChannelVersion {
                label: c.label.clone(),
                quality: c.q.clone(),
                rate: c.rate,
                stream_id: row.stream_id,
                raw: row.raw.clone(),
                epg_channel_id: row.epg_channel_id.clone(),
            });
        }
        if st.logo.is_empty() && !row.image.is_empty() {
            st.logo = row.image.clone();
        }
        st.raws.push(row.raw.clone());
        add(&mut st.tags.quality, &c.q);
        let cc = memo.entry(row.category.clone()).or_insert_with(|| read_channel_category(&row.category));
        for v in &cc.country {
            add(&mut st.tags.country, v);
        }
        if cc.country.is_empty() {
            if let Some(v) = w.country_of_code(&c.code) {
                add(&mut st.tags.country, v);
            }
        }
        for v in &cc.genre {
            add(&mut st.tags.genre, v);
        }
    }
    for (i, st) in list.iter_mut().enumerate() {
        let qd = |q: &str| if q.is_empty() { "SD".to_string() } else { q.to_string() };
        st.versions.sort_by(|a, b| {
            by_quality(&qd(&a.quality), &qd(&b.quality)).then_with(|| {
                let d = b.rate - a.rate;
                if d > 0.0 { Ordering::Greater } else if d < 0.0 { Ordering::Less } else { Ordering::Equal }
            })
        });
        st.tags.quality.sort_by(|a, b| by_quality(a, b));
        st.number = i + 1;
    }
    list
}

/// The channel shelves in first-seen order.
pub fn channel_shelves(channels: &[Channel]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in channels {
        if !out.contains(&c.shelf) {
            out.push(c.shelf.clone());
        }
    }
    out
}

// ---------------------------------------------------------------- filters

/// Anything carrying tags (titles and channels).
pub trait Tagged {
    fn tags(&self) -> &Tags;
}
impl Tagged for Title {
    fn tags(&self) -> &Tags {
        &self.tags
    }
}
impl Tagged for Channel {
    fn tags(&self) -> &Tags {
        &self.tags
    }
}

/// One value of a filter and how many items it would leave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacetValue {
    pub value: String,
    pub count: usize,
}

/// An approximation of `String.prototype.localeCompare` (ICU root collation) good for the
/// tag values the rules produce: punctuation and spaces before digits before letters,
/// letters compared without case first, then lower case before upper case.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    fn primary(s: &str) -> Vec<(u8, String)> {
        s.nfd()
            .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
            .map(|c| {
                let class = if c.is_alphabetic() { 3 } else if c.is_numeric() { 2 } else if c.is_whitespace() { 0 } else { 1 };
                (class, c.to_lowercase().collect::<String>())
            })
            .collect()
    }
    primary(a)
        .cmp(&primary(b))
        .then_with(|| {
            // tertiary: lower case first
            for (x, y) in a.chars().zip(b.chars()) {
                if x != y && x.to_lowercase().eq(y.to_lowercase()) {
                    return if x.is_lowercase() { Ordering::Less } else { Ordering::Greater };
                }
            }
            Ordering::Equal
        })
        .then_with(|| a.cmp(b))
}

/// Whether an item has every filter value (`matches`).
pub fn matches_filters(t: &Tags, filters: &[(Facet, String)]) -> bool {
    filters.iter().all(|(f, v)| t.has(*f, v))
}

/// `facetValues`: the values of one filter, each with how many items it would leave given
/// the other filters. Years newest first, qualities best first, others most common first.
pub fn facet_values<T: Tagged>(items: &[T], facet: Facet, filters: &[(Facet, String)]) -> Vec<FacetValue> {
    let rest: Vec<(Facet, String)> = filters.iter().filter(|(f, _)| *f != facet).cloned().collect();
    let mut order: Vec<String> = Vec::new();
    let mut count: HashMap<String, usize> = HashMap::new();
    for it in items.iter().filter(|it| matches_filters(it.tags(), &rest)) {
        for v in it.tags().get(facet) {
            let n = count.entry(v.clone()).or_insert(0);
            if *n == 0 {
                order.push(v.clone());
            }
            *n += 1;
        }
    }
    let mut vals: Vec<FacetValue> = order.into_iter().map(|v| FacetValue { count: count[&v], value: v }).collect();
    match facet {
        Facet::Year => vals.sort_by(|a, b| b.value.parse::<f64>().unwrap_or(0.0).total_cmp(&a.value.parse::<f64>().unwrap_or(0.0))),
        Facet::Quality => vals.sort_by(|a, b| by_quality(&a.value, &b.value)),
        _ => vals.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| locale_compare(&a.value, &b.value))),
    }
    vals
}

/// `usableFacets`: a filter is only offered where the provider's text gives two or more values.
pub fn usable_facets<T: Tagged>(items: &[T]) -> Vec<Facet> {
    Facet::ALL.into_iter().filter(|f| facet_values(items, *f, &[]).len() > 1).collect()
}

/// `caption`: "2026 · Comedy".
pub fn caption(t: &Tags) -> String {
    [t.year.first(), t.genre.first().or(t.language.first())].into_iter().flatten().cloned().collect::<Vec<_>>().join(" · ")
}
/// `metaLine`: "2026 · FHD / HD".
pub fn meta_line(t: &Tags) -> String {
    let q = t.quality.join(" / ");
    [t.year.first().cloned(), Some(q)].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}
/// `tagLine`: every tag except year and quality.
pub fn tag_line(t: &Tags) -> String {
    [&t.language, &t.country, &t.genre, &t.collection, &t.actor, &t.audio]
        .into_iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Habits {
        Habits::default()
    }
    fn read(raw: &str, cat: &str) -> TitleRead {
        let h = none();
        read_title(raw, &read_category(cat), TitleRules { codes: &h.codes, series: false })
    }
    fn read_series(raw: &str) -> String {
        let h = none();
        read_title(raw, &read_category(""), TitleRules { codes: &h.codes, series: true }).title
    }

    #[test]
    fn titles_and_categories() {
        let ct = read_category("ENGLISH ACTION 2026");
        assert_eq!(ct.tags.language, ["English"]);
        assert_eq!(ct.tags.genre, ["Action"]);
        assert_eq!(ct.tags.year, ["2026"]);
        let r = read("[SD] Knight And Day", "ENGLISH ACTION 2026");
        assert_eq!(r.title, "Knight And Day");
        assert_eq!(r.q, ["SD"]);
        let r = read("Zootopia ( 2016", "");
        assert_eq!((r.title.as_str(), r.year.as_str()), ("Zootopia", "2016"));
        assert_eq!(read("The.Whisper", "").title, "The Whisper");
        assert_eq!(read("The.Made.Up.Wind.2020", "").title, "The Made Up Wind 2020");
        assert_eq!(read("Inside Made Up.", "").title, "Inside Made Up");
        assert_eq!(read("Made.2.Up", "").title, "Made 2 Up");
        assert_eq!(read("Made Up 2.5", "").title, "Made Up 2.5");
        assert_eq!(read("Cam FR", "FRENCH MOVIES SUB").title, "");
        assert_eq!(read("K.G.F: Made Up", "").title, "K.G.F: Made Up");
        assert_eq!(read("Mr. Made.s Up", "").title, "Mr. Made's Up");
        assert_eq!(read("Made Up Pvt. Ltd.", "").title, "Made Up Pvt. Ltd.");
        assert_eq!(read("Made Up No.23", "").title, "Made Up No.23");
        assert_eq!(read("وهمي.ا جدا", "").title, "وهمي.ا جدا");
        assert_eq!(read("واحد.وهمي", "").title, "واحد وهمي");
        assert_eq!(read("G.I. Made Up", "").title, "G.I. Made Up");
        assert_eq!(read("E.T.", "").title, "E.T.");
        assert_eq!(read("Made Up ( ) Film [ ]", "").title, "Made Up Film");
        assert_eq!(read("Wonder Woman 1984", "").title, "Wonder Woman 1984");
        let r = read("HD الكينج", "");
        assert_eq!(r.title, "الكينج");
        assert_eq!(r.q, ["HD"]);
        let r = read("العشق المر \\ مدبلج", "");
        assert_eq!((r.title.as_str(), r.audio.as_str()), ("العشق المر", "Dubbed"));
        assert_eq!(read_category("TOM CRUISE MOVIES").tags.actor, ["Tom Cruise"]);
        assert_eq!(key_of("MBC 1"), key_of("MBC1"));
        assert_eq!(norm("  أحمد  Hello-World "), "احمد hello world");
        assert_eq!(norm("Время Ü ١٢"), "время u 12");
    }

    #[test]
    fn categories_in_parts() {
        assert_eq!(category_parts("Made Up-ميد اب"), ["MADE UP", "ميد اب"]);
        assert_eq!(category_parts("NAME (الاسم)"), ["NAME", "الاسم"]);
        let c = read_category("EN | 2026| اجنبي");
        assert_eq!((c.tags.language.clone(), c.tags.year.clone()), (vec!["English".to_string()], vec!["2026".to_string()]));
        let c = read_category("RAMADAN | 2026 | مصر");
        assert_eq!(c.tags.collection, ["Ramadan 2026"]);
        assert_eq!(c.tags.country, ["Egypt"]);
        assert_eq!(c.tags.language, ["Arabic"]);
        assert!(read_category("ANIME SERIES 2022-2023").tags.year.is_empty());
        assert_eq!(read_category("KIDS DUB | اطفال مدبلج").tags.audio, ["Dubbed"]);
        // actors only where the category reads as a person's name
        assert_eq!(read_category("Made Upper | ميد ابر").tags.actor, ["Made Upper"]);
        assert_eq!(read_category("Made Upper-ميد ابر").tags.actor, ["Made Upper"]);
        for c in ["ROMANTIC MOVIES", "SCIFI MOVIES", "FANTSAY MOVIES", "HISTORICAL MOVIES", "3D MOVIES", "Gaza || غزه", "NETFLIX 2026 | نتفلكس"] {
            assert!(read_category(c).tags.actor.is_empty(), "{c}");
        }
        assert_eq!(read_category("FANTSAY MOVIES").tags.genre, ["Fantasy"]);
        let ch = read_channel_category("Turky - تركيا");
        assert_eq!(ch.country, ["Turkey"]);
        assert_eq!(read_channel_category("TURKISH CHANNELS").country, ["Turkey"]);
        assert_eq!(read_channel_category("News Channels - الاخبار").genre, ["News"]);
    }

    #[test]
    fn seasons() {
        for (raw, want) in [
            ("Made Up S01-S04", "Made Up"),
            ("Made Up S3 - S6", "Made Up"),
            ("Made Up Season 2", "Made Up"),
            ("مسلسل وهمي الموسم الثاني", "مسلسل وهمي"),
            ("مسلسل وهمي الجزء 3", "مسلسل وهمي"),
            ("مسلسل وهمي مترجم - م 1-2", "مسلسل وهمي"),
            ("مسلسل وهمي ج2", "مسلسل وهمي"),
            ("Made Up 2", "Made Up 2"),
        ] {
            assert_eq!(read_series(raw), want, "{raw}");
        }
    }

    #[test]
    fn channels() {
        let c = read_channel("BEIN SPORT 1 H265 FHD 4M", "BEIN SPORT FHD 4M", false);
        assert_eq!(c.name, "BEIN SPORT 1");
        assert_eq!(c.label, "H265 FHD 4M");
        assert_eq!(c.rate, 4.0);
        assert_eq!(c.shelf, "beIN Sport");
        let c = read_channel("US: Made Up News (1080p)", "", true);
        assert_eq!((c.name.as_str(), c.code.as_str(), c.q.as_str()), ("Made Up News", "US", "FHD"));
        assert_eq!(read_channel("VIP AT: Made Up", "", true).code, "AT");
        let c = read_channel("Made Up HEVC ( )", "", false);
        assert_eq!((c.name.as_str(), c.label.as_str()), ("Made Up", "H265"));
    }

    #[test]
    fn latin_alphabet_languages() {
        let row = |cat: &str, raw: &str| Row { category: cat.into(), raw: raw.into(), ..Default::default() };
        let mut rows = vec![];
        // five Hindi films also on a made-up star's shelf: the shelf speaks Hindi
        for n in 1..=5 {
            rows.push(row("INDIAN MOVIES", &format!("Made Up Song {n}")));
            rows.push(row("MADE UP STAR | نجم", &format!("Made Up Song {n}")));
        }
        rows.push(row("MADE UP STAR | نجم", "Made Up Dance")); // on the shelf only
        rows.push(row("HORROR MOVIES", "Made Up Fright")); // a genre shelf: English
        rows.push(row("HORROR MOVIES", "Café Lumière")); // Latin letters with accents: English too
        rows.push(row("HORROR MOVIES", "فيلم مرعب")); // Arabic letters: Arabic
        let t = build_titles(&rows, &none(), false);
        let lang = |name: &str| t.iter().find(|x| x.title == name).unwrap().tags.language.clone();
        assert_eq!(lang("Made Up Song 1"), ["Hindi"]);
        assert_eq!(lang("Made Up Dance"), ["Hindi"], "the shelf's language");
        assert_eq!(lang("Made Up Fright"), ["English"]);
        assert_eq!(lang("Café Lumière"), ["English"]);
        assert_eq!(lang("فيلم مرعب"), ["Arabic"]);
        // four are too few to speak for a shelf; shelves that disagree say nothing
        let mut rows = vec![];
        for n in 1..=4 {
            rows.push(row("INDIAN MOVIES", &format!("Made Up Song {n}")));
            rows.push(row("MADE UP STAR", &format!("Made Up Song {n}")));
        }
        rows.push(row("MADE UP STAR", "Made Up Dance"));
        assert_eq!(build_titles(&rows, &none(), false).iter().find(|x| x.title == "Made Up Dance").unwrap().tags.language, ["English"]);
        let mut rows = vec![];
        for n in 1..=5 {
            rows.extend([row("INDIAN MOVIES", &format!("Made Up Song {n}")), row("SHELF A", &format!("Made Up Song {n}"))]);
            rows.extend([row("TURKISH MOVIES", &format!("Made Up Tale {n}")), row("SHELF B", &format!("Made Up Tale {n}"))]);
        }
        rows.extend([row("SHELF A", "Made Up Both"), row("SHELF B", "Made Up Both")]);
        assert_eq!(build_titles(&rows, &none(), false).iter().find(|x| x.title == "Made Up Both").unwrap().tags.language, ["English"]);
    }

    #[test]
    fn merging() {
        let row = |cat: &str, raw: &str| Row { category: cat.into(), raw: raw.into(), ..Default::default() };
        let t = build_titles(&[row("ENGLISH MOVIES 2025", "[SD] Made Up Film"), row("ENGLISH ACTION", "Made Up Film HD")], &none(), false);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].tags.quality, ["HD", "SD"]);
        assert_eq!(t[0].tags.genre, ["Action"]);
        assert_eq!(t[0].copies.len(), 2);
        // a remake is not the same film
        let t = build_titles(&[row("", "Made Up (1950)"), row("", "Made Up (2015)"), row("", "Made Up")], &none(), false);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].copies.len(), 2);
        // provider fields come first
        let t = build_titles(
            &[Row { raw: "Made Up".into(), genre: "دراما / Comedy".into(), release_date: "2019-11-20".into(), rating: Some(7.5), cast: "A, B".into(), ..Default::default() }],
            &none(),
            true,
        );
        assert_eq!(t[0].tags.genre, ["Drama", "Comedy"]);
        assert_eq!(t[0].tags.year, ["2019"]);
        assert_eq!(t[0].rating, Some(7.5));
        assert_eq!(t[0].cast, "A, B");
        // language from the script when nothing else gives one
        let t = build_titles(&[row("", "Время")], &none(), false);
        assert_eq!(t[0].tags.language, ["Russian"]);
        assert!(build_titles(&[row("", "1917")], &none(), false)[0].tags.language.is_empty(), "no letters: no language");
        let c = build_channels(&[row("SPORT SD 2M", "MADE UP SPORT 1 SD 2M"), row("SPORT FHD 4M", "MADE UP SPORT 1 FHD 4M"), row("SPORT", "MADE UP SPORT 1")], &none());
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].variants(), ["FHD 4M", "SD 2M", "Standard"]);
    }
}
