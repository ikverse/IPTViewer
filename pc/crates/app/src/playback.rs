//! What plays: the stream address for a channel version, movie or episode, the player
//! behind a small interface (the real libmpv player, or a fake in tests), and the audio and
//! subtitle tracks as the screens name them.
//!
//! Stream addresses contain the password (the Xtream format). They go to the player and
//! nowhere else: never into the log, an error line or a message.

use std::path::Path;

use iptviewer_core::{Catalog, Client, Episode};
use iptviewer_player::{Player, Track};

/// The player as the app uses it. Errors are plain text, already masked.
pub trait Video {
    fn load(&self, url: &str, start: f64) -> Result<(), String>;
    fn play(&self) -> Result<(), String>;
    fn pause(&self) -> Result<(), String>;
    fn seek_to(&self, secs: f64) -> Result<(), String>;
    fn stop(&self) -> Result<(), String>;
    fn set_volume(&self, v: u32) -> Result<(), String>;
    fn set_mute(&self, on: bool) -> Result<(), String>;
    fn select_audio(&self, id: Option<i64>) -> Result<(), String>;
    fn select_subtitle(&self, id: Option<i64>) -> Result<(), String>;
    fn save_frame(&self, path: &Path) -> Result<(), String>;
}

/// The real player (libmpv).
pub struct MpvVideo(pub Player);

fn m<T>(r: Result<T, iptviewer_player::PlayerError>) -> Result<(), String> {
    r.map(|_| ()).map_err(|e| crate::log::mask(&e.0))
}

impl Video for MpvVideo {
    fn load(&self, url: &str, start: f64) -> Result<(), String> {
        m(self.0.load(url, start))
    }
    fn play(&self) -> Result<(), String> {
        m(self.0.play())
    }
    fn pause(&self) -> Result<(), String> {
        m(self.0.pause())
    }
    fn seek_to(&self, secs: f64) -> Result<(), String> {
        m(self.0.seek_to(secs))
    }
    fn stop(&self) -> Result<(), String> {
        m(self.0.stop())
    }
    fn set_volume(&self, v: u32) -> Result<(), String> {
        m(self.0.set_volume(v))
    }
    fn set_mute(&self, on: bool) -> Result<(), String> {
        m(self.0.set_mute(on))
    }
    fn select_audio(&self, id: Option<i64>) -> Result<(), String> {
        m(self.0.select_audio(id))
    }
    fn select_subtitle(&self, id: Option<i64>) -> Result<(), String> {
        m(self.0.select_subtitle(id))
    }
    fn save_frame(&self, path: &Path) -> Result<(), String> {
        m(self.0.save_frame(path))
    }
}

const QUALITY_ORDER: [&str; 5] = ["4K", "FHD", "HD", "SD", "CAM"];

fn quality_rank(q: &[String]) -> usize {
    q.iter().filter_map(|x| QUALITY_ORDER.iter().position(|o| o == x)).min().unwrap_or(QUALITY_ORDER.len() - 1)
}

/// A channel's stream: the version with this label, else the best one.
pub fn channel_url(client: &Client, cat: &Catalog, index: usize, version: Option<&str>) -> Option<String> {
    let ch = cat.channels.get(index)?;
    let v = version.and_then(|l| ch.versions.iter().find(|v| v.label == l)).or(ch.versions.first())?;
    Some(client.live_url(v.stream_id, "ts"))
}

/// A movie's stream: the copy of this quality (Quality in the player), else the best one.
pub fn movie_url(client: &Client, cat: &Catalog, index: usize, version: Option<&str>) -> Option<String> {
    let t = cat.movies.get(index)?;
    let chosen = version.and_then(|v| t.copies.iter().find(|c| c.quality.iter().any(|q| q == v)));
    let c = chosen.or_else(|| t.copies.iter().enumerate().min_by_key(|(i, c)| (quality_rank(&c.quality), *i)).map(|(_, c)| c))?;
    let ext = if c.extension.is_empty() { "mp4" } else { c.extension.as_str() };
    Some(client.movie_url(c.stream_id, ext))
}

pub fn episode_url(client: &Client, e: &Episode) -> String {
    let ext = if e.extension.is_empty() { "mp4" } else { e.extension.as_str() };
    client.episode_url(&e.id, ext)
}

/// The series copy to ask the provider about (its first copy).
pub fn series_id(cat: &Catalog, index: usize) -> Option<i64> {
    cat.series.get(index)?.copies.first().map(|c| c.stream_id)
}

/// The track lists as the screens show them, with the mpv id behind each name.
#[derive(Default, Debug, Clone)]
pub struct Tracks {
    pub audio: Vec<(String, i64)>,
    /// "Off" first, with no id
    pub subs: Vec<(String, Option<i64>)>,
    pub audio_now: String,
    pub subs_now: String,
}

/// Names are made unique ("English", "English 2") so each panel row picks one track.
pub fn tracks(list: &[Track]) -> Tracks {
    use iptviewer_player::TrackKind;
    let mut t = Tracks { subs: vec![("Off".into(), None)], subs_now: "Off".into(), ..Default::default() };
    let unique = |taken: &Vec<String>, base: String| -> String {
        if !taken.contains(&base) {
            return base;
        }
        (2..).map(|n| format!("{base} {n}")).find(|c| !taken.contains(c)).unwrap()
    };
    for tr in list {
        let name = language_name(tr);
        match tr.kind {
            TrackKind::Audio => {
                let taken: Vec<String> = t.audio.iter().map(|x| x.0.clone()).collect();
                let n = unique(&taken, name);
                if tr.selected {
                    t.audio_now = n.clone();
                }
                t.audio.push((n, tr.id));
            }
            TrackKind::Subtitle => {
                let taken: Vec<String> = t.subs.iter().map(|x| x.0.clone()).collect();
                let n = unique(&taken, name);
                if tr.selected {
                    t.subs_now = n.clone();
                }
                t.subs.push((n, Some(tr.id)));
            }
            TrackKind::Video => {}
        }
    }
    if t.audio_now.is_empty() {
        t.audio_now = t.audio.first().map(|x| x.0.clone()).unwrap_or_default();
    }
    t
}

/// "Arabic", "English", else the track's own label.
fn language_name(tr: &Track) -> String {
    match lang_of(tr) {
        Some("ar") => "Arabic".into(),
        Some("en") => "English".into(),
        _ => tr.label(),
    }
}

fn lang_of(tr: &Track) -> Option<&'static str> {
    let l = tr.lang.as_deref().unwrap_or("").to_lowercase();
    let t = tr.title.as_deref().unwrap_or("").to_lowercase();
    if ["ar", "ara", "arb", "arabic"].contains(&l.as_str()) || t.contains("arabic") || t.contains("عربي") {
        Some("ar")
    } else if ["en", "eng", "english"].contains(&l.as_str()) || t.contains("english") {
        Some("en")
    } else {
        None
    }
}

/// The track a setting asks for ("Arabic", "English"); `None` when there is none or the
/// setting leaves the stream's own choice ("Original", "Off" is handled by the caller).
pub fn preferred(list: &[Track], kind: iptviewer_player::TrackKind, setting: &str) -> Option<i64> {
    let want = match setting {
        "Arabic" => "ar",
        "English" => "en",
        _ => return None,
    };
    list.iter().find(|t| t.kind == kind && lang_of(t) == Some(want)).map(|t| t.id)
}

/// A stream failure for the screen: the player's own words, and the provider's HTTP answer when it
/// gave one. The rest of the detail (it can hold the address) stays in the log, masked.
pub fn reason(text: &str) -> String {
    let words = text.split(" (").next().unwrap_or("").trim().trim_end_matches('.');
    let words = if words.is_empty() || words.contains(['/', '{']) { "The stream could not be opened" } else { words };
    let code: String = text.split("HTTP error ").nth(1).unwrap_or("").chars().take_while(char::is_ascii_digit).take(3).collect();
    if code.len() == 3 { format!("{words}. (HTTP error {code})") } else { format!("{words}.") }
}
