//! Settings › Export and Import (version 3). The file's format and wording live in the core
//! (`iptviewer_core::backup`), shared with the TV; here the PC's SQLite stores are read for it.

use iptviewer_core::Library;

pub use iptviewer_core::backup::{describe, read, Backup, ProviderPart, FORMAT, SUGGESTED, VERSION};

/// The file's text: the shared settings and each (name, library).
pub fn write(settings: &Library, providers: &[(String, &Library)]) -> Result<String, String> {
    let set = settings.settings_all().map_err(|e| e.to_string())?;
    let mut list = vec![];
    for (name, lib) in providers {
        list.push((name.clone(), lib.export_data().map_err(|e| e.to_string())?));
    }
    iptviewer_core::backup::write(&set, &list)
}

/// Settings the file would change.
pub fn settings_changed(settings: &Library, b: &Backup) -> usize {
    iptviewer_core::backup::settings_changed(|k| settings.setting(k).ok().flatten(), b)
}
