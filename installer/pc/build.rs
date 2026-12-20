// Builds the screens, puts the brand icon inside the .exe, and makes the TV app file the
// installer carries (samsung/dist/IPTViewer-unsigned.wgt) fresh from the TV app's sources.
//
// The TV package is remade (`npm run package -- --unsigned` in samsung/, which also runs the
// 2020-TV check, the brain's WebAssembly build and the private-data check) whenever one of the
// TV app's sources below has changed since the last installer build. So the installer always
// carries the TV app as it is in the working tree, uncommitted changes included.
use std::path::{Path, PathBuf};
use std::process::Command;

// The TV app's sources, relative to the project folder. A change to any of them remakes the package.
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
];

fn main() {
    slint_build::compile("ui/installer.slint").expect("could not build the installer screens");

    let project: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let samsung = project.join("samsung");
    for source in TV_SOURCES {
        println!("cargo:rerun-if-changed={}", project.join(source).display());
    }
    package_tv_app(&samsung);

    let wgt = samsung.join("dist/IPTViewer-unsigned.wgt");
    if !wgt.exists() {
        panic!("\n\nThe TV app package was not made (expected at {}).\n\n", wgt.display());
    }
    println!("cargo:rustc-env=IPTVIEWER_WGT={}", wgt.display());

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

// Runs `npm run package -- --unsigned` in samsung/. The installer build stops if it fails.
fn package_tv_app(samsung: &Path) {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let mut cmd = Command::new(npm);
    cmd.args(["run", "package", "--", "--unsigned"]).current_dir(samsung);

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
        panic!("\n\nCould not run `{npm} run package -- --unsigned` in {}: {e}\nIs Node.js installed?\n\n", samsung.display())
    });
    if !out.status.success() {
        panic!(
            "\n\nThe TV app package could not be made (`npm run package -- --unsigned` in {}).\n\
             The installer was not built, so it does not carry an old TV app.\n\n{}\n{}\n",
            samsung.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
