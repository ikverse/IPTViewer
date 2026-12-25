//! Where the app keeps its files: `%LOCALAPPDATA%\IPTViewer\`. Tests use their own folder.
//!
//! The data folder holds the log, `providers.json` (the saved providers, no logins) and
//! `settings.db` (settings shared by every provider). Each provider has its own folder,
//! `providers\<id>\`, with its catalogue, library, posters, left-off pictures and found art.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    /// `%LOCALAPPDATA%\IPTViewer`, created when missing.
    pub fn default_location() -> std::io::Result<Paths> {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).ok_or_else(|| std::io::Error::other("LOCALAPPDATA is not set"))?;
        Paths::at(base.join("IPTViewer"))
    }

    /// The data folder at `root`, created when missing.
    pub fn at(root: impl Into<PathBuf>) -> std::io::Result<Paths> {
        let p = Paths { root: root.into() };
        std::fs::create_dir_all(&p.root)?;
        Ok(p)
    }

    /// A provider's own folder (and its picture folders), created when missing.
    pub fn provider(&self, id: &str) -> std::io::Result<Paths> {
        let p = Paths { root: self.provider_dir(id) };
        std::fs::create_dir_all(p.posters())?;
        std::fs::create_dir_all(p.frames())?;
        std::fs::create_dir_all(p.art())?;
        Ok(p)
    }
    pub fn provider_dir(&self, id: &str) -> PathBuf {
        self.root.join("providers").join(id)
    }
    pub fn providers_list(&self) -> PathBuf {
        self.root.join("providers.json")
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.db")
    }

    pub fn catalogue(&self) -> PathBuf {
        self.root.join("catalogue.db")
    }
    pub fn library(&self) -> PathBuf {
        self.root.join("library.db")
    }
    pub fn posters(&self) -> PathBuf {
        self.root.join("posters")
    }
    pub fn frames(&self) -> PathBuf {
        self.root.join("frames")
    }
    /// Posters found for titles the provider sends none for (TVmaze, Wikipedia or a frame of
    /// the stream).
    pub fn art(&self) -> PathBuf {
        self.root.join("art")
    }
    /// Titles for which nothing was found (one key a line), so they are not looked up again.
    pub fn art_misses(&self) -> PathBuf {
        self.art().join("misses-v3.txt")
    }
    pub fn art_of(&self, key: &str) -> PathBuf {
        self.art().join(format!("{:016x}.img", fnv(key)))
    }
    /// Years, countries, languages, genres and ratings, and the files they come from: one
    /// folder for all providers, whichever provider's folder this is
    pub fn details(&self) -> PathBuf {
        let device = self.root.parent().filter(|p| p.file_name().is_some_and(|n| n == "providers")).and_then(Path::parent);
        device.unwrap_or(&self.root).join("details")
    }
    /// Live TV › Matches: the saved schedule and found logos (the same for every provider)
    pub fn matches(&self) -> PathBuf {
        self.root.join("matches.json")
    }
    /// Team logos for the match cards
    pub fn teams(&self) -> PathBuf {
        self.root.join("teams")
    }
    pub fn log(&self) -> PathBuf {
        self.root.join("iptviewer.log")
    }

    /// The left-off picture of a watch position (core key, e.g. "episode:…:1:2").
    pub fn frame_of(&self, key: &str) -> PathBuf {
        self.frames().join(format!("{:016x}.jpg", fnv(key)))
    }

    /// The cached copy of a poster address.
    pub fn poster_of(&self, url: &str) -> PathBuf {
        self.posters().join(format!("{:016x}.img", fnv(url)))
    }
}

/// FNV-1a: a short, stable file name for a key or address (not for security).
pub fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn exists(p: &Path) -> bool {
    p.is_file()
}
