//! IPTViewer for PC: the core (provider, catalogue, search, library), the player (libmpv
//! under the window) and the screens (the approved mockup in Slint) joined into one program.
//! `main.rs` opens the window; everything else lives here so the tests can drive it.

pub mod account;
pub mod app;
pub mod art;
pub mod awake;
pub mod backup;
pub mod cloud;
pub mod convert;
pub mod details;
pub mod files;
pub mod log;
pub mod matches;
pub mod media;
pub mod mpv_unpack;
pub mod paths;
pub mod playback;
pub mod posters;
pub mod providers;
pub mod search;
pub mod secrets;
pub mod store;
pub mod touch;
pub mod update;
