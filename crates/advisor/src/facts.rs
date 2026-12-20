//! Facts: the only way numbers and dates reach the user.
//!
//! A [`Fact`] is one value (a price, a date, a count, a name) together with
//! *where it comes from* and *when it was observed*. Tools return a bag of
//! facts ([`Facts`]), keyed by a stable `fact_id` such as
//! `price_new_sold_p50:75192-1`.
//!
//! The model only ever *refers* to a fact by its id; the formatting below is
//! done by Rust, so the number the user reads is exactly the number in the
//! database.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Language of the text shown to the user (the app ships in English and French).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Fr,
    En,
}

impl Lang {
    /// Human name of the language, used in the system prompt.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Fr => "French",
            Lang::En => "English",
        }
    }
}

/// The value part of a fact.
///
/// Money is stored as an integer number of *minor units* (cents) to avoid
/// floating-point rounding surprises with prices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FactValue {
    /// An amount of money, e.g. `amount_minor: 64999, currency: "EUR"` = 649.99 EUR.
    Money { amount_minor: i64, currency: String },
    /// Any other number, with an optional unit ("%", "sales", "days"...).
    Number { value: f64, unit: Option<String> },
    /// A calendar date, always shown in ISO format (`2027-12-31`).
    Date { date: NaiveDate },
    /// Free text coming from our data (a set name, a theme...).
    Text { text: String },
}

impl FactValue {
    /// Convenience constructor for money.
    pub fn money(amount_minor: i64, currency: &str) -> Self {
        FactValue::Money {
            amount_minor,
            currency: currency.to_string(),
        }
    }

    /// Convenience constructor for a number with an optional unit.
    pub fn number(value: f64, unit: Option<&str>) -> Self {
        FactValue::Number {
            value,
            unit: unit.map(str::to_string),
        }
    }

    /// Convenience constructor for a date.
    pub fn date(date: NaiveDate) -> Self {
        FactValue::Date { date }
    }

    /// Convenience constructor for text.
    pub fn text(text: &str) -> Self {
        FactValue::Text {
            text: text.to_string(),
        }
    }

    /// Formats the value for display, e.g. `1,249.99 EUR` (EN) or `1 249,99 EUR` (FR).
    ///
    /// We keep the ISO currency code instead of a symbol: it is unambiguous
    /// (USD vs CAD) and easy to read in both languages.
    pub fn format(&self, lang: Lang) -> String {
        match self {
            FactValue::Money {
                amount_minor,
                currency,
            } => {
                let decimals = currency_decimals(currency);
                let number = format_fixed(*amount_minor, decimals, lang);
                format!("{number} {currency}")
            }
            FactValue::Number { value, unit } => {
                let number = format_float(*value, lang);
                match unit {
                    Some(unit) if !unit.is_empty() => format!("{number} {unit}"),
                    _ => number,
                }
            }
            FactValue::Date { date } => date.format("%Y-%m-%d").to_string(),
            FactValue::Text { text } => text.clone(),
        }
    }
}

/// One value with its provenance. PRD principle 2: every number shown has a
/// source, a date and (when it makes sense) a sample size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub value: FactValue,
    /// Where the value comes from, e.g. "BrickLink, sold, new, last 6 months".
    pub source: String,
    /// When the value was observed (date of the snapshot).
    pub observed_at: NaiveDate,
    /// How many observations the value is based on, if relevant.
    pub sample_size: Option<u32>,
}

impl Fact {
    pub fn new(value: FactValue, source: &str, observed_at: NaiveDate) -> Self {
        Fact {
            value,
            source: source.to_string(),
            observed_at,
            sample_size: None,
        }
    }

    /// Builder-style helper to attach a sample size.
    pub fn with_sample_size(mut self, sample_size: u32) -> Self {
        self.sample_size = Some(sample_size);
        self
    }
}

/// A set of facts keyed by `fact_id`.
///
/// It is a `BTreeMap` (sorted) rather than a `HashMap` so that prompts and
/// test output are always in the same order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    map: BTreeMap<String, Fact>,
}

impl Facts {
    pub fn new() -> Self {
        Facts::default()
    }

    /// Adds (or replaces) a fact.
    pub fn insert(&mut self, fact_id: &str, fact: Fact) {
        self.map.insert(fact_id.to_string(), fact);
    }

    /// Builder-style variant of [`Facts::insert`], handy in tests.
    pub fn with(mut self, fact_id: &str, fact: Fact) -> Self {
        self.insert(fact_id, fact);
        self
    }

    pub fn get(&self, fact_id: &str) -> Option<&Fact> {
        self.map.get(fact_id)
    }

    pub fn contains(&self, fact_id: &str) -> bool {
        self.map.contains_key(fact_id)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// All fact ids, sorted.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.map.keys().map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Fact)> {
        self.map.iter().map(|(id, fact)| (id.as_str(), fact))
    }

    /// Adds every fact of `other` into `self` (later values win).
    pub fn merge(&mut self, other: Facts) {
        self.map.extend(other.map);
    }

    /// The JSON the model sees as a tool result.
    ///
    /// The model *does* see the values (it needs them to reason, e.g. to
    /// compare a sold price with the retail price), but it is told to cite
    /// them with `{{fact:<id>}}` and never to copy them.
    pub fn to_tool_json(&self, lang: Lang) -> Value {
        let mut facts = serde_json::Map::new();
        for (id, fact) in &self.map {
            let mut entry = json!({
                "value": fact.value.format(lang),
                "source": fact.source,
                "observed_at": fact.observed_at.format("%Y-%m-%d").to_string(),
                "cite_as": format!("{{{{fact:{id}}}}}"),
            });
            if let Some(n) = fact.sample_size {
                entry["sample_size"] = json!(n);
            }
            facts.insert(id.clone(), entry);
        }
        if facts.is_empty() {
            json!({ "facts": {}, "note": "No data found. Do not guess: answer INSUFFICIENT_DATA if this data is needed." })
        } else {
            json!({ "facts": facts })
        }
    }
}

/// Number of decimals of a currency (ISO 4217). Only the common cases.
fn currency_decimals(currency: &str) -> u32 {
    match currency {
        "JPY" | "KRW" | "HUF" | "ISK" | "CLP" => 0,
        _ => 2,
    }
}

/// Formats an integer amount of minor units as a decimal string.
/// `format_fixed(124999, 2, En)` -> `"1,249.99"`.
fn format_fixed(amount_minor: i64, decimals: u32, lang: Lang) -> String {
    let negative = amount_minor < 0;
    let abs = amount_minor.unsigned_abs();
    let divisor = 10u64.pow(decimals);
    let whole = group_thousands(abs / divisor, lang);
    let sign = if negative { "-" } else { "" };
    if decimals == 0 {
        return format!("{sign}{whole}");
    }
    let frac = abs % divisor;
    let sep = decimal_separator(lang);
    format!(
        "{sign}{whole}{sep}{frac:0width$}",
        width = decimals as usize
    )
}

/// Formats a float: no decimals if it is a whole number, otherwise two.
fn format_float(value: f64, lang: Lang) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        // Safe cast: checked above that it is a whole number in range.
        let as_int = value as i64;
        return format_fixed(as_int, 0, lang);
    }
    let cents = (value * 100.0).round() as i64;
    format_fixed(cents, 2, lang)
}

fn decimal_separator(lang: Lang) -> char {
    match lang {
        Lang::Fr => ',',
        Lang::En => '.',
    }
}

/// `1234567` -> `"1,234,567"` (EN) or `"1 234 567"` (FR, narrow no-break space).
fn group_thousands(n: u64, lang: Lang) -> String {
    let sep = match lang {
        Lang::Fr => '\u{202F}',
        Lang::En => ',',
    };
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn money_is_formatted_with_currency_and_grouping() {
        let v = FactValue::money(124_999, "EUR");
        assert_eq!(v.format(Lang::En), "1,249.99 EUR");
        assert_eq!(v.format(Lang::Fr), "1\u{202F}249,99 EUR");
        assert_eq!(FactValue::money(5, "USD").format(Lang::En), "0.05 USD");
        assert_eq!(
            FactValue::money(-1050, "EUR").format(Lang::En),
            "-10.50 EUR"
        );
        assert_eq!(
            FactValue::money(12000, "JPY").format(Lang::En),
            "12,000 JPY"
        );
    }

    #[test]
    fn dates_are_iso() {
        assert_eq!(
            FactValue::date(d(2027, 1, 5)).format(Lang::Fr),
            "2027-01-05"
        );
    }

    #[test]
    fn numbers_keep_their_unit() {
        assert_eq!(
            FactValue::number(42.0, Some("sales")).format(Lang::En),
            "42 sales"
        );
        assert_eq!(
            FactValue::number(3.456, Some("%")).format(Lang::Fr),
            "3,46 %"
        );
        assert_eq!(FactValue::number(1500.0, None).format(Lang::En), "1,500");
    }

    #[test]
    fn tool_json_tells_the_model_how_to_cite() {
        let facts = Facts::new().with(
            "retail_price:75192-1",
            Fact::new(FactValue::money(84999, "EUR"), "LEGO.com", d(2026, 12, 1)),
        );
        let json = facts.to_tool_json(Lang::En);
        assert_eq!(
            json["facts"]["retail_price:75192-1"]["cite_as"],
            "{{fact:retail_price:75192-1}}"
        );
        assert_eq!(json["facts"]["retail_price:75192-1"]["value"], "849.99 EUR");
    }
}
