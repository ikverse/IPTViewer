//! Client for the Xtream Codes player API.
//!
//! Parsing is separate from fetching (`parse_*` functions take the response text), so tests
//! run on recorded responses and never on a live server. Providers send numbers as strings,
//! nulls and missing fields; every field is read leniently.
//!
//! The password is held only in memory, inside [`Credentials`], whose `Debug` output hides
//! it. This crate never writes it to disk or logs, and error messages have it masked.
//! Stream addresses must contain it (that is the Xtream format): callers must not log them.

use std::fmt;
#[cfg(feature = "network")]
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Error;

// ---------------------------------------------------------------- lenient readers

fn field<'a>(v: &'a Value, k: &str) -> &'a Value {
    v.get(k).unwrap_or(&Value::Null)
}

/// Any JSON value as text: strings as they are, numbers written out, null and missing as "".
pub fn as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => if *b { "1" } else { "0" }.to_string(),
        _ => String::new(),
    }
}
/// Any JSON value as a whole number: numbers, numeric strings ("12", " 12 ", "12.0"), booleans.
pub fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f as i64)),
        Value::String(s) => {
            let s = s.trim();
            s.parse::<i64>().ok().or_else(|| s.parse::<f64>().ok().filter(|f| f.is_finite()).map(|f| f as i64))
        }
        Value::Bool(b) => Some(*b as i64),
        _ => None,
    }
}
/// Any JSON value as a decimal number.
pub fn as_float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        Value::Bool(b) => Some(*b as i64 as f64),
        _ => None,
    }
}
fn as_bool(v: &Value) -> bool {
    as_int(v).is_some_and(|n| n != 0) || matches!(v, Value::String(s) if s.eq_ignore_ascii_case("true"))
}
/// A list, also when the provider sends an object keyed "0", "1", … or a single object.
fn as_list(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) if o.values().all(|x| x.is_object()) => o.values().collect(),
        _ => Vec::new(),
    }
}
fn parse_json(text: &str) -> Result<Value, Error> {
    let text = text.trim_start_matches('\u{FEFF}');
    serde_json::from_str(text).map_err(|e| Error::Parse(e.to_string()))
}
/// `category_id`, or the first of `category_ids` when it is missing.
fn category_of(v: &Picked) -> String {
    let c = as_text(v.f("category_id"));
    if !c.is_empty() {
        return c;
    }
    v.f("category_ids").as_array().and_then(|a| a.first()).map(as_text).unwrap_or_default()
}

// ---------------------------------------------------------------- lists, item by item

/// One list item with only the fields a parser reads, each as the same JSON value reading
/// the whole list as one tree gave (a missing field is null). Reading item by item skips
/// that tree, which took several times the text's memory and most of the reading time.
struct Picked {
    keys: &'static [&'static str],
    vals: Vec<Value>,
    /// The item was a JSON object (a list sent as an object keyed "0", "1", … counts only
    /// when every value is one, as before).
    object: bool,
}

impl Picked {
    /// The field `k` (one of the parser's keys), or null.
    fn f(&self, k: &str) -> &Value {
        self.keys.iter().position(|x| *x == k).map(|i| &self.vals[i]).unwrap_or(&Value::Null)
    }
}

/// Reads one item, keeping the fields in `.0`; anything that is not an object reads as an
/// item whose fields are all null (as `field` gave on it).
struct PickItem(&'static [&'static str]);

/// Reads an item's key as the place of a kept field, without copying it.
struct PickKey(&'static [&'static str]);

impl<'de> serde::de::DeserializeSeed<'de> for PickKey {
    type Value = Option<usize>;
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Option<usize>, D::Error> {
        d.deserialize_str(self)
    }
}

impl<'de> serde::de::Visitor<'de> for PickKey {
    type Value = Option<usize>;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a field name")
    }
    fn visit_str<E: serde::de::Error>(self, k: &str) -> Result<Option<usize>, E> {
        Ok(self.0.iter().position(|x| *x == k))
    }
}

impl<'de> serde::de::DeserializeSeed<'de> for PickItem {
    type Value = Picked;
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Picked, D::Error> {
        d.deserialize_any(self)
    }
}

impl PickItem {
    fn other(&self) -> Picked {
        Picked { keys: self.0, vals: vec![Value::Null; self.0.len()], object: false }
    }
}

impl<'de> serde::de::Visitor<'de> for PickItem {
    type Value = Picked;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list item")
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Picked, A::Error> {
        let mut vals = vec![Value::Null; self.0.len()];
        // a field sent twice keeps its last value, as in the whole tree
        while let Some(k) = m.next_key_seed(PickKey(self.0))? {
            match k {
                Some(i) => vals[i] = m.next_value()?,
                None => {
                    m.next_value::<serde::de::IgnoredAny>()?;
                }
            }
        }
        Ok(Picked { keys: self.0, vals, object: true })
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut s: A) -> Result<Picked, A::Error> {
        while s.next_element::<serde::de::IgnoredAny>()?.is_some() {}
        Ok(self.other())
    }
    fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Picked, E> {
        Ok(self.other())
    }
    fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Picked, E> {
        Ok(self.other())
    }
    fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Picked, E> {
        Ok(self.other())
    }
    fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Picked, E> {
        Ok(self.other())
    }
    fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Picked, E> {
        Ok(self.other())
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<Picked, E> {
        Ok(self.other())
    }
}

/// The whole list: an array, or an object whose values are all objects (in key order, as the
/// tree kept them); anything else is an empty list.
struct PickList(&'static [&'static str]);

impl<'de> serde::de::DeserializeSeed<'de> for PickList {
    type Value = Vec<Picked>;
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Vec<Picked>, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> serde::de::Visitor<'de> for PickList {
    type Value = Vec<Picked>;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut s: A) -> Result<Vec<Picked>, A::Error> {
        let mut out = Vec::with_capacity(s.size_hint().unwrap_or(0));
        while let Some(p) = s.next_element_seed(PickItem(self.0))? {
            out.push(p);
        }
        Ok(out)
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Vec<Picked>, A::Error> {
        let mut items = std::collections::BTreeMap::new();
        while let Some(k) = m.next_key::<String>()? {
            let p = m.next_value_seed(PickItem(self.0))?;
            items.insert(k, p);
        }
        Ok(if items.values().all(|p| p.object) { items.into_values().collect() } else { Vec::new() })
    }
    fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Vec<Picked>, E> {
        Ok(Vec::new())
    }
    fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Vec<Picked>, E> {
        Ok(Vec::new())
    }
    fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Vec<Picked>, E> {
        Ok(Vec::new())
    }
    fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Vec<Picked>, E> {
        Ok(Vec::new())
    }
    fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Vec<Picked>, E> {
        Ok(Vec::new())
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<Vec<Picked>, E> {
        Ok(Vec::new())
    }
}

/// A provider list read item by item, keeping the fields `keys`.
fn pick_list(text: &str, keys: &'static [&'static str]) -> Result<Vec<Picked>, Error> {
    let text = text.trim_start_matches('\u{FEFF}');
    let mut de = serde_json::Deserializer::from_str(text);
    serde::de::DeserializeSeed::deserialize(PickList(keys), &mut de)
        .and_then(|v| de.end().map(|_| v))
        .map_err(|e| Error::Parse(e.to_string()))
}

// ---------------------------------------------------------------- types

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub parent_id: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveStream {
    pub stream_id: i64,
    pub num: i64,
    pub name: String,
    pub category_id: String,
    pub icon: String,
    pub epg_channel_id: String,
    pub tv_archive: bool,
    pub tv_archive_duration: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VodStream {
    pub stream_id: i64,
    pub num: i64,
    pub name: String,
    pub category_id: String,
    pub icon: String,
    /// "mp4", "mkv", "m3u8", … ("mp4" when the provider sends none).
    pub extension: String,
    pub added: i64,
    pub rating: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub series_id: i64,
    pub num: i64,
    pub name: String,
    pub category_id: String,
    pub cover: String,
    pub plot: String,
    pub cast: String,
    pub genre: String,
    pub release_date: String,
    pub rating: f64,
    pub last_modified: i64,
}

/// The result of the account check.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// The provider accepted the login.
    pub auth: bool,
    /// "Active", "Expired", "Banned", "Disabled", …
    pub status: String,
    pub username: String,
    /// Unix seconds; `None` means no expiry.
    pub expires: Option<i64>,
    pub is_trial: bool,
    pub max_connections: i64,
    pub active_connections: i64,
    pub allowed_formats: Vec<String>,
    pub server_url: String,
    pub server_port: String,
    pub https_port: String,
    pub server_protocol: String,
    pub timezone: String,
    pub server_time: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Season {
    pub season_number: i64,
    pub name: String,
    pub episode_count: i64,
    pub cover: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    /// The episode's stream id (used in its address).
    pub id: String,
    pub season: i64,
    pub episode_num: i64,
    pub title: String,
    pub extension: String,
    pub duration_secs: Option<i64>,
    pub image: String,
    pub plot: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SeriesInfo {
    pub name: String,
    pub cover: String,
    pub plot: String,
    pub cast: String,
    pub genre: String,
    pub release_date: String,
    pub seasons: Vec<Season>,
    /// Sorted by season, then episode number.
    pub episodes: Vec<Episode>,
}

impl SeriesInfo {
    /// The episode after (season, episode): the next in the same season, else the first of
    /// the next season that has episodes.
    pub fn next_episode(&self, season: i64, episode_num: i64) -> Option<&Episode> {
        let i = self.episodes.iter().position(|e| e.season == season && e.episode_num == episode_num)?;
        self.episodes.get(i + 1)
    }
}

// ---------------------------------------------------------------- parsers

pub fn parse_categories(text: &str) -> Result<Vec<Category>, Error> {
    Ok(pick_list(text, &["category_id", "category_name", "parent_id"])?
        .into_iter()
        .map(|c| Category {
            id: as_text(c.f("category_id")),
            name: as_text(c.f("category_name")),
            parent_id: as_int(c.f("parent_id")).unwrap_or(0),
        })
        .filter(|c| !c.id.is_empty())
        .collect())
}

pub fn parse_live_streams(text: &str) -> Result<Vec<LiveStream>, Error> {
    const KEYS: &[&str] = &["stream_id", "num", "name", "category_id", "category_ids", "stream_icon", "epg_channel_id", "tv_archive", "tv_archive_duration"];
    Ok(pick_list(text, KEYS)?
        .into_iter()
        .filter_map(|s| {
            Some(LiveStream {
                stream_id: as_int(s.f("stream_id"))?,
                num: as_int(s.f("num")).unwrap_or(0),
                name: as_text(s.f("name")),
                category_id: category_of(&s),
                icon: as_text(s.f("stream_icon")),
                epg_channel_id: as_text(s.f("epg_channel_id")),
                tv_archive: as_bool(s.f("tv_archive")),
                tv_archive_duration: as_int(s.f("tv_archive_duration")).unwrap_or(0),
            })
        })
        .collect())
}

pub fn parse_vod_streams(text: &str) -> Result<Vec<VodStream>, Error> {
    const KEYS: &[&str] = &["container_extension", "stream_id", "num", "name", "category_id", "category_ids", "stream_icon", "added", "rating"];
    Ok(pick_list(text, KEYS)?
        .into_iter()
        .filter_map(|s| {
            let ext = as_text(s.f("container_extension"));
            Some(VodStream {
                stream_id: as_int(s.f("stream_id"))?,
                num: as_int(s.f("num")).unwrap_or(0),
                name: as_text(s.f("name")),
                category_id: category_of(&s),
                icon: as_text(s.f("stream_icon")),
                extension: if ext.trim().is_empty() { "mp4".into() } else { ext.trim().to_string() },
                added: as_int(s.f("added")).unwrap_or(0),
                rating: as_float(s.f("rating")).unwrap_or(0.0),
            })
        })
        .collect())
}

pub fn parse_series(text: &str) -> Result<Vec<Series>, Error> {
    const KEYS: &[&str] =
        &["series_id", "num", "name", "category_id", "category_ids", "cover", "plot", "cast", "genre", "releaseDate", "release_date", "rating", "last_modified"];
    Ok(pick_list(text, KEYS)?
        .into_iter()
        .filter_map(|s| {
            Some(Series {
                series_id: as_int(s.f("series_id"))?,
                num: as_int(s.f("num")).unwrap_or(0),
                name: as_text(s.f("name")),
                category_id: category_of(&s),
                cover: as_text(s.f("cover")),
                plot: as_text(s.f("plot")),
                cast: as_text(s.f("cast")),
                genre: as_text(s.f("genre")),
                release_date: {
                    let r = as_text(s.f("releaseDate"));
                    if r.is_empty() { as_text(s.f("release_date")) } else { r }
                },
                rating: as_float(s.f("rating")).unwrap_or(0.0),
                last_modified: as_int(s.f("last_modified")).unwrap_or(0),
            })
        })
        .collect())
}

pub fn parse_account(text: &str) -> Result<Account, Error> {
    let v = parse_json(text)?;
    let u = field(&v, "user_info");
    let s = field(&v, "server_info");
    if !u.is_object() {
        return Ok(Account::default()); // a refused login often answers with an empty body or []
    }
    let exp = as_int(field(u, "exp_date")).filter(|n| *n > 0);
    Ok(Account {
        auth: as_bool(field(u, "auth")),
        status: as_text(field(u, "status")),
        username: as_text(field(u, "username")),
        // the provider echoes the password in user_info: it is deliberately not read
        expires: exp,
        is_trial: as_bool(field(u, "is_trial")),
        max_connections: as_int(field(u, "max_connections")).unwrap_or(0),
        active_connections: as_int(field(u, "active_cons")).unwrap_or(0),
        allowed_formats: field(u, "allowed_output_formats").as_array().map(|a| a.iter().map(as_text).collect()).unwrap_or_default(),
        server_url: as_text(field(s, "url")),
        server_port: as_text(field(s, "port")),
        https_port: as_text(field(s, "https_port")),
        server_protocol: as_text(field(s, "server_protocol")),
        timezone: as_text(field(s, "timezone")),
        server_time: as_int(field(s, "timestamp_now")),
    })
}

pub fn parse_series_info(text: &str) -> Result<SeriesInfo, Error> {
    let v = parse_json(text)?;
    let info = field(&v, "info");
    let mut out = SeriesInfo {
        name: as_text(field(info, "name")),
        cover: as_text(field(info, "cover")),
        plot: as_text(field(info, "plot")),
        cast: as_text(field(info, "cast")),
        genre: as_text(field(info, "genre")),
        release_date: as_text(field(info, "releaseDate")),
        ..Default::default()
    };
    out.seasons = as_list(field(&v, "seasons"))
        .into_iter()
        .map(|s| Season {
            season_number: as_int(field(s, "season_number")).unwrap_or(0),
            name: as_text(field(s, "name")),
            episode_count: as_int(field(s, "episode_count")).unwrap_or(0),
            cover: as_text(field(s, "cover")),
        })
        .collect();
    out.seasons.sort_by_key(|s| s.season_number);
    // episodes: {"1": [...], "2": [...]} or [[...], [...]] or a flat list
    let mut groups: Vec<(Option<i64>, &Value)> = Vec::new();
    match field(&v, "episodes") {
        Value::Object(o) => groups.extend(o.iter().map(|(k, x)| (k.trim().parse::<i64>().ok(), x))),
        Value::Array(a) => groups.extend(a.iter().map(|x| (None, x))),
        _ => {}
    }
    for (season_key, g) in groups {
        let items: Vec<&Value> = match g {
            Value::Array(a) => a.iter().collect(),
            Value::Object(_) => vec![g],
            _ => Vec::new(),
        };
        for e in items {
            let id = as_text(field(e, "id"));
            if id.is_empty() {
                continue;
            }
            let ei = field(e, "info");
            let ext = as_text(field(e, "container_extension"));
            let dur = as_int(field(ei, "duration_secs")).or_else(|| {
                // "01:02:03"
                let d = as_text(field(ei, "duration"));
                let p: Vec<i64> = d.split(':').filter_map(|x| x.trim().parse().ok()).collect();
                (p.len() == 3).then(|| p[0] * 3600 + p[1] * 60 + p[2])
            });
            out.episodes.push(Episode {
                id,
                season: as_int(field(e, "season")).or(season_key).unwrap_or(1),
                episode_num: as_int(field(e, "episode_num")).unwrap_or(0),
                title: as_text(field(e, "title")),
                extension: if ext.trim().is_empty() { "mp4".into() } else { ext.trim().to_string() },
                duration_secs: dur.filter(|d| *d > 0),
                image: as_text(field(ei, "movie_image")),
                plot: as_text(field(ei, "plot")),
            });
        }
    }
    out.episodes.sort_by_key(|e| (e.season, e.episode_num));
    Ok(out)
}


// ---------------------------------------------------------------- credentials and client

/// The login. The password is private and never shown by `Debug`.
#[derive(Clone)]
pub struct Credentials {
    server: String,
    username: String,
    password: String,
}

impl Credentials {
    /// `server` may be "host:port", "http://host:port" or have a trailing slash.
    pub fn new(server: &str, username: &str, password: &str) -> Self {
        let mut s = server.trim().trim_end_matches('/').to_string();
        if !s.contains("://") {
            s = format!("http://{s}");
        }
        Credentials { server: s, username: username.trim().to_string(), password: password.to_string() }
    }
    pub fn server(&self) -> &str {
        &self.server
    }
    pub fn username(&self) -> &str {
        &self.username
    }
    /// Replaces the password (plain and URL-encoded) in a message with "***".
    pub fn mask(&self, msg: &str) -> String {
        if self.password.is_empty() {
            return msg.to_string();
        }
        msg.replace(&self.password, "***").replace(&encode(&self.password), "***")
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials").field("server", &self.server).field("username", &self.username).field("password", &"***").finish()
    }
}

/// Percent-encodes everything but unreserved characters.
pub(crate) fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The six list requests.
pub const LIST_ACTIONS: [&str; 6] = [
    "get_live_categories",
    "get_live_streams",
    "get_vod_categories",
    "get_vod_streams",
    "get_series_categories",
    "get_series",
];

#[cfg(feature = "network")]
/// Talks to one provider.
pub struct Client {
    creds: Credentials,
    agent: ureq::Agent,
}

#[cfg(feature = "network")]
impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client").field("creds", &self.creds).finish()
    }
}

#[cfg(feature = "network")]
impl Client {
    pub fn new(creds: Credentials) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier) // the Windows certificate store
            .build();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .tls_config(tls)
            .user_agent("IPTViewer")
            .build()
            .into();
        Client { creds, agent }
    }
    pub fn credentials(&self) -> &Credentials {
        &self.creds
    }

    /// `player_api.php?username=…&password=…[&action=…&k=v…]`. Contains the password.
    pub fn api_url(&self, action: Option<&str>, extra: &[(&str, &str)]) -> String {
        api_url(&self.creds, action, extra)
    }

    fn get(&self, action: Option<&str>, extra: &[(&str, &str)]) -> Result<String, Error> {
        let url = self.api_url(action, extra);
        let mut resp = self.agent.get(&url).call().map_err(|e| Error::Http(self.creds.mask(&e.to_string())))?;
        resp.body_mut()
            .with_config()
            .limit(512 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| Error::Http(self.creds.mask(&e.to_string())))
    }

    /// The account check (login).
    pub fn account(&self) -> Result<Account, Error> {
        parse_account(&self.get(None, &[])?)
    }
    /// The raw text of one of the six list requests (for saving or parsing later).
    pub fn list_text(&self, action: &str) -> Result<String, Error> {
        self.get(Some(action), &[])
    }
    /// Like [`Client::list_text`], reading the answer in pieces: `received` is called with
    /// the bytes read so far each time more arrive (the sync screen's "Downloading · 4.2 MB").
    /// Same 512 MB limit and masked errors as the other requests.
    pub fn list_text_progress(&self, action: &str, received: &mut dyn FnMut(u64)) -> Result<String, Error> {
        use std::io::Read;
        let url = self.api_url(Some(action), &[]);
        let masked = |e: &dyn fmt::Display| Error::Http(self.creds.mask(&e.to_string()));
        let mut resp = self.agent.get(&url).call().map_err(|e| masked(&e))?;
        let mut reader = resp.body_mut().with_config().limit(512 * 1024 * 1024).reader();
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        received(0);
        loop {
            let n = reader.read(&mut buf).map_err(|e| masked(&e))?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
            received(out.len() as u64);
        }
        String::from_utf8(out).map_err(|e| masked(&e))
    }
    pub fn live_categories(&self) -> Result<Vec<Category>, Error> {
        parse_categories(&self.list_text("get_live_categories")?)
    }
    pub fn live_streams(&self) -> Result<Vec<LiveStream>, Error> {
        parse_live_streams(&self.list_text("get_live_streams")?)
    }
    pub fn vod_categories(&self) -> Result<Vec<Category>, Error> {
        parse_categories(&self.list_text("get_vod_categories")?)
    }
    pub fn vod_streams(&self) -> Result<Vec<VodStream>, Error> {
        parse_vod_streams(&self.list_text("get_vod_streams")?)
    }
    pub fn series_categories(&self) -> Result<Vec<Category>, Error> {
        parse_categories(&self.list_text("get_series_categories")?)
    }
    pub fn series(&self) -> Result<Vec<Series>, Error> {
        parse_series(&self.list_text("get_series")?)
    }
    pub fn series_info(&self, series_id: i64) -> Result<SeriesInfo, Error> {
        parse_series_info(&self.get(Some("get_series_info"), &[("series_id", &series_id.to_string())])?)
    }
    /// Fetches all six lists.
    pub fn all_lists(&self) -> Result<ProviderLists, Error> {
        Ok(ProviderLists {
            live_categories: self.live_categories()?,
            live_streams: self.live_streams()?,
            vod_categories: self.vod_categories()?,
            vod_streams: self.vod_streams()?,
            series_categories: self.series_categories()?,
            series: self.series()?,
        })
    }

    /// Address of a live channel: `/live/user/pass/id.ts` (or `.m3u8`). Contains the password.
    pub fn live_url(&self, stream_id: i64, ext: &str) -> String {
        stream_url(&self.creds, "live", &stream_id.to_string(), ext)
    }
    /// Address of a movie: `/movie/user/pass/id.ext`. Contains the password.
    pub fn movie_url(&self, stream_id: i64, ext: &str) -> String {
        stream_url(&self.creds, "movie", &stream_id.to_string(), ext)
    }
    /// Address of an episode: `/series/user/pass/id.ext`. Contains the password.
    pub fn episode_url(&self, episode_id: &str, ext: &str) -> String {
        stream_url(&self.creds, "series", episode_id, ext)
    }
}

/// A provider request address: `player_api.php?username=…&password=…[&action=…&k=v…]`.
/// Contains the password: never log it. (Kept outside [`Client`] so the TV, which fetches
/// through the browser, builds the same addresses.)
pub fn api_url(c: &Credentials, action: Option<&str>, extra: &[(&str, &str)]) -> String {
    let mut u = format!("{}/player_api.php?username={}&password={}", c.server, encode(&c.username), encode(&c.password));
    if let Some(a) = action {
        u.push_str("&action=");
        u.push_str(&encode(a));
    }
    for (k, v) in extra {
        u.push_str(&format!("&{}={}", encode(k), encode(v)));
    }
    u
}

/// Builds a stream address. Contains the password: never log it.
pub fn stream_url(c: &Credentials, kind: &str, id: &str, ext: &str) -> String {
    let ext = ext.trim().trim_start_matches('.');
    let ext = if ext.is_empty() { if kind == "live" { "ts" } else { "mp4" } } else { ext };
    format!("{}/{}/{}/{}/{}.{}", c.server, kind, encode(&c.username), encode(&c.password), encode(id), ext)
}

/// The six lists as the provider sent them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderLists {
    pub live_categories: Vec<Category>,
    pub live_streams: Vec<LiveStream>,
    pub vod_categories: Vec<Category>,
    pub vod_streams: Vec<VodStream>,
    pub series_categories: Vec<Category>,
    pub series: Vec<Series>,
}

impl ProviderLists {
    /// Reads the six lists from a folder of saved responses named after their action
    /// (`get_live_streams.json`, …), as in `sample/`.
    pub fn from_dir(dir: &std::path::Path) -> Result<Self, Error> {
        let read = |n: &str| std::fs::read_to_string(dir.join(format!("{n}.json"))).map_err(|e| Error::Io(format!("{n}.json: {e}")));
        Ok(ProviderLists {
            live_categories: parse_categories(&read("get_live_categories")?)?,
            live_streams: parse_live_streams(&read("get_live_streams")?)?,
            vod_categories: parse_categories(&read("get_vod_categories")?)?,
            vod_streams: parse_vod_streams(&read("get_vod_streams")?)?,
            series_categories: parse_categories(&read("get_series_categories")?)?,
            series: parse_series(&read("get_series")?)?,
        })
    }
}
