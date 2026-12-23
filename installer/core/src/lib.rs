//! Puts IPTViewer on a Samsung TV from a PC or a phone, without Tizen Studio.
//!
//! The steps, in the order an installer runs them:
//! 1. [`tv::discover`] / [`tv::info`]: find TVs on the home network and read whether developer
//!    mode is on and which address it was given.
//! 2. [`sdb::Sdb`]: talk to the TV's developer port (26101) and read its ID ([`tv::duid`]).
//! 3. [`signin`] + [`cert`]: the user signs in to their own Samsung account in the browser, and
//!    Samsung issues a certificate for their TVs' IDs. It is kept on this device.
//! 4. [`sign`]: the app file is signed with that certificate, the way Tizen Studio signs it.
//! 5. [`tv::install`]: the signed file is sent to the TV and installed.
//!
//! Samsung's certificate service is the one Tizen Studio itself uses. Samsung does not document
//! it, so if Samsung changes it this part needs updating.
//!
//! LG TVs (webOS) work differently and have their own module, [`lg`]: the TV's Developer Mode
//! app hands out an SSH key, and the app file is installed over SSH. No certificate, no signing.

pub mod cert;
pub mod lg;
pub mod sdb;
pub mod sign;
pub mod signin;
pub mod tv;

mod error;
mod http;
mod text;

pub use error::{Error, Kind, Result};

/// The app this installer puts on the TV (samsung/config.xml).
pub const PACKAGE_ID: &str = "IPTViewer1";
pub const APP_ID: &str = "IPTViewer1.IPTViewer";
