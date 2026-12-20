//! LEGO set numbers in one canonical form: `"75192-1"`.
//!
//! Every source writes set numbers a little differently. LEGO boxes say
//! `75192`, Rebrickable and Brickset say `75192-1` (the `-1` is the *variant*:
//! a few sets were re-released with the same number, e.g. `6399-1` and
//! `6399-2`). Users type `75192`.
//!
//! [`SetNum`] stores the canonical `<base>-<variant>` form so that a set has
//! exactly one key in the database, whatever the user or the source typed.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::CoreError;

/// Longest set number we accept. Real ones are under 20 characters; the limit
/// only stops garbage (a pasted paragraph) from reaching the database.
const MAX_LEN: usize = 40;

/// A normalised LEGO set number such as `75192-1`.
///
/// - `"75192"` is parsed as `"75192-1"` (variant 1 is the default).
/// - `" 75192-1 "` is trimmed.
/// - Letters are kept as they are (`"SDCC2014-1"`): Rebrickable uses the same
///   spelling, and changing the case could break lookups in its catalog.
///
/// Serialised as a plain string (`"75192-1"`) in JSON.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SetNum(String);

impl SetNum {
    /// Parses and normalises a set number typed by a user or sent by a source.
    ///
    /// Accepted characters: ASCII letters, digits, `-`, `_` and `.`. The text
    /// must start with a letter or a digit. If it does not end with
    /// `-<digits>`, the default variant `-1` is appended.
    pub fn parse(text: &str) -> Result<Self, CoreError> {
        let text = text.trim();
        let invalid = || CoreError::InvalidSetNum(text.to_string());

        let starts_well = text
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric());
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        if !starts_well || text.len() > MAX_LEN || !text.chars().all(allowed) {
            return Err(invalid());
        }

        if has_variant_suffix(text) {
            Ok(SetNum(text.to_string()))
        } else if text.ends_with('-') {
            // "75192-" is a typo, not a set number: refuse rather than guess.
            Err(invalid())
        } else {
            Ok(SetNum(format!("{text}-1")))
        }
    }

    /// The canonical text, e.g. `"75192-1"`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The number without its variant, e.g. `"75192"` (what is printed on the box).
    pub fn base(&self) -> &str {
        // Safe: `parse` guarantees a `-<digits>` suffix.
        self.0.rsplit_once('-').map_or(&self.0, |(base, _)| base)
    }

    /// The variant number, e.g. `1` for `"75192-1"`.
    pub fn variant(&self) -> u32 {
        self.0
            .rsplit_once('-')
            .and_then(|(_, variant)| variant.parse().ok())
            .unwrap_or(1)
    }
}

/// True if `text` ends with `-` followed by at least one digit (`"75192-1"`).
fn has_variant_suffix(text: &str) -> bool {
    match text.rsplit_once('-') {
        Some((base, variant)) => {
            !base.is_empty() && !variant.is_empty() && variant.bytes().all(|b| b.is_ascii_digit())
        }
        None => false,
    }
}

impl fmt::Display for SetNum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for SetNum {
    type Err = CoreError;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        SetNum::parse(text)
    }
}

impl TryFrom<String> for SetNum {
    type Error = CoreError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        SetNum::parse(&value)
    }
}

impl From<SetNum> for String {
    fn from(value: SetNum) -> Self {
        value.0
    }
}

impl AsRef<str> for SetNum {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_default_variant() {
        assert_eq!(SetNum::parse("75192").unwrap().as_str(), "75192-1");
        assert_eq!(SetNum::parse(" 75192 ").unwrap().as_str(), "75192-1");
    }

    #[test]
    fn keeps_an_explicit_variant() {
        assert_eq!(SetNum::parse("75192-1").unwrap().as_str(), "75192-1");
        assert_eq!(SetNum::parse("6399-2").unwrap().as_str(), "6399-2");
        assert_eq!(SetNum::parse("SDCC2014-1").unwrap().as_str(), "SDCC2014-1");
    }

    #[test]
    fn base_and_variant() {
        let set = SetNum::parse("6399-2").unwrap();
        assert_eq!(set.base(), "6399");
        assert_eq!(set.variant(), 2);
        // A dash inside the base is kept: only the last part is the variant.
        let fig = SetNum::parse("fig-000001").unwrap();
        assert_eq!(fig.base(), "fig");
        assert_eq!(fig.variant(), 1);
        let odd = SetNum::parse("comcon-abc").unwrap();
        assert_eq!(odd.as_str(), "comcon-abc-1");
        assert_eq!(odd.base(), "comcon-abc");
    }

    #[test]
    fn rejects_garbage() {
        for bad in [
            "",
            "   ",
            "75192 1",
            "-1",
            "75192-",
            "75/192",
            "é123",
            &"9".repeat(41),
        ] {
            assert!(SetNum::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn round_trips_through_json() {
        let set = SetNum::parse("75192").unwrap();
        let json = serde_json::to_string(&set).unwrap();
        assert_eq!(json, "\"75192-1\"");
        let back: SetNum = serde_json::from_str(&json).unwrap();
        assert_eq!(back, set);
        assert!(serde_json::from_str::<SetNum>("\"not valid!\"").is_err());
    }
}
