//! A small made-up catalogue so the screens run without the core crate.
//! Every title, channel and name here is invented for this crate; nothing comes from
//! `sample/` or `mockup/src/data.js`. Posters are flat pictures drawn in code.

use iptviewer_core::ratings::Rating;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// The eight filters, in the mockup's order (FACETS in shared.js).
pub const FACETS: [&str; 8] = ["Language", "Country", "Year", "Genre", "Quality", "Collection", "Actor", "Audio"];
const QUALS: [&str; 5] = ["4K", "FHD", "HD", "SD", "CAM"];

/// The mockup's tile colours (COLORS in shared.js): design values, not provider data.
pub const COLORS: [u32; 18] = [
    0x8A4B2A, 0x4A3A1C, 0x28303E, 0x3A1F1F, 0x1F3A5A, 0x2A3A4A, 0x6E3A1E, 0x2F4A3A, 0x5A2A3A, 0x5A3A6A, 0x1F3F6A, 0x6A2A1F,
    0x1F6A4A, 0x3A5A9A, 0x4A4A1F, 0x33304A, 0x24402E, 0x7A2E2E,
];

/// The sample clock: Saturday 12 December, 21:04 (minutes since midnight), as in the mockup.
pub const NOW: i32 = 21 * 60 + 4;

#[derive(Clone, Debug, Default)]
pub struct Tags(pub [Vec<String>; 8]);

impl Tags {
    pub fn get(&self, facet: &str) -> &[String] {
        let i = FACETS.iter().position(|f| *f == facet).expect("unknown facet");
        &self.0[i]
    }
    fn add(&mut self, facet: &str, v: &str) {
        let i = FACETS.iter().position(|f| *f == facet).expect("unknown facet");
        if !v.is_empty() && !self.0[i].iter().any(|x| x == v) {
            self.0[i].push(v.to_string());
        }
    }
    /// Does the title carry this value? `OTHER` means it carries none for this facet.
    pub fn has(&self, facet: &str, v: &str) -> bool {
        TagSource::has(self, facet_of(facet), v)
    }
}

/// The filter value "Other" and how it is shown: the core's rules (version 3).
pub use iptviewer_core::rules::{shown, OTHER};
pub use iptviewer_core::rules::{HomeRow, RowOrder};
use iptviewer_core::rules::{RuleItem, TagSource};
use iptviewer_core::Facet;

/// A filter's name ("Genre") as the core's facet.
pub fn facet_of(name: &str) -> Facet {
    Facet::from_name(name).expect("unknown facet")
}

impl TagSource for Tags {
    fn values(&self, f: Facet) -> &[String] {
        // FACETS is the core's facet order
        &self.0[f as usize]
    }
}

impl TagSource for Title {
    fn values(&self, f: Facet) -> &[String] {
        self.t.values(f)
    }
}

impl RuleItem for Title {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
    fn added(&self) -> i64 {
        self.added
    }
    fn rating(&self) -> Option<f64> {
        self.rating
    }
    fn imdb(&self) -> Option<Rating> {
        self.imdb
    }
    fn has_poster(&self) -> bool {
        self.poster.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct Station {
    pub id: String,
    pub num: u32,
    pub name: String,
    pub color: u32,
    pub cat: String,
    pub variants: Vec<String>,
    pub fav: bool,
    /// the logo's slot in `Catalogue::posters`, when the provider sends one
    pub poster: Option<usize>,
    pub t: Tags,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Live,
    Movie,
    Series,
}

#[derive(Clone, Debug)]
pub struct Title {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub color: u32,
    /// index into the generated poster set, when this title has a picture
    pub poster: Option<usize>,
    pub t: Tags,
    /// provider categories it was listed under (made up)
    pub cats: Vec<String>,
    /// the raw names as a provider would write them (made up)
    pub raws: Vec<String>,
    /// episodes per season (series only)
    pub seasons: Vec<u32>,
    /// When the provider added it (Unix seconds); for a series its last change, which a new
    /// episode moves on. 0 when the provider sends none.
    pub added: i64,
    /// The provider's rating out of 10, when it sends one.
    pub rating: Option<f64>,
    /// The IMDb rating on its tiles.
    pub imdb: Option<Rating>,
}

#[derive(Clone)]
pub struct Catalogue {
    pub stations: Vec<Station>,
    pub movies: Vec<Title>,
    pub series: Vec<Title>,
    /// Live TV categories in list order
    pub categories: Vec<String>,
    /// Poster pictures, indexed by `Title::poster`. A picture of size 0 is not loaded yet:
    /// the screens ask for it through the app's hook and show the coloured tile meanwhile.
    pub posters: Vec<Image>,
    /// The poster rows on Home after Continue watching: the ones not `suggested` before My
    /// list, the rest after it (after the rows worked out from what was watched). Rows that
    /// come out empty are left out.
    pub home_rows: Vec<HomeRow>,
    /// The day `home_rows` are for (days since 1970-01-01, local): picks the actor of the day.
    pub day: i64,
    /// Episode names per series id: `[season - 1][episode - 1]`. Missing names show
    /// "Episode n".
    pub episode_names: std::collections::HashMap<String, Vec<Vec<String>>>,
}

fn hash(s: &str) -> u32 {
    let mut h: u32 = 7;
    for c in s.chars() {
        h = h.wrapping_mul(31).wrapping_add(c as u32);
    }
    h
}

pub fn hash_of(s: &str) -> u32 {
    hash(s)
}

// (name, category, country, genre, versions, favourite)
const CHANNELS: &[(&str, &str, &str, &str, &[&str], bool)] = &[
    ("ARENA SPORT 1", "Arena Sports", "", "Sports", &["4K", "FHD", "HD", "SD", "H265 FHD", "LOW 2M", "MINI 512K", "HQ 6M", "POWER 8M", "PURE 4M"], true),
    ("ARENA SPORT 2", "Arena Sports", "", "Sports", &["FHD", "HD", "SD"], true),
    ("ARENA SPORT 3", "Arena Sports", "", "Sports", &["HD", "SD"], false),
    ("ARENA EXTRA", "Arena Sports", "", "Sports", &["HD"], false),
    ("PITCH ONE", "Nile Sports", "Egypt", "Sports", &["FHD", "HD", "SD"], true),
    ("GOAL PLUS", "Nile Sports", "Egypt", "Sports", &["HD", "SD"], false),
    ("NILE ONE", "Nile Channels", "Egypt", "", &["FHD", "HD", "SD"], true),
    ("NILE DRAMA", "Nile Channels", "Egypt", "", &["HD", "SD"], true),
    ("CAIRO LIVE", "Nile Channels", "Egypt", "", &["HD"], false),
    ("DELTA TV", "Nile Channels", "Egypt", "", &["HD", "SD"], false),
    ("قناة الواحة", "Nile Channels", "Egypt", "", &["HD"], false),
    ("GULF ONE", "Gulf Channels", "Gulf", "", &["FHD", "HD"], true),
    ("DUNE TV", "Gulf Channels", "Gulf", "", &["HD", "SD"], false),
    ("PEARL DRAMA", "Gulf Channels", "Gulf", "", &["HD"], false),
    ("SAHARA NEWS", "News Channels", "", "News", &["FHD", "HD"], true),
    ("WORLD NEWS 24", "News Channels", "", "News", &["HD", "SD"], false),
    ("CITY NEWS", "News Channels", "Egypt", "News", &["HD"], false),
    ("KIDS PLANET", "Kids Channels", "", "Kids", &["HD", "SD"], false),
    ("TOON TOWN", "Kids Channels", "", "Kids", &["HD"], false),
    ("CINEMA ONE", "Cinema Channels", "", "Movies", &["FHD", "HD", "SD"], true),
    ("CINEMA CLASSIC", "Cinema Channels", "Egypt", "Movies", &["HD"], false),
    ("ACTION MAX", "Cinema Channels", "", "Movies", &["4K", "HD"], false),
    ("MELODY HITS", "Music Channels", "", "Music", &["HD"], false),
    ("TARAB TV", "Music Channels", "Egypt", "Music", &["SD"], false),
    ("WILD EARTH", "Documentary", "", "Documentary", &["FHD", "HD"], false),
    ("OCEAN DOCS", "Documentary", "", "Documentary", &["HD"], false),
];

// Movies: (title, year, genre, language, qualities, collection, actor, audio, poster?)
const MOVIES: &[(&str, &str, &str, &str, &str, &str, &str, &str, bool)] = &[
    ("Glass Harbour", "2026", "Drama", "English", "FHD HD", "Recently added", "", "", true),
    ("The Last Lantern", "2026", "Thriller", "English", "4K FHD", "Recently added", "Sam Holloway", "", true),
    ("Paper Moons", "2026", "Animation", "English", "HD", "Recently added", "", "Dubbed", true),
    ("بيت الريح", "2026", "Drama", "Arabic", "HD SD", "Recently added", "", "", false),
    ("Northbound", "2026", "Action", "English", "FHD", "Recently added", "Sam Holloway", "", false),
    ("Salt and Iron", "2026", "Action", "Hindi", "HD", "Recently added", "", "Subtitled", true),
    ("ليالي القاهرة", "2026", "Comedy", "Arabic", "HD", "Recently added", "", "", false),
    ("Quiet Engines", "2026", "Sci-fi", "English", "4K", "Recently added", "", "", false),
    ("Midnight Orchard", "2026", "Horror", "English", "HD", "Recently added", "", "", true),
    ("The Cartographer", "2025", "Drama", "French", "HD", "", "", "Subtitled", false),
    ("الطريق الطويل", "2026", "Action", "Arabic", "FHD HD", "", "", "", true),
    ("Low Tide", "2025", "Thriller", "English", "HD SD", "", "", "", false),
    ("Copper Sky", "2025", "Western", "English", "HD", "Classic", "Sam Holloway", "", false),
    ("Echo Valley", "2025", "Horror", "English", "HD", "", "", "", false),
    ("حكاية بحر", "2026", "Romance", "Arabic", "HD", "", "", "", false),
    ("Ninth Floor", "2024", "Thriller", "Turkish", "HD", "", "", "Subtitled", false),
    ("The Long Table", "2024", "Comedy", "English", "FHD", "Top IMDb", "", "", true),
    ("Silver Line", "2024", "Action", "English", "FHD HD", "", "Sam Holloway", "", false),
    ("نجمة الصباح", "2025", "Drama", "Arabic", "SD", "Classic", "", "", false),
    ("Red Meridian", "2026", "Action", "English", "4K FHD", "", "", "", false),
    ("Winter Signal", "2025", "Sci-fi", "English", "HD", "Top IMDb", "", "", false),
    ("Hollow Point Road", "2024", "Crime", "English", "HD", "", "Sam Holloway", "", false),
    ("Little Comet", "2026", "Animation", "English", "HD", "", "", "Dubbed", false),
    ("The Beekeeper's Son", "2023", "Drama", "English", "HD", "Top IMDb", "", "", false),
    ("ظل الجبل", "2026", "Thriller", "Arabic", "HD", "", "", "", false),
    ("Sundown Express", "2024", "Action", "Hindi", "HD SD", "", "", "", false),
    ("Garden of Wires", "2025", "Sci-fi", "English", "FHD", "", "", "", false),
    ("Blue Static", "2026", "Crime", "Turkish", "HD", "", "", "Subtitled", false),
    ("Iron Lullaby", "2025", "Horror", "English", "HD", "", "", "", false),
    ("Fourth Wall", "2024", "Comedy", "French", "HD", "", "", "Subtitled", false),
    ("مدينة الضباب", "2026", "Crime", "Arabic", "HD", "", "", "", false),
    ("The Quiet Hour", "2026", "Drama", "English", "FHD", "Recently added", "Sam Holloway", "", false),
];

// Series: (title, year, genre, language, country, qualities, collection, seasons, poster?)
const SERIES: &[(&str, &str, &str, &str, &str, &str, &str, &[u32], bool)] = &[
    ("بيت العيلة", "2026", "Drama", "Arabic", "Egypt", "HD SD", "Ramadan 2026", &[15], true),
    ("Harbour Lights", "2025", "Drama", "English", "", "FHD", "Recently added", &[8, 8], true),
    ("أيام الحارة", "2026", "Comedy", "Arabic", "Egypt", "HD", "Ramadan 2026", &[30], false),
    ("The Night Shift", "2026", "Crime", "English", "", "HD", "Recently added", &[10], false),
    ("Kuzey Rüzgarı", "2026", "Romance", "Turkish", "", "HD", "Recently added", &[12, 6], true),
    ("المسافر", "2026", "Drama", "Arabic", "Syria", "HD", "Ramadan 2026", &[30], false),
    ("Signal Lost", "2025", "Sci-fi", "English", "", "FHD HD", "", &[6], false),
    ("سر النهر", "2026", "Thriller", "Arabic", "Egypt", "FHD HD", "Ramadan 2026", &[15], true),
    ("Crown of Sand", "2024", "Action", "English", "", "HD", "Top IMDb", &[10, 10, 8], false),
    ("Second Spring", "2026", "Romance", "Hindi", "", "HD", "Recently added", &[20], false),
    ("بنات الحي", "2026", "Comedy", "Arabic", "Kuwait", "HD", "Ramadan 2026", &[30], false),
    ("Small Hours", "2025", "Comedy", "English", "", "HD", "", &[8], false),
    ("Valley of Kites", "2026", "Drama", "Turkish", "", "HD", "Recently added", &[24], false),
    ("حكايات جدتي", "2025", "Drama", "Arabic", "Egypt", "SD", "Classic", &[13], false),
    ("Blackwater Lane", "2026", "Crime", "English", "", "FHD", "Recently added", &[6], false),
    ("وعد الصيف", "2026", "Romance", "Arabic", "Gulf", "HD", "Ramadan 2026", &[30], false),
];

/// A flat placeholder poster: a dark field in the title's colour, a large soft disc,
/// a horizon band and a light bar where a title block would be. 400x600, 2:3.
fn draw_poster(seed: u32, base: u32) -> Image {
    let (w, h) = (400u32, 600u32);
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let (r0, g0, b0) = (((base >> 16) & 255) as f32, ((base >> 8) & 255) as f32, (base & 255) as f32);
    let light = |k: f32| -> (u8, u8, u8) {
        let f = |c: f32| (c + (255.0 - c) * k).clamp(0.0, 255.0) as u8;
        (f(r0), f(g0), f(b0))
    };
    let dark = |k: f32| -> (u8, u8, u8) {
        let f = |c: f32| (c * (1.0 - k)).clamp(0.0, 255.0) as u8;
        (f(r0), f(g0), f(b0))
    };
    let cx = 120.0 + (seed % 160) as f32;
    let cy = 170.0 + (seed % 90) as f32;
    let rad = 95.0 + (seed % 50) as f32;
    let horizon = 380.0 + (seed % 60) as f32;
    let px = buf.make_mut_slice();
    for y in 0..h {
        for x in 0..w {
            let (xf, yf) = (x as f32, y as f32);
            let mut c = dark(0.35 * yf / h as f32);
            if yf > horizon {
                c = dark(0.55);
            }
            let d = ((xf - cx).powi(2) + (yf - cy).powi(2)).sqrt();
            if d < rad {
                c = light(0.45);
            }
            if yf > 470.0 && yf < 482.0 && xf > 40.0 && xf < 260.0 {
                c = light(0.8);
            }
            if yf > 496.0 && yf < 504.0 && xf > 40.0 && xf < 180.0 {
                c = light(0.55);
            }
            px[(y * w + x) as usize] = Rgba8Pixel { r: c.0, g: c.1, b: c.2, a: 255 };
        }
    }
    Image::from_rgba8(buf)
}

fn quality_sort(v: &mut [String]) {
    v.sort_by_key(|q| QUALS.iter().position(|x| x == q).unwrap_or(99));
}

pub fn catalogue() -> Catalogue {
    let mut posters = Vec::new();
    // stations
    let mut stations = Vec::new();
    for (i, (name, cat, country, genre, versions, fav)) in CHANNELS.iter().enumerate() {
        let mut t = Tags::default();
        if !country.is_empty() {
            t.add("Country", country);
        }
        if !genre.is_empty() {
            t.add("Genre", genre);
        }
        for v in versions.iter() {
            for q in QUALS {
                if v.split_whitespace().any(|w| w == q) {
                    t.add("Quality", q);
                }
            }
        }
        quality_sort(&mut t.0[4]);
        let h = hash(name);
        stations.push(Station {
            id: format!("st{i}"),
            num: [1, 2, 3, 4, 7, 8, 10, 11, 12, 13, 14, 20, 21, 22, 30, 31, 32, 40, 41, 50, 51, 52, 60, 61, 70, 71][i],
            name: name.to_string(),
            color: COLORS[(h as usize) % COLORS.len()],
            cat: cat.to_string(),
            variants: versions.iter().map(|s| s.to_string()).collect(),
            fav: *fav,
            poster: None,
            t,
        });
    }
    let mut categories: Vec<String> = Vec::new();
    for s in &stations {
        if !categories.contains(&s.cat) {
            categories.push(s.cat.clone());
        }
    }

    let mut movies = Vec::new();
    for (i, (title, year, genre, lang, quals, coll, actor, audio, has_poster)) in MOVIES.iter().enumerate() {
        let mut t = Tags::default();
        t.add("Language", lang);
        t.add("Year", year);
        t.add("Genre", genre);
        for q in quals.split_whitespace() {
            t.add("Quality", q);
        }
        quality_sort(&mut t.0[4]);
        t.add("Collection", coll);
        t.add("Actor", actor);
        t.add("Audio", audio);
        let color = COLORS[(hash(title) as usize) % COLORS.len()];
        let poster = if *has_poster {
            posters.push(draw_poster(hash(title), color));
            Some(posters.len() - 1)
        } else {
            None
        };
        let cat = format!("{} MOVIES {}", lang.to_uppercase(), year);
        let raws = quals.split_whitespace().map(|q| format!("{} {}", title.to_uppercase(), q)).collect();
        // made-up dates, newest first in list order, and a made-up rating on most titles
        let added = SAMPLE_NOW - i as i64 * 2 * DAY;
        let rating = (hash(title) % 5 != 0).then(|| 5.0 + (hash(title) % 40) as f64 / 10.0);
        movies.push(Title { id: format!("m{i}"), kind: Kind::Movie, title: title.to_string(), color, poster, t, cats: vec![cat], raws, seasons: vec![], added, rating, imdb: imdb(title, rating) });
    }

    let mut series = Vec::new();
    for (i, (title, year, genre, lang, country, quals, coll, seasons, has_poster)) in SERIES.iter().enumerate() {
        let mut t = Tags::default();
        t.add("Language", lang);
        t.add("Country", country);
        t.add("Year", year);
        t.add("Genre", genre);
        for q in quals.split_whitespace() {
            t.add("Quality", q);
        }
        quality_sort(&mut t.0[4]);
        t.add("Collection", coll);
        let color = COLORS[(hash(title) as usize) % COLORS.len()];
        let poster = if *has_poster {
            posters.push(draw_poster(hash(title), color));
            Some(posters.len() - 1)
        } else {
            None
        };
        let cat = if coll.starts_with("Ramadan") {
            format!("RAMADAN 2026 {} {}", country.to_uppercase(), quals.split_whitespace().next().unwrap_or("HD"))
        } else {
            format!("{} SERIES {}", lang.to_uppercase(), year)
        };
        let raws = quals.split_whitespace().map(|q| format!("{} {}", q, title)).collect();
        let added = SAMPLE_NOW - i as i64 * DAY;
        let rating = (hash(title) % 4 != 0).then(|| 5.0 + (hash(title) % 40) as f64 / 10.0);
        series.push(Title { id: format!("s{i}"), kind: Kind::Series, title: title.to_string(), color, poster, t, cats: vec![cat], raws, seasons: seasons.to_vec(), added, rating, imdb: imdb(title, rating) });
    }

    let home_rows = home_rows(SAMPLE_HOME_DAY);
    Catalogue { stations, movies, series, categories, posters, home_rows, day: SAMPLE_HOME_DAY, episode_names: Default::default() }
}

/// A made-up IMDb rating, for the titles with a made-up rating: the same, with votes from
/// 1,000 to 3 million.
fn imdb(title: &str, rating: Option<f64>) -> Option<Rating> {
    rating.map(|r| Rating { tenths: (r * 10.0).round() as u8, votes: 1_000 * 3u32.pow(hash(title) as u32 % 8) + hash(title) as u32 % 700 })
}

/// The sample clock's day, in Unix seconds (12 December 2026, 21:04 UTC).
pub const SAMPLE_NOW: i64 = 1_797_109_440;
const DAY: i64 = 86_400;
/// The day the sample's Home rows are for: 1 March 2026, so the Ramadan row is in season.
const SAMPLE_HOME_DAY: i64 = 20_513;

/// Home's poster rows on `day` (days since 1970-01-01; the app passes today): recently added
/// Arabic and English movies and series, then the suggestions that need no watch history.
/// Wrestling and sports shows, which arrive every week, are left out of the movie rows.
pub fn home_rows(day: i64) -> Vec<HomeRow> {
    iptviewer_core::rules::home_rows(day)
}

/// "21:04"
pub fn hhmm(m: i32) -> String {
    let m = ((m % 1440) + 1440) % 1440;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// "1:02:03" or "2:03" (fmt in shared.js)
pub fn fmt(s: i64) -> String {
    iptviewer_core::rules::fmt_time(s)
}

/// Live TV › Matches on sample data (pictures and tests): a fixed schedule on the sample's
/// sports channels, at the sample clock (Sat 12 Dec, 21:04 Egypt time).
pub fn matches_view(cat: &Catalogue, filter: &str) -> iptviewer_core::matches::View {
    use iptviewer_core::matches::{Card, CardChannel, Group, View};
    let ch = |name: &str| {
        cat.stations.iter().find(|s| s.name == name).map(|s| CardChannel { index: s.id.trim_start_matches("st").parse().unwrap_or(0), name: s.name.clone() })
    };
    let ini = |t: &str| -> String {
        let w: Vec<&str> = t.split_whitespace().filter(|w| w.len() > 2).collect();
        if w.len() == 1 { w[0].chars().take(2).collect::<String>().to_uppercase() } else { w.iter().take(2).filter_map(|x| x.chars().next()).collect() }
    };
    let card = |home: &str, away: &str, comp: &str, time: &str, live: bool, chans: &[&str]| {
        let channels: Vec<CardChannel> = chans.iter().filter_map(|c| ch(c)).collect();
        let note = if channels.is_empty() { "Not in your channels".to_string() } else if live { format!("since {time}") } else { String::new() };
        Card {
            id: format!("m_{}_{}", home.to_lowercase().replace(' ', "-"), away.to_lowercase().replace(' ', "-")),
            home: home.into(),
            away: away.into(),
            home_initials: ini(home),
            away_initials: ini(away),
            competition: comp.into(),
            time: time.into(),
            live,
            note,
            channels,
            ..Default::default()
        }
    };
    let groups = vec![
        ("Live now", vec![
            card("Arsenal", "Manchester United", "Premier League", "20:28", true, &["ARENA SPORT 1", "ARENA SPORT 2"]),
            card("Al Ahly", "Esperance de Tunis", "CAF Champions League", "20:58", true, &["PITCH ONE"]),
        ]),
        ("Today", vec![
            card("Real Madrid", "Sevilla", "LaLiga", "21:43", false, &["ARENA SPORT 3"]),
            card("Inter", "Napoli", "Serie A", "21:28", false, &["ARENA EXTRA"]),
        ]),
        ("Tomorrow · Sun 13 Dec", vec![
            card("Liverpool", "Chelsea", "Premier League", "17:58", false, &["ARENA SPORT 1"]),
            card("Zamalek", "Simba", "CAF Confederation Cup", "18:58", false, &["GOAL PLUS"]),
            card("Barcelona", "Valencia", "LaLiga", "22:43", false, &["BEIN SPORT 7"]),
        ]),
    ];
    let mut v = View { state: "ok".into(), live: 2, ..Default::default() };
    v.filters.push("All".into());
    for (_, cards) in &groups {
        for c in cards {
            if !v.filters.contains(&c.competition) {
                v.filters.push(c.competition.clone());
            }
        }
    }
    v.filter = if v.filters.iter().any(|f| f == filter) { filter.to_string() } else { "All".into() };
    for (title, cards) in groups {
        let cards: Vec<Card> = cards.into_iter().filter(|c| v.filter == "All" || c.competition == v.filter).collect();
        if !cards.is_empty() {
            v.groups.push(Group { title: title.into(), cards });
        }
    }
    v
}
