//! The saved providers: `providers.json` in the data folder holds each one's id, name,
//! server address and last sync time, and (for the IPTViewer account) when each was last
//! changed, which were removed, and the username of one that came from the account. Logins are not in it: each provider's username and
//! password are in Windows' credential store under "IPTViewer/provider/<id>".
//!
//! The first version kept one provider's data straight in the data folder and its login under
//! "IPTViewer/provider". `load` moves that to provider "p1" once, named after the host.

use std::path::Path;

use serde_json::{json, Value};

use crate::log;
use crate::paths::Paths;
use crate::secrets::{provider_entry, Secrets, OLD_ENTRY};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub server: String,
    /// Unix seconds of the last finished sync.
    pub last_synced: Option<i64>,
    /// the username a provider from the IPTViewer account came with, before its password is
    /// typed here ("" otherwise: a signed-in provider's username is in the credential store)
    pub username: String,
    /// Unix milliseconds of the last change the account syncs (added, renamed, edited; 0 if
    /// never changed since the account came)
    pub at: i64,
}

#[derive(Default, Debug)]
pub struct Providers {
    pub list: Vec<Provider>,
    /// providers removed or renamed (their old name), and when: the account removes them
    /// on the other devices too
    pub removed: Vec<iptviewer_core::cloud::SyncProvider>,
}

impl Providers {
    /// The saved list (after moving the first version's data, if there is any).
    pub fn load(root: &Paths, secrets: &dyn Secrets) -> Providers {
        let file = root.providers_list();
        if !file.is_file() {
            if let Some(p) = migrate(root, secrets) {
                let ps = Providers { list: vec![p], removed: vec![] };
                ps.save(root);
                return ps;
            }
            return Providers::default();
        }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let list = v
            .get("providers")
            .and_then(|l| l.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|p| {
                        Some(Provider {
                            id: p.get("id")?.as_str()?.to_string(),
                            name: p.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            server: p.get("server").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            last_synced: p.get("last_synced").and_then(|x| x.as_i64()),
                            username: p.get("username").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            at: p.get("at").and_then(|x| x.as_i64()).unwrap_or(0),
                        })
                    })
                    .filter(|p| valid_id(&p.id))
                    .collect()
            })
            .unwrap_or_default();
        let removed = v.get("removed").cloned().and_then(|r| serde_json::from_value(r).ok()).unwrap_or_default();
        Providers { list, removed }
    }

    /// Writes the list (to a temporary file first, so a crash never leaves half a file).
    pub fn save(&self, root: &Paths) {
        let v = json!({ "providers": self.list.iter().map(|p| json!({
            "id": p.id, "name": p.name, "server": p.server, "last_synced": p.last_synced,
            "username": p.username, "at": p.at,
        })).collect::<Vec<_>>(), "removed": self.removed });
        let file = root.providers_list();
        let tmp = file.with_extension("json.part");
        let r = std::fs::write(&tmp, serde_json::to_string_pretty(&v).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &file));
        if let Err(e) = r {
            log::line(&format!("providers list: {e}"));
        }
    }

    pub fn get(&self, id: &str) -> Option<&Provider> {
        self.list.iter().find(|p| p.id == id)
    }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Provider> {
        self.list.iter_mut().find(|p| p.id == id)
    }

    /// An id no saved provider uses and no folder holds ("p1", "p2", …).
    pub fn new_id(&self, root: &Paths) -> String {
        (1..).map(|n| format!("p{n}")).find(|id| self.get(id).is_none() && !root.provider_dir(id).exists()).unwrap()
    }

    /// Forgets a provider: its entry in the list, its login and its whole folder. The
    /// account is told (`at`: now, Unix milliseconds).
    pub fn remove(&mut self, root: &Paths, secrets: &dyn Secrets, id: &str, at: i64) {
        if let Some(p) = self.get(id) {
            let name = p.name.clone();
            self.note_removed(&name, at);
        }
        self.list.retain(|p| p.id != id);
        self.save(root);
        if let Err(e) = secrets.delete(&provider_entry(id)) {
            log::line(&e);
        }
        remove_folder(root, id);
    }

    /// Removed on another device: its entry and login go; its folder (lists, history)
    /// stays on this PC.
    pub fn forget(&mut self, root: &Paths, secrets: &dyn Secrets, id: &str) {
        self.list.retain(|p| p.id != id);
        self.save(root);
        if let Err(e) = secrets.delete(&provider_entry(id)) {
            log::line(&e);
        }
    }

    /// A name no longer used here (removed, or renamed away from), for the account.
    pub fn note_removed(&mut self, name: &str, at: i64) {
        let name = name.trim().to_string();
        self.removed.retain(|r| r.name != name);
        self.removed.push(iptviewer_core::cloud::SyncProvider { name, at, removed: true, ..Default::default() });
    }

    /// The list as the account keeps it: each provider's name, address, username (the saved
    /// login's, else the one it came with) and password (the saved login's, 2026-12-20), and
    /// the removals.
    pub fn sync_list(&self, secrets: &dyn Secrets) -> Vec<iptviewer_core::cloud::SyncProvider> {
        let mut out: Vec<_> = self.removed.iter().filter(|r| !self.list.iter().any(|p| p.name.trim() == r.name)).cloned().collect();
        for p in &self.list {
            let login = secrets.load(&provider_entry(&p.id)).map(|l| {
                log::add_secret(&l.password);
                log::add_secret(&l.username);
                (l.username, l.password)
            });
            let (username, password) = login.unwrap_or_else(|| (p.username.clone(), String::new()));
            out.push(iptviewer_core::cloud::SyncProvider { name: p.name.trim().to_string(), server: p.server.clone(), username, password, at: p.at, removed: false });
        }
        out
    }
}

/// Deletes a provider's folder (only ever one under `providers\`).
pub fn remove_folder(root: &Paths, id: &str) {
    if !valid_id(id) {
        return;
    }
    let dir = root.provider_dir(id);
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            log::line(&format!("removing a provider's folder: {e}"));
        }
    }
}

/// Ids are made here: "p" and digits. Anything else in the file is ignored.
fn valid_id(id: &str) -> bool {
    id.len() > 1 && id.starts_with('p') && id[1..].bytes().all(|b| b.is_ascii_digit())
}

/// The host of a server address, a new provider's default name (the core's rule).
pub use iptviewer_core::labels::host_of;

/// The first version's data and login → provider "p1". `None` when there is nothing to move.
fn migrate(root: &Paths, secrets: &dyn Secrets) -> Option<Provider> {
    let old_login = secrets.load(OLD_ENTRY);
    let old_files = ["catalogue.db", "library.db"].iter().any(|f| root.root.join(f).is_file());
    if old_login.is_none() && !old_files {
        return None;
    }
    let id = "p1".to_string();
    let to = root.provider_dir(&id);
    if let Err(e) = std::fs::create_dir_all(&to) {
        log::line(&format!("moving the first provider: {e}"));
        return None;
    }
    // settings are shared by every provider from now on: they start as the old ones
    let lib = root.root.join("library.db");
    if lib.is_file() && !root.settings().exists() {
        if let Err(e) = std::fs::copy(&lib, root.settings()) {
            log::line(&format!("moving the settings: {e}"));
        }
    }
    for name in ["catalogue.db", "catalogue.db-wal", "catalogue.db-shm", "library.db", "library.db-wal", "library.db-shm", "posters", "frames"] {
        move_item(&root.root.join(name), &to.join(name));
    }
    let server = old_login.as_ref().map(|l| l.server.clone()).unwrap_or_default();
    if let Some(l) = &old_login {
        match secrets.save(&provider_entry(&id), l) {
            Ok(()) => {
                if let Err(e) = secrets.delete(OLD_ENTRY) {
                    log::line(&e);
                }
            }
            Err(e) => log::line(&e),
        }
    }
    let last_synced = iptviewer_core::CatalogueStore::open(&to.join("catalogue.db")).ok().and_then(|s| s.load().ok().flatten()).and_then(|c| c.last_synced);
    let host = host_of(&server);
    let name = if host.is_empty() { "Provider 1".to_string() } else { host };
    log::line("moved the first provider's data to its own folder");
    Some(Provider { id, name, server, last_synced, username: String::new(), at: 0 })
}

fn move_item(from: &Path, to: &Path) {
    if !from.exists() {
        return;
    }
    if to.exists() {
        // a fresh, empty folder made by an earlier start: the old one wins
        if to.is_dir() {
            let _ = std::fs::remove_dir_all(to);
        } else {
            let _ = std::fs::remove_file(to);
        }
    }
    if let Err(e) = std::fs::rename(from, to) {
        log::line(&format!("moving {}: {e}", from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
    }
}
