//! The external data sources BrickStreet talks to (PRD §4).
//!
//! One enum for all of them, so the store, the collector, the network journal
//! and the UI agree on the names. The lowercase identifier
//! ([`Source::as_str`]) is what goes into the `source` columns of the database.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::CoreError;

/// An external data source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Catalog (CSV dumps) and collection import (API v3).
    Rebrickable,
    /// Retail prices, launch/exit dates, owners count.
    Brickset,
    /// Main source of market prices (price guide, sold and stock).
    BrickLink,
    /// Second source of market prices.
    BrickOwl,
    /// European Central Bank: daily exchange rates.
    Ecb,
}

impl Source {
    /// Every source, in a stable order (useful for status screens).
    pub const ALL: [Source; 5] = [
        Source::Rebrickable,
        Source::Brickset,
        Source::BrickLink,
        Source::BrickOwl,
        Source::Ecb,
    ];

    /// Stable lowercase identifier, stored in the database: `"bricklink"`...
    ///
    /// Never change these strings: existing databases contain them.
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Rebrickable => "rebrickable",
            Source::Brickset => "brickset",
            Source::BrickLink => "bricklink",
            Source::BrickOwl => "brickowl",
            Source::Ecb => "ecb",
        }
    }

    /// Name shown to people: `"BrickLink"`, `"Brick Owl"`...
    pub fn label(self) -> &'static str {
        match self {
            Source::Rebrickable => "Rebrickable",
            Source::Brickset => "Brickset",
            Source::BrickLink => "BrickLink",
            Source::BrickOwl => "Brick Owl",
            Source::Ecb => "ECB",
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for Source {
    type Err = CoreError;

    /// Accepts the identifier (`"bricklink"`) or the label (`"Brick Owl"`), any case.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wanted = text
            .trim()
            .to_ascii_lowercase()
            .replace([' ', '-', '_'], "");
        Source::ALL
            .into_iter()
            .find(|source| source.as_str() == wanted)
            .ok_or_else(|| CoreError::UnknownName {
                kind: "source",
                value: text.to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_round_trip() {
        for source in Source::ALL {
            assert_eq!(source.as_str().parse::<Source>().unwrap(), source);
            assert_eq!(source.label().parse::<Source>().unwrap(), source);
        }
        assert!("ebay".parse::<Source>().is_err());
    }

    #[test]
    fn json_matches_the_database_identifier() {
        for source in Source::ALL {
            let json = serde_json::to_string(&source).unwrap();
            assert_eq!(json, format!("\"{}\"", source.as_str()));
        }
    }
}
