//! Rebrickable: the offline catalog (CSV dumps) and the user's set lists.
//!
//! - [`catalog`]: streaming parsers for `sets.csv(.gz)` and `themes.csv(.gz)`,
//!   the free daily dumps from <https://rebrickable.com/downloads/>.
//!   Downloading them is the collector's job (at most once a day, with
//!   attribution); this module only *reads* a file or any `Read` stream.
//! - [`api`]: a tiny API v3 client used **only** to import the user's
//!   collection (`users/_token/` then `users/{user_token}/sets/`).
//!   The API is described as heavily overloaded: about 1 request per second,
//!   enforced by the caller with `CallBudget::rebrickable()`.

pub mod api;
pub mod catalog;

pub use api::{RebrickableClient, UserSet, UserSetsPage, UserToken};
pub use catalog::{SetRow, ThemeRow, read_sets, read_themes};
