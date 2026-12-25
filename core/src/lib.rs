//! IPTViewer core: Xtream client, local catalogue, name and tag rules, search, watch
//! positions, skip marks and favourites. No UI or video code.
//!
//! Typical use by the app:
//! ```no_run
//! use iptviewer_core::*;
//! # fn main() -> Result<(), Error> {
//! let mut store = CatalogueStore::open(std::path::Path::new("catalogue.db"))?;
//! let catalog = match store.load()? {
//!     Some(c) => c,
//!     None => {
//!         let client = Client::new(Credentials::new("http://provider:8080", "user", "typed-in-login-screen"));
//!         sync(&client, &mut store, 0)?
//!     }
//! };
//! let index = SearchIndex::new(&catalog);
//! let library = Library::open(std::path::Path::new("library.db"))?;
//! let result = index.search(&catalog, "arabic comedy movies", &library.search_context()?);
//! # Ok(()) }
//! ```

mod js;

pub mod art;
pub mod ask;
pub mod backup;
pub mod catalogue;
pub mod cloud;
pub mod details;
pub mod files;
pub mod labels;
pub mod learn;
pub mod library;
pub mod matches;
pub mod ratings;
pub mod rules;
pub mod search;
pub mod sync;
pub mod tags;
pub mod words;
pub mod xtream;

pub use catalogue::Catalog;
#[cfg(feature = "storage")]
pub use catalogue::CatalogueStore;
pub use library::{ContinueEntry, FavouriteKind, LibraryData, Marks, MemLibrary, MergeCount, NextEpisode, Position, SkipOffer, WatchItem, skip_offer};
#[cfg(feature = "storage")]
pub use library::Library;
pub use search::{SearchContext, SearchIndex, SearchResult};
pub use tags::{Channel, ChannelVersion, Copy, Facet, FacetValue, Tags, Title};
#[cfg(feature = "network")]
pub use xtream::Client;
pub use xtream::{Account, Credentials, Episode, ProviderLists, SeriesInfo};

use std::fmt;

/// Errors from this crate. Messages never contain the password.
#[derive(Debug)]
pub enum Error {
    /// Network or HTTP status error (password masked).
    Http(String),
    /// The provider's answer could not be read as JSON.
    Parse(String),
    /// Database error.
    #[cfg(feature = "storage")]
    Db(rusqlite::Error),
    /// File error.
    Io(String),
    /// A request that makes no sense (e.g. an intro ending before it starts).
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http(m) => write!(f, "network: {m}"),
            Error::Parse(m) => write!(f, "provider answer: {m}"),
            #[cfg(feature = "storage")]
            Error::Db(e) => write!(f, "database: {e}"),
            Error::Io(m) => write!(f, "file: {m}"),
            Error::Invalid(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(feature = "storage")]
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

#[cfg(all(feature = "network", feature = "storage"))]
/// Fetches the six lists and replaces the stored catalogue with them. `now` is Unix seconds.
pub fn sync(client: &Client, store: &mut CatalogueStore, now: i64) -> Result<Catalog, Error> {
    let lists = client.all_lists()?;
    store.replace_all(&lists, now)
}
