//! Catalog repository: the `sets` table, and the bookkeeping of catalog syncs.
//!
//! - [`upsert_sets`]: write thousands of sets from the Rebrickable dump in one
//!   transaction.
//! - [`search`], [`get`], [`count`]: read the catalog for `brickstreet search`
//!   and the app.
//! - [`start_sync`], [`finish_sync`], [`last_sync`]: one row of
//!   `collection_runs` (source `rebrickable`) per catalog sync, so the CLI can
//!   download at most once a day.
//!
//! The theme is stored as text in `sets.theme`, already resolved from the
//! Rebrickable theme id to a readable path such as
//! `"Star Wars > Ultimate Collector Series"`.

use brickstreet_core::{SetNum, Source};
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::StoreError;
use crate::repo::{now_utc, set_num_column};
use serde::Serialize;

/// One set of the catalog, as written by a sync and read by searches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSet {
    pub set_num: SetNum,
    pub name: String,
    pub year: Option<i32>,
    /// Readable theme path, e.g. `"Star Wars > Ultimate Collector Series"`.
    pub theme: Option<String>,
    pub pieces: Option<u32>,
    pub image_url: Option<String>,
}

/// What [`upsert_sets`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UpsertStats {
    /// Sets that were not in the catalog.
    pub inserted: u64,
    /// Sets whose name, year, theme, pieces or image changed.
    pub updated: u64,
    /// Sets already up to date (left untouched, `updated_at` included).
    pub unchanged: u64,
}

impl UpsertStats {
    /// Every set seen, whatever happened to it.
    pub fn total(&self) -> u64 {
        self.inserted + self.updated + self.unchanged
    }
}

/// The insert-or-update statement.
///
/// `ON CONFLICT ... DO UPDATE ... WHERE` only rewrites a row when something
/// changed (`IS NOT` also compares NULLs correctly). So an unchanged row keeps
/// its `updated_at`, and SQLite reports 0 changed rows for it, which is how we
/// count unchanged sets. `minifigs` is not in the Rebrickable dump, so it is
/// left alone (another source may fill it).
const UPSERT_SQL: &str = "
    INSERT INTO sets (set_num, name, year, theme, pieces, image_url, updated_at)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
    ON CONFLICT (set_num) DO UPDATE SET
        name = excluded.name,
        year = excluded.year,
        theme = excluded.theme,
        pieces = excluded.pieces,
        image_url = excluded.image_url,
        updated_at = excluded.updated_at
    WHERE sets.name IS NOT excluded.name
       OR sets.year IS NOT excluded.year
       OR sets.theme IS NOT excluded.theme
       OR sets.pieces IS NOT excluded.pieces
       OR sets.image_url IS NOT excluded.image_url";

/// Inserts new sets and updates changed ones, all in one transaction.
///
/// One transaction for the whole batch matters for speed: without it, SQLite
/// would sync the file to disk after every one of the ~30 000 rows. The
/// statement is prepared once and reused for each row.
///
/// If `conn` is already inside a transaction (the caller passed a
/// `Transaction`), the rows simply join it; otherwise this function opens and
/// commits its own. Either way, an error leaves the catalog as it was.
pub fn upsert_sets<I>(conn: &Connection, sets: I) -> Result<UpsertStats, StoreError>
where
    I: IntoIterator<Item = CatalogSet>,
{
    // `unchecked_transaction` works on a shared `&Connection`. "Unchecked"
    // means Rust cannot prove no other transaction is open, so we check
    // `is_autocommit` (true = no transaction in progress) ourselves.
    let own_tx = if conn.is_autocommit() {
        Some(conn.unchecked_transaction()?)
    } else {
        None
    };

    let before = count(conn)?;
    let now = now_utc();
    let mut seen: u64 = 0;
    let mut changed: u64 = 0;
    {
        let mut statement = conn.prepare_cached(UPSERT_SQL)?;
        for set in sets {
            changed += statement.execute(params![
                set.set_num.as_str(),
                set.name,
                set.year,
                set.theme,
                set.pieces,
                set.image_url,
                now,
            ])? as u64;
            seen += 1;
        }
    }
    let after = count(conn)?;

    if let Some(tx) = own_tx {
        tx.commit()?;
    }

    // Every changed row is either new or updated; the number of new rows is
    // how much the table grew.
    let inserted = after.saturating_sub(before);
    let updated = changed.saturating_sub(inserted);
    Ok(UpsertStats {
        inserted,
        updated,
        unchanged: seen.saturating_sub(changed),
    })
}

/// Number of sets in the catalog.
pub fn count(conn: &Connection) -> Result<u64, StoreError> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM sets", [], |row| row.get(0))?;
    Ok(n.max(0) as u64)
}

/// One set by number, or `None` if it is not in the catalog.
pub fn get(conn: &Connection, set_num: &SetNum) -> Result<Option<CatalogSet>, StoreError> {
    let set = conn
        .query_row(
            "SELECT set_num, name, year, theme, pieces, image_url FROM sets WHERE set_num = ?1",
            [set_num.as_str()],
            read_set,
        )
        .optional()?;
    Ok(set)
}

/// Finds sets by number or by name, best matches first.
///
/// - A query that looks like a set number (`75192`, `75192-1`, `7519`)
///   matches set numbers that start with it. `75192` also matches `75192-1`
///   exactly, which always comes first.
/// - Otherwise (and in addition), every word of the query must appear in the
///   name, ignoring case: `millennium falcon` finds "Millennium Falcon".
///
/// After the exact match, results are sorted newest year first, then by
/// set number. An empty query returns nothing.
pub fn search(conn: &Connection, query: &str, limit: usize) -> Result<Vec<CatalogSet>, StoreError> {
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }

    // "75192" -> exact "75192-1". Only for a single word: "75192 falcon" is a
    // name search.
    let exact = match words.as_slice() {
        [single] => SetNum::parse(single).ok(),
        _ => None,
    };

    // Build "name LIKE ?2 AND name LIKE ?3 ..." with one parameter per word.
    // `LIKE` ignores case for ASCII letters. Wildcards typed by the user (`%`,
    // `_`) are escaped so they match themselves.
    let mut values: Vec<String> = Vec::with_capacity(words.len() + 2);
    values.push(exact.as_ref().map_or(String::new(), |s| s.to_string())); // ?1
    values.push(match exact {
        Some(_) => format!("{}%", escape_like(words[0])), // ?2: number prefix
        None => String::new(),
    });
    let mut name_conditions = Vec::with_capacity(words.len());
    for word in &words {
        values.push(format!("%{}%", escape_like(word)));
        name_conditions.push(format!("name LIKE ?{} ESCAPE '\\'", values.len()));
    }

    // `limit` is a `usize`, so writing it into the SQL text cannot inject anything.
    let sql = format!(
        "SELECT set_num, name, year, theme, pieces, image_url FROM sets
         WHERE set_num = ?1
            OR (?2 <> '' AND set_num LIKE ?2 ESCAPE '\\')
            OR ({names})
         ORDER BY set_num = ?1 DESC, year IS NULL, year DESC, set_num
         LIMIT {limit}",
        names = name_conditions.join(" AND "),
    );
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map(rusqlite::params_from_iter(values.iter()), read_set)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// Escapes `\`, `%` and `_` for a `LIKE ... ESCAPE '\'` pattern.
fn escape_like(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Reads one row of `SELECT set_num, name, year, theme, pieces, image_url`.
fn read_set(row: &Row<'_>) -> rusqlite::Result<CatalogSet> {
    Ok(CatalogSet {
        set_num: set_num_column(row, 0)?,
        name: row.get(1)?,
        year: row.get(2)?,
        theme: row.get(3)?,
        pieces: row.get(4)?,
        image_url: row.get(5)?,
    })
}

/// How a catalog sync ended, as stored in `collection_runs.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncOutcome {
    /// Downloaded and saved (or the server said nothing changed).
    Ok,
    /// Download or save failed; the catalog was left as it was.
    Failed,
}

impl SyncOutcome {
    fn as_str(self) -> &'static str {
        match self {
            SyncOutcome::Ok => "ok",
            SyncOutcome::Failed => "failed",
        }
    }
}

/// The `source` written in `collection_runs` for catalog syncs.
const SYNC_SOURCE: Source = Source::Rebrickable;

/// Records the start of a catalog sync (status `running`). Returns the row id
/// to pass to [`finish_sync`].
///
/// Writing the row *before* downloading means a crash leaves a visible
/// `running` row instead of nothing.
pub fn start_sync(conn: &Connection) -> Result<i64, StoreError> {
    conn.execute(
        "INSERT INTO collection_runs (started_at, source, status) VALUES (?1, ?2, 'running')",
        params![now_utc(), SYNC_SOURCE.as_str()],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Records the end of the sync started with [`start_sync`].
///
/// `requests` is the number of HTTP requests sent (stored in `calls_used`).
pub fn finish_sync(
    conn: &Connection,
    run_id: i64,
    outcome: SyncOutcome,
    requests: u32,
) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE collection_runs SET finished_at = ?1, status = ?2, calls_used = ?3 WHERE id = ?4",
        params![now_utc(), outcome.as_str(), requests, run_id],
    )?;
    Ok(())
}

/// When the last *successful* catalog sync finished, if there was one.
///
/// Failed or unfinished runs are ignored: after a failure, the next
/// `catalog sync` must try again instead of waiting a day.
pub fn last_sync(conn: &Connection) -> Result<Option<Timestamp>, StoreError> {
    let time = conn
        .query_row(
            "SELECT finished_at FROM collection_runs
             WHERE source = ?1 AND status = 'ok' AND finished_at IS NOT NULL
             ORDER BY finished_at DESC LIMIT 1",
            [SYNC_SOURCE.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    Ok(time)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::test_support::test_conn;

    fn set(num: &str, name: &str, year: i32) -> CatalogSet {
        CatalogSet {
            set_num: SetNum::parse(num).unwrap(),
            name: name.into(),
            year: Some(year),
            theme: Some("Star Wars".into()),
            pieces: Some(100),
            image_url: None,
        }
    }

    #[test]
    fn escape_like_escapes_wildcards() {
        assert_eq!(escape_like(r"50%_off\"), r"50\%\_off\\");
    }

    #[test]
    fn upsert_joins_an_open_transaction() {
        let mut conn = test_conn();
        let tx = conn.transaction().unwrap();
        upsert_sets(&tx, [set("1-1", "A", 2000)]).unwrap();
        tx.rollback().unwrap();
        assert_eq!(count(&conn).unwrap(), 0);
    }

    #[test]
    fn empty_query_finds_nothing() {
        let conn = test_conn();
        upsert_sets(&conn, [set("1-1", "A", 2000)]).unwrap();
        assert!(search(&conn, "   ", 10).unwrap().is_empty());
    }
}
