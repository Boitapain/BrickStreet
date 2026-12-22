//! Browsing the catalog with filters, and following many sets at once.
//!
//! [`catalog::search`](super::catalog::search) answers "find this set". This
//! module answers "show me sets like these" and "follow all of them":
//!
//! - [`themes`]: every top-level theme ("Star Wars", "Technic"...) with how
//!   many sets it has and how many are followed;
//! - [`browse`]: one page of sets matching a [`CatalogFilter`], with the total;
//! - [`watch_matching`] / [`unwatch_matching`]: follow or stop following every
//!   set matching a filter, in one SQL statement.
//!
//! Following is capped at [`MAX_WATCHED`] sets so that the daily collection
//! can still visit every followed set within the sources' daily quotas.

use brickstreet_core::CurrencyCode;
use rusqlite::Connection;
use rusqlite::types::Value;
use serde::{Deserialize, Serialize};

use super::catalog::CatalogSet;
use super::{now_utc, set_num_column};
use crate::StoreError;

/// Most sets the watchlist may hold.
///
/// Brick Owl allows 8,000 price-history calls a day and the collector keeps
/// 85 % of them for the watchlist (about 6,800): 5,000 leaves room for the
/// one-time id lookups and for retries, so every followed set gets its price
/// every day. Above that, some sets would silently miss days.
pub const MAX_WATCHED: u64 = 5_000;

/// Which sets to show or follow. Every field is optional; an empty filter
/// matches the whole catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogFilter {
    /// Words that must all appear in the name or the theme, or the start of
    /// a set number.
    pub query: Option<String>,
    /// A top-level theme such as "Star Wars": matches its sub-themes too.
    pub theme: Option<String>,
    /// First year, included.
    pub year_from: Option<i32>,
    /// Last year, included.
    pub year_to: Option<i32>,
    /// Hides books, gear and other products with fewer pieces than this.
    pub min_pieces: Option<u32>,
    /// Only followed sets.
    pub watched_only: bool,
}

/// One top-level theme of the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeCount {
    pub theme: String,
    pub sets: u64,
    pub watched: u64,
    pub first_year: Option<i32>,
    pub last_year: Option<i32>,
}

/// One set in a browse page, with whether it is followed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseItem {
    #[serde(flatten)]
    pub set: CatalogSet,
    pub watched: bool,
}

/// One page of results, and how many sets match in total.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowsePage {
    pub total: u64,
    pub items: Vec<BrowseItem>,
}

/// What a bulk follow or unfollow did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkOutcome {
    /// Sets matching the filter.
    pub matched: u64,
    /// Sets whose state changed (newly followed, or no longer followed).
    pub changed: u64,
    /// Sets followed after the operation, in the whole watchlist.
    pub watched_total: u64,
}

/// The top-level part of `sets.theme`: "Star Wars > UCS" -> "Star Wars".
const TOP_THEME: &str = "CASE WHEN instr(s.theme, ' > ') > 0 THEN substr(s.theme, 1, instr(s.theme, ' > ') - 1) ELSE s.theme END";

/// Every top-level theme, the biggest first.
pub fn themes(conn: &Connection) -> Result<Vec<ThemeCount>, StoreError> {
    let sql = format!(
        "SELECT {TOP_THEME} AS top, COUNT(*), COUNT(w.set_num), MIN(s.year), MAX(s.year)
         FROM sets s LEFT JOIN watchlist w ON w.set_num = s.set_num
         WHERE s.theme IS NOT NULL AND s.theme <> ''
         GROUP BY top
         ORDER BY COUNT(*) DESC, top"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok(ThemeCount {
            theme: row.get(0)?,
            sets: row.get::<_, i64>(1)?.max(0) as u64,
            watched: row.get::<_, i64>(2)?.max(0) as u64,
            first_year: row.get(3)?,
            last_year: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// Every sub-theme, as "Top > Sub" (deeper levels are counted in their
/// second level), grouped by top-level theme and biggest first inside it.
///
/// Some well-known ranges are only sub-themes: the Botanical Collection is
/// "Icons > Botanical Collection" in the Rebrickable catalog.
pub fn sub_themes(conn: &Connection) -> Result<Vec<ThemeCount>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT s.theme, COUNT(*), COUNT(w.set_num), MIN(s.year), MAX(s.year)
         FROM sets s LEFT JOIN watchlist w ON w.set_num = s.set_num
         WHERE instr(s.theme, ' > ') > 0
         GROUP BY s.theme",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ThemeCount {
            theme: row.get(0)?,
            sets: row.get::<_, i64>(1)?.max(0) as u64,
            watched: row.get::<_, i64>(2)?.max(0) as u64,
            first_year: row.get(3)?,
            last_year: row.get(4)?,
        })
    })?;

    // Folding "A > B > C" into "A > B" is easier to read in Rust than in SQL.
    let mut merged: std::collections::BTreeMap<String, ThemeCount> = Default::default();
    for row in rows {
        let row = row?;
        let key: String = row
            .theme
            .split(" > ")
            .take(2)
            .collect::<Vec<_>>()
            .join(" > ");
        let entry = merged.entry(key.clone()).or_insert(ThemeCount {
            theme: key,
            sets: 0,
            watched: 0,
            first_year: None,
            last_year: None,
        });
        entry.sets += row.sets;
        entry.watched += row.watched;
        entry.first_year = min_year(entry.first_year, row.first_year);
        entry.last_year = entry.last_year.max(row.last_year);
    }
    let mut list: Vec<ThemeCount> = merged.into_values().collect();
    list.sort_by(|a, b| {
        let top = |t: &ThemeCount| t.theme.split(" > ").next().unwrap_or("").to_string();
        top(a)
            .cmp(&top(b))
            .then(b.sets.cmp(&a.sets))
            .then(a.theme.cmp(&b.theme))
    });
    Ok(list)
}

/// The earlier of two optional years (`None` = unknown, not "earliest").
fn min_year(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, None) => a,
        (None, b) => b,
    }
}

/// One page of sets matching `filter`, newest first, and the total count.
pub fn browse(
    conn: &Connection,
    filter: &CatalogFilter,
    limit: usize,
    offset: usize,
) -> Result<BrowsePage, StoreError> {
    let (condition, values) = where_clause(filter);
    let from =
        format!("FROM sets s LEFT JOIN watchlist w ON w.set_num = s.set_num WHERE {condition}");

    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) {from}"),
        rusqlite::params_from_iter(values.iter()),
        |row| row.get(0),
    )?;

    // `limit` and `offset` are `usize`: writing them into the SQL cannot inject anything.
    let sql = format!(
        "SELECT s.set_num, s.name, s.year, s.theme, s.pieces, s.image_url, w.set_num IS NOT NULL
         {from}
         ORDER BY s.year IS NULL, s.year DESC, s.set_num
         LIMIT {limit} OFFSET {offset}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |row| {
        Ok(BrowseItem {
            set: CatalogSet {
                set_num: set_num_column(row, 0)?,
                name: row.get(1)?,
                year: row.get(2)?,
                theme: row.get(3)?,
                pieces: row.get(4)?,
                image_url: row.get(5)?,
            },
            watched: row.get(6)?,
        })
    })?;
    Ok(BrowsePage {
        total: total.max(0) as u64,
        items: rows.collect::<Result<Vec<_>, _>>()?,
    })
}

/// Follows every set matching `filter` that is not followed yet, in
/// `currency`. Sets already followed keep their targets.
///
/// Fails with [`StoreError::InvalidInput`], and changes nothing, if the
/// watchlist would grow past [`MAX_WATCHED`] sets.
pub fn watch_matching(
    conn: &Connection,
    filter: &CatalogFilter,
    currency: CurrencyCode,
) -> Result<BulkOutcome, StoreError> {
    let (condition, mut values) = where_clause(filter);
    let matched = count_where(conn, &condition, &values)?;
    let new = count_where(
        conn,
        &format!("({condition}) AND w.set_num IS NULL"),
        &values,
    )?;
    let before = watched_count(conn)?;
    if before + new > MAX_WATCHED {
        return Err(StoreError::InvalidInput(format!(
            "following these {new} sets would make {} in total; the limit is {MAX_WATCHED} \
             so that the daily collection can price every followed set (narrow the filter)",
            before + new
        )));
    }

    // The filter's parameters come first (?1..?n); currency and date follow.
    values.push(Value::Text(currency.as_str().to_string()));
    let currency_param = values.len();
    // Same text as rusqlite writes for a `Timestamp` in `watchlist::add`.
    values.push(Value::Text(now_utc().to_string()));
    let date_param = values.len();
    let changed = conn.execute(
        &format!(
            "INSERT INTO watchlist (set_num, target_low_minor, target_high_minor, currency, created_at)
             SELECT s.set_num, NULL, NULL, ?{currency_param}, ?{date_param}
             FROM sets s LEFT JOIN watchlist w ON w.set_num = s.set_num
             WHERE ({condition}) AND w.set_num IS NULL"
        ),
        rusqlite::params_from_iter(values.iter()),
    )?;
    Ok(BulkOutcome {
        matched,
        changed: changed as u64,
        watched_total: watched_count(conn)?,
    })
}

/// Stops following every followed set matching `filter`.
pub fn unwatch_matching(
    conn: &Connection,
    filter: &CatalogFilter,
) -> Result<BulkOutcome, StoreError> {
    let (condition, values) = where_clause(filter);
    let matched = count_where(conn, &condition, &values)?;
    let changed = conn.execute(
        &format!(
            "DELETE FROM watchlist WHERE set_num IN (
                 SELECT s.set_num FROM sets s LEFT JOIN watchlist w ON w.set_num = s.set_num
                 WHERE ({condition}) AND w.set_num IS NOT NULL)"
        ),
        rusqlite::params_from_iter(values.iter()),
    )?;
    Ok(BulkOutcome {
        matched,
        changed: changed as u64,
        watched_total: watched_count(conn)?,
    })
}

/// How many sets are followed.
pub fn watched_count(conn: &Connection) -> Result<u64, StoreError> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM watchlist", [], |row| row.get(0))?;
    Ok(n.max(0) as u64)
}

fn count_where(conn: &Connection, condition: &str, values: &[Value]) -> Result<u64, StoreError> {
    let n: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM sets s LEFT JOIN watchlist w ON w.set_num = s.set_num WHERE {condition}"),
        rusqlite::params_from_iter(values.iter()),
        |row| row.get(0),
    )?;
    Ok(n.max(0) as u64)
}

/// Turns a filter into SQL conditions on `sets s` (joined to `watchlist w`)
/// and their parameters, numbered `?1`, `?2`... in order. User text only ever
/// travels as a parameter, never inside the SQL.
fn where_clause(filter: &CatalogFilter) -> (String, Vec<Value>) {
    let mut conditions: Vec<String> = Vec::new();
    let mut values: Vec<Value> = Vec::new();
    let param = |values: &mut Vec<Value>, value: Value| {
        values.push(value);
        format!("?{}", values.len())
    };

    if let Some(query) = filter.query.as_deref() {
        for word in query.split_whitespace() {
            let name = param(&mut values, Value::Text(format!("%{}%", escape_like(word))));
            let number = param(&mut values, Value::Text(format!("{}%", escape_like(word))));
            // The theme path counts too: "botanical" finds
            // "Icons > Botanical Collection" even when no set name says it.
            conditions.push(format!(
                "(s.name LIKE {name} ESCAPE '\\' OR s.theme LIKE {name} ESCAPE '\\' \
                 OR s.set_num LIKE {number} ESCAPE '\\')"
            ));
        }
    }
    if let Some(theme) = filter
        .theme
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        let exact = param(&mut values, Value::Text(theme.to_string()));
        let children = param(
            &mut values,
            Value::Text(format!("{} > %", escape_like(theme))),
        );
        conditions.push(format!(
            "(s.theme = {exact} OR s.theme LIKE {children} ESCAPE '\\')"
        ));
    }
    if let Some(year) = filter.year_from {
        let p = param(&mut values, Value::Integer(year.into()));
        conditions.push(format!("s.year >= {p}"));
    }
    if let Some(year) = filter.year_to {
        let p = param(&mut values, Value::Integer(year.into()));
        conditions.push(format!("s.year <= {p}"));
    }
    if let Some(pieces) = filter.min_pieces.filter(|&p| p > 0) {
        let p = param(&mut values, Value::Integer(pieces.into()));
        conditions.push(format!("s.pieces >= {p}"));
    }
    if filter.watched_only {
        conditions.push("w.set_num IS NOT NULL".to_string());
    }

    if conditions.is_empty() {
        ("1 = 1".to_string(), values)
    } else {
        (conditions.join(" AND "), values)
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::catalog::upsert_sets;
    use crate::repo::test_support::test_conn;
    use crate::repo::watchlist;
    use brickstreet_core::SetNum;

    fn set(num: &str, name: &str, year: i32, theme: &str, pieces: u32) -> CatalogSet {
        CatalogSet {
            set_num: SetNum::parse(num).unwrap(),
            name: name.into(),
            year: Some(year),
            theme: Some(theme.into()),
            pieces: Some(pieces),
            image_url: None,
        }
    }

    fn sample() -> Connection {
        let conn = test_conn();
        upsert_sets(
            &conn,
            [
                set(
                    "75192-1",
                    "Millennium Falcon",
                    2017,
                    "Star Wars > Ultimate Collector Series",
                    7541,
                ),
                set("75257-1", "Millennium Falcon", 2019, "Star Wars", 1351),
                set("75375-1", "Millennium Falcon", 2024, "Star Wars", 921),
                set("5006-1", "Star Wars Keychain", 2019, "Star Wars > Gear", 0),
                set("10294-1", "Titanic", 2021, "Icons", 9090),
                set("42143-1", "Ferrari Daytona SP3", 2022, "Technic", 3778),
                // "Star Warsish" must not count as a sub-theme of "Star Wars".
                set("1-1", "Odd", 2000, "Star Warsish", 10),
            ],
        )
        .unwrap();
        conn
    }

    fn by_theme(theme: &str) -> CatalogFilter {
        CatalogFilter {
            theme: Some(theme.into()),
            ..CatalogFilter::default()
        }
    }

    #[test]
    fn themes_group_sub_themes_under_their_top_theme() {
        let conn = sample();
        let themes = themes(&conn).unwrap();
        assert_eq!(themes[0].theme, "Star Wars");
        assert_eq!(themes[0].sets, 4);
        assert_eq!(
            (themes[0].first_year, themes[0].last_year),
            (Some(2017), Some(2024))
        );
        assert!(
            themes
                .iter()
                .any(|t| t.theme == "Star Warsish" && t.sets == 1)
        );
    }

    #[test]
    fn sub_themes_fold_deep_levels_and_search_finds_theme_words() {
        let conn = sample();
        upsert_sets(
            &conn,
            [
                set(
                    "10280-1",
                    "Flower Bouquet",
                    2021,
                    "Icons > Botanical Collection",
                    756,
                ),
                set(
                    "10311-1",
                    "Orchid",
                    2022,
                    "Icons > Botanical Collection > Plants",
                    608,
                ),
            ],
        )
        .unwrap();
        let subs = sub_themes(&conn).unwrap();
        let botanical = subs
            .iter()
            .find(|t| t.theme == "Icons > Botanical Collection")
            .unwrap();
        assert_eq!(botanical.sets, 2);
        assert_eq!(
            (botanical.first_year, botanical.last_year),
            (Some(2021), Some(2022))
        );
        assert!(!subs.iter().any(|t| t.theme == "Icons"));

        let filter = CatalogFilter {
            query: Some("botanical".into()),
            ..CatalogFilter::default()
        };
        assert_eq!(browse(&conn, &filter, 10, 0).unwrap().total, 2);
        assert_eq!(
            browse(&conn, &by_theme("Icons > Botanical Collection"), 10, 0)
                .unwrap()
                .total,
            2
        );
    }

    #[test]
    fn browse_filters_by_theme_year_and_pieces_newest_first() {
        let conn = sample();
        let filter = CatalogFilter {
            theme: Some("Star Wars".into()),
            year_from: Some(2018),
            min_pieces: Some(100),
            ..CatalogFilter::default()
        };
        let page = browse(&conn, &filter, 10, 0).unwrap();
        assert_eq!(page.total, 2);
        let nums: Vec<&str> = page.items.iter().map(|i| i.set.set_num.as_str()).collect();
        assert_eq!(nums, ["75375-1", "75257-1"]);
    }

    #[test]
    fn browse_pages_and_query_by_number_or_name() {
        let conn = sample();
        let filter = CatalogFilter {
            query: Some("falcon".into()),
            ..CatalogFilter::default()
        };
        let first = browse(&conn, &filter, 2, 0).unwrap();
        let second = browse(&conn, &filter, 2, 2).unwrap();
        assert_eq!(
            (first.total, first.items.len(), second.items.len()),
            (3, 2, 1)
        );

        let by_number = CatalogFilter {
            query: Some("4214".into()),
            ..CatalogFilter::default()
        };
        assert_eq!(browse(&conn, &by_number, 10, 0).unwrap().total, 1);
    }

    #[test]
    fn watch_matching_follows_new_sets_and_keeps_existing_targets() {
        let conn = sample();
        let falcon = SetNum::parse("75192").unwrap();
        let target = brickstreet_core::Money::new(65_000, CurrencyCode::EUR);
        watchlist::add(&conn, &falcon, CurrencyCode::EUR, Some(target), None).unwrap();

        let outcome = watch_matching(&conn, &by_theme("Star Wars"), CurrencyCode::EUR).unwrap();
        assert_eq!(
            outcome,
            BulkOutcome {
                matched: 4,
                changed: 3,
                watched_total: 4
            }
        );
        // The target set before the bulk follow is still there.
        assert_eq!(
            watchlist::get(&conn, &falcon).unwrap().unwrap().target_low,
            Some(target)
        );

        let page = browse(
            &conn,
            &CatalogFilter {
                watched_only: true,
                ..CatalogFilter::default()
            },
            10,
            0,
        )
        .unwrap();
        assert_eq!(page.total, 4);
        assert!(page.items.iter().all(|i| i.watched));

        // Running it again changes nothing.
        let again = watch_matching(&conn, &by_theme("Star Wars"), CurrencyCode::EUR).unwrap();
        assert_eq!(again.changed, 0);
    }

    #[test]
    fn unwatch_matching_only_touches_matching_sets() {
        let conn = sample();
        watch_matching(&conn, &CatalogFilter::default(), CurrencyCode::EUR).unwrap();
        let outcome = unwatch_matching(&conn, &by_theme("Star Wars")).unwrap();
        assert_eq!(
            outcome,
            BulkOutcome {
                matched: 4,
                changed: 4,
                watched_total: 3
            }
        );
    }

    #[test]
    fn watch_matching_refuses_to_pass_the_limit_and_changes_nothing() {
        let conn = test_conn();
        let many = (1..=MAX_WATCHED + 1).map(|i| set(&format!("{i}-1"), "Set", 2020, "City", 100));
        upsert_sets(&conn, many).unwrap();
        let error =
            watch_matching(&conn, &CatalogFilter::default(), CurrencyCode::EUR).unwrap_err();
        assert!(matches!(error, StoreError::InvalidInput(_)));
        assert_eq!(watched_count(&conn).unwrap(), 0);
    }

    #[test]
    fn user_wildcards_match_themselves() {
        let conn = sample();
        let filter = CatalogFilter {
            query: Some("%".into()),
            ..CatalogFilter::default()
        };
        assert_eq!(browse(&conn, &filter, 10, 0).unwrap().total, 0);
    }
}
