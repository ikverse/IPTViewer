//! Events the player sends to the app, and the plain data types they carry.

use std::path::PathBuf;

/// Kind of a media track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
}

/// One audio, video or subtitle track of the current stream.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// mpv's track id, unique per kind. Pass it to `select_audio` / `select_subtitle`.
    pub id: i64,
    pub kind: TrackKind,
    pub title: Option<String>,
    /// Language code as the stream gives it (for example `ara`, `eng`), if any.
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub selected: bool,
    pub default: bool,
    pub external: bool,
}

impl Track {
    /// A short label for menus: title, else language, else "Track N".
    pub fn label(&self) -> String {
        match (&self.title, &self.lang) {
            (Some(t), Some(l)) if !t.is_empty() => format!("{t} ({l})"),
            (Some(t), _) if !t.is_empty() => t.clone(),
            (_, Some(l)) if !l.is_empty() => l.clone(),
            _ => format!("Track {}", self.id),
        }
    }
}

/// Why playback ended.
#[derive(Debug, Clone, PartialEq)]
pub enum EndReason {
    /// The end of the stream was reached.
    Finished,
    /// `stop` or a new `load` replaced it.
    Stopped,
    /// Playback failed; the text says why in plain words.
    Error(String),
}

/// Something that happened in the player. Sent from the player's event thread.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    /// The stream was opened and is about to play.
    Loaded,
    /// Current position in seconds. Sent at most about 4 times a second and after seeks.
    Position(f64),
    /// The length in seconds is known (live streams usually never send this).
    Duration(f64),
    /// Paused or playing.
    Paused(bool),
    /// Waiting for the network (true) or playing again (false).
    Buffering(bool),
    /// The list of tracks changed (new stream, or selection changed).
    TracksChanged(Vec<Track>),
    /// Playback ended.
    Ended(EndReason),
    /// `save_frame` finished: `Ok(path)` or `Err(message)`.
    FrameSaved(Result<PathBuf, String>),
    /// A command failed, or another error that does not end playback.
    Error(String),
}

/// Plain-words message for an mpv error code. Falls back to mpv's own text.
pub fn readable_error(code: i32, mpv_text: &str, last_log_error: Option<&str>) -> String {
    let base = match code {
        -13 => "The stream could not be opened",
        -16 => "There is nothing to play in this stream",
        -17 => "This stream's format is not recognised",
        -14 => "No sound device could be opened",
        -15 => "Video output could not be started",
        _ => "",
    };
    let base = if base.is_empty() { mpv_text.to_string() } else { base.to_string() };
    match last_log_error.map(str::trim).filter(|s| !s.is_empty()) {
        Some(detail) => format!("{base} ({detail})"),
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_error_texts() {
        assert_eq!(readable_error(-13, "loading failed", None), "The stream could not be opened");
        assert_eq!(
            readable_error(-13, "loading failed", Some("HTTP error 403 Forbidden\n")),
            "The stream could not be opened (HTTP error 403 Forbidden)"
        );
        assert_eq!(readable_error(-20, "something happened", None), "something happened");
    }

    #[test]
    fn track_labels() {
        let mut t = Track {
            id: 2,
            kind: TrackKind::Audio,
            title: None,
            lang: None,
            codec: None,
            selected: false,
            default: false,
            external: false,
        };
        assert_eq!(t.label(), "Track 2");
        t.lang = Some("ara".into());
        assert_eq!(t.label(), "ara");
        t.title = Some("Stereo".into());
        assert_eq!(t.label(), "Stereo (ara)");
    }
}
