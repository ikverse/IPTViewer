//! Settings › Export and Import: Windows' own Save and Open dialogs (comdlg32), behind a
//! trait so the tests answer with a path and no dialog ever opens.

use std::path::PathBuf;

/// Asks the viewer for a file. `owner` is the window the dialog belongs to (0: none).
pub trait FilePicker {
    /// A file to write, starting with the name `suggested`; None when cancelled.
    fn save(&self, owner: isize, suggested: &str) -> Option<PathBuf>;
    /// A file to read; None when cancelled.
    fn open(&self, owner: isize) -> Option<PathBuf>;
}

/// The standard Windows dialogs.
pub struct WindowsDialogs;

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::PathBuf;
    use windows_sys::Win32::UI::Controls::Dialogs::*;

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn ask(owner: isize, save: bool, suggested: &str) -> Option<PathBuf> {
        let mut file = vec![0u16; 1024];
        for (i, c) in std::ffi::OsStr::new(suggested).encode_wide().take(1000).enumerate() {
            file[i] = c;
        }
        // "Settings (*.json)\0*.json\0All files\0*.*\0\0"
        let filter: Vec<u16> = "Settings (*.json)\0*.json\0All files\0*.*\0\0".encode_utf16().collect();
        let ext = wide("json");
        let title = wide(if save { "Export settings" } else { "Import settings" });
        let mut o = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: owner as _,
            lpstrFilter: filter.as_ptr(),
            nFilterIndex: 1,
            lpstrFile: file.as_mut_ptr(),
            nMaxFile: file.len() as u32,
            lpstrTitle: title.as_ptr(),
            lpstrDefExt: ext.as_ptr(),
            Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
            ..Default::default()
        };
        // SAFETY: every pointer in `o` points at a buffer that lives until the call returns
        let ok = unsafe { if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } };
        if ok == 0 {
            return None;
        }
        let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
        Some(PathBuf::from(std::ffi::OsString::from_wide(&file[..end])))
    }
}

impl FilePicker for WindowsDialogs {
    fn save(&self, owner: isize, suggested: &str) -> Option<PathBuf> {
        #[cfg(windows)]
        return win::ask(owner, true, suggested);
        #[cfg(not(windows))]
        return None;
    }
    fn open(&self, owner: isize) -> Option<PathBuf> {
        #[cfg(windows)]
        return win::ask(owner, false, "");
        #[cfg(not(windows))]
        return None;
    }
}
