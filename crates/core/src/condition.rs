//! New (sealed) or used: the two conditions every price is split by.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::CoreError;

/// The condition of a set. Prices for new and used sets are never mixed.
///
/// In the database and in the BrickLink API it is a one-letter code
/// (`'N'` / `'U'`, see [`Condition::as_code`]). In JSON it is `"new"` / `"used"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Condition {
    /// New, sealed in its box.
    New,
    /// Used (built, opened, or incomplete).
    Used,
}

impl Condition {
    /// Both conditions, new first.
    pub const ALL: [Condition; 2] = [Condition::New, Condition::Used];

    /// The one-letter code used by the database and BrickLink: `"N"` or `"U"`.
    pub fn as_code(self) -> &'static str {
        match self {
            Condition::New => "N",
            Condition::Used => "U",
        }
    }

    /// Reads a one-letter code (`"N"` or `"U"`, exact case).
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "N" => Some(Condition::New),
            "U" => Some(Condition::Used),
            _ => None,
        }
    }

    /// Lowercase English name: `"new"` or `"used"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Condition::New => "new",
            Condition::Used => "used",
        }
    }
}

impl fmt::Display for Condition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Condition {
    type Err = CoreError;

    /// Accepts `new`/`used` (any case) and the codes `N`/`U`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim().to_ascii_lowercase().as_str() {
            "new" | "n" => Ok(Condition::New),
            "used" | "u" => Ok(Condition::Used),
            _ => Err(CoreError::UnknownName {
                kind: "condition",
                value: text.to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        for condition in Condition::ALL {
            assert_eq!(Condition::from_code(condition.as_code()), Some(condition));
        }
        assert_eq!(Condition::from_code("n"), None);
    }

    #[test]
    fn parses_names_and_codes() {
        assert_eq!("New".parse::<Condition>().unwrap(), Condition::New);
        assert_eq!("u".parse::<Condition>().unwrap(), Condition::Used);
        assert!("mint".parse::<Condition>().is_err());
    }

    #[test]
    fn json_uses_lowercase_names() {
        assert_eq!(serde_json::to_string(&Condition::Used).unwrap(), "\"used\"");
    }
}
