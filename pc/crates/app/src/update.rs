//! Auto update (not in the mockup, 2026-12-21): a release build looks at the GitHub
//! Releases of ikverse/IPTViewer, takes the newest one tagged `pc-vX.Y.Z` that carries
//! `IPTViewer-PC.exe`, and when its version is above this exe's (Cargo.toml) downloads it
//! next to this exe. "Restart to update" swaps the two files and starts the new one.
//!
//! - Only builds made by `pc\build-release.ps1` (IPTVIEWER_RELEASE) check; dev builds never do.
//! - The Android and TV releases (`android-v…`, `tv-v…`) are other apps: never looked at here.
//! - A running exe can be renamed on Windows, not overwritten: the old one becomes
//!   `<exe>.old` and is deleted at the next start.
//! - When this exe's folder cannot be written to, the download page is offered instead.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::log;

pub const RELEASES: &str = "https://api.github.com/repos/ikverse/IPTViewer/releases?per_page=50";
pub const TAG_PREFIX: &str = "pc-v";
pub const ASSET: &str = "IPTViewer-PC.exe";
/// a new release is looked for once a day
pub const EVERY: i64 = 24 * 60 * 60;
const LIST_BYTES_MAX: u64 = 4 * 1024 * 1024;
const EXE_BYTES_MAX: u64 = 512 * 1024 * 1024;

/// This exe's version.
pub fn current() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Made by pc\build-release.ps1: only these look for updates.
pub fn release_build() -> bool {
    option_env!("IPTVIEWER_RELEASE").is_some()
}

/// "1.2.3" (or "1.2", "1") as numbers; anything else is no version.
pub fn parse_version(s: &str) -> Option<[u32; 3]> {
    let mut v = [0u32; 3];
    let parts: Vec<&str> = s.trim().split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        v[i] = p.parse().ok()?;
    }
    Some(v)
}

/// A newer release to download.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    /// the exe's download address
    pub url: String,
    pub size: u64,
    /// the release's page, for when this folder cannot be written to
    pub page: String,
}

/// The newest release in GitHub's list whose tag is `prefix` + a version above `current`
/// and that carries `asset` (drafts and pre-releases are left out).
pub fn newest(json: &str, prefix: &str, asset: &str, current: &str) -> Result<Option<Offer>, String> {
    let list: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("the release list could not be read: {e}"))?;
    let list = list.as_array().ok_or("the release list is not a list")?;
    let mine = parse_version(current).unwrap_or([0, 0, 0]);
    let mut best: Option<([u32; 3], Offer)> = None;
    for r in list {
        if r["draft"].as_bool().unwrap_or(false) || r["prerelease"].as_bool().unwrap_or(false) {
            continue;
        }
        let Some(v) = r["tag_name"].as_str().and_then(|t| t.strip_prefix(prefix)).and_then(parse_version) else { continue };
        if v <= mine || best.as_ref().is_some_and(|(b, _)| v <= *b) {
            continue;
        }
        let Some(a) = r["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"].as_str() == Some(asset))) else { continue };
        let Some(url) = a["browser_download_url"].as_str() else { continue };
        let offer = Offer {
            version: format!("{}.{}.{}", v[0], v[1], v[2]),
            url: url.to_string(),
            size: a["size"].as_u64().unwrap_or(0),
            page: r["html_url"].as_str().unwrap_or("https://github.com/ikverse/IPTViewer/releases").to_string(),
        };
        best = Some((v, offer));
    }
    Ok(best.map(|(_, o)| o))
}

/// What a check on the background thread found.
pub enum Got {
    /// a newer version was found and is downloading
    Found(String),
    /// this is the newest version
    UpToDate,
    /// downloaded next to this exe: (version, the file)
    Ready(String, PathBuf),
    /// newer, but this exe's folder cannot be written to: (version, release page)
    Manual(String, String),
    /// the check or the download failed (logged)
    Failed,
}

/// `<exe>.new`, `<exe>.old`
fn beside(exe: &Path, ext: &str) -> PathBuf {
    let mut s = exe.as_os_str().to_owned();
    s.push(ext);
    PathBuf::from(s)
}

/// At start: the exe an update replaced, and a download left half done.
pub fn clean_up() {
    let Ok(exe) = std::env::current_exe() else { return };
    for ext in [".old", ".new"] {
        let p = beside(&exe, ext);
        if p.exists() {
            match std::fs::remove_file(&p) {
                Ok(()) => log::line(&format!("update: removed {}", p.display())),
                Err(e) => log::line(&format!("update: could not remove {}: {e}", p.display())),
            }
        }
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    // GitHub's API refuses a request with no name
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15 * 60))).tls_config(tls).user_agent(concat!("IPTViewer/", env!("CARGO_PKG_VERSION"))).build().into()
}

/// Checks on a background thread; `done` gets `Found` (if any) and then the outcome.
pub fn check(done: Arc<dyn Fn(Got) + Send + Sync>) {
    std::thread::spawn(move || {
        let got = run(&*done).unwrap_or_else(|e| {
            log::line(&format!("update: {e}"));
            Got::Failed
        });
        done(got);
    });
}

fn run(done: &dyn Fn(Got)) -> Result<Got, String> {
    let agent = agent();
    let list = agent
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("the release list: {e}"))?
        .body_mut()
        .with_config()
        .limit(LIST_BYTES_MAX)
        .read_to_string()
        .map_err(|e| format!("the release list: {e}"))?;
    let Some(offer) = newest(&list, TAG_PREFIX, ASSET, current())? else {
        log::line(&format!("update: {} is the newest", current()));
        return Ok(Got::UpToDate);
    };
    log::line(&format!("update: version {} found", offer.version));
    let exe = std::env::current_exe().map_err(|e| format!("this exe: {e}"))?;
    let new = beside(&exe, ".new");
    let mut file = match std::fs::File::create(&new) {
        Ok(f) => f,
        Err(e) => {
            log::line(&format!("update: {} cannot be written ({e}): the download page is offered", new.display()));
            return Ok(Got::Manual(offer.version, offer.page));
        }
    };
    done(Got::Found(offer.version.clone()));
    let got = (|| -> Result<u64, String> {
        let mut r = agent.get(&offer.url).call().map_err(|e| format!("the download: {e}"))?;
        let mut body = r.body_mut().with_config().limit(EXE_BYTES_MAX).reader();
        let n = std::io::copy(&mut body, &mut file).map_err(|e| format!("the download: {e}"))?;
        file.flush().map_err(|e| format!("the download: {e}"))?;
        Ok(n)
    })();
    drop(file);
    let n = match got {
        Ok(n) => n,
        Err(e) => {
            let _ = std::fs::remove_file(&new);
            return Err(e);
        }
    };
    // a cut-off download is never put in place
    if n == 0 || (offer.size > 0 && n != offer.size) {
        let _ = std::fs::remove_file(&new);
        return Err(format!("the download is {n} bytes, not {}", offer.size));
    }
    log::line(&format!("update: version {} downloaded ({n} bytes)", offer.version));
    Ok(Got::Ready(offer.version, new))
}

/// Puts the downloaded exe in this one's place (this one becomes `<exe>.old`). The caller
/// then starts `std::env::current_exe()` and closes.
pub fn swap(new: &Path) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("this exe: {e}"))?;
    let old = beside(&exe, ".old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("could not move {} aside: {e}", exe.display()))?;
    if let Err(e) = std::fs::rename(new, &exe) {
        // put this exe back, so the app still starts
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("could not put the new exe in place: {e}"));
    }
    Ok(exe)
}

/// Opens an address in the default browser.
pub fn open_page(url: &str) {
    if let Err(e) = std::process::Command::new("explorer").arg(url).spawn() {
        log::line(&format!("update: could not open the download page: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, asset: &str, pre: bool) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/x/releases/tag/{tag}","draft":false,"prerelease":{pre},
            "assets":[{{"name":"{asset}","size":123,"browser_download_url":"https://github.com/x/{tag}/{asset}"}}]}}"#
        )
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(parse_version("1.10.0"), Some([1, 10, 0]));
        assert_eq!(parse_version("2"), Some([2, 0, 0]));
        assert!(parse_version("1.10.0") > parse_version("1.9.9"));
        assert_eq!(parse_version("1.0.0-beta"), None);
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn takes_the_newest_pc_release_only() {
        let json = format!(
            "[{},{},{},{},{}]",
            rel("android-v9.0.0", "IPTViewer-Android.apk", false),
            rel("tv-v5.0.0", "IPTViewer-SamsungTV-unsigned.wgt", false),
            rel("pc-v1.2.0", ASSET, false),
            rel("pc-v1.10.0", ASSET, false),
            rel("v2026.12.21", ASSET, false),
        );
        let o = newest(&json, TAG_PREFIX, ASSET, "1.0.0").unwrap().unwrap();
        assert_eq!(o.version, "1.10.0");
        assert_eq!(o.url, "https://github.com/x/pc-v1.10.0/IPTViewer-PC.exe");
        assert_eq!(o.size, 123);
    }

    #[test]
    fn nothing_when_up_to_date_or_not_a_full_release() {
        let json = format!("[{},{}]", rel("pc-v1.0.0", ASSET, false), rel("pc-v2.0.0", ASSET, true));
        assert_eq!(newest(&json, TAG_PREFIX, ASSET, "1.0.0").unwrap(), None);
        // a release without the exe is skipped
        let json = format!("[{}]", rel("pc-v3.0.0", "notes.txt", false));
        assert_eq!(newest(&json, TAG_PREFIX, ASSET, "1.0.0").unwrap(), None);
        assert!(newest("not json", TAG_PREFIX, ASSET, "1.0.0").is_err());
    }
}
