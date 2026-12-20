//! Unpacks the libmpv-2.dll that `iptviewer.exe` carries inside itself (packed by build.rs),
//! so the app is a single file.
//!
//! The DLL goes to `<data folder>\mpv\<fingerprint>\libmpv-2.dll`, once: a later start finds it
//! there and unpacks nothing. A new mpv has a new fingerprint, so an update unpacks it into a
//! new folder, and folders of older ones are removed. The DLL is written to a temporary file
//! and renamed only when complete, so a start that is cut short never leaves half a DLL.
//!
//! The packed bytes live in `main.rs` (only the exe carries them); this module takes them as
//! an argument so the tests can use small made-up ones.

use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

/// Unpacks `packed` (raw deflate of a DLL `len` bytes long, fingerprint `key`) under `root`.
/// Returns where the DLL is, or `None` when nothing is packed (a build without the DLL).
pub fn unpack_into(root: &Path, packed: &[u8], key: &str, len: u64) -> io::Result<Option<PathBuf>> {
    if packed.is_empty() || key.is_empty() {
        return Ok(None);
    }
    let base = root.join("mpv");
    let dir = base.join(key);
    let target = dir.join(iptviewer_player::MPV_DLL_NAME);
    if !matches!(fs::metadata(&target), Ok(m) if m.is_file() && m.len() == len) {
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!("{}.part-{}", iptviewer_player::MPV_DLL_NAME, std::process::id()));
        let written = write_unpacked(&tmp, packed);
        match written {
            Ok(n) if n == len => {}
            Ok(n) => {
                let _ = fs::remove_file(&tmp);
                return Err(io::Error::other(format!("unpacked {n} bytes, expected {len}")));
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        }
        if let Err(e) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            // Another IPTViewer starting at the same moment may have put it there first.
            if !matches!(fs::metadata(&target), Ok(m) if m.len() == len) {
                return Err(e);
            }
        }
    }
    remove_old(&base, key);
    Ok(Some(target))
}

fn write_unpacked(tmp: &Path, packed: &[u8]) -> io::Result<u64> {
    let mut out = BufWriter::new(fs::File::create(tmp)?);
    let n = io::copy(&mut flate2::read::DeflateDecoder::new(packed), &mut out)?;
    out.flush()?;
    out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    Ok(n)
}

/// Removes the folders of older mpv versions. One still loaded by a running older
/// IPTViewer cannot be removed; it is left for the next start.
fn remove_old(base: &Path, key: &str) {
    let Ok(entries) = fs::read_dir(base) else { return };
    for e in entries.flatten() {
        if e.file_name().to_string_lossy() != key && e.path().is_dir() {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}
