// Builds the screens, puts the brand icon inside the .exe, and makes the two TV app files the
// installer carries (samsung/dist/IPTViewer-unsigned.wgt and lg/dist/IPTViewer-LG.ipk) fresh from
// the TV apps' sources.
//
// The packages are remade (`npm run package -- --unsigned` in samsung/ and `npm run package` in
// lg/, which also run the oldest-TV checks, the brain's WebAssembly build and the private-data
// check) whenever one of the sources below has changed since the last installer build. The LG app
// is built from the Samsung app's screens and brain, so both are always made together. So the
// installer always carries the TV apps as they are in the working tree, uncommitted changes
// included.
use std::path::{Path, PathBuf};
use std::process::Command;

// The TV apps' sources (and lg/, below), relative to the project folder. A change to any of them remakes the packages.
const TV_SOURCES: &[&str] = &[
    "samsung/app",
    "samsung/ui",
    "samsung/platform",
    "samsung/contract",
    "samsung/build",
    "samsung/config.xml",
    "samsung/package.json",
    "samsung/core-wasm/src",
    "samsung/core-wasm/Cargo.toml",
    "samsung/core-wasm/.cargo",
    "samsung/core-wasm/rust-toolchain.toml",
    "samsung/core-wasm/build.mjs",
    "samsung/core-wasm/worker.ts",
    "samsung/core-wasm/client.ts",
    "core-brain",
    "core/src",
    "core/Cargo.toml",
    "title-database",
];

// Not sources in lg/: what the package step itself writes, and downloaded tools.
const LG_NOT_SOURCES: &[&str] = &["dist", "node_modules"];

fn main() {
    slint_build::compile("ui/installer.slint").expect("could not build the installer screens");

    let project: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let samsung = project.join("samsung");
    for source in TV_SOURCES {
        println!("cargo:rerun-if-changed={}", project.join(source).display());
    }
    // everything in lg/ except its dist: listed one by one, because watching lg/ as a whole
    // would see the package this script makes and rebuild every time
    let lg = project.join("lg");
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&lg).expect("could not read lg/").filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for entry in entries {
        let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if !name.starts_with('.') && !LG_NOT_SOURCES.contains(&name.as_str()) {
            println!("cargo:rerun-if-changed={}", entry.display());
        }
    }

    // one after the other: both build the same brain
    let wgt = package_tv_app(&samsung, &["run", "package", "--", "--unsigned"], "dist/IPTViewer-unsigned.wgt");
    println!("cargo:rustc-env=IPTVIEWER_WGT={}", wgt.display());
    let ipk = package_tv_app(&lg, &["run", "package"], "dist/IPTViewer-LG.ipk");
    println!("cargo:rustc-env=IPTVIEWER_IPK={}", ipk.display());

    let ico = "../../brand/icon.ico";
    println!("cargo:rerun-if-changed={ico}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico);
        res.set("FileDescription", "IPTViewer Installer");
        res.set("ProductName", "IPTViewer Installer");
        res.compile().expect("could not put the icon into the installer");
    }
}

// Runs npm with `args` in `folder` and gives the package it made. The installer build stops if it
// fails.
fn package_tv_app(folder: &Path, args: &[&str], made: &str) -> PathBuf {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let mut cmd = Command::new(npm);
    cmd.args(args).current_dir(folder);
    let line = format!("{npm} {}", args.join(" "));

    // The TV brain builds with its own Rust (nightly, samsung/core-wasm/rust-toolchain.toml).
    // This build's own Rust and Cargo settings would override that, so they are cleared.
    for (key, _) in std::env::vars_os() {
        let Some(key) = key.to_str() else { continue };
        let inherited = (key.starts_with("CARGO") && key != "CARGO_HOME")
            || key.starts_with("RUSTC")
            || key.starts_with("RUSTDOC")
            || matches!(
                key,
                "RUSTUP_TOOLCHAIN" | "RUSTFLAGS" | "TARGET" | "HOST" | "OUT_DIR" | "OPT_LEVEL" | "PROFILE" | "DEBUG" | "NUM_JOBS"
            );
        if inherited {
            cmd.env_remove(key);
        }
    }

    // Output is collected rather than passed through: Cargo reads this script's own output.
    let out = cmd.output().unwrap_or_else(|e| {
        panic!("\n\nCould not run `{line}` in {}: {e}\nIs Node.js installed?\n\n", folder.display())
    });
    if !out.status.success() {
        panic!(
            "\n\nThe TV app package could not be made (`{line}` in {}).\n\
             The installer was not built, so it does not carry an old TV app.\n\n{}\n{}\n",
            folder.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let package = folder.join(made);
    if !package.exists() {
        panic!("\n\nThe TV app package was not made (expected at {}).\n\n", package.display());
    }
    package
}
