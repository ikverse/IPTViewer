//! The app's one log file. Every line is masked before it is kept: stream and provider
//! addresses lose everything after the host (`mask_urls`), and the password and username
//! of the signed-in account are replaced wherever they appear, plain or URL-encoded.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

struct State {
    file: Option<PathBuf>,
    secrets: Vec<String>,
    /// tests read every line written here
    capture: Option<Vec<String>>,
}

static STATE: Mutex<State> = Mutex::new(State { file: None, secrets: Vec::new(), capture: None });

/// The log file kept from now on (cut back to nothing when it is over 1 MB).
pub fn init_file(path: PathBuf) {
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1024 * 1024) {
        let _ = std::fs::write(&path, b"");
    }
    STATE.lock().unwrap_or_else(|e| e.into_inner()).file = Some(path);
}

/// Keep every following line in memory too (tests).
pub fn start_capture() {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if s.capture.is_none() {
        s.capture = Some(Vec::new());
    }
}

/// The lines kept since `start_capture`.
pub fn captured() -> Vec<String> {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).capture.clone().unwrap_or_default()
}

/// A word that must never appear in the log (the password, the username).
pub fn add_secret(s: &str) {
    if s.chars().count() < 3 {
        return; // too short to mask without garbling every line; it is never logged anyway
    }
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !st.secrets.iter().any(|x| x == s) {
        st.secrets.push(s.to_string());
    }
}

/// Text made safe to keep or show: addresses cut to their host, secrets replaced.
pub fn mask(text: &str) -> String {
    let secrets = STATE.lock().unwrap_or_else(|e| e.into_inner()).secrets.clone();
    mask_with(text, &secrets)
}

pub fn mask_with(text: &str, secrets: &[String]) -> String {
    let mut out = iptviewer_player::mask_urls(text, secrets);
    for s in secrets {
        for form in [s.clone(), encode(s)] {
            if !form.is_empty() && out.contains(&form) {
                out = out.replace(&form, "***");
            }
        }
    }
    out
}

/// One line in the log, masked.
pub fn line(msg: &str) {
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let masked = mask_with(msg, &st.secrets);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let text = format!("{stamp} {masked}");
    if let Some(c) = &mut st.capture {
        c.push(text.clone());
    }
    if let Some(p) = &st.file {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{text}");
        }
    }
}

/// Percent-encoding as addresses carry it (letters, digits and `-_.~` kept).
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
