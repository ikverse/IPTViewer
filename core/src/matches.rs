//! Matches: beIN's football schedule, shown in Live TV as cards (design: `docs/matches.md`).
//!
//! Like `art.rs`, this holds the addresses asked and the rules that read the answers; the
//! fetching, waiting and keeping is each app's own. Everything a screen shows is decided
//! here once for every app: which rows are football, how the same match on several channels
//! becomes one card, Egypt time, the day headings, which of the provider's channels shows a
//! beIN channel, and which logo belongs to a team.
//!
//! Sources, none needing a key or an account:
//! - beIN's own schedule (`/api/opta/tv-channel`, `/api/opta/tv-event?isLive=true`);
//! - ESPN's public scoreboard, for team logos of the leagues it covers;
//! - TheSportsDB's team search with the public test key "123" from its own documentation,
//!   for the teams ESPN has no logo for.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::art::enc;
use crate::labels::{days_from_civil, when};
use crate::tags::Channel;

// ---------------------------------------------------------------------------------------
// Where the services answer
// ---------------------------------------------------------------------------------------

/// Where the services answer. Tests point them at a made-up server on 127.0.0.1.
#[derive(Clone, Debug)]
pub struct Sources {
    pub bein: String,
    pub espn: String,
    /// ESPN's picture host (logos are asked from its resizing service there)
    pub espn_img: String,
    pub tsdb: String,
}

impl Default for Sources {
    fn default() -> Self {
        Sources {
            bein: "https://www.beinsports.com".into(),
            espn: "https://site.api.espn.com".into(),
            espn_img: "https://a.espncdn.com".into(),
            tsdb: "https://www.thesportsdb.com".into(),
        }
    }
}

/// beIN refuses requests with no User-Agent; this one says what the program is, nothing
/// about the user.
pub const USER_AGENT: &str = crate::art::USER_AGENT;

/// The schedule is asked again after this long.
pub const REFRESH_EVERY: i64 = 3 * 3600;
/// After a failed download, the next try waits this long.
pub const RETRY_AFTER: i64 = 10 * 60;
/// beIN's channel list (names and ids) is asked again after this long.
pub const CHANNELS_EVERY: i64 = 7 * 86400;
/// A team no service had a logo for is looked up again after this long.
pub const LOGO_RETRY: i64 = 7 * 86400;
/// Matches that started up to this long ago are asked for, so extra time and penalties
/// still show as live.
pub const LOOK_BACK: i64 = 4 * 3600;
/// Days asked for: 7 on PC and Android, 3 on the Samsung TV.
pub const DAYS_WIDE: i64 = 7;
pub const DAYS_TV: i64 = 3;

// ---------------------------------------------------------------------------------------
// Egypt time
// ---------------------------------------------------------------------------------------

/// Egypt's offset from UTC at `utc` (seconds): UTC+2, and UTC+3 in summer time, which Egypt
/// has kept again since 2023: from the last Friday of April at 00:00 to the end of the last
/// Thursday of October (24:00 summer time). If Egypt changes the rule, this needs updating.
pub fn cairo_offset(utc: i64) -> i64 {
    let year = when(utc + 7200).year;
    if year < 2023 {
        return 7200;
    }
    let last = |month: i64, last_day: i64, weekday: i64| {
        let d = days_from_civil(year, month, last_day);
        d - (d + 4 - weekday).rem_euclid(7)
    };
    // starts at 00:00 UTC+2 on the last Friday of April
    let on = last(4, 30, 5) * 86400 - 7200;
    // ends at 24:00 UTC+3 on the last Thursday of October
    let off = (last(10, 31, 4) + 1) * 86400 - 10800;
    if utc >= on && utc < off { 10800 } else { 7200 }
}

/// Unix seconds moved to Egypt's local time.
pub fn cairo(utc: i64) -> i64 {
    utc + cairo_offset(utc)
}

/// "20:58" in Egypt time.
pub fn time_label(utc: i64) -> String {
    let w = when(cairo(utc));
    format!("{:02}:{:02}", w.hour, w.minute)
}

const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The heading of a day of coming matches: "Today", "Tomorrow · Sat 19 Dec",
/// "Wednesday 23 Dec" (days in Egypt time).
pub fn day_heading(start: i64, now: i64) -> String {
    let (s, n) = (when(cairo(start)), when(cairo(now)));
    match s.days - n.days {
        i64::MIN..=0 => "Today".into(),
        1 => format!("Tomorrow · {} {} {}", &WEEKDAYS[s.weekday as usize][..3], s.day, MONTHS[s.month as usize - 1]),
        _ => format!("{} {} {}", WEEKDAYS[s.weekday as usize], s.day, MONTHS[s.month as usize - 1]),
    }
}

/// beIN's "2026-12-18T23:00:00.000Z" as Unix seconds.
pub fn iso_secs(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let days = days_from_civil(n(0, 4)?, n(5, 7)?, n(8, 10)?);
    Some(days * 86400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?)
}

/// Unix seconds as "2026-12-18T23:00:00.000Z".
pub fn iso(utc: i64) -> String {
    let w = when(utc);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z", w.year, w.month, w.day, w.hour, w.minute, utc.rem_euclid(60))
}

// ---------------------------------------------------------------------------------------
// What is kept
// ---------------------------------------------------------------------------------------

/// One of beIN's channels.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeinChannel {
    pub id: String,
    pub name: String,
}

/// One showing of a match on one beIN channel.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Airing {
    /// beIN's channel name, "beIN SPORTS 1"
    pub channel: String,
    pub start: i64,
    pub end: i64,
}

/// A live football match, with every beIN channel showing it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Match {
    pub home: String,
    pub away: String,
    pub competition: String,
    pub airings: Vec<Airing>,
}

impl Match {
    pub fn start(&self) -> i64 {
        self.airings.iter().map(|a| a.start).min().unwrap_or(0)
    }
}

/// A team's logo address; "" when no service had one at `at`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logo {
    pub url: String,
    pub at: i64,
}

/// Everything the apps keep for Matches: one small text file (about 20 KB), the same for
/// every provider. Only the linking to channels is worked out per provider.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    /// when the schedule last downloaded and read correctly (0 = never)
    #[serde(default)]
    pub fetched: i64,
    /// when the schedule was last asked for, and whether that try failed
    #[serde(default)]
    pub tried: i64,
    #[serde(default)]
    pub failed: bool,
    #[serde(default)]
    pub channels_at: i64,
    #[serde(default)]
    pub channels: Vec<BeinChannel>,
    #[serde(default)]
    pub matches: Vec<Match>,
    /// by `team_key`
    #[serde(default)]
    pub logos: BTreeMap<String, Logo>,
    /// ESPN scoreboards already asked: "eng.1|20261219" → when
    #[serde(default)]
    pub espn: BTreeMap<String, i64>,
}

impl Store {
    /// The saved text read back; a missing or damaged file gives an empty store.
    pub fn from_text(s: &str) -> Store {
        serde_json::from_str(s).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

// ---------------------------------------------------------------------------------------
// beIN: channels and schedule
// ---------------------------------------------------------------------------------------

/// Is beIN's channel list missing or a week old?
pub fn channels_due(st: &Store, now: i64) -> bool {
    st.channels.is_empty() || now - st.channels_at >= CHANNELS_EVERY
}

pub fn channels_url(src: &Sources) -> String {
    format!("{}/api/opta/tv-channel?region=en-mena", src.bein)
}

/// Reads beIN's channel list. An answer that does not read keeps the old list.
pub fn read_channels(st: &mut Store, body: &str, now: i64) -> Result<usize, String> {
    #[derive(Deserialize)]
    struct Rows {
        rows: Vec<BeinChannel>,
    }
    let rows: Rows = serde_json::from_str(body).map_err(|e| format!("beIN channels: {e}"))?;
    let list: Vec<BeinChannel> = rows.rows.into_iter().filter(|c| !c.id.is_empty() && !c.name.is_empty()).collect();
    if list.is_empty() {
        return Err("beIN channels: empty list".into());
    }
    st.channels = list;
    st.channels_at = now;
    Ok(st.channels.len())
}

/// Is the schedule due: 3 hours after the last good download, 10 minutes after a failed try?
pub fn schedule_due(st: &Store, now: i64) -> bool {
    if st.tried == 0 {
        return true;
    }
    let wait = if st.failed { RETRY_AFTER } else { REFRESH_EVERY };
    now - st.tried >= wait
}

/// The schedule's address: live broadcasts only (`isLive=true`, about 10 times smaller), on
/// the beIN channels the provider carries, from 4 hours ago to `days` ahead. `None` when the
/// provider has none of beIN's channels (or the channel list is not known yet).
pub fn schedule_url(st: &Store, src: &Sources, chans: &[Channel], now: i64, days: i64) -> Option<String> {
    let links = Links::new(chans);
    let ids: Vec<&str> = st.channels.iter().filter(|c| links.find(&c.name).is_some()).map(|c| c.id.as_str()).collect();
    if ids.is_empty() {
        return None;
    }
    let mut url = format!(
        "{}/api/opta/tv-event?startBefore={}&endAfter={}&isLive=true&limit=5000",
        src.bein,
        enc(&iso(now + days * 86400)),
        enc(&iso(now - LOOK_BACK))
    );
    for id in ids {
        url.push_str("&channelIds=");
        url.push_str(&enc(id));
    }
    Some(url)
}

/// A failed download: the saved schedule stays; the next try is in 10 minutes.
pub fn schedule_failed(st: &mut Store, now: i64) {
    st.tried = now;
    st.failed = true;
}

/// Reads beIN's schedule. Only live football is kept; the same match on several channels
/// becomes one match. An answer that does not read keeps the saved schedule (and counts as a
/// failed try). Returns the number of matches.
pub fn read_schedule(st: &mut Store, body: &str, now: i64) -> Result<usize, String> {
    #[derive(Deserialize)]
    struct Rows {
        rows: Vec<Row>,
    }
    #[derive(Deserialize)]
    struct Row {
        #[serde(default)]
        title: String,
        #[serde(default, rename = "startDate")]
        start: String,
        #[serde(default, rename = "endDate")]
        end: String,
        #[serde(default)]
        live: bool,
        #[serde(default)]
        category: String,
        #[serde(default)]
        data: Data,
    }
    #[derive(Deserialize, Default)]
    struct Data {
        #[serde(default, rename = "ChannelName")]
        channel: String,
    }
    let rows: Rows = match serde_json::from_str(body) {
        Ok(r) => r,
        Err(e) => {
            schedule_failed(st, now);
            return Err(format!("beIN schedule: {e}"));
        }
    };
    let mut out: Vec<Match> = vec![];
    for r in rows.rows {
        if !r.live || r.data.channel.is_empty() || !is_football(&r.category, &r.title) {
            continue;
        }
        let (Some(start), Some(end)) = (iso_secs(&r.start), iso_secs(&r.end)) else { continue };
        let Some((home, away)) = teams_of(&r.title, &r.category) else { continue };
        let airing = Airing { channel: r.data.channel.trim().to_string(), start, end };
        let (hk, ak) = (team_key(&home), team_key(&away));
        match out.iter_mut().find(|m| team_key(&m.home) == hk && team_key(&m.away) == ak && (m.start() - start).abs() <= 3600) {
            Some(m) => {
                if !m.airings.iter().any(|a| a.channel == airing.channel) {
                    m.airings.push(airing);
                }
            }
            None => out.push(Match { competition: competition_of(&r.category, &r.title), home, away, airings: vec![airing] }),
        }
    }
    out.sort_by_key(|m| m.start());
    st.matches = out;
    st.fetched = now;
    st.tried = now;
    st.failed = false;
    Ok(st.matches.len())
}

const NOT_FOOTBALL: &[&str] = &[
    "nba", "basketball", "nfl", "american football", "tennis", "boxing", "handball", "volley", "motogp", "formula", "golf", "rugby", "cricket", "mma",
    "ufc", "wwe", "swimming", "athletics", "padel", "snooker", "darts", "cycling", "esports", "e-sports",
];

/// Is a live row a football match? Its title names two sides ("A vs B") and its category is
/// not another sport. (beIN files a swimming event under "Qatar Cup", and a Turkish league
/// match under "Entertainment".)
pub fn is_football(category: &str, title: &str) -> bool {
    let c = category.to_lowercase();
    let t = title.to_lowercase();
    t.contains(" vs ") && !NOT_FOOTBALL.iter().any(|w| c.contains(w) || t.contains(w))
}

/// The title's head, before the first " - " (beIN also writes " -English…" and "… French Cup -  2026").
fn head_of(title: &str) -> &str {
    let cut = [" -", " –", " —"].iter().filter_map(|d| title.find(d)).min().unwrap_or(title.len());
    title[..cut].trim()
}

/// The two teams of a title: "Liverpool vs Tottenham Hotspur -English Premier League …".
/// A competition name stuck to the second team ("Stade Rennais French Cup") is taken off.
pub fn teams_of(title: &str, category: &str) -> Option<(String, String)> {
    let head = head_of(title);
    let low = head.to_lowercase();
    let i = low.find(" vs ")?;
    let home = head[..i].trim().to_string();
    let mut away = head[i + 4..].trim().to_string();
    let cat = category.trim();
    if !cat.is_empty() && away.len() > cat.len() && away.to_lowercase().ends_with(&cat.to_lowercase()) {
        away = away[..away.len() - cat.len()].trim().to_string();
    }
    (!home.is_empty() && !away.is_empty()).then_some((home, away))
}

/// Short names for beIN's competition names (category or title text, lower case "contains").
const COMPETITIONS: &[(&str, &str)] = &[
    ("english premier league", "Premier League"),
    ("championship", "EFL Championship"),
    ("primera divi", "LaLiga"),
    ("laliga hypermotion", "LaLiga 2"),
    ("segunda divi", "LaLiga 2"),
    ("laliga", "LaLiga"),
    ("caf champions", "CAF Champions League"),
    ("caf confederation", "CAF Confederation Cup"),
    ("africa cup of nations", "Africa Cup of Nations"),
    ("african nations", "Africa Cup of Nations"),
    ("uefa champions", "UEFA Champions League"),
    ("europa league", "UEFA Europa League"),
    ("conference league", "UEFA Conference League"),
    ("french cup", "French Cup"),
    ("coupe de france", "French Cup"),
    ("ligue 1", "Ligue 1"),
    ("serie a", "Serie A"),
    ("bundesliga", "Bundesliga"),
    ("turkish super", "Turkish Super League"),
    ("saudi pro", "Saudi Pro League"),
    ("copa del rey", "Copa del Rey"),
    ("fa cup", "FA Cup"),
    ("world cup", "World Cup"),
    ("euro 20", "Euro"),
    ("uefa euro", "Euro"),
];

const GENERIC: &[&str] = &["football", "soccer", "entertainment", "sports general", "sport"];

fn short_name(s: &str) -> Option<&'static str> {
    let l = s.to_lowercase();
    COMPETITIONS.iter().find(|(k, _)| l.contains(k)).map(|(_, v)| *v)
}

/// The competition shown on a card: beIN's category made short, or, when the category says
/// only "Football", the competition named in the title (years and match days taken off).
pub fn competition_of(category: &str, title: &str) -> String {
    let cat = category.trim();
    if !GENERIC.contains(&cat.to_lowercase().as_str()) {
        return short_name(cat).map(str::to_string).unwrap_or_else(|| cat.to_string());
    }
    let rest = title[head_of(title).len()..].trim_start_matches([' ', '-', '–', '—']);
    let part = rest.split(" - ").next().unwrap_or("").trim();
    if let Some(s) = short_name(part) {
        return s.to_string();
    }
    let words: Vec<&str> = part
        .split_whitespace()
        .filter(|w| !w.chars().next().is_some_and(|c| c.is_ascii_digit()) && !(w.starts_with("MD") && w[2..].chars().all(|c| c.is_ascii_digit())))
        .collect();
    if words.is_empty() { cat.to_string() } else { words.join(" ") }
}

// ---------------------------------------------------------------------------------------
// Linking beIN's channels to the provider's
// ---------------------------------------------------------------------------------------

const QUALITY_WORDS: &[&str] = &["hd", "fhd", "uhd", "sd", "hq", "nano", "pure", "mini", "h265", "hevc", "power", "low", "tv", "720", "1080", "2160", "p"];

/// A channel name made comparable across beIN and providers: "beIN SPORTS 1 AFC",
/// "beIN SPORT AFC 1" and "BEIN SPORT 1 HQ" become "1 afc bein" / "1 bein"; "BeinSport.Max4"
/// becomes "4 bein max". Quality words and bit rates are left out ("4K" stays: beIN's "beIN 4K"
/// is a channel of its own); the words are sorted.
pub fn channel_norm(name: &str) -> String {
    // bit rates such as "4/8M" go first, before "/" splits them
    let mut s: String = name
        .to_lowercase()
        .split_whitespace()
        .filter(|w| !(w.contains('/') && w.chars().all(|c| c.is_ascii_digit() || matches!(c, '/' | '.' | 'k' | 'm'))))
        .collect::<Vec<_>>()
        .join(" ");
    for w in ["bein sports", "bein-sports", "beinsports", "bein sport", "bein-sport", "beinsport"] {
        s = s.replace(w, " bein ");
    }
    let mut spaced = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() {
        let c = if c.is_alphanumeric() { c } else { ' ' };
        if let Some(p) = prev {
            if (p.is_ascii_digit() && c.is_alphabetic() && !(c == 'k' || c == 'm')) || (p.is_alphabetic() && c.is_ascii_digit() && p != 'h') {
                spaced.push(' ');
            }
        }
        spaced.push(c);
        prev = Some(c);
    }
    let mut words: Vec<&str> = spaced
        .split_whitespace()
        .filter(|w| !QUALITY_WORDS.contains(w))
        .filter(|w| !(w.len() > 1 && (w.ends_with('k') || w.ends_with('m')) && w[..w.len() - 1].chars().all(|c| c.is_ascii_digit())))
        .collect();
    words.sort_unstable();
    words.dedup();
    words.join(" ")
}

/// The provider's beIN channels by `channel_norm` of their names and raw names; the lowest
/// channel index wins.
pub struct Links {
    by: HashMap<String, usize>,
}

impl Links {
    pub fn new(chans: &[Channel]) -> Links {
        let mut by = HashMap::new();
        for (i, c) in chans.iter().enumerate() {
            if !c.name.to_lowercase().contains("bein") && !c.raws.iter().any(|r| r.to_lowercase().contains("bein")) {
                continue;
            }
            for n in std::iter::once(&c.name).chain(c.raws.iter()) {
                let k = channel_norm(n);
                if k.split(' ').any(|w| w == "bein") {
                    by.entry(k).or_insert(i);
                }
            }
        }
        Links { by }
    }

    /// The provider's channel (index into the list) showing a beIN channel.
    pub fn find(&self, bein: &str) -> Option<usize> {
        self.by.get(&channel_norm(bein)).copied()
    }
}

/// Order of the channel buttons on a card: main beIN SPORTS 1–9, then AFC, XTRA, MAX, others.
fn channel_rank(bein: &str) -> (u8, u32) {
    let n = channel_norm(bein);
    let words: Vec<&str> = n.split(' ').collect();
    let num = words.iter().find_map(|w| w.parse::<u32>().ok()).unwrap_or(99);
    let kind = if words.contains(&"afc") {
        1
    } else if words.contains(&"xtra") {
        2
    } else if words.contains(&"max") {
        3
    } else if num != 99 && words.len() == 2 {
        0
    } else {
        4
    };
    (kind, num)
}

// ---------------------------------------------------------------------------------------
// The cards
// ---------------------------------------------------------------------------------------

/// A channel button on a card: the provider's channel and its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CardChannel {
    /// index into the provider's channel list
    pub index: usize,
    pub name: String,
}

/// One match card.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Card {
    /// stable while the match is listed (letters, digits, '-' and '_' only)
    pub id: String,
    pub home: String,
    pub away: String,
    /// logo addresses, "" when none (the screen shows initials)
    pub home_logo: String,
    pub away_logo: String,
    pub home_initials: String,
    pub away_initials: String,
    pub competition: String,
    /// "20:58" (Egypt time): the start on the first of the provider's channels
    pub time: String,
    pub live: bool,
    /// "since 20:58" on a live match, "Not in your channels", or ""
    pub note: String,
    pub channels: Vec<CardChannel>,
    pub start: i64,
    pub end: i64,
}

/// Cards under a heading.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Group {
    pub title: String,
    pub cards: Vec<Card>,
}

/// What the Matches view shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct View {
    /// "ok", "loading", "failed" (nothing saved and the download failed) or "empty"
    pub state: String,
    /// the message for every state but "ok"
    pub message: String,
    /// "Schedule from 16:10" when showing the saved list after a failed download
    pub stale: String,
    /// matches live now (the category's "N live")
    pub live: usize,
    /// "All", then each competition, in order of first match
    pub filters: Vec<String>,
    /// the filter in use (an unknown one falls back to "All")
    pub filter: String,
    pub groups: Vec<Group>,
}

/// "West Bromwich Albion" → "WB", "Zamalek" → "ZA", "OM" → "OM".
fn initials(name: &str) -> String {
    let all: Vec<&str> = name.split_whitespace().collect();
    if all.len() == 1 {
        return all[0].chars().filter(|c| c.is_alphanumeric()).take(2).flat_map(|c| c.to_uppercase()).collect();
    }
    let long: Vec<&str> = all.iter().copied().filter(|w| w.chars().count() > 2).collect();
    let pick = if long.is_empty() { all } else { long };
    pick.iter().take(2).filter_map(|w| w.chars().next()).flat_map(|c| c.to_uppercase()).collect()
}

fn card_id(m: &Match) -> String {
    let k = |s: &str| team_key(s).replace(' ', "-");
    format!("m{}_{}_{}", m.start() / 60, k(&m.home), k(&m.away))
}

/// The Matches view at `now`: matches that have not ended, on the provider's channels,
/// grouped Live now / Today / Tomorrow / each later day, with the competition filters.
pub fn view(st: &Store, chans: &[Channel], now: i64, filter: &str, days: i64) -> View {
    let links = Links::new(chans);
    let mut cards: Vec<Card> = vec![];
    for m in &st.matches {
        let mut airings: Vec<(&Airing, Option<usize>)> = m.airings.iter().map(|a| (a, links.find(&a.channel))).collect();
        airings.sort_by_key(|(a, _)| channel_rank(&a.channel));
        let linked: Vec<&(&Airing, Option<usize>)> = airings.iter().filter(|(_, i)| i.is_some()).collect();
        let shown: Vec<&Airing> = if linked.is_empty() { airings.iter().map(|(a, _)| *a).collect() } else { linked.iter().map(|(a, _)| *a).collect() };
        let start = shown.iter().map(|a| a.start).min().unwrap_or(0);
        let end = shown.iter().map(|a| a.end).max().unwrap_or(0);
        if end <= now {
            continue;
        }
        let mut channels: Vec<CardChannel> = vec![];
        for (_, i) in &linked {
            let i = i.unwrap_or(0);
            if !channels.iter().any(|c| c.index == i) {
                channels.push(CardChannel { index: i, name: chans[i].name.clone() });
            }
        }
        let live = start <= now;
        let note = if channels.is_empty() {
            "Not in your channels".to_string()
        } else if live {
            format!("since {}", time_label(start))
        } else {
            String::new()
        };
        let logo = |t: &str| st.logos.get(&team_key(t)).map(|l| l.url.clone()).unwrap_or_default();
        cards.push(Card {
            id: card_id(m),
            home_logo: logo(&m.home),
            away_logo: logo(&m.away),
            home_initials: initials(&m.home),
            away_initials: initials(&m.away),
            home: m.home.clone(),
            away: m.away.clone(),
            competition: m.competition.clone(),
            time: time_label(start),
            live,
            note,
            channels,
            start,
            end,
        });
    }
    cards.sort_by(|a, b| b.live.cmp(&a.live).then(a.start.cmp(&b.start)));
    let mut v = View { live: cards.iter().filter(|c| c.live && !c.channels.is_empty()).count(), ..View::default() };
    v.filters.push("All".into());
    for c in &cards {
        if !v.filters.contains(&c.competition) {
            v.filters.push(c.competition.clone());
        }
    }
    v.filter = if v.filters.iter().any(|f| f == filter) { filter.to_string() } else { "All".into() };
    for c in cards.into_iter().filter(|c| v.filter == "All" || c.competition == v.filter) {
        let title = if c.live { "Live now".to_string() } else { day_heading(c.start, now) };
        match v.groups.last_mut() {
            Some(g) if g.title == title => g.cards.push(c),
            _ => v.groups.push(Group { title, cards: vec![c] }),
        }
    }
    if st.fetched == 0 {
        v.state = if st.failed { "failed" } else { "loading" }.into();
        v.message = if st.failed { "Couldn't load the match schedule." } else { "Loading the match schedule…" }.into();
    } else if v.groups.is_empty() {
        v.state = "empty".into();
        v.message = format!("No matches on beIN in the next {days} days.");
    } else {
        v.state = "ok".into();
    }
    if st.failed && st.fetched > 0 {
        v.stale = format!("Schedule from {}", time_label(st.fetched));
    }
    v
}

// ---------------------------------------------------------------------------------------
// Team names and logos
// ---------------------------------------------------------------------------------------

/// Nicknames beIN writes for clubs the services know by their full names.
const ALIASES: &[(&str, &str)] = &[
    ("ol", "Lyon"),
    ("om", "Marseille"),
    ("psg", "Paris Saint-Germain"),
    ("losc", "Lille"),
    ("man utd", "Manchester United"),
    ("man city", "Manchester City"),
    ("spurs", "Tottenham Hotspur"),
    ("wolves", "Wolverhampton Wanderers"),
    ("barca", "Barcelona"),
    ("inter", "Internazionale"),
];

/// Words that say nothing about which club it is.
const NOISE: &[&str] = &["fc", "sc", "cf", "ac", "afc", "cd", "ca", "club", "de", "del", "la", "le", "les", "the", "as", "us", "sd", "ud", "sk", "fk", "al", "el"];

/// A team's name as its full name when beIN writes a nickname.
pub fn full_name(team: &str) -> String {
    let l = team.trim().to_lowercase();
    ALIASES.iter().find(|(k, _)| *k == l).map(|(_, v)| v.to_string()).unwrap_or_else(|| team.trim().to_string())
}

fn words_of(name: &str) -> Vec<String> {
    let folded: String = full_name(name).to_lowercase().nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect();
    let mut out: Vec<String> = folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| if w == "st" { "saint".to_string() } else { w.to_string() })
        .filter(|w| !NOISE.contains(&w.as_str()))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The key a team's logo is kept under: its words without accents and noise ("Espérance de
/// Tunis" = "Esperance de Tunis" → "esperance tunis").
pub fn team_key(name: &str) -> String {
    let w = words_of(name);
    if w.is_empty() { name.trim().to_lowercase() } else { w.join(" ") }
}

/// Do two names mean the same club? The same words, or all of one's words in the other when
/// they are specific enough (a word of 4 letters or more, or two words). "Racing Santander" =
/// "Racing de Santander", "Newcastle" = "Newcastle United"; "OL" ≠ "OLS"; "Manchester City" ≠
/// "Manchester United".
pub fn same_team(a: &str, b: &str) -> bool {
    let (x, y) = (words_of(a), words_of(b));
    if x.is_empty() || y.is_empty() {
        return false;
    }
    if x == y {
        return true;
    }
    let (small, big) = if x.len() <= y.len() { (&x, &y) } else { (&y, &x) };
    let inside = small.iter().all(|w| big.contains(w));
    inside && (small.len() >= 2 || small.iter().any(|w| w.chars().count() >= 4))
}

/// ESPN's league for a competition (the ones ESPN covers).
pub fn espn_league(competition: &str) -> Option<&'static str> {
    const L: &[(&str, &str)] = &[
        ("Premier League", "eng.1"),
        ("EFL Championship", "eng.2"),
        ("FA Cup", "eng.fa"),
        ("LaLiga", "esp.1"),
        ("LaLiga 2", "esp.2"),
        ("Copa del Rey", "esp.copa_del_rey"),
        ("Serie A", "ita.1"),
        ("Bundesliga", "ger.1"),
        ("Ligue 1", "fra.1"),
        ("French Cup", "fra.coupe_de_france"),
        ("Turkish Super League", "tur.1"),
        ("Saudi Pro League", "ksa.1"),
        ("UEFA Champions League", "uefa.champions"),
        ("UEFA Europa League", "uefa.europa"),
        ("UEFA Conference League", "uefa.europa.conf"),
        ("CAF Champions League", "caf.champions"),
        ("CAF Confederation Cup", "caf.confed"),
        ("Africa Cup of Nations", "caf.nations"),
        ("World Cup", "fifa.world"),
        ("Euro", "uefa.euro"),
    ];
    L.iter().find(|(k, _)| *k == competition).map(|(_, v)| *v)
}

/// One lookup to make for logos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LogoStep {
    /// "espn" (a league's scoreboard of one day: every team in it at once) or "tsdb" (one team)
    pub service: String,
    /// for "espn" the "league|yyyymmdd" asked; for "tsdb" the team's name
    pub key: String,
    pub url: String,
}

fn logo_known(st: &Store, team: &str, now: i64) -> bool {
    st.logos.get(&team_key(team)).is_some_and(|l| !l.url.is_empty() || now - l.at < LOGO_RETRY)
}

/// The lookups still to make for the logos of these cards, in card order: ESPN scoreboards
/// first (one per league and day, never asked twice), then TheSportsDB for each team ESPN
/// has no logo for. Each team is looked up once; a team with none anywhere after a week.
pub fn logo_steps(st: &Store, src: &Sources, cards: &[&Card], now: i64) -> Vec<LogoStep> {
    let mut espn = vec![];
    let mut tsdb = vec![];
    let mut seen = HashSet::new();
    for c in cards {
        for team in [&c.home, &c.away] {
            if logo_known(st, team, now) || !seen.insert(team_key(team)) {
                continue;
            }
            if let Some(league) = espn_league(&c.competition) {
                let w = when(c.start);
                let date = format!("{:04}{:02}{:02}", w.year, w.month, w.day);
                let key = format!("{league}|{date}");
                if !st.espn.contains_key(&key) {
                    if !espn.iter().any(|s: &LogoStep| s.key == key) {
                        espn.push(LogoStep { service: "espn".into(), url: format!("{}/apis/site/v2/sports/soccer/{league}/scoreboard?dates={date}", src.espn), key });
                    }
                    continue;
                }
            }
            let name = full_name(team);
            tsdb.push(LogoStep { service: "tsdb".into(), url: format!("{}/api/v1/json/123/searchteams.php?t={}", src.tsdb, enc(&name)), key: team.clone() });
        }
    }
    espn.extend(tsdb);
    espn
}

/// ESPN's logo address, asked from its resizing service at 80 pixels (about 10 KB, not 185 KB).
fn espn_small(src: &Sources, logo: &str) -> Option<String> {
    let path = logo.strip_prefix(&src.espn_img).or_else(|| logo.strip_prefix("https://a.espncdn.com"))?;
    path.starts_with("/i/").then(|| format!("{}/combiner/i?img={}&h=80&w=80", src.espn_img, path))
}

/// Reads an answer to a `LogoStep`. ESPN's scoreboard gives the logos of every listed team it
/// has; TheSportsDB's search gives one team's badge, only a football team with the same name
/// (a loose search returns "OLS" for "OL"). A team with no logo is noted, to be asked again
/// in a week. Returns the number of logos found.
pub fn read_logos(st: &mut Store, src: &Sources, step: &LogoStep, body: &str, now: i64) -> usize {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let mut found = 0;
    if step.service == "espn" {
        st.espn.insert(step.key.clone(), now);
        st.espn.retain(|_, at| now - *at < 14 * 86400);
        let mut teams: Vec<(Vec<String>, String)> = vec![];
        for ev in v["events"].as_array().into_iter().flatten() {
            for comp in ev["competitions"].as_array().into_iter().flatten() {
                for c in comp["competitors"].as_array().into_iter().flatten() {
                    let t = &c["team"];
                    let Some(logo) = t["logo"].as_str().and_then(|l| espn_small(src, l)) else { continue };
                    let names = ["displayName", "shortDisplayName", "name"].iter().filter_map(|k| t[*k].as_str()).map(str::to_string).collect();
                    teams.push((names, logo));
                }
            }
        }
        let wanted: Vec<String> = st.matches.iter().flat_map(|m| [m.home.clone(), m.away.clone()]).collect();
        for team in wanted {
            if st.logos.get(&team_key(&team)).is_some_and(|l| !l.url.is_empty()) {
                continue;
            }
            if let Some((_, logo)) = teams.iter().find(|(names, _)| names.iter().any(|n| same_team(&team, n))) {
                st.logos.insert(team_key(&team), Logo { url: logo.clone(), at: now });
                found += 1;
            }
        }
    } else {
        let hit = v["teams"].as_array().into_iter().flatten().find(|t| {
            let sport_ok = t["strSport"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("soccer"));
            let names: Vec<&str> = t["strTeam"].as_str().into_iter().chain(t["strTeamAlternate"].as_str().into_iter().flat_map(|a| a.split(','))).collect();
            sport_ok && t["strBadge"].as_str().is_some_and(|b| b.starts_with("https://")) && names.iter().any(|n| same_team(&step.key, n.trim()))
        });
        let url = hit.and_then(|t| t["strBadge"].as_str()).map(|b| format!("{b}/tiny")).unwrap_or_default();
        found = usize::from(!url.is_empty());
        st.logos.insert(team_key(&step.key), Logo { url, at: now });
    }
    found
}

/// Is a logo address one of the services' own picture places?
pub fn logo_allowed(src: &Sources, url: &str) -> bool {
    !url.contains("..") && (url.starts_with(&format!("{}/combiner/i?img=/i/teamlogos/", src.espn_img)) || url.starts_with("https://r2.thesportsdb.com/images/media/team/badge/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> i64 {
        days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60
    }

    #[test]
    fn egypt_time_follows_summer_time() {
        // winter: UTC+2
        assert_eq!(cairo_offset(at(2026, 12, 18, 19, 0)), 7200);
        assert_eq!(time_label(at(2026, 12, 18, 18, 58)), "20:58");
        // 2026: summer time from Friday 24 April 00:00 to the end of Thursday 29 October
        assert_eq!(cairo_offset(at(2026, 4, 23, 21, 59)), 7200);
        assert_eq!(cairo_offset(at(2026, 4, 23, 22, 0)), 10800);
        assert_eq!(cairo_offset(at(2026, 7, 1, 12, 0)), 10800);
        assert_eq!(cairo_offset(at(2026, 10, 29, 20, 59)), 10800);
        assert_eq!(cairo_offset(at(2026, 10, 29, 21, 0)), 7200);
        assert_eq!(time_label(at(2026, 7, 1, 17, 0)), "20:00");
    }

    #[test]
    fn day_headings_in_egypt_time() {
        let now = at(2026, 12, 18, 19, 52);
        assert_eq!(day_heading(at(2026, 12, 18, 21, 0), now), "Today");
        // 22:30 UTC on the 18th is already the 19th in Egypt
        assert_eq!(day_heading(at(2026, 12, 18, 22, 30), now), "Tomorrow · Sat 19 Dec");
        assert_eq!(day_heading(at(2026, 12, 23, 12, 0), now), "Wednesday 23 Dec");
    }

    #[test]
    fn iso_round_trip() {
        let t = iso_secs("2026-12-18T23:00:00.000Z").unwrap();
        assert_eq!(t, at(2026, 12, 18, 23, 0));
        assert_eq!(iso(t), "2026-12-18T23:00:00.000Z");
    }

    #[test]
    fn football_titles_and_teams() {
        assert!(is_football("Entertainment", "Beşiktaş vs Çaykur Rizespor - Turkish Super League 2027 - MD16"));
        assert!(!is_football("Qatar Cup", "ISL All - Star Match – Swimming"));
        assert!(!is_football("Basketball - NBA", "Atlanta vs Denver - NBA Season - 2026"));
        assert!(!is_football("NFL- National Football League", "Seattle Seahawks @ Philadelphia Eagles - NFL"));
        assert_eq!(teams_of("Liverpool vs Tottenham Hotspur -English Premier League 2026/2027 - Week 16", "English Premier League"), Some(("Liverpool".into(), "Tottenham Hotspur".into())));
        assert_eq!(teams_of("Sable-sur-Sarthe vs Stade Rennais French Cup -  2026", "French Cup"), Some(("Sable-sur-Sarthe".into(), "Stade Rennais".into())));
        assert_eq!(competition_of("Football", "Al Ahly FC vs Raja CA - CAF Confederations Cup 2026/27 MD3"), "CAF Confederation Cup");
        assert_eq!(competition_of("Entertainment", "Beşiktaş vs Çaykur Rizespor - Turkish Super League 2027 - MD16"), "Turkish Super League");
        assert_eq!(competition_of("Spanish League - Primera División", "x vs y"), "LaLiga");
        assert_eq!(competition_of("English League - Championship", "x vs y"), "EFL Championship");
    }

    #[test]
    fn channel_names_line_up() {
        assert_eq!(channel_norm("beIN SPORTS 1"), channel_norm("BEIN SPORT 1 HQ"));
        assert_eq!(channel_norm("beIN SPORTS 1"), channel_norm("BEIN SPORT 1 PURE 4/8M"));
        assert_eq!(channel_norm("beIN SPORTS 1"), channel_norm("BEIN SPORT 1 MINI 512K"));
        assert_eq!(channel_norm("beIN SPORTS 2 AFC"), channel_norm("beIN SPORT AFC 2"));
        assert_eq!(channel_norm("beIN SPORTS XTRA 1"), channel_norm("beIN SPORTS XTRA 1 720"));
        assert_eq!(channel_norm("beIN SPORTS MAX 4"), channel_norm("BeinSport.Max4"));
        assert_eq!(channel_norm("beIN SPORTS NEWS"), channel_norm("BEIN-SPORTS NEWS"));
        assert_ne!(channel_norm("beIN SPORTS 1"), channel_norm("beIN SPORTS 1 AFC"));
        assert_ne!(channel_norm("beIN SPORTS 1"), channel_norm("beIN SPORTS EN 1"));
        assert!(channel_rank("beIN SPORTS 2") < channel_rank("beIN SPORTS 1 AFC"));
        assert!(channel_rank("beIN SPORTS 9 AFC") < channel_rank("beIN SPORTS XTRA 1"));
        assert!(channel_rank("beIN SPORTS XTRA 3") < channel_rank("beIN SPORTS MAX 1"));
    }

    #[test]
    fn team_names() {
        assert!(same_team("Espérance de Tunis", "Esperance de Tunis"));
        assert!(same_team("Racing Santander", "Racing de Santander"));
        assert!(same_team("Red Arrows FC", "Red Arrows"));
        assert!(same_team("Newcastle", "Newcastle United"));
        assert!(same_team("La St Pierre de Milizac", "Saint-Pierre Milizac"));
        assert!(same_team("Atlético Petroleos", "Atlético Petróleos"));
        assert!(same_team("OL", "Lyon"));
        assert!(same_team("OM", "Olympique Marseille"));
        assert!(!same_team("OL", "OLS"));
        assert!(!same_team("OM", "Oman"));
        assert!(!same_team("Manchester City", "Manchester United"));
        assert!(!same_team("Atlético Petroleos", "Petro de Luanda"));
        assert_eq!(initials("West Bromwich Albion"), "WB");
        assert_eq!(initials("OM"), "OM");
        assert_eq!(initials("Zamalek"), "ZA");
    }
}
