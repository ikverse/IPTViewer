//! Settings › Export and Import: one JSON file with the shared settings and, per provider (by
//! name), My list, favourite channels, skip marks and watch positions. It never holds a login,
//! a password, a server address or a stream link: only provider names, the catalogue's stable
//! keys and numbers. Shared by the PC (SQLite store) and the TV (memory store).

use serde_json::{json, Value};

use crate::library::{LibraryData, MergeCount};
use crate::rules::SETTINGS;

pub const FORMAT: &str = "IPTViewer settings";
pub const VERSION: i64 = 1;
/// The name the save dialog suggests.
pub const SUGGESTED: &str = "IPTViewer-settings.json";

pub const NOT_A_FILE: &str = "This is not an IPTViewer settings file.";
pub const TOO_NEW: &str = "This settings file is from a newer IPTViewer.";
pub const NOTHING_NEW: &str = "Nothing new in this settings file.";
pub const IMPORTED: &str = "Settings imported";
pub const NOT_SAVED: &str = "The settings file could not be saved.";
pub const NOT_READ: &str = "The settings file could not be read.";

/// "Settings saved to {name}".
pub fn saved_to(name: &str) -> String {
    format!("Settings saved to {name}")
}

/// One provider's part of a file.
pub struct ProviderPart {
    pub name: String,
    pub data: LibraryData,
}

/// A file as read.
pub struct Backup {
    pub settings: Vec<(String, String)>,
    pub providers: Vec<ProviderPart>,
}

/// Only the known settings, with one of their known values.
pub fn known(k: &str, v: &str) -> bool {
    SETTINGS.iter().any(|(key, vals)| *key == k && vals.contains(&v))
}

/// The file's text: the shared settings (unknown ones are left out) and each (name, library).
pub fn write(settings: &[(String, String)], providers: &[(String, LibraryData)]) -> Result<String, String> {
    let set: serde_json::Map<String, Value> =
        settings.iter().filter(|(k, v)| known(k, v)).map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
    let mut list = vec![];
    for (name, data) in providers {
        list.push(json!({ "name": name, "library": serde_json::to_value(data).map_err(|e| e.to_string())? }));
    }
    let v = json!({ "format": FORMAT, "version": VERSION, "settings": set, "providers": list });
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// Reads a file's text. Anything that is not such a file is refused.
pub fn read(text: &str) -> Result<Backup, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| NOT_A_FILE.to_string())?;
    if v.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(NOT_A_FILE.into());
    }
    if v.get("version").and_then(|x| x.as_i64()).unwrap_or(0) > VERSION {
        return Err(TOO_NEW.into());
    }
    let settings = v
        .get("settings")
        .and_then(|s| s.as_object())
        .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).filter(|(k, v)| known(k, v)).collect())
        .unwrap_or_default();
    let providers = v
        .get("providers")
        .and_then(|p| p.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let name = p.get("name")?.as_str()?.to_string();
                    let data: LibraryData = serde_json::from_value(p.get("library")?.clone()).ok()?;
                    Some(ProviderPart { name, data })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Backup { settings, providers })
}

/// Settings the file would change; `current` gives a setting's stored value.
pub fn settings_changed(current: impl Fn(&str) -> Option<String>, b: &Backup) -> usize {
    b.settings.iter().filter(|(k, v)| current(k).as_deref() != Some(v.as_str())).count()
}

/// "Home: 12 in My list, 40 watch positions" / "Home: nothing new".
pub fn describe(name: &str, n: &MergeCount) -> String {
    let mut parts = vec![];
    let mut add = |c: usize, one: &str, many: &str| {
        if c > 0 {
            parts.push(format!("{c} {}", if c == 1 { one } else { many }));
        }
    };
    add(n.my_list, "in My list", "in My list");
    add(n.channels, "favourite channel", "favourite channels");
    add(n.positions, "watch position", "watch positions");
    add(n.marks, "skip mark", "skip marks");
    if parts.is_empty() { format!("{name}: nothing new") } else { format!("{name}: {}", parts.join(", ")) }
}

/// The lines an import shows before it is confirmed, and whether anything at all is new.
/// `preview` gives what a provider's part would add, or `None` when no provider here has that
/// name; `changed` is [`settings_changed`].
pub fn preview_lines(b: &Backup, preview: impl Fn(&ProviderPart) -> Option<MergeCount>, changed: usize) -> (Vec<String>, bool) {
    let mut lines = vec![];
    let mut any = false;
    for part in &b.providers {
        match preview(part) {
            Some(n) => {
                any |= !n.is_empty();
                lines.push(describe(&part.name, &n));
            }
            None => lines.push(format!("{}: no provider with this name here", part.name)),
        }
    }
    if changed > 0 {
        any = true;
        lines.push(format!("{changed} {} changed", if changed == 1 { "setting" } else { "settings" }));
    }
    (lines, any)
}

/// How the preview lines are shown on one line.
pub fn join_lines(lines: &[String]) -> String {
    lines.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(k: &str, v: &str) -> (String, String) {
        (k.to_string(), v.to_string())
    }

    #[test]
    fn write_then_read() {
        let settings = vec![set("audio", "English"), set("bogus", "x"), set("subs", "Purple")];
        let text = write(&settings, &[("Home".into(), LibraryData::default())]).unwrap();
        assert!(!text.contains("bogus") && !text.contains("Purple"));
        let b = read(&text).unwrap();
        assert_eq!(b.settings, vec![set("audio", "English")]);
        assert_eq!(b.providers.len(), 1);
        assert_eq!(b.providers[0].name, "Home");
    }

    #[test]
    fn refused_files() {
        assert_eq!(read("not json").err().as_deref(), Some(NOT_A_FILE));
        assert_eq!(read(r#"{"format":"other"}"#).err().as_deref(), Some(NOT_A_FILE));
        assert_eq!(read(r#"{"format":"IPTViewer settings","version":2}"#).err().as_deref(), Some(TOO_NEW));
    }

    #[test]
    fn preview_wording() {
        let b = Backup {
            settings: vec![set("audio", "English"), set("subs", "Off")],
            providers: vec![
                ProviderPart { name: "Home".into(), data: LibraryData::default() },
                ProviderPart { name: "Away".into(), data: LibraryData::default() },
                ProviderPart { name: "Same".into(), data: LibraryData::default() },
            ],
        };
        let changed = settings_changed(|k| (k == "subs").then(|| "Off".to_string()), &b);
        assert_eq!(changed, 1);
        let (lines, any) = preview_lines(
            &b,
            |p| match p.name.as_str() {
                "Home" => Some(MergeCount { my_list: 12, channels: 1, positions: 40, marks: 0 }),
                "Same" => Some(MergeCount::default()),
                _ => None,
            },
            changed,
        );
        assert!(any);
        assert_eq!(
            join_lines(&lines),
            "Home: 12 in My list, 1 favourite channel, 40 watch positions · Away: no provider with this name here · Same: nothing new · 1 setting changed"
        );
        let (_, any) = preview_lines(&Backup { settings: vec![], providers: vec![] }, |_| None, 0);
        assert!(!any);
    }
}
