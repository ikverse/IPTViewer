//! The year, country, language, genres and IMDb number of movies and series, for what the
//! provider leaves out: which of the titles that share a name a provider's entry means.
//!
//! The titles come from the details files (`files.rs`), which a device downloads and looks
//! its names up in itself. [`names_of`] gives the names an entry goes by, [`pick`] chooses
//! among the titles of those names. Countries, languages and genres are in the app's own words
//! (`shared/words.json`). What the provider gives always stays; a wrong detail is worse than a
//! missing one, so a doubtful match is left out.

use serde::{Deserialize, Serialize};

use crate::art::is_arabic;
use crate::tags::{add, norm, Title};
use crate::words::{words, Meaning};

/// One movie or series of the details files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// Wikidata's number: 47703 is Q47703
    #[serde(rename = "q")]
    pub item: u32,
    /// TVmaze's number, 0 when it does not come from there
    #[serde(rename = "v", default, skip_serializing_if = "is_zero")]
    pub tvmaze: u32,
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

/// Wrestling, fights and matches: a new one every week, none of them a title to look up.
fn is_event(name: &str) -> bool {
    let n = format!(" {} ", norm(name));
    [" wwe ", " aew ", " ufc ", " ضد "].iter().any(|w| n.contains(w))
}

/// A name that ends in a year, without it, and the year: "Follow Me 2019" -> ("Follow Me",
/// 2019). The year may be the name's own ("Blade Runner 2049"): a title that has the whole name
/// comes first.
pub fn dated_name(title: &str) -> Option<(String, i32)> {
    let t = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let (rest, y) = t.rsplit_once(' ')?;
    let year = y.parse().ok().filter(|y: &i32| y.to_string().len() == 4 && (1900..2100).contains(y))?;
    Some((rest.to_string(), year))
}

/// The names one provider's title goes by: itself without web codes and a date at its end,
/// each half of a name in two scripts ("Shahmaran - شاهماران"), and with "and" for "&". None for
/// a sports event.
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
    // "&" and "and" are written for each other, or left out ("Fast & Furious" has the key of
    // "Fast Furious")
    for n in out.clone() {
        let words: Vec<&str> = n.split(' ').collect();
        if words.contains(&"&") {
            add(&mut out, &n.replace(" & ", " and "));
        }
        if words.iter().any(|w| w.eq_ignore_ascii_case("and")) {
            add(&mut out, &words.iter().copied().filter(|w| !w.eq_ignore_ascii_case("and")).collect::<Vec<_>>().join(" "));
        }
    }
    out
}

/// Whether the kinds Wikidata gives ("film|animated film") are a series'; `None` for what is
/// neither a movie nor a series (an episode, a season, a video game).
pub fn is_series(kinds: &str) -> Option<bool> {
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

pub fn countries(field: &str) -> Vec<String> {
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
pub fn languages(field: &str, countries: &[String]) -> Vec<String> {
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
pub fn genres(field: &str) -> Vec<String> {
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

impl Found {
    /// Of the kind that is dubbed: cartoons and children's titles.
    fn is_dubbed_kind(&self) -> bool {
        self.genres.iter().any(|g| matches!(g.as_str(), "Animation" | "Anime" | "Kids" | "Family"))
    }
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
    pub fn contradicts(&self, f: &Found) -> bool {
        // "Asian" is any of several, and the provider calls every Indian film Hindi
        let open = |l: &String| l == "Asian" || (l == "Hindi" && f.countries.iter().any(|c| c == "India"));
        !self.languages.is_empty() && !f.languages.is_empty() && !self.languages.iter().any(|l| open(l) || f.languages.contains(l))
    }

    /// Whether a found title is in one of the provider's languages, or from where one is
    /// spoken. False too when the provider gives no language.
    fn agrees(&self, f: &Found) -> bool {
        self.languages.iter().any(|l| f.languages.contains(l) || f.countries.iter().any(|c| spoken_in(l, c)))
    }

    /// Whether a title found under a nearly equal name may be the entry's: nothing known
    /// speaks against it, not even its age.
    pub fn near_fits(&self, f: &Found) -> bool {
        // a shelf of one language: from there, or a cartoon dubbed for it
        let known = !f.countries.is_empty() || !f.languages.is_empty();
        let dubbed = self.languages.iter().any(|l| l == "Arabic") && f.is_dubbed_kind();
        if self.contradicts(f) && !dubbed || known && !self.any_language() && !self.agrees(f) && !dubbed {
            return false;
        }
        match self.year {
            // its year is not known, but IMDb gave its number long before
            Some(y) if f.year == 0 => y < NEW_YEAR || f.imdb == 0 || f.imdb >= NEW_NUMBER,
            Some(y) => !self.series || y - f.year <= NEAR_SERIES_YEARS,
            None => true,
        }
    }

    /// The provider's shelf says nothing of the language: it names none, or only English,
    /// where it puts films from everywhere.
    fn any_language(&self) -> bool {
        self.languages.iter().all(|l| l == "English")
    }

    /// What tells two entries of one name apart: the same name with the same year and
    /// languages is the same title, whichever provider lists it.
    pub fn hint(&self) -> String {
        format!("{}|{}", self.year.map(|y| y.to_string()).unwrap_or_default(), self.languages.join(","))
    }
}

/// IMDb gave numbers from `NEW_NUMBER` on from about 2013: a title the provider puts in
/// `NEW_YEAR` or later has none below it.
const NEW_YEAR: i32 = 2020;
const NEW_NUMBER: u32 = 3_000_000;
/// A series found under a nearly equal name may have started this long before the provider's
/// year.
const NEAR_SERIES_YEARS: i32 = 8;

const ASIAN: [&str; 14] = ["China", "Japan", "South Korea", "Hong Kong", "Taiwan", "Thailand", "Philippines", "Indonesia", "Vietnam", "Malaysia", "Singapore", "India", "North Korea", "Mongolia"];

/// Whether a language the provider names is spoken in a country ("Asian" is the provider's
/// word for the Far East's).
fn spoken_in(language: &str, country: &str) -> bool {
    let any = |cs: &[&str]| cs.contains(&country);
    match language {
        "Arabic" => any(&ARAB),
        "Asian" => any(&ASIAN),
        "English" => any(&["USA", "UK", "Canada", "Australia", "Ireland", "New Zealand"]),
        "Hindi" => any(&["India"]),
        "Korean" => any(&["South Korea"]),
        "French" => any(&["France", "Belgium"]),
        "German" => any(&["Germany", "Austria"]),
        "Spanish" => any(&["Spain", "Mexico", "Argentina", "Chile", "Colombia", "Peru", "Ecuador", "Uruguay", "Bolivia"]),
        "Portuguese" => any(&["Portugal", "Brazil"]),
        "Chinese" => any(&["China", "Hong Kong", "Taiwan"]),
        l => words().lookup(&norm(l)).iter().any(|(m, _)| matches!(m, Meaning::Language { country: Some(c), .. } if c == country)),
    }
}

/// A series the provider lists under a year may have started this long before it.
const SERIES_YEARS: i32 = 30;

/// Of several titles of one name, the best known is taken when it has this many times the
/// votes of the next ...
const CLEAR_TIMES: u64 = 10;
/// ... and at least this many.
const CLEAR_VOTES: u32 = 10_000;

/// The titles an entry can mean among those that share its name: none, one (that is the
/// match), or several, of which only [`best_known`] can tell. A movie must be from the
/// entry's year or the one beside it; a series may have started earlier (the provider gives
/// the year of a later season). Under an Arabic name an Arabic work comes before a foreign
/// one whose translated name is the same, and a foreign one alone is taken only when its year
/// agrees, it is from where the provider says, or it is a dubbed cartoon. Of several, those in
/// the provider's language come first.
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
                    // not a series of the same name from long before
                    l = dated(&|x| x < y && y - x <= SERIES_YEARS);
                }
                l.extend(same.iter().copied().filter(|f| f.year == 0));
            }
            l
        }
        None if e.two_scripts => vec![],
        None => same,
    };
    let home = |f: &Found| f.languages.iter().any(|l| l == "Arabic") || f.countries.iter().any(|c| ARAB.contains(&c.as_str()));
    let arabic_shelf = e.languages.is_empty() || e.languages.iter().any(|l| l == "Arabic");
    if e.arabic && arabic_shelf && list.iter().any(|f| home(f)) {
        list.retain(|f| home(f));
    } else if e.arabic {
        // a translated name is many titles' name ("سلطان" is an Indian film's too, and "عمر"
        // on a Turkish shelf is not the Arabic series)
        let unknown = |f: &Found| f.countries.is_empty() && f.languages.is_empty();
        let year = |f: &Found| e.year.is_some_and(|y| f.year != 0 && (f.year - y).abs() <= 1);
        list.retain(|f| year(f) || f.is_dubbed_kind() || unknown(f) || (!arabic_shelf && e.agrees(f)));
    }
    // a shelf of one language says what its titles are; the English shelves hold films from
    // everywhere, so there the best known comes first ([`choose`])
    if list.len() > 1 && !e.any_language() && list.iter().any(|f| e.agrees(f)) {
        list.retain(|f| e.agrees(f));
    }
    list
}

/// Of several [`candidates`]: the one far better known, or else the only one in the
/// provider's language.
pub fn choose<'a>(list: &[&'a Found], e: &Entry, votes: impl Fn(u32) -> u32) -> Option<&'a Found> {
    best_known(list, votes).or_else(|| match list.iter().filter(|f| e.agrees(f)).collect::<Vec<_>>()[..] {
        [one] => Some(*one),
        _ => None,
    })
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
        ref several => choose(several, e, votes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_without_what_is_not_theirs() {
        assert_eq!(names_of("Remarriage &amp; Desires"), ["Remarriage & Desires", "Remarriage and Desires"]);
        assert_eq!(names_of("You''re My Brother"), ["You're My Brother"]);
        assert_eq!(names_of("Follow Me 2019"), ["Follow Me 2019", "Follow Me"]);
        assert_eq!(names_of("Shahmaran - شاهماران"), ["Shahmaran - شاهماران", "Shahmaran", "شاهماران"]);
        assert_eq!(names_of("Fast And Furious"), ["Fast And Furious", "Fast Furious"]);
        assert_eq!(names_of("الفيل الأزرق"), ["الفيل الأزرق"]);
        assert!(names_of("WWE Monday Night Raw 2025 09 01").is_empty());
        assert!(names_of("المغرب ضد فرنسا").is_empty());
    }

    #[test]
    fn details_in_the_apps_words() {
        assert_eq!(is_series("film|animated film"), Some(false));
        assert_eq!(is_series("anime television series"), Some(true));
        assert_eq!(is_series("television series episode"), None);
        assert_eq!(countries("United States|United Kingdom|United Arab Republic"), ["USA", "UK", "Egypt"]);
        assert_eq!(languages("Japanese|French|English", &["USA".to_string()]), ["English"]);
        assert_eq!(languages("Egyptian Arabic", &[]), ["Arabic"]);
        assert_eq!(genres("science fiction film|heist film|drama film"), ["Sci-fi", "Drama"]);
        assert_eq!(genres("anime television series"), ["Anime"]);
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
        assert_eq!(got(&show(Some(2045)), &few), Some(4), "not the one from long before");
        assert_eq!(dated_name("Follow  Me 2019"), Some(("Follow Me".into(), 2019)));
        assert_eq!((dated_name("2012"), dated_name("Se7en"), dated_name("Apollo 13")), (None, None, None));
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
    fn a_translated_name_is_not_enough() {
        let arabic = |languages: &[&str], year| Entry { arabic: true, year, languages: languages.iter().map(|l| l.to_string()).collect(), ..Default::default() };
        let from = |country: &str, language: &str, genre: &str| Found {
            countries: vec![country.into()],
            languages: if language.is_empty() { vec![] } else { vec![language.into()] },
            genres: if genre.is_empty() { vec![] } else { vec![genre.into()] },
            ..f(1, false, 2016)
        };
        let got = |f: &Found, e: &Entry| pick(std::slice::from_ref(f), e, |_| 0).is_some();
        assert!(!got(&from("India", "Hindi", "Drama"), &arabic(&["Arabic"], None)), "an Indian film of the same Arabic name");
        assert!(got(&from("India", "Hindi", "Drama"), &arabic(&["Arabic"], Some(2016))), "its year agrees");
        assert!(!got(&from("Mexico", "", ""), &arabic(&["Turkish"], None)), "not from where the provider says");
        assert!(got(&from("Turkey", "", ""), &arabic(&["Turkish"], None)));
        assert!(got(&from("USA", "English", "Animation"), &arabic(&["Arabic"], None)), "a dubbed cartoon");
        assert!(got(&Found { ..f(1, false, 1950) }, &arabic(&["Arabic"], None)), "nothing known against it");
        // of several, the one from where the provider says
        let two = [Found { countries: vec!["USA".into()], ..f(1, false, 2006) }, Found { countries: vec!["South Korea".into()], ..f(2, false, 2014) }];
        let asian = Entry { languages: vec!["Asian".into()], ..Default::default() };
        assert_eq!(pick(&two, &asian, |n| if n == 1 { 900_000 } else { 50 }).map(|f| f.imdb), Some(2));
    }
}
