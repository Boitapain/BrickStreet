//! Clients for external data sources: Rebrickable, Brickset, BrickLink, Brick Owl, ECB.
//!
//! Design rules shared by every client in this crate:
//!
//! - **No scraping.** We only talk to official, documented APIs (or files the
//!   source publishes for download), using the user's own keys.
//! - **Every request is reported** to a [`NetworkObserver`] so the app can show
//!   it in the "Journal réseau" screen. Secrets are redacted *before* the
//!   observer sees anything.
//! - **Quotas are respected** with [`CallBudget`], a small piece of pure logic
//!   that the collector asks before each call.
//! - **Money is never a float.** Prices are stored as integer minor units plus
//!   an ISO 4217 currency code (see [`Money`]).
//!
//! Every client takes a `base_url` so tests can point it at a local mock
//! server (`wiremock`) instead of the real service.

pub mod bricklink;
pub mod brickowl;
pub mod brickset;
pub mod budget;
pub mod ecb;
mod error;
mod http;
pub mod images;
pub mod money;
pub mod network;
pub mod rebrickable;

pub use budget::{BudgetDecision, CallBudget, Demand, Plan, Priority};
pub use error::SourceError;
pub use http::HttpContext;
pub use money::{CurrencyCode, Money};
pub use network::{InMemoryObserver, NetworkEvent, NetworkObserver, NoopObserver, Purpose};
