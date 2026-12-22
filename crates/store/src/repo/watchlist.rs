//! Watchlist repository: the sets the user follows, with optional price targets.
//!
//! A watched set gets a daily price snapshot from the collector, and the
//! targets drive the price alerts:
//!
//! - `target_low`: alert when the market price goes **below** it (buy signal);
//! - `target_high`: alert when it goes **above** it (sell signal).
//!
//! Both targets are in the entry's currency. The set must already be in the
//! local catalog (`sets` table), because the watchlist has a foreign key to it.
//!
//! ```no_run
//! use brickstreet_core::{CurrencyCode, Money, SetNum};
//! use brickstreet_store::repo::watchlist;
//! # fn demo(db: &brickstreet_store::Database) -> Result<(), brickstreet_store::StoreError> {
//! let set = SetNum::parse("75192").unwrap();
//! let below = Money::new(65_000, CurrencyCode::EUR); // 650.00 EUR
//! watchlist::add(db.connection(), &set, CurrencyCode::EUR, Some(below), None)?;
//! for entry in watchlist::list(db.connection())? {
//!     println!("{} {:?}", entry.set_num, entry.target_low);
//! }
//! # Ok(())
//! # }
//! ```

use brickstreet_core::{CurrencyCode, Money, SetNum};
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use super::{currency_column, ensure_set_exists, now_utc, set_num_column};
use crate::StoreError;

/// One watched set, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchEntry {
    pub set_num: SetNum,
    /// Name of the set, from the catalog (read-only, for display).
    pub set_name: String,
    /// Currency of the targets (and of the prices the user wants to see).
    pub currency: CurrencyCode,
    /// Alert when the price goes below this amount.
    pub target_low: Option<Money>,
    /// Alert when the price goes above this amount.
    pub target_high: Option<Money>,
    /// When the set was first added (updating the targets keeps it).
    pub created_at: Timestamp,
}

/// What [`add`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddOutcome {
    /// The set was not watched before.
    Added,
    /// The set was already watched: its currency and targets were replaced.
    Updated,
}

/// Watches a set, or updates its targets if it is already watched.
///
/// Fails with:
/// - [`StoreError::UnknownSet`] if the set is not in the local catalog;
/// - [`StoreError::InvalidInput`] if a target is negative, is not in
///   `currency`, or if `target_low` is above `target_high`.
pub fn add(
    conn: &Connection,
    set_num: &SetNum,
    currency: CurrencyCode,
    target_low: Option<Money>,
    target_high: Option<Money>,
) -> Result<AddOutcome, StoreError> {
    let low = target_minor_units(target_low, currency, "low")?;
    let high = target_minor_units(target_high, currency, "high")?;
    if let (Some(low), Some(high)) = (low, high)
        && low > high
    {
        return Err(StoreError::InvalidInput(format!(
            "the low target ({}) is above the high target ({})",
            Money::new(low, currency),
            Money::new(high, currency)
        )));
    }
    ensure_set_exists(conn, set_num)?;

    let outcome = if contains(conn, set_num)? {
        AddOutcome::Updated
    } else {
        AddOutcome::Added
    };
    // "Upsert": insert, or update the targets of the existing row. The
    // `created_at` of an existing row is kept on purpose.
    conn.execute(
        "INSERT INTO watchlist (set_num, target_low_minor, target_high_minor, currency, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (set_num) DO UPDATE SET
             target_low_minor  = excluded.target_low_minor,
             target_high_minor = excluded.target_high_minor,
             currency          = excluded.currency",
        params![set_num.as_str(), low, high, currency.as_str(), now_utc()],
    )?;
    Ok(outcome)
}

/// Every watched set, sorted by set number.
pub fn list(conn: &Connection) -> Result<Vec<WatchEntry>, StoreError> {
    let sql = format!("{SELECT_ENTRY} ORDER BY w.set_num");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], entry_from_row)?;
    let mut entries = Vec::new();
    for row in rows {
        entries.push(row?);
    }
    Ok(entries)
}

/// One watched set, or `None` if it is not watched.
pub fn get(conn: &Connection, set_num: &SetNum) -> Result<Option<WatchEntry>, StoreError> {
    let entry = conn
        .query_row(
            &format!("{SELECT_ENTRY} WHERE w.set_num = ?1"),
            [set_num.as_str()],
            entry_from_row,
        )
        .optional()?;
    Ok(entry)
}

/// Stops watching a set. Returns `false` if it was not watched.
pub fn remove(conn: &Connection, set_num: &SetNum) -> Result<bool, StoreError> {
    let deleted = conn.execute(
        "DELETE FROM watchlist WHERE set_num = ?1",
        [set_num.as_str()],
    )?;
    Ok(deleted > 0)
}

/// True if the set is watched.
pub fn contains(conn: &Connection, set_num: &SetNum) -> Result<bool, StoreError> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM watchlist WHERE set_num = ?1",
            [set_num.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

/// Checks one target and returns its minor units for the database.
fn target_minor_units(
    target: Option<Money>,
    currency: CurrencyCode,
    which: &str,
) -> Result<Option<i64>, StoreError> {
    let Some(money) = target else {
        return Ok(None);
    };
    if money.currency != currency {
        return Err(StoreError::InvalidInput(format!(
            "the {which} target is in {} but the watch is in {currency}",
            money.currency
        )));
    }
    if money.minor_units < 0 {
        return Err(StoreError::InvalidInput(format!(
            "the {which} target cannot be negative ({money})"
        )));
    }
    Ok(Some(money.minor_units))
}

/// The columns [`entry_from_row`] expects, in this order. The join adds the
/// set name from the catalog.
const SELECT_ENTRY: &str = "
    SELECT w.set_num, w.currency, w.target_low_minor, w.target_high_minor, w.created_at, s.name
    FROM watchlist AS w
    JOIN sets AS s ON s.set_num = w.set_num";

/// Turns a row of [`SELECT_ENTRY`] into a [`WatchEntry`].
fn entry_from_row(row: &Row<'_>) -> rusqlite::Result<WatchEntry> {
    let currency = currency_column(row, 1)?;
    let money = |minor: Option<i64>| minor.map(|m| Money::new(m, currency));
    Ok(WatchEntry {
        set_num: set_num_column(row, 0)?,
        set_name: row.get(5)?,
        currency,
        target_low: money(row.get(2)?),
        target_high: money(row.get(3)?),
        created_at: row.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::test_support::{insert_set, test_conn};

    const EUR: CurrencyCode = CurrencyCode::EUR;

    fn falcon() -> SetNum {
        SetNum::parse("75192").unwrap()
    }

    fn setup() -> Connection {
        let conn = test_conn();
        insert_set(&conn, "75192-1", "Millennium Falcon");
        insert_set(&conn, "10294-1", "Titanic");
        conn
    }

    #[test]
    fn add_list_remove() {
        let conn = setup();
        let below = Money::new(65_000, EUR);
        assert_eq!(
            add(&conn, &falcon(), EUR, Some(below), None).unwrap(),
            AddOutcome::Added
        );
        assert!(contains(&conn, &falcon()).unwrap());

        let entries = list(&conn).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].set_num.as_str(), "75192-1");
        assert_eq!(entries[0].set_name, "Millennium Falcon");
        assert_eq!(entries[0].target_low, Some(below));
        assert_eq!(entries[0].target_high, None);

        assert!(remove(&conn, &falcon()).unwrap());
        assert!(!remove(&conn, &falcon()).unwrap());
        assert!(!contains(&conn, &falcon()).unwrap());
        assert!(list(&conn).unwrap().is_empty());
    }

    #[test]
    fn adding_twice_updates_targets_and_keeps_created_at() {
        let conn = setup();
        add(&conn, &falcon(), EUR, Some(Money::new(60_000, EUR)), None).unwrap();
        let first = get(&conn, &falcon()).unwrap().unwrap();

        let high = Money::new(90_000, EUR);
        assert_eq!(
            add(&conn, &falcon(), EUR, None, Some(high)).unwrap(),
            AddOutcome::Updated
        );
        let second = get(&conn, &falcon()).unwrap().unwrap();
        assert_eq!(second.target_low, None);
        assert_eq!(second.target_high, Some(high));
        assert_eq!(second.created_at, first.created_at);
        assert_eq!(list(&conn).unwrap().len(), 1);
    }

    #[test]
    fn list_is_sorted_by_set_number() {
        let conn = setup();
        add(&conn, &falcon(), EUR, None, None).unwrap();
        add(&conn, &SetNum::parse("10294").unwrap(), EUR, None, None).unwrap();
        let sets: Vec<String> = list(&conn)
            .unwrap()
            .into_iter()
            .map(|e| e.set_num.to_string())
            .collect();
        assert_eq!(sets, ["10294-1", "75192-1"]);
    }

    #[test]
    fn unknown_set_is_refused() {
        let conn = setup();
        let unknown = SetNum::parse("99999").unwrap();
        assert!(matches!(
            add(&conn, &unknown, EUR, None, None),
            Err(StoreError::UnknownSet(set)) if set == "99999-1"
        ));
    }

    #[test]
    fn invalid_targets_are_refused() {
        let conn = setup();
        let usd = Money::new(100, CurrencyCode::USD);
        let low = Money::new(80_000, EUR);
        let high = Money::new(70_000, EUR);
        let negative = Money::new(-1, EUR);
        for (low, high) in [
            (Some(usd), None),
            (Some(low), Some(high)),
            (Some(negative), None),
        ] {
            assert!(matches!(
                add(&conn, &falcon(), EUR, low, high),
                Err(StoreError::InvalidInput(_))
            ));
        }
        assert!(!contains(&conn, &falcon()).unwrap());
    }

    #[test]
    fn get_returns_none_for_unwatched_sets() {
        let conn = setup();
        assert_eq!(get(&conn, &falcon()).unwrap(), None);
    }
}
