//! Money helpers specific to parsing API responses.
//!
//! The [`Money`] and [`CurrencyCode`] types themselves live in
//! `brickstreet-core` (every crate needs them); they are re-exported here so
//! existing `brickstreet_sources::Money` paths keep working.

use serde::Deserialize;

pub use brickstreet_core::money::parse_decimal_scaled;
pub use brickstreet_core::{CurrencyCode, Money};

use crate::SourceError;

/// A decimal amount as found in JSON: either a string (`"96.0440"`, as
/// BrickLink sends) or a number (`159.99`, as Brickset sends).
///
/// We keep the *text* and parse it with [`Money::parse_decimal`], so a JSON
/// number never goes through `f64` arithmetic.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub(crate) enum DecimalText {
    Text(String),
    Number(serde_json::Number),
}

impl DecimalText {
    pub(crate) fn to_money(&self, currency: CurrencyCode) -> Result<Money, SourceError> {
        let text = match self {
            DecimalText::Text(text) => text.clone(),
            DecimalText::Number(number) => number.to_string(),
        };
        Ok(Money::parse_decimal(&text, currency)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_numbers_and_strings_give_the_same_money() {
        let from_text: DecimalText = serde_json::from_str("\"159.99\"").unwrap();
        let from_number: DecimalText = serde_json::from_str("159.99").unwrap();
        let usd = CurrencyCode::USD;
        assert_eq!(from_text.to_money(usd).unwrap(), Money::new(15999, usd));
        assert_eq!(from_number.to_money(usd).unwrap(), Money::new(15999, usd));
    }

    #[test]
    fn bad_amounts_become_invalid_input() {
        let text: DecimalText = serde_json::from_str("\"n/a\"").unwrap();
        assert!(matches!(
            text.to_money(CurrencyCode::EUR),
            Err(SourceError::InvalidInput(_))
        ));
    }
}
