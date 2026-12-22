//! Repositories: the queries of the app, one module per group of tables.
//!
//! Conventions shared by every module here:
//!
//! - Functions are plain functions that take a `&Connection`. Pass
//!   `db.connection()`, or a `Transaction` (it dereferences to a
//!   `Connection`) to group several writes atomically.
//! - Arguments and results use the domain types of `brickstreet-core`
//!   ([`SetNum`], [`Money`](brickstreet_core::Money), [`CurrencyCode`]...),
//!   never raw strings or floats.
//! - Timestamps are UTC, stored as `'2026-12-20T08:30:00Z'` (see [`now_utc`]);
//!   dates as `'YYYY-MM-DD'`. With the `jiff` feature of `rusqlite`,
//!   `jiff::Timestamp` and `jiff::civil::Date` can be bound and read directly.

pub mod browse;
pub mod catalog;
pub mod network_log;
pub mod set_page;
pub mod snapshots;
pub mod status;
pub mod watchlist;

use brickstreet_core::{CurrencyCode, SetNum};
use jiff::Timestamp;
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row};

use crate::StoreError;

/// The current time in UTC, rounded down to the second.
///
/// Rounding keeps the stored text in the documented shape
/// (`2026-12-20T08:30:00Z`, no fractional part), so timestamps sort correctly
/// as plain text.
pub fn now_utc() -> Timestamp {
    let now = Timestamp::now();
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}

/// Fails with [`StoreError::UnknownSet`] if `set_num` is not in the `sets` table.
///
/// Tables that mention a set have a foreign key to `sets`: checking first
/// gives the user a clear message instead of "FOREIGN KEY constraint failed".
pub(crate) fn ensure_set_exists(conn: &Connection, set_num: &SetNum) -> Result<(), StoreError> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM sets WHERE set_num = ?1",
            [set_num.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    match found {
        Some(_) => Ok(()),
        None => Err(StoreError::UnknownSet(set_num.to_string())),
    }
}

/// Reads a `set_num` column as a [`SetNum`].
pub(crate) fn set_num_column(row: &Row<'_>, index: usize) -> rusqlite::Result<SetNum> {
    let text: String = row.get(index)?;
    SetNum::parse(&text).map_err(|e| conversion_error(index, e))
}

/// Reads a `currency` column as a [`CurrencyCode`].
pub(crate) fn currency_column(row: &Row<'_>, index: usize) -> rusqlite::Result<CurrencyCode> {
    let text: String = row.get(index)?;
    CurrencyCode::parse(&text).map_err(|e| conversion_error(index, e))
}

/// Wraps a core validation error as the error `rusqlite` expects when a
/// column holds text that is not a valid domain value (corrupted data).
fn conversion_error(index: usize, err: brickstreet_core::CoreError) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(err))
}

/// Helpers for unit tests of the repository modules.
#[cfg(test)]
pub(crate) mod test_support {
    use rusqlite::Connection;

    /// An in-memory database with the full schema and foreign keys on.
    ///
    /// Not encrypted (no key is given): enough to test queries, and fast.
    pub(crate) fn test_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        crate::migrations::run(&mut conn).unwrap();
        conn
    }

    /// Adds a minimal row to the catalog so other tables can reference it.
    pub(crate) fn insert_set(conn: &Connection, set_num: &str, name: &str) {
        conn.execute(
            "INSERT INTO sets (set_num, name, updated_at) VALUES (?1, ?2, '2026-12-20T00:00:00Z')",
            [set_num, name],
        )
        .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_has_no_fractional_seconds() {
        let text = now_utc().to_string();
        assert!(text.ends_with('Z') && !text.contains('.'), "{text}");
    }

    #[test]
    fn unknown_set_is_reported_clearly() {
        let conn = test_support::test_conn();
        let set = SetNum::parse("75192").unwrap();
        assert!(matches!(
            ensure_set_exists(&conn, &set),
            Err(StoreError::UnknownSet(_))
        ));
        test_support::insert_set(&conn, "75192-1", "Millennium Falcon");
        ensure_set_exists(&conn, &set).unwrap();
    }
}
