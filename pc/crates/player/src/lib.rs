//! IPTViewer PC player: a libmpv wrapper whose video is drawn as the background of a
//! Slint window, with Slint items on top.
//!
//! ```no_run
//! # slint::slint! { export component Ui inherits Window {} }
//! use iptviewer_player::{attach_video, select_backend, Player, PlayerConfig};
//! select_backend().unwrap();                     // winit + FemtoVG (OpenGL)
//! let ui = Ui::new().unwrap();
//! let player = Player::new(PlayerConfig::default(), |ev| println!("{ev:?}")).unwrap();
//! attach_video(&ui, &player).unwrap();
//! ui.show().unwrap();
//! player.load("https://example.invalid/movie.m3u8", 0.0).unwrap();
//! slint::run_event_loop().unwrap();
//! ```
//!
//! See `STATUS.md` for what is proven, threading rules and how libmpv-2.dll is found.

mod events;
mod ffi;
mod player;
mod redact;
mod video;

pub use events::{EndReason, PlayerEvent, Track, TrackKind};
pub use player::{Player, PlayerConfig, PlayerError};
pub use redact::mask_urls;
pub use video::{attach_video, attach_video_with_hook, backend_selector, select_backend, FrameInfo};

/// Re-exported so hook users get the same `glow` version as this crate.
pub use glow;

/// Name of the DLL the app ships inside or next to its executable.
pub const MPV_DLL_NAME: &str = ffi::DLL_NAME;

/// Where the app unpacked the DLL it carries inside its exe; searched before the exe's folder.
pub use ffi::set_unpacked_dll;
