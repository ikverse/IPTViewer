// Puts the brand icon inside iptviewer.exe, so Explorer and a pinned taskbar button show it.
// The running window's icon is set separately, in the ui crate's app.slint.
//
// Also packs libmpv-2.dll, compressed, inside iptviewer.exe, so the app is one file: it is
// unpacked once at start (src/mpv_unpack.rs). The DLL is read from IPTVIEWER_MPV_DLL, else
// from the player crate's third_party/mpv/. Without it the exe packs nothing and finds the
// DLL next to itself as before.
//
// A release also packs the title database (title-database/ in the project folder, made by
// tools/details-files.rs) and says of which day it is; without it the build stops. Other builds
// pack none and look nothing up.
use std::io::Write;
use std::path::{Path, PathBuf};

fn main() {
    pack_mpv();
    pack_titles();
    let ico = "../../../brand/icon.ico";
    println!("cargo:rerun-if-changed={ico}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico);
        res.compile().expect("could not put the icon into iptviewer.exe");
    }
}

fn pack_mpv() {
    println!("cargo:rerun-if-env-changed=IPTVIEWER_MPV_DLL");
    let dll: PathBuf = match std::env::var_os("IPTVIEWER_MPV_DLL") {
        Some(p) => PathBuf::from(p),
        None => Path::new("../player/third_party/mpv/libmpv-2.dll").to_path_buf(),
    };
    println!("cargo:rerun-if-changed={}", dll.display());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("libmpv-2.dll.deflate");
    let (key, len) = match std::fs::read(&dll) {
        Ok(bytes) => {
            let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
            enc.write_all(&bytes).expect("could not compress libmpv-2.dll");
            std::fs::write(&out, enc.finish().expect("could not compress libmpv-2.dll")).expect("could not write the packed libmpv");
            (fingerprint(&bytes), bytes.len())
        }
        Err(_) => {
            println!("cargo:warning=libmpv-2.dll not found at {}: iptviewer.exe will look for it next to itself", dll.display());
            std::fs::write(&out, []).expect("could not write the packed libmpv");
            (String::new(), 0)
        }
    };
    println!("cargo:rustc-env=IPTVIEWER_MPV_KEY={key}");
    println!("cargo:rustc-env=IPTVIEWER_MPV_LEN={len}");
}

fn pack_titles() {
    println!("cargo:rerun-if-env-changed=IPTVIEWER_RELEASE");
    let release = std::env::var_os("IPTVIEWER_RELEASE").is_some();
    let from = Path::new("../../../title-database");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for name in ["files.json", "wikidata.gz", "tvmaze.gz"] {
        let mut bytes = vec![];
        if release {
            let file = from.join(name);
            println!("cargo:rerun-if-changed={}", file.display());
            bytes = std::fs::read(&file).unwrap_or_else(|_| panic!("title-database/{name} is missing. {MAKE_TITLES}"));
            if name == "files.json" {
                println!("cargo:warning=Title database made on {} (an old one is fine)", made_on(&String::from_utf8_lossy(&bytes)));
            }
        }
        std::fs::write(out.join(name), bytes).expect("could not write the packed title database");
    }
}

/// The day the older of the two files was made, from files.json ("made": "2026-12-25").
fn made_on(list: &str) -> String {
    list.split("\"made\"").skip(1).filter_map(|rest| rest.split('"').nth(1)).min().unwrap_or("an unknown day").to_string()
}

const MAKE_TITLES: &str = "Make it first, in core/: cargo run --release --example details-files";

/// FNV-1a 64 of the DLL with its length: names the folder it is unpacked into, so a new
/// mpv gets a new folder and an unchanged one is never unpacked twice.
fn fingerprint(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:016x}-{}", h, bytes.len())
}
