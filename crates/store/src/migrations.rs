//! A tiny versioned migration runner.
//!
//! SQLite keeps a free integer in the file header called `user_version`
//! (0 for a new database). We use it as the schema version:
//!
//! - `MIGRATIONS[0]` upgrades version 0 to 1, `MIGRATIONS[1]` 1 to 2, etc.
//! - On open, we run every migration above the current version, each one in
//!   its own transaction together with the `user_version` bump. If a
//!   migration fails, nothing of it is kept and the version does not move.
//! - Running it twice does nothing the second time (idempotent).
//!
//! To change the schema: add a new `.sql` file and append it to `MIGRATIONS`
//! with the next version number. Never edit a migration that has been released.
//!
//! Reserved numbers for sprint 1 (agents work in parallel, so each one owns a
//! number and a file; a test below checks that versions are 1, 2, 3... with
//! no gap, so 0003 can only land once 0002 exists):
//!
//! - `0002_collector.sql` — collector agent: sales dedup index, `skipped`
//!   status + `detail` in `collection_runs`, `exchange_rates`, `external_ids`,
//!   `collector_state`.
//! - `0003_...`           — next free number (catalog agent, if it needs one).

use rusqlite::Connection;

use crate::error::StoreError;

/// All migrations, in order: `(version, sql)`. The schema version is the
/// number of migrations applied, so versions must be 1, 2, 3... (checked by
/// the `versions_are_consecutive` test).
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("migrations/0001_initial.sql")),
    (2, include_str!("migrations/0002_collector.sql")),
    (3, include_str!("migrations/0003_set_dates.sql")),
];

/// The schema version this build of BrickStreet expects.
pub const LATEST_VERSION: i64 = MIGRATIONS.len() as i64;

/// Reads the current schema version from the database header.
pub fn current_version(conn: &Connection) -> Result<i64, StoreError> {
    Ok(conn.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

/// Brings the database schema up to [`LATEST_VERSION`].
pub fn run(conn: &mut Connection) -> Result<(), StoreError> {
    let current = current_version(conn)?;
    if current > LATEST_VERSION {
        // Opening a newer database with an older app could corrupt it.
        return Err(StoreError::SchemaTooNew {
            found: current,
            supported: LATEST_VERSION,
        });
    }

    for &(version, sql) in MIGRATIONS {
        if version <= current {
            continue; // already applied
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_consecutive() {
        for (index, (version, _)) in MIGRATIONS.iter().enumerate() {
            assert_eq!(
                *version,
                index as i64 + 1,
                "migration versions must be 1, 2, 3..."
            );
        }
    }

    #[test]
    fn running_twice_is_a_no_op() {
        // An in-memory, unencrypted connection is enough to test the runner itself.
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn).unwrap();
        assert_eq!(current_version(&conn).unwrap(), LATEST_VERSION);
        run(&mut conn).unwrap();
        assert_eq!(current_version(&conn).unwrap(), LATEST_VERSION);
    }
}
