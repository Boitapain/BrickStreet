//! The error type of the core crate.
//!
//! Core only *validates* values (a currency code, an amount, a set number), so
//! it has a single, small error type. Other crates wrap it in their own error
//! (for example `SourceError::InvalidInput`).

use thiserror::Error;

/// A value given to a core type is not valid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CoreError {
    /// Not three ASCII letters, e.g. `"US"` or `"U5D"`.
    #[error("not a currency code: {0:?}")]
    InvalidCurrency(String),

    /// Not a decimal number, e.g. `"12,5"` or `"abc"`.
    #[error("not a decimal amount: {0:?}")]
    InvalidAmount(String),

    /// The amount does not fit in an `i64` number of minor units.
    #[error("amount too large: {0:?}")]
    AmountTooLarge(String),

    /// Not a LEGO set number, e.g. `""` or `"75192 1"`.
    #[error("not a set number: {0:?}")]
    InvalidSetNum(String),

    /// An unknown name for an enum such as [`Condition`](crate::Condition),
    /// [`Source`](crate::Source) or [`Region`](crate::Region).
    #[error("unknown {kind}: {value:?}")]
    UnknownName { kind: &'static str, value: String },
}
