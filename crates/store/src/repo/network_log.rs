//! Activity journal: the `network_log` table (PRD principle 1) and the
//! `collection_runs` table (one row per collector run and source).
//!
//! The network log proves that nothing leaves the machine except calls to
//! the APIs the user configured. Rows come from the `NetworkEvent`s reported
//! by `brickstreet_sources`, whose paths are **already redacted**: never
//! store anything else from a request (no headers, no body, no full URL).
//!
//! `collection_runs` powers the "Data health" screen, `brickstreet schedule
//! status` and the catch-up step (when did the collector last succeed?).

use std::fmt;

use brickstreet_core::Source;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use crate::StoreError;

/// One outgoing request, as stored in `network_log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkEntry {
    pub at: Timestamp,
    /// e.g. `api.bricklink.com`
    pub host: String,
    /// e.g. `GET`
    pub method: String,
    /// Path and query with every secret replaced by `REDACTED`.
    pub path_redacted: String,
    /// HTTP status, or `None` if there was no answer (timeout, DNS...).
    pub status: Option<u16>,
    /// Why the request was made, e.g. `price snapshot`.
    pub purpose: String,
}

/// Appends one request to the journal.
pub fn record(conn: &Connection, entry: &NetworkEntry) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO network_log (at, host, method, path_redacted, status, purpose)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            whole_seconds(entry.at),
            entry.host,
            entry.method,
            entry.path_redacted,
            entry.status,
            entry.purpose
        ],
    )?;
    Ok(())
}

/// The `limit` most recent requests, newest first.
pub fn latest(conn: &Connection, limit: u32) -> Result<Vec<NetworkEntry>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT at, host, method, path_redacted, status, purpose
         FROM network_log ORDER BY at DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |row| {
        Ok(NetworkEntry {
            at: row.get(0)?,
            host: row.get(1)?,
            method: row.get(2)?,
            path_redacted: row.get(3)?,
            status: row.get(4)?,
            purpose: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Deletes requests older than `before`. Returns how many rows went away.
pub fn prune_before(conn: &Connection, before: Timestamp) -> Result<usize, StoreError> {
    Ok(conn.execute(
        "DELETE FROM network_log WHERE at < ?1",
        [whole_seconds(before)],
    )?)
}

/// How a collector run ended for one source (`collection_runs.status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    /// Every planned call succeeded (or there was nothing to do).
    Ok,
    /// Some data was collected, but calls failed or the budget ran out.
    Partial,
    /// Not run at all, e.g. no API key. The reason is in `detail`.
    Skipped,
    /// Nothing could be collected because of errors. Stored as `failed`.
    Failed,
}

impl RunOutcome {
    /// The text stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            RunOutcome::Ok => "ok",
            RunOutcome::Partial => "partial",
            RunOutcome::Skipped => "skipped",
            RunOutcome::Failed => "failed",
        }
    }
}

impl fmt::Display for RunOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One row of `collection_runs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionRun {
    pub source: Source,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    pub calls_used: u32,
    /// `running`, `ok`, `partial`, `skipped` or `failed`.
    pub status: String,
    /// Why it was skipped, or what went wrong.
    pub detail: Option<String>,
}

/// Records the start of a run for `source` (status `running`). Returns the
/// row id, to pass to [`finish_run`].
///
/// A row left in `running` means the process was killed mid-run.
pub fn start_run(
    conn: &Connection,
    source: Source,
    started_at: Timestamp,
) -> Result<i64, StoreError> {
    conn.execute(
        "INSERT INTO collection_runs (started_at, source, calls_used, status)
         VALUES (?1, ?2, 0, 'running')",
        params![whole_seconds(started_at), source.as_str()],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Records the end of a run started with [`start_run`].
pub fn finish_run(
    conn: &Connection,
    run_id: i64,
    finished_at: Timestamp,
    calls_used: u32,
    outcome: RunOutcome,
    detail: Option<&str>,
) -> Result<(), StoreError> {
    let updated = conn.execute(
        "UPDATE collection_runs
         SET finished_at = ?2, calls_used = ?3, status = ?4, detail = ?5
         WHERE id = ?1",
        params![
            run_id,
            whole_seconds(finished_at),
            calls_used,
            outcome.as_str(),
            detail
        ],
    )?;
    if updated == 0 {
        return Err(StoreError::InvalidInput(format!(
            "no collection run {run_id}"
        )));
    }
    Ok(())
}

/// The UTC day of the most recent run that collected something (`ok` or
/// `partial`), for any source, strictly before `before`. Used by the
/// catch-up step to find the days the collector missed.
pub fn last_success_day(conn: &Connection, before: Timestamp) -> Result<Option<Date>, StoreError> {
    let at: Option<Timestamp> = conn
        .query_row(
            "SELECT MAX(started_at) FROM collection_runs
             WHERE status IN ('ok', 'partial') AND started_at < ?1",
            [whole_seconds(before)],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    Ok(at.map(|at| TimeZone::UTC.to_datetime(at).date()))
}

/// The most recent run of each source, sorted by source identifier.
pub fn latest_runs(conn: &Connection) -> Result<Vec<CollectionRun>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT r.source, r.started_at, r.finished_at, r.calls_used, r.status, r.detail
         FROM collection_runs r
         WHERE r.id = (SELECT id FROM collection_runs
                       WHERE source = r.source
                       ORDER BY started_at DESC, id DESC LIMIT 1)
         ORDER BY r.source",
    )?;
    let rows = stmt.query_map([], run_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn run_from_row(row: &Row<'_>) -> rusqlite::Result<CollectionRun> {
    let source: String = row.get(0)?;
    let source = source
        .parse()
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(e)))?;
    Ok(CollectionRun {
        source,
        started_at: row.get(1)?,
        finished_at: row.get(2)?,
        calls_used: row.get(3)?,
        status: row.get(4)?,
        detail: row.get(5)?,
    })
}

/// Drops sub-second precision, to match the documented timestamp text.
fn whole_seconds(at: Timestamp) -> Timestamp {
    Timestamp::from_second(at.as_second()).unwrap_or(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::test_support::test_conn;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn network_entries_round_trip_newest_first() {
        let conn = test_conn();
        for (time, status) in [
            ("2026-12-19T09:00:00Z", Some(200)),
            ("2026-12-20T09:00:00Z", None),
        ] {
            record(
                &conn,
                &NetworkEntry {
                    at: at(time),
                    host: "api.bricklink.com".into(),
                    method: "GET".into(),
                    path_redacted: "/api/store/v1/items/SET/75192-1/price?guide_type=sold".into(),
                    status,
                    purpose: "price snapshot".into(),
                },
            )
            .unwrap();
        }
        let entries = latest(&conn, 10).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].status, None);
        assert_eq!(entries[1].status, Some(200));

        assert_eq!(prune_before(&conn, at("2026-12-20T00:00:00Z")).unwrap(), 1);
        assert_eq!(latest(&conn, 10).unwrap().len(), 1);
    }

    #[test]
    fn runs_track_outcome_and_last_success() {
        let conn = test_conn();
        let id = start_run(&conn, Source::BrickLink, at("2026-12-17T09:00:00Z")).unwrap();
        finish_run(
            &conn,
            id,
            at("2026-12-17T09:01:00Z"),
            8,
            RunOutcome::Partial,
            Some("budget"),
        )
        .unwrap();
        let id = start_run(&conn, Source::BrickOwl, at("2026-12-19T09:00:00Z")).unwrap();
        finish_run(
            &conn,
            id,
            at("2026-12-19T09:00:01Z"),
            0,
            RunOutcome::Skipped,
            Some("no key"),
        )
        .unwrap();

        // The skipped run does not count as a success.
        assert_eq!(
            last_success_day(&conn, at("2026-12-20T09:00:00Z")).unwrap(),
            Some(jiff::civil::date(2026, 12, 17))
        );
        assert_eq!(
            last_success_day(&conn, at("2026-12-17T08:00:00Z")).unwrap(),
            None
        );

        let runs = latest_runs(&conn).unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].source, Source::BrickLink);
        assert_eq!(runs[0].status, "partial");
        assert_eq!(runs[0].calls_used, 8);
        assert_eq!(runs[1].status, "skipped");
        assert_eq!(runs[1].detail.as_deref(), Some("no key"));
    }

    #[test]
    fn finishing_an_unknown_run_fails() {
        let conn = test_conn();
        assert!(
            finish_run(
                &conn,
                42,
                at("2026-12-20T09:00:00Z"),
                0,
                RunOutcome::Ok,
                None
            )
            .is_err()
        );
    }
}
