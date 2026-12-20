//! Retail regions, as Brickset reports official prices (PRD §4).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{CoreError, CurrencyCode};

/// A region for which LEGO publishes an official retail price (RRP).
///
/// Brickset gives prices for these four. The code ([`Region::as_code`]) is
/// what the `retail_prices.region` column stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Region {
    #[serde(rename = "US")]
    Us,
    #[serde(rename = "UK")]
    Uk,
    #[serde(rename = "CA")]
    Ca,
    /// Germany: Brickset's reference for euro prices.
    #[serde(rename = "DE")]
    De,
}

impl Region {
    /// Every region, in Brickset's order.
    pub const ALL: [Region; 4] = [Region::Us, Region::Uk, Region::Ca, Region::De];

    /// Two-letter code: `"US"`, `"UK"`, `"CA"`, `"DE"`.
    pub fn as_code(self) -> &'static str {
        match self {
            Region::Us => "US",
            Region::Uk => "UK",
            Region::Ca => "CA",
            Region::De => "DE",
        }
    }

    /// The currency retail prices of this region are in.
    pub fn currency(self) -> CurrencyCode {
        match self {
            Region::Us => CurrencyCode::USD,
            Region::Uk => CurrencyCode::GBP,
            Region::Ca => CurrencyCode::CAD,
            Region::De => CurrencyCode::EUR,
        }
    }
}

impl fmt::Display for Region {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_code())
    }
}

impl FromStr for Region {
    type Err = CoreError;

    /// Accepts the code in any case. `"GB"` is read as the UK.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim().to_ascii_uppercase().as_str() {
            "US" => Ok(Region::Us),
            "UK" | "GB" => Ok(Region::Uk),
            "CA" => Ok(Region::Ca),
            "DE" => Ok(Region::De),
            _ => Err(CoreError::UnknownName {
                kind: "region",
                value: text.to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_currencies() {
        for region in Region::ALL {
            assert_eq!(region.as_code().parse::<Region>().unwrap(), region);
        }
        assert_eq!("gb".parse::<Region>().unwrap(), Region::Uk);
        assert_eq!(Region::De.currency(), CurrencyCode::EUR);
        assert_eq!(serde_json::to_string(&Region::Uk).unwrap(), "\"UK\"");
    }
}
