//! A tiny money type: integer minor units + ISO 4217 currency code.
//!
//! **Temporary home.** This type belongs to the domain and will move to
//! `brickstreet-core` once that crate exists for real. It lives here for now
//! so the source clients can return prices without depending on unfinished code.
//!
//! Why not `f64`? Floats cannot store most decimal prices exactly
//! (`0.1 + 0.2 != 0.3`), and rounding errors pile up when we compute medians
//! and gains. Integers of "cents" (minor units) are exact.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::SourceError;

/// A three-letter ISO 4217 currency code such as `EUR`, `USD` or `GBP`.
///
/// Stored as three ASCII uppercase bytes so it is `Copy` and cheap to compare.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CurrencyCode([u8; 3]);

impl CurrencyCode {
    pub const EUR: CurrencyCode = CurrencyCode(*b"EUR");
    pub const USD: CurrencyCode = CurrencyCode(*b"USD");
    pub const GBP: CurrencyCode = CurrencyCode(*b"GBP");
    pub const CAD: CurrencyCode = CurrencyCode(*b"CAD");

    /// Parses a code like `"usd"` or `"USD"`. Only checks the shape
    /// (three ASCII letters), not that the currency really exists.
    pub fn parse(code: &str) -> Result<Self, SourceError> {
        let bytes = code.trim().as_bytes();
        if bytes.len() != 3 || !bytes.iter().all(u8::is_ascii_alphabetic) {
            return Err(SourceError::InvalidInput(format!(
                "not a currency code: {code:?}"
            )));
        }
        let mut out = [0u8; 3];
        for (slot, byte) in out.iter_mut().zip(bytes) {
            *slot = byte.to_ascii_uppercase();
        }
        Ok(CurrencyCode(out))
    }

    /// The code as a `&str`, e.g. `"EUR"`.
    pub fn as_str(&self) -> &str {
        // Safe to unwrap: `parse` only accepts ASCII letters.
        std::str::from_utf8(&self.0).unwrap_or("???")
    }

    /// Number of digits after the decimal point for this currency
    /// (ISO 4217 "minor unit"): 2 for EUR/USD, 0 for JPY, 3 for KWD...
    ///
    /// Only the currencies we are likely to meet are listed; everything else
    /// defaults to 2, which is right for the vast majority of currencies.
    pub fn minor_unit_digits(&self) -> u32 {
        match self.as_str() {
            "JPY" | "KRW" | "ISK" | "CLP" | "VND" | "PYG" | "UGX" | "XAF" | "XOF" => 0,
            "BHD" | "KWD" | "OMR" | "JOD" | "TND" | "LYD" | "IQD" => 3,
            _ => 2,
        }
    }
}

impl fmt::Debug for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<String> for CurrencyCode {
    type Error = SourceError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        CurrencyCode::parse(&value)
    }
}

impl From<CurrencyCode> for String {
    fn from(value: CurrencyCode) -> Self {
        value.as_str().to_string()
    }
}

/// An amount of money: `minor_units` of `currency`.
///
/// `Money { minor_units: 15999, currency: USD }` means 159.99 USD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Money {
    pub minor_units: i64,
    pub currency: CurrencyCode,
}

impl Money {
    pub fn new(minor_units: i64, currency: CurrencyCode) -> Self {
        Money {
            minor_units,
            currency,
        }
    }

    /// Parses a decimal string such as `"159.99"` or `"96.0440"` into money.
    ///
    /// Extra decimals (BrickLink sends four) are rounded to the currency's
    /// minor unit, half away from zero: `"96.0450"` USD becomes 96.05 USD.
    pub fn parse_decimal(text: &str, currency: CurrencyCode) -> Result<Self, SourceError> {
        let digits = currency.minor_unit_digits();
        let scaled = parse_decimal_scaled(text, digits)
            .ok_or_else(|| SourceError::InvalidInput(format!("not a decimal amount: {text:?}")))?;
        let minor_units = i64::try_from(scaled)
            .map_err(|_| SourceError::InvalidInput(format!("amount too large: {text:?}")))?;
        Ok(Money::new(minor_units, currency))
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.currency.minor_unit_digits();
        if digits == 0 {
            return write!(f, "{} {}", self.minor_units, self.currency);
        }
        let factor = 10i64.pow(digits);
        let sign = if self.minor_units < 0 { "-" } else { "" };
        let abs = self.minor_units.unsigned_abs();
        let factor = factor.unsigned_abs();
        write!(
            f,
            "{sign}{}.{:0width$} {}",
            abs / factor,
            abs % factor,
            self.currency,
            width = digits as usize
        )
    }
}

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
        match self {
            DecimalText::Text(text) => Money::parse_decimal(text, currency),
            DecimalText::Number(number) => Money::parse_decimal(&number.to_string(), currency),
        }
    }
}

/// Turns a decimal string into an integer scaled by `10^scale`,
/// rounding half away from zero. Returns `None` if the text is not a number.
///
/// Examples with `scale = 2`: `"1.5"` -> 150, `"0.005"` -> 1, `"-2.345"` -> -235.
///
/// We do this by hand (no floats) so that `"0.1"` really is 10 cents.
pub(crate) fn parse_decimal_scaled(text: &str, scale: u32) -> Option<i128> {
    let text = text.trim();
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (int_part, frac_part) = match unsigned.split_once('.') {
        Some((i, f)) => (i, f),
        None => (unsigned, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    let all_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(int_part) || !all_digits(frac_part) || int_part.len() > 30 {
        return None;
    }

    let mut value: i128 = if int_part.is_empty() {
        0
    } else {
        int_part.parse().ok()?
    };
    let frac_bytes = frac_part.as_bytes();
    for i in 0..scale as usize {
        let digit = frac_bytes.get(i).map_or(0, |b| i128::from(b - b'0'));
        value = value.checked_mul(10)?.checked_add(digit)?;
    }
    // Round on the first dropped digit (half away from zero).
    if let Some(next) = frac_bytes.get(scale as usize)
        && *next >= b'5'
    {
        value += 1;
    }
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn currency_code_is_normalised_to_uppercase() {
        assert_eq!(CurrencyCode::parse("usd").unwrap(), CurrencyCode::USD);
        assert!(CurrencyCode::parse("US").is_err());
        assert!(CurrencyCode::parse("U5D").is_err());
    }

    #[test]
    fn parses_decimal_strings_without_floats() {
        assert_eq!(parse_decimal_scaled("159.99", 2), Some(15999));
        assert_eq!(parse_decimal_scaled("1.5", 2), Some(150));
        assert_eq!(parse_decimal_scaled("42", 2), Some(4200));
        assert_eq!(parse_decimal_scaled(".5", 2), Some(50));
        assert_eq!(parse_decimal_scaled("96.0440", 2), Some(9604));
        assert_eq!(parse_decimal_scaled("96.0450", 2), Some(9605));
        assert_eq!(parse_decimal_scaled("-2.345", 2), Some(-235));
        assert_eq!(parse_decimal_scaled("abc", 2), None);
        assert_eq!(parse_decimal_scaled("1.2.3", 2), None);
        assert_eq!(parse_decimal_scaled("", 2), None);
    }

    #[test]
    fn money_respects_currency_minor_units() {
        let yen = CurrencyCode::parse("JPY").unwrap();
        assert_eq!(Money::parse_decimal("1500", yen).unwrap().minor_units, 1500);
        let usd = Money::parse_decimal("159.99", CurrencyCode::USD).unwrap();
        assert_eq!(usd.minor_units, 15999);
        assert_eq!(usd.to_string(), "159.99 USD");
        assert_eq!(Money::new(-5, CurrencyCode::EUR).to_string(), "-0.05 EUR");
    }

    #[test]
    fn currency_code_round_trips_through_json() {
        let json = serde_json::to_string(&CurrencyCode::GBP).unwrap();
        assert_eq!(json, "\"GBP\"");
        let back: CurrencyCode = serde_json::from_str(&json).unwrap();
        assert_eq!(back, CurrencyCode::GBP);
    }
}
