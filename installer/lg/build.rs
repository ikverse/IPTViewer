// Builds the screens, puts the brand icon inside the .exe, and makes the TV app file the
// installer carries (lg/dist/IPTViewer-LG.ipk) fresh from the TV app's sources.
//
// The TV package is remade (`npm run package` in lg/) whenever one of the TV app's sources below
// has changed since the last installer build. The LG app is built from the Samsung app's screens
// and brain, so those count too. So the installer always carries the TV app as it is in the
// working tree, uncommitted changes included.
use std::path::{Path, PathBuf};
use std::process::Command;

// What the LG app is built from besides lg/ itself, relative to the project folder (the same
// list as the Samsung installer's). A change to any of them remakes the package.
const SHARED_SOURCES: &[&str] = &[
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
];

// Not sources: what the package step itself writes, and downloaded tools.
const LG_NOT_SOURCES: &[&str] = &["dist", "node_modules"];

fn main() {
    slint_build::compile("ui/installer.slint").expect("could not build the installer screens");

    let project: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lg = project.join("lg");
    if !lg.join("package.json").exists() {
        panic!("\n\nThe LG TV app is not there (expected {}).\n\n", lg.join("package.json").display());
    }
    // everything in lg/ except its dist: listed one by one, because watching lg/ as a whole
    // would see the package this script makes and rebuild every time
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&lg).expect("could not read lg/").filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for entry in entries {
        let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if !name.starts_with('.') && !LG_NOT_SOURCES.contains(&name.as_str()) {
            println!("cargo:rerun-if-changed={}", entry.display());
        }
    }
    for source in SHARED_SOURCES {
        println!("cargo:rerun-if-changed={}", project.join(source).display());
    }
    package_tv_app(&lg);

    let ipk = lg.join("dist/IPTViewer-LG.ipk");
    if !ipk.exists() {
        panic!("\n\nThe TV app package was not made (expected at {}).\n\n", ipk.display());
    }
    println!("cargo:rustc-env=IPTVIEWER_IPK={}", ipk.display());

    let ico = "../../brand/icon.ico";
    println!("cargo:rerun-if-changed={ico}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico);
        res.set("FileDescription", "IPTViewer Installer for LG TV");
        res.set("ProductName", "IPTViewer Installer for LG TV");
        res.compile().expect("could not put the icon into the installer");
    }
}

// Runs `npm run package` in lg/. The installer build stops if it fails.
fn package_tv_app(lg: &Path) {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let mut cmd = Command::new(npm);
    cmd.args(["run", "package"]).current_dir(lg);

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
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("\n\nCould not run `{npm} run package` in {}: {e}\nIs Node.js installed?\n\n", lg.display()));
    if !out.status.success() {
        panic!(
            "\n\nThe TV app package could not be made (`npm run package` in {}).\n\
             The installer was not built, so it does not carry an old TV app.\n\n{}\n{}\n",
            lg.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
