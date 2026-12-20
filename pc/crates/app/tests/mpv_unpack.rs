//! The DLL packed inside the exe is unpacked once, whole, into its own folder.

use std::io::Write;
use std::path::PathBuf;

use iptviewer_app::mpv_unpack::unpack_into;

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("iptviewer-mpv-unpack-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn pack(bytes: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(bytes).unwrap();
    enc.finish().unwrap()
}

fn made_up_dll() -> Vec<u8> {
    (0..200_000u32).map(|i| (i % 251) as u8).collect()
}

#[test]
fn unpacks_once_whole_and_removes_older_versions() {
    let root = temp_root("once");
    let dll = made_up_dll();
    let packed = pack(&dll);
    let len = dll.len() as u64;

    // an older mpv's folder, left from an earlier version of the app
    let old = root.join("mpv").join("oldkey-1");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("libmpv-2.dll"), b"old").unwrap();

    let path = unpack_into(&root, &packed, "newkey-200000", len).unwrap().expect("a DLL path");
    assert_eq!(path, root.join("mpv").join("newkey-200000").join("libmpv-2.dll"));
    assert_eq!(std::fs::read(&path).unwrap(), dll);
    assert!(!old.exists(), "the older mpv's folder is removed");

    // a second start finds it and unpacks nothing: a mark put in the file stays
    let mut marked = dll.clone();
    marked[0] ^= 0xff;
    std::fs::write(&path, &marked).unwrap();
    let again = unpack_into(&root, &packed, "newkey-200000", len).unwrap().unwrap();
    assert_eq!(again, path);
    assert_eq!(std::fs::read(&path).unwrap(), marked);

    // no temporary file is left behind
    let names: Vec<String> = std::fs::read_dir(path.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["libmpv-2.dll".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_cut_short_dll_is_unpacked_again() {
    let root = temp_root("short");
    let dll = made_up_dll();
    let packed = pack(&dll);
    let dir = root.join("mpv").join("k-200000");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("libmpv-2.dll"), &dll[..1000]).unwrap();
    let path = unpack_into(&root, &packed, "k-200000", dll.len() as u64).unwrap().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), dll);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_wrong_length_leaves_no_dll() {
    let root = temp_root("wrong");
    let dll = made_up_dll();
    let err = unpack_into(&root, &pack(&dll), "k-1", 1).unwrap_err();
    assert!(err.to_string().contains("expected 1"), "{err}");
    let dir = root.join("mpv").join("k-1");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "neither the DLL nor a temporary file is left");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn nothing_packed_means_no_path() {
    let root = temp_root("none");
    assert_eq!(unpack_into(&root, &[], "", 0).unwrap(), None);
    assert!(!root.join("mpv").exists());
    let _ = std::fs::remove_dir_all(&root);
}
