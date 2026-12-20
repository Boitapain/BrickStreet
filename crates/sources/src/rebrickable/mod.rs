//! Rebrickable: the offline catalog (CSV dumps) and the user's set lists.
//!
//! - [`catalog`]: streaming parsers for `sets.csv(.gz)` and `themes.csv(.gz)`,
//!   the free daily dumps from <https://rebrickable.com/downloads/>.
//!   They only *read* a file or any `Read` stream.
//! - [`download`]: fetches those dumps from the Rebrickable CDN (conditional
//!   `If-Modified-Since` requests; the caller syncs at most once a day and
//!   shows [`ATTRIBUTION`]).
//! - [`api`]: a tiny API v3 client used **only** to import the user's
//!   collection (`users/_token/` then `users/{user_token}/sets/`).
//!   The API is described as heavily overloaded: about 1 request per second,
//!   enforced by the caller with `CallBudget::rebrickable()`.

pub mod api;
pub mod catalog;
pub mod download;

pub use api::{RebrickableClient, UserSet, UserSetsPage, UserToken};
pub use catalog::{SetRow, ThemeRow, read_sets, read_themes};
pub use download::{
    ATTRIBUTION, CatalogDownload, CatalogDownloader, CatalogDump, REBRICKABLE_CDN_URL,
};
