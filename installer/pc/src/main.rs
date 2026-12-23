//! IPTViewer Installer for Windows: puts IPTViewer on a Samsung or an LG TV.
//!
//! The window (ui/installer.slint) asks which TV first; the steps for each are in samsung.rs and
//! lg.rs. Each has its own part of the window's state, so one never touches the other's.

// no console window in the release build
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod lg;
mod samsung;

slint::include_modules!();

fn open_browser(url: &str) {
    std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn().ok();
}

fn main() -> Result<(), slint::PlatformError> {
    let w = AppWindow::new()?;
    w.set_version(format!("IPTViewer Installer {}", env!("CARGO_PKG_VERSION")).into());
    samsung::setup(&w);
    lg::setup(&w);
    w.run()
}
