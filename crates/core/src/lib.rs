//! Domain types and signal computations (pure, no I/O).
//!
//! This crate is the shared vocabulary of BrickStreet. Every other crate
//! (sources, store, collector, advisor, cli, app) depends on it, and it
//! depends on nothing of ours. Rules:
//!
//! - **No I/O.** No files, no network, no clock, no database. Functions take
//!   everything they need as arguments, which makes them trivial to test.
//! - **Money is never a float** (see [`Money`]).
//! - **One spelling per concept**: a set is a [`SetNum`] (`"75192-1"`), a
//!   source is a [`Source`], a condition is a [`Condition`].

mod condition;
mod error;
pub mod money;
mod region;
mod set_num;
mod source;

pub use condition::Condition;
pub use error::CoreError;
pub use money::{CurrencyCode, Money};
pub use region::Region;
pub use set_num::SetNum;
pub use source::Source;
