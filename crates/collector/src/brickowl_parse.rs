//! Cautious reading of Brick Owl answers whose fields are **not documented**.
//!
//! The Brick Owl docs list the parameters of `catalog/price_history` and
//! `catalog/availability`, not their response fields (`docs/spikes/sources.md`).
//! Until a real answer has been seen, we accept only shapes whose meaning is
//! unambiguous, and refuse everything else with a reason that names the
//! top-level keys (never the values). A refused answer stores nothing: a
//! wrong price is worse than a missing one (PRD principle 2).
//!
//! Accepted shapes (hypotheses, to confirm with a real key):
//!
//! - `price_history`: `{"new": {...}, "used": {...}}` where each object has an
//!   average (`avg` or `average`) and a count (`count`, `qty` or `quantity`),
//!   and optionally `min` / `max`. Read as **sold** prices.
//! - `availability`: a list of lots, or an object whose values are lots; each
//!   lot has `price`, a quantity (`qty` or `quantity`) and a condition
//!   (`con` or `condition`) starting with `new` or `used`. Read as **stock**
//!   (asking) prices and aggregated here.
//!
//! Prices are in GBP (documented).

use brickstreet_core::{Condition, CurrencyCode, Money};
use serde_json::{Map, Value};

/// Aggregated prices for one condition, ready for a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregate {
    pub condition: Condition,
    pub min: Option<Money>,
    pub avg: Option<Money>,
    pub max: Option<Money>,
    pub qty_avg: Option<Money>,
    pub sample_size: u32,
}

/// Brick Owl prices are in pounds sterling.
pub const CURRENCY: CurrencyCode = CurrencyCode::GBP;

/// Reads a `price_history` answer. `Err` explains why nothing is usable.
pub fn price_history(json: &Value) -> Result<Vec<Aggregate>, String> {
    let object = json
        .as_object()
        .ok_or_else(|| format!("expected an object, got {}", kind_of(json)))?;
    let mut result = Vec::new();
    for (key, condition) in [("new", Condition::New), ("used", Condition::Used)] {
        let Some(entry) = object.get(key) else {
            continue;
        };
        let entry = entry
            .as_object()
            .ok_or_else(|| format!("`{key}` is not an object"))?;
        let avg = field(entry, &["avg", "average"])
            .ok_or_else(|| format!("`{key}` has no `avg`/`average` (keys: {})", keys(entry)))?;
        let count = field(entry, &["count", "qty", "quantity"])
            .and_then(as_count)
            .ok_or_else(|| format!("`{key}` has no usable count (keys: {})", keys(entry)))?;
        let money = |value: Option<&Value>| value.map(as_money).transpose();
        result.push(Aggregate {
            condition,
            min: money(field(entry, &["min"]))?,
            avg: Some(as_money(avg)?),
            max: money(field(entry, &["max"]))?,
            qty_avg: None,
            sample_size: count,
        });
    }
    if result.is_empty() {
        return Err(format!(
            "unrecognised shape (top-level keys: {})",
            keys(object)
        ));
    }
    Ok(result)
}

/// Reads an `availability` answer and aggregates its lots per condition.
pub fn availability(json: &Value) -> Result<Vec<Aggregate>, String> {
    let lots: Vec<&Value> = match json {
        Value::Array(items) => items.iter().collect(),
        Value::Object(map) => map.values().collect(),
        other => return Err(format!("expected a list of lots, got {}", kind_of(other))),
    };
    // (condition, unit price in pence, quantity) for every lot.
    let mut parsed = Vec::with_capacity(lots.len());
    for lot in lots {
        let lot = lot
            .as_object()
            .ok_or_else(|| "a lot is not an object".to_string())?;
        let price = field(lot, &["price"])
            .ok_or_else(|| format!("a lot has no `price` (keys: {})", keys(lot)))
            .and_then(as_money)?;
        let qty = field(lot, &["qty", "quantity"])
            .and_then(as_count)
            .filter(|q| *q > 0)
            .ok_or_else(|| format!("a lot has no usable quantity (keys: {})", keys(lot)))?;
        let condition = field(lot, &["con", "condition"])
            .and_then(Value::as_str)
            .and_then(|c| {
                let c = c.to_ascii_lowercase();
                if c.starts_with("new") {
                    Some(Condition::New)
                } else if c.starts_with("used") {
                    Some(Condition::Used)
                } else {
                    None
                }
            })
            .ok_or_else(|| format!("a lot has no new/used condition (keys: {})", keys(lot)))?;
        parsed.push((condition, price.minor_units, i64::from(qty)));
    }

    let mut result = Vec::new();
    for condition in Condition::ALL {
        let rows: Vec<_> = parsed.iter().filter(|(c, _, _)| *c == condition).collect();
        if rows.is_empty() {
            continue;
        }
        let lots = rows.len() as i64;
        let units: i64 = rows.iter().map(|(_, _, q)| q).sum();
        let sum: i64 = rows.iter().map(|(_, p, _)| p).sum();
        let weighted: i64 = rows.iter().map(|(_, p, q)| p * q).sum();
        let money = |minor: i64| Some(Money::new(minor, CURRENCY));
        result.push(Aggregate {
            condition,
            min: money(rows.iter().map(|(_, p, _)| *p).min().unwrap_or(0)),
            avg: money(div_round(sum, lots)),
            max: money(rows.iter().map(|(_, p, _)| *p).max().unwrap_or(0)),
            qty_avg: money(div_round(weighted, units)),
            sample_size: u32::try_from(lots).unwrap_or(u32::MAX),
        });
    }
    Ok(result)
}

/// Integer division rounded half up (both numbers are positive here).
fn div_round(numerator: i64, denominator: i64) -> i64 {
    (2 * numerator + denominator) / (2 * denominator)
}

/// The first of `names` present in `object`.
fn field<'a>(object: &'a Map<String, Value>, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|name| object.get(*name))
}

/// A price as JSON text (`"12.34"`) or number (`12.34`), read without floats.
fn as_money(value: &Value) -> Result<Money, String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        other => return Err(format!("a price is {}", kind_of(other))),
    };
    let money = Money::parse_decimal(&text, CURRENCY).map_err(|e| e.to_string())?;
    if money.minor_units < 0 {
        return Err("a price is negative".into());
    }
    Ok(money)
}

/// A count as a JSON integer or integer text.
fn as_count(value: &Value) -> Option<u32> {
    match value {
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// The keys of an object, for error messages (values are never shown).
fn keys(object: &Map<String, Value>) -> String {
    let mut keys: Vec<&str> = object.keys().map(String::as_str).take(10).collect();
    if keys.is_empty() {
        keys.push("none");
    }
    keys.join(", ")
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn gbp(minor: i64) -> Option<Money> {
        Some(Money::new(minor, CURRENCY))
    }

    #[test]
    fn history_with_the_expected_shape_is_read() {
        let json = json!({"new": {"min": "500.00", "avg": "612.50", "max": 700, "count": 4}});
        assert_eq!(
            price_history(&json).unwrap(),
            vec![Aggregate {
                condition: Condition::New,
                min: gbp(50_000),
                avg: gbp(61_250),
                max: gbp(70_000),
                qty_avg: None,
                sample_size: 4,
            }]
        );
    }

    #[test]
    fn unknown_history_shapes_are_refused_without_values() {
        let err = price_history(&json!({"history": [{"d": "secret-ish"}]})).unwrap_err();
        assert!(
            err.contains("history") && !err.contains("secret-ish"),
            "{err}"
        );
        assert!(price_history(&json!({"new": {"avg": "1.00"}})).is_err());
        assert!(price_history(&json!([1, 2])).is_err());
    }

    #[test]
    fn availability_lots_are_aggregated_per_condition() {
        let json = json!([
            {"price": "600.00", "qty": 1, "con": "news"},
            {"price": "700.00", "qty": 3, "con": "new"},
            {"price": "400.00", "quantity": "2", "condition": "usedc"},
        ]);
        let result = availability(&json).unwrap();
        assert_eq!(result.len(), 2);
        let new = &result[0];
        assert_eq!(new.condition, Condition::New);
        assert_eq!(
            (new.min, new.avg, new.max),
            (gbp(60_000), gbp(65_000), gbp(70_000))
        );
        assert_eq!(new.qty_avg, gbp(67_500));
        assert_eq!(new.sample_size, 2);
        assert_eq!(result[1].condition, Condition::Used);
    }

    #[test]
    fn availability_with_an_unclear_lot_is_refused_entirely() {
        let json = json!([
            {"price": "600.00", "qty": 1, "con": "new"},
            {"price": "1.00", "qty": 1, "con": "other"},
        ]);
        assert!(availability(&json).is_err());
    }
}
