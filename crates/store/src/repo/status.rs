//! Data health repository: what `brickstreet status` and the "Data health"
//! screen show.
//!
//! Everything here is **read-only**: [`summary`] runs a handful of `SELECT`s
//! and returns plain structs. It answers three questions:
//!
//! - **How much data?** Sets in the catalog, snapshots and sales per watched set.
//! - **How fresh?** Date of the latest snapshot per watched set, and the last
//!   collector run per source (`collection_runs`).
//! - **Any holes?** Days without a snapshot in the last 30 days (the "gaps"
//!   the collector's catch-up step tries to fill), and how many requests went
//!   to each host in the last 24 hours (`network_log`).
//!
//! ```no_run
//! use brickstreet_store::repo::{now_utc, status};
//! # fn demo(db: &brickstreet_store::Database) -> Result<(), brickstreet_store::StoreError> {
//! let report = status::summary(db.connection(), now_utc())?;
//! println!("{} sets in the catalog", report.catalog_sets);
//! # Ok(())
//! # }
//! ```

use std::fmt;

use brickstreet_core::{SetNum, Source};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};
use rusqlite::types::Type;
use rusqlite::{Connection, Row, params};
use serde::Serialize;

use super::set_num_column;
use crate::StoreError;

/// How many days [`WatchedSetHealth::missing_days`] looks back (today included).
pub const GAP_WINDOW_DAYS: i64 = 30;

/// Everything `brickstreet status` shows about the local data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataStatus {
    /// Number of rows in the `sets` table (the local catalog).
    pub catalog_sets: i64,
    /// One entry per watched set, sorted by set number.
    pub watched: Vec<WatchedSetHealth>,
    /// The latest collector run of each source, sorted by source.
    pub last_runs: Vec<RunSummary>,
    /// Requests per host in the 24 hours before `now`, busiest host first.
    pub network_last_24h: Vec<HostCount>,
}

/// Freshness of the data of one watched set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedSetHealth {
    pub set_num: SetNum,
    /// Name of the set, from the catalog.
    pub set_name: String,
    /// Number of price snapshots (all sources, conditions and kinds).
    pub snapshots: i64,
    /// Number of individual dated sales.
    pub sales: i64,
    /// Market day described by the most recent snapshot, if there is one.
    pub last_snapshot: Option<Date>,
    /// Days checked for gaps: the last [`GAP_WINDOW_DAYS`] days, but never
    /// before the day the set was added to the watchlist (the collector could
    /// not know about it earlier, so those days are not "missing").
    pub window_days: i64,
    /// Days of that window without any snapshot (today included: before the
    /// daily run, today counts as missing).
    pub missing_days: i64,
}

/// The state of a collector run, as stored in `collection_runs.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RunStatus {
    /// Started and not finished (or the process was killed).
    Running,
    /// Every planned call succeeded.
    Ok,
    /// Some calls failed or the daily budget ran out.
    Partial,
    /// Deliberately not run (no API key, nothing to do...). See `detail`.
    Skipped,
    /// Nothing useful was collected.
    Failed,
}

impl RunStatus {
    /// The text stored in the database: `"running"`, `"ok"`...
    pub fn as_str(self) -> &'static str {
        match self {
            RunStatus::Running => "running",
            RunStatus::Ok => "ok",
            RunStatus::Partial => "partial",
            RunStatus::Skipped => "skipped",
            RunStatus::Failed => "failed",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "running" => Some(RunStatus::Running),
            "ok" => Some(RunStatus::Ok),
            "partial" => Some(RunStatus::Partial),
            "skipped" => Some(RunStatus::Skipped),
            "failed" => Some(RunStatus::Failed),
            _ => None,
        }
    }
}

impl fmt::Display for RunStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The latest row of `collection_runs` for one source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub source: Source,
    pub status: RunStatus,
    pub started_at: Timestamp,
    /// `None` while the run is in progress (or if it crashed).
    pub finished_at: Option<Timestamp>,
    /// API calls spent by that run (counted against the daily budget).
    pub calls_used: i64,
    /// Why the run was skipped or what failed, written for people.
    pub detail: Option<String>,
}

/// Number of requests sent to one host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostCount {
    pub host: String,
    pub requests: i64,
}

/// Reads the whole data health report.
///
/// `now` is a parameter (instead of reading the clock here) so tests can pin
/// it. "Today" is the UTC day of `now`, like the `observed_at` dates.
pub fn summary(conn: &Connection, now: Timestamp) -> Result<DataStatus, StoreError> {
    let catalog_sets = conn.query_row("SELECT COUNT(*) FROM sets", [], |row| row.get(0))?;
    Ok(DataStatus {
        catalog_sets,
        watched: watched_sets(conn, utc_date(now))?,
        last_runs: last_runs(conn)?,
        network_last_24h: network_last_24h(conn, now)?,
    })
}

/// Health of every watched set.
fn watched_sets(conn: &Connection, today: Date) -> Result<Vec<WatchedSetHealth>, StoreError> {
    // Sub-queries keep one row per watched set (a JOIN on both snapshots and
    // sales would multiply the counts).
    let mut stmt = conn.prepare(
        "SELECT w.set_num, s.name, w.created_at,
                (SELECT COUNT(*) FROM price_snapshots p WHERE p.set_num = w.set_num),
                (SELECT COUNT(*) FROM sales x WHERE x.set_num = w.set_num),
                (SELECT MAX(p.observed_at) FROM price_snapshots p WHERE p.set_num = w.set_num)
         FROM watchlist w
         JOIN sets s ON s.set_num = w.set_num
         ORDER BY w.set_num",
    )?;
    let rows = stmt.query_map([], |row| {
        let created_at: Timestamp = row.get(2)?;
        Ok((
            set_num_column(row, 0)?,
            row.get::<_, String>(1)?,
            created_at,
            row.get::<_, i64>(3)?,
            row.get::<_, i64>(4)?,
            row.get::<_, Option<Date>>(5)?,
        ))
    })?;

    let mut result = Vec::new();
    for row in rows {
        let (set_num, set_name, created_at, snapshots, sales, last_snapshot) = row?;

        // The window starts 29 days before today (30 days with today), or on
        // the day the set was added, whichever is later.
        let window_start = today
            .checked_sub((GAP_WINDOW_DAYS - 1).days())
            .map_err(|e| StoreError::InvalidInput(format!("date out of range: {e}")))?
            .max(utc_date(created_at));
        let window_days = if window_start > today {
            0 // added "in the future" (clock changed): nothing to check
        } else {
            i64::from(window_start.until(today).map_or(0, |span| span.get_days())) + 1
        };

        let days_with_data: i64 = conn.query_row(
            "SELECT COUNT(DISTINCT observed_at) FROM price_snapshots
             WHERE set_num = ?1 AND observed_at BETWEEN ?2 AND ?3",
            params![set_num.as_str(), window_start, today],
            |row| row.get(0),
        )?;

        result.push(WatchedSetHealth {
            set_num,
            set_name,
            snapshots,
            sales,
            last_snapshot,
            window_days,
            missing_days: (window_days - days_with_data).max(0),
        });
    }
    Ok(result)
}

/// The most recent run of each source.
fn last_runs(conn: &Connection) -> Result<Vec<RunSummary>, StoreError> {
    // For each source, keep the row with the latest `started_at` (the id
    // breaks ties: it grows with each insert).
    let mut stmt = conn.prepare(
        "SELECT r.source, r.status, r.started_at, r.finished_at, r.calls_used, r.detail
         FROM collection_runs r
         WHERE r.id = (SELECT id FROM collection_runs
                       WHERE source = r.source
                       ORDER BY started_at DESC, id DESC LIMIT 1)
         ORDER BY r.source",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(RunSummary {
            source: source_column(row, 0)?,
            status: status_column(row, 1)?,
            started_at: row.get(2)?,
            finished_at: row.get(3)?,
            calls_used: row.get(4)?,
            detail: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Requests per host since `now - 24 h`.
fn network_last_24h(conn: &Connection, now: Timestamp) -> Result<Vec<HostCount>, StoreError> {
    let since = now
        .checked_sub(SignedDuration::from_hours(24))
        .map_err(|e| StoreError::InvalidInput(format!("time out of range: {e}")))?;
    // Timestamps are stored as '2026-12-20T08:30:00Z' text, which sorts like
    // time. Format `since` the same way (no fractional seconds) to compare.
    let since = Timestamp::from_second(since.as_second()).unwrap_or(since);
    let mut stmt = conn.prepare(
        "SELECT host, COUNT(*) FROM network_log
         WHERE at >= ?1
         GROUP BY host
         ORDER BY COUNT(*) DESC, host",
    )?;
    let rows = stmt.query_map([since.to_string()], |row| {
        Ok(HostCount {
            host: row.get(0)?,
            requests: row.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The calendar day of a timestamp, in UTC.
fn utc_date(at: Timestamp) -> Date {
    TimeZone::UTC.to_datetime(at).date()
}

/// Reads a `source` column as a [`Source`].
fn source_column(row: &Row<'_>, index: usize) -> rusqlite::Result<Source> {
    let text: String = row.get(index)?;
    text.parse()
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(e)))
}

/// Reads a `collection_runs.status` column as a [`RunStatus`].
fn status_column(row: &Row<'_>, index: usize) -> rusqlite::Result<RunStatus> {
    let text: String = row.get(index)?;
    // The schema's CHECK constraint only allows the known values.
    RunStatus::parse(&text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            Type::Text,
            format!("unknown run status {text:?}").into(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::test_support::{insert_set, test_conn};

    /// A fixed "now": 2026-12-20 at noon UTC.
    fn now() -> Timestamp {
        "2026-12-20T12:00:00Z".parse().unwrap()
    }

    fn watch(conn: &Connection, set_num: &str, created_at: &str) {
        conn.execute(
            "INSERT INTO watchlist (set_num, currency, created_at) VALUES (?1, 'EUR', ?2)",
            [set_num, created_at],
        )
        .unwrap();
    }

    fn snapshot(conn: &Connection, set_num: &str, kind: &str, day: &str) {
        conn.execute(
            "INSERT INTO price_snapshots
                 (set_num, source, condition, kind, currency, avg_minor, sample_size,
                  observed_at, collected_at)
             VALUES (?1, 'bricklink', 'N', ?2, 'EUR', 50000, 3, ?3, '2026-12-20T08:00:00Z')",
            [set_num, kind, day],
        )
        .unwrap();
    }

    #[test]
    fn empty_database() {
        let conn = test_conn();
        let report = summary(&conn, now()).unwrap();
        assert_eq!(
            report,
            DataStatus {
                catalog_sets: 0,
                watched: vec![],
                last_runs: vec![],
                network_last_24h: vec![],
            }
        );
    }

    #[test]
    fn counts_freshness_and_gaps_of_watched_sets() {
        let conn = test_conn();
        insert_set(&conn, "75192-1", "Millennium Falcon");
        insert_set(&conn, "10294-1", "Titanic");
        insert_set(&conn, "21330-1", "Home Alone"); // in the catalog, not watched

        // Watched for a long time: the full 30-day window applies.
        watch(&conn, "75192-1", "2026-01-01T00:00:00Z");
        // Two snapshots on the same day count as one day with data.
        snapshot(&conn, "75192-1", "sold", "2026-12-19");
        snapshot(&conn, "75192-1", "stock", "2026-12-19");
        snapshot(&conn, "75192-1", "sold", "2026-12-18");
        // Outside the window: counted in `snapshots`, not as a day with data.
        snapshot(&conn, "75192-1", "sold", "2026-10-01");
        conn.execute(
            "INSERT INTO sales (set_num, source, condition, unit_price_minor, currency,
                                quantity, date_ordered, collected_at)
             VALUES ('75192-1', 'bricklink', 'N', 70000, 'EUR', 1, '2026-12-01',
                     '2026-12-20T08:00:00Z')",
            [],
        )
        .unwrap();

        // Watched since three days ago: the window is 18, 19 and 20 December.
        watch(&conn, "10294-1", "2026-12-18T09:00:00Z");

        let report = summary(&conn, now()).unwrap();
        assert_eq!(report.catalog_sets, 3);
        assert_eq!(report.watched.len(), 2);

        let titanic = &report.watched[0];
        assert_eq!(titanic.set_num.as_str(), "10294-1");
        assert_eq!(titanic.set_name, "Titanic");
        assert_eq!((titanic.snapshots, titanic.sales), (0, 0));
        assert_eq!(titanic.last_snapshot, None);
        assert_eq!((titanic.window_days, titanic.missing_days), (3, 3));

        let falcon = &report.watched[1];
        assert_eq!(falcon.set_num.as_str(), "75192-1");
        assert_eq!((falcon.snapshots, falcon.sales), (4, 1));
        assert_eq!(falcon.last_snapshot, Some(jiff::civil::date(2026, 12, 19)));
        // 30 days, two of them with data.
        assert_eq!((falcon.window_days, falcon.missing_days), (30, 28));
    }

    #[test]
    fn last_run_per_source_and_recent_network_requests() {
        let conn = test_conn();
        conn.execute_batch(
            "INSERT INTO collection_runs (started_at, finished_at, source, calls_used, status) VALUES
                ('2026-12-18T08:00:00Z', '2026-12-18T08:05:00Z', 'bricklink', 40, 'ok'),
                ('2026-12-19T08:00:00Z', '2026-12-19T08:03:00Z', 'bricklink', 12, 'partial'),
                ('2026-12-20T08:00:00Z', NULL, 'brickowl', 3, 'running');
             INSERT INTO collection_runs (started_at, finished_at, source, calls_used, status, detail)
             VALUES ('2026-12-20T08:00:00Z', '2026-12-20T08:00:00Z', 'brickset', 0, 'skipped',
                     'no Brickset API key');
             INSERT INTO network_log (at, host, method, path_redacted, status, purpose) VALUES
                ('2026-12-20T08:00:00Z', 'api.bricklink.com', 'GET', '/a', 200, 'test'),
                ('2026-12-20T08:01:00Z', 'api.bricklink.com', 'GET', '/b', 200, 'test'),
                ('2026-12-20T08:02:00Z', 'api.brickowl.com', 'GET', '/c', 200, 'test'),
                ('2026-12-19T11:59:59Z', 'brickset.com', 'GET', '/d', 200, 'too old');",
        )
        .unwrap();

        let report = summary(&conn, now()).unwrap();

        assert_eq!(report.last_runs.len(), 3);
        let bricklink = &report.last_runs[0];
        assert_eq!(bricklink.source, Source::BrickLink);
        assert_eq!(bricklink.status, RunStatus::Partial);
        assert_eq!(bricklink.calls_used, 12);
        assert_eq!(
            bricklink.finished_at,
            Some("2026-12-19T08:03:00Z".parse().unwrap())
        );
        assert_eq!(bricklink.detail, None);
        let brickowl = &report.last_runs[1];
        assert_eq!(brickowl.source, Source::BrickOwl);
        assert_eq!(brickowl.status, RunStatus::Running);
        assert_eq!(brickowl.finished_at, None);
        let brickset = &report.last_runs[2];
        assert_eq!(brickset.status, RunStatus::Skipped);
        assert_eq!(brickset.detail.as_deref(), Some("no Brickset API key"));

        assert_eq!(
            report.network_last_24h,
            vec![
                HostCount {
                    host: "api.bricklink.com".into(),
                    requests: 2
                },
                HostCount {
                    host: "api.brickowl.com".into(),
                    requests: 1
                },
            ]
        );
    }
}
