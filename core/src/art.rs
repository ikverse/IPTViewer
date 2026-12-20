//! Poster matching for movies and series the provider sends none for, from free services that
//! need no key or account: TVmaze (series) and Wikipedia (movies and series). Only the title is
//! sent. Here are the addresses asked and the rules that pick a picture from an answer; the
//! fetching, waiting and keeping is each app's own (the PC's `art.rs`, the TV's platform).

use serde_json::Value;

/// Where the services answer. Tests point them at a made-up server on 127.0.0.1.
#[derive(Clone, Debug)]
pub struct Sources {
    /// TVmaze's API
    pub tvmaze: String,
    /// Arabic and English Wikipedia (their `/w/api.php`)
    pub wiki_ar: String,
    pub wiki_en: String,
    /// the only places pictures are fetched from (address starts)
    pub pictures: Vec<String>,
}

impl Default for Sources {
    fn default() -> Self {
        Sources {
            tvmaze: "https://api.tvmaze.com".into(),
            wiki_ar: "https://ar.wikipedia.org".into(),
            wiki_en: "https://en.wikipedia.org".into(),
            pictures: vec!["https://static.tvmaze.com/".into(), "https://upload.wikimedia.org/".into()],
        }
    }
}

/// Wikipedia asks for a User-Agent that says what the program is; nothing about the user.
pub const USER_AGENT: &str = "IPTViewer/0.1 (private family player)";

/// Percent-encoding for a query value.
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A name made comparable: lower case, Arabic letter forms folded (alef forms, taa marbuta,
/// alef maqsura), Arabic marks and punctuation dropped, spaces collapsed.
pub fn simple(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(|c| c.to_lowercase()) {
        let c = match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            _ => c,
        };
        if ('\u{064B}'..='\u{0652}').contains(&c) || c == '\u{0640}' {
            continue; // short vowels and the stretching line
        }
        out.push(if c.is_alphanumeric() { c } else { ' ' });
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An article or show name without a trailing "(...)": "Low Tide (2025 film)" -> "Low Tide".
pub fn without_brackets(s: &str) -> (&str, &str) {
    match s.rfind('(') {
        Some(i) if s.trim_end().ends_with(')') => (s[..i].trim(), &s[i..]),
        _ => (s.trim(), ""),
    }
}

/// The years (1900–2099) written as whole four-digit numbers in a text.
pub fn years_in(s: &str) -> Vec<i32> {
    let b = s.as_bytes();
    let mut v = vec![];
    for i in 0..b.len().saturating_sub(3) {
        let edge = |j: usize| j >= b.len() || !b[j].is_ascii_digit();
        if (i == 0 || edge(i - 1)) && b[i..i + 4].iter().all(|c| c.is_ascii_digit()) && edge(i + 4) {
            if let Ok(y) = s[i..i + 4].parse::<i32>() {
                if (1900..2100).contains(&y) {
                    v.push(y);
                }
            }
        }
    }
    v
}

/// The service a picture address may be fetched from (its address start), or `None` when the
/// address is not one of the services' own picture places.
pub fn picture_allowed<'a>(src: &'a Sources, url: &str) -> Option<&'a str> {
    let from = src.pictures.iter().find(|p| url.starts_with(p.as_str()))?;
    if url.contains("..") {
        return None;
    }
    Some(from.as_str())
}

/// TVmaze's search for a title.
pub fn tvmaze_url(base: &str, title: &str) -> String {
    format!("{base}/search/shows?q={}", enc(title))
}

/// TVmaze: of the shows its search found (best first, the first five), those whose name is
/// the title and, when the year is known, that started within a year of it. Their picture
/// addresses, best first: the next is tried when one cannot be had.
pub fn tvmaze_pick(answer: &Value, title: &str, year: Option<i32>) -> Vec<String> {
    let mut out = vec![];
    let Some(hits) = answer.as_array() else { return out };
    let want = simple(title);
    for hit in hits.iter().take(5) {
        let Some(show) = hit.get("show") else { continue };
        let name = show.get("name").and_then(|n| n.as_str()).unwrap_or("");
        if simple(name) != want {
            continue;
        }
        let started = show.get("premiered").and_then(|p| p.as_str()).and_then(|p| p.get(..4)).and_then(|y| y.parse::<i32>().ok());
        if let (Some(y), Some(s)) = (year, started) {
            if (s - y).abs() > 1 {
                continue;
            }
        }
        let img = show.get("image").and_then(|i| i.get("original").or_else(|| i.get("medium"))).and_then(|u| u.as_str());
        if let Some(u) = img {
            out.push(u.to_string());
        }
    }
    out
}

/// Whether a title is written in Arabic script.
pub fn is_arabic(title: &str) -> bool {
    title.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
}

/// The Wikipedias to ask, in order: Arabic titles Arabic first, then English; others English.
pub fn wiki_sites<'a>(src: &'a Sources, title: &str) -> Vec<&'a str> {
    if is_arabic(title) { vec![&src.wiki_ar, &src.wiki_en] } else { vec![&src.wiki_en] }
}

/// A Wikipedia's search for a title, with each hit's top picture and short description.
pub fn wiki_url(base: &str, title: &str) -> String {
    format!(
        "{base}/w/api.php?action=query&format=json&formatversion=2&generator=search&gsrsearch={}&gsrnamespace=0&gsrlimit=5&prop=pageimages%7Cdescription&piprop=thumbnail&pithumbsize=500&pilicense=any",
        enc(title)
    )
}

/// The picture at the top of the article about this title: of the first five search hits (in
/// their order), those whose name is the title (a "(film)", "(TV series)", "(2026 film)" or
/// "(مسلسل)" after it is fine), that are a film or a series by their short description or
/// those brackets (an article with neither is taken on its name), and that give no other year
/// when the year is known. Their picture addresses, best first.
pub fn wiki_pick(answer: &Value, title: &str, series: bool, year: Option<i32>) -> Vec<String> {
    let mut out = vec![];
    let Some(pages) = answer.get("query").and_then(|q| q.get("pages")).and_then(|p| p.as_array()) else { return out };
    let mut pages: Vec<&Value> = pages.iter().collect();
    pages.sort_by_key(|p| p.get("index").and_then(|i| i.as_i64()).unwrap_or(99));
    let want = simple(title);
    let words: &[&str] = if series { &["series", "television", "tv ", "sitcom", "drama", "show", "مسلسل", "برنامج"] } else { &["film", "movie", "فيلم"] };
    for page in pages {
        let name = page.get("title").and_then(|t| t.as_str()).unwrap_or("");
        let (bare, brackets) = without_brackets(name);
        if simple(bare) != want {
            continue;
        }
        let about = format!("{} {}", page.get("description").and_then(|d| d.as_str()).unwrap_or(""), brackets).to_lowercase();
        if !about.trim().is_empty() && !words.iter().any(|w| about.contains(w)) {
            continue;
        }
        if let Some(y) = year {
            let ys = years_in(&about);
            if !ys.is_empty() && !ys.iter().any(|x| (x - y).abs() <= 1) {
                continue;
            }
        }
        if let Some(u) = page.get("thumbnail").and_then(|t| t.get("source")).and_then(|s| s.as_str()) {
            out.push(u.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_brackets_years() {
        assert_eq!(simple("  The  Low-Tide! "), "the low tide");
        assert_eq!(simple("أَحْمَد"), simple("احمد"));
        assert_eq!(simple("مدرسة"), simple("مدرسه"));
        assert_eq!(without_brackets("Low Tide (2025 film)"), ("Low Tide", "(2025 film)"));
        assert_eq!(without_brackets("Low Tide"), ("Low Tide", ""));
        assert_eq!(years_in("a 2025 film, 12345, 1899"), vec![2025]);
        assert_eq!(enc("a b/ب"), "a%20b%2F%D8%A8");
        assert!(is_arabic("مسلسل"));
        let src = Sources::default();
        assert_eq!(wiki_sites(&src, "مسلسل").len(), 2);
        assert_eq!(wiki_sites(&src, "Low Tide"), vec!["https://en.wikipedia.org"]);
    }

    #[test]
    fn pictures_only_from_the_services() {
        let src = Sources::default();
        assert_eq!(picture_allowed(&src, "https://static.tvmaze.com/a.jpg"), Some("https://static.tvmaze.com/"));
        assert_eq!(picture_allowed(&src, "https://static.tvmaze.com/../x.jpg"), None);
        assert_eq!(picture_allowed(&src, "https://elsewhere.example/a.jpg"), None);
    }

    #[test]
    fn tvmaze_answer() {
        let answer = json!([
            {"show": {"name": "Made Up Show", "premiered": "2010-01-01", "image": {"original": "https://static.tvmaze.com/old.jpg"}}},
            {"show": {"name": "Other", "premiered": "2024-01-01", "image": {"original": "https://static.tvmaze.com/other.jpg"}}},
            {"show": {"name": "made-up show", "premiered": "2024-05-01", "image": {"medium": "https://static.tvmaze.com/new.jpg"}}},
        ]);
        assert_eq!(tvmaze_pick(&answer, "Made Up Show", Some(2025)), vec!["https://static.tvmaze.com/new.jpg"]);
        assert_eq!(tvmaze_pick(&answer, "Made Up Show", None).len(), 2);
        assert!(tvmaze_url("https://api.tvmaze.com", "Made Up").ends_with("/search/shows?q=Made%20Up"));
    }

    #[test]
    fn wikipedia_answer() {
        let answer = json!({"query": {"pages": [
            {"index": 3, "title": "Made Up (2025 film)", "description": "", "thumbnail": {"source": "https://upload.wikimedia.org/c.jpg"}},
            {"index": 1, "title": "Made Up (song)", "description": "2025 single", "thumbnail": {"source": "https://upload.wikimedia.org/a.jpg"}},
            {"index": 2, "title": "Made Up", "description": "1990 film", "thumbnail": {"source": "https://upload.wikimedia.org/b.jpg"}},
            {"index": 4, "title": "Made Up", "thumbnail": {"source": "https://upload.wikimedia.org/d.jpg"}},
        ]}});
        assert_eq!(wiki_pick(&answer, "Made Up", false, Some(2025)), vec!["https://upload.wikimedia.org/c.jpg", "https://upload.wikimedia.org/d.jpg"]);
        assert!(wiki_pick(&answer, "Made Up", true, Some(2025)).ends_with(&["https://upload.wikimedia.org/d.jpg".to_string()]));
        assert!(wiki_pick(&json!({}), "Made Up", false, None).is_empty());
    }
}
