//! Everything the set page of the desktop app shows, read in one call.
//!
//! This is a *read model*: it only reads, and shapes the rows the other repo
//! modules return into what one screen needs. Keeping it here (and not in the
//! app) means it is tested by `cargo test --workspace` like the rest.

use std::collections::BTreeMap;

use brickstreet_core::{Condition, Money, SetNum, Source};
use jiff::civil::Date;
use rusqlite::Connection;
use serde::Serialize;

use super::catalog::{self, CatalogSet};
use super::snapshots::{self, PriceKind, RetailPrice, Sale, Snapshot};
use super::watchlist::{self, WatchEntry};
use crate::StoreError;

/// How many recent sales the page lists.
pub const RECENT_SALES: usize = 20;

/// One point of the sold-price history chart: the average sold price that a
/// source reported for one day, in one condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub source: Source,
    pub condition: Condition,
    pub day: Date,
    pub avg: Money,
    pub sample_size: u32,
}

/// The set page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPage {
    pub set: CatalogSet,
    /// From Brickset. `None` when unknown.
    pub launch_date: Option<Date>,
    pub exit_date: Option<Date>,
    /// Official LEGO price per region, from Brickset.
    pub retail_prices: Vec<RetailPrice>,
    /// The most recent snapshot of each (source, condition, sold/stock).
    pub latest: Vec<Snapshot>,
    /// Sold average per day, oldest first.
    pub history: Vec<HistoryPoint>,
    /// The most recent dated sales, newest first.
    pub recent_sales: Vec<Sale>,
    /// Watchlist entry, if the set is followed.
    pub watch: Option<WatchEntry>,
}

/// Reads the set page. `Ok(None)` if the set is not in the catalog.
pub fn load(conn: &Connection, set_num: &SetNum) -> Result<Option<SetPage>, StoreError> {
    let Some(set) = catalog::get(conn, set_num)? else {
        return Ok(None);
    };
    let (launch_date, exit_date) = snapshots::set_dates(conn, set_num)?;
    let all = snapshots::snapshots_for_set(conn, set_num)?;

    // Rows come oldest first, so the last one seen for a key is the latest.
    let mut latest: BTreeMap<(Source, Condition, PriceKind), Snapshot> = BTreeMap::new();
    let mut history = Vec::new();
    for snapshot in all {
        if snapshot.kind == PriceKind::Sold
            && let Some(avg) = snapshot.avg
        {
            history.push(HistoryPoint {
                source: snapshot.source,
                condition: snapshot.condition,
                day: snapshot.observed_at,
                avg,
                sample_size: snapshot.sample_size,
            });
        }
        let key = (snapshot.source, snapshot.condition, snapshot.kind);
        latest.insert(key, snapshot);
    }

    Ok(Some(SetPage {
        set,
        launch_date,
        exit_date,
        retail_prices: snapshots::retail_prices(conn, set_num)?,
        latest: latest.into_values().collect(),
        history,
        recent_sales: recent_sales(conn, set_num)?,
        watch: watchlist::get(conn, set_num)?,
    }))
}

/// The [`RECENT_SALES`] most recent sales, new and used together, newest first.
fn recent_sales(conn: &Connection, set_num: &SetNum) -> Result<Vec<Sale>, StoreError> {
    // All stored sales: the page keeps only the newest ones below.
    let since = jiff::civil::date(1970, 1, 1);
    let mut sales = Vec::new();
    for condition in [Condition::New, Condition::Used] {
        sales.extend(snapshots::sales_since(conn, set_num, condition, since)?);
    }
    sales.sort_by_key(|sale| std::cmp::Reverse(sale.date_ordered));
    sales.truncate(RECENT_SALES);
    Ok(sales)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::test_support::{insert_set, test_conn};
    use brickstreet_core::CurrencyCode;
    use jiff::Timestamp;

    fn falcon() -> SetNum {
        SetNum::parse("75192-1").unwrap()
    }

    fn sold(day: Date, avg: i64) -> Snapshot {
        Snapshot {
            set_num: falcon(),
            source: Source::BrickLink,
            condition: Condition::New,
            kind: PriceKind::Sold,
            currency: CurrencyCode::EUR,
            min: None,
            avg: Some(Money::new(avg, CurrencyCode::EUR)),
            max: None,
            qty_avg: None,
            sample_size: 3,
            observed_at: day,
            collected_at: "2026-12-20T09:00:00Z".parse().unwrap(),
        }
    }

    #[test]
    fn unknown_set_has_no_page() {
        let conn = test_conn();
        assert_eq!(load(&conn, &falcon()).unwrap(), None);
    }

    #[test]
    fn page_keeps_latest_snapshot_and_full_history() {
        let conn = test_conn();
        insert_set(&conn, "75192-1", "Millennium Falcon");
        let day1 = jiff::civil::date(2026, 12, 19);
        let day2 = jiff::civil::date(2026, 12, 20);
        snapshots::insert_snapshot(&conn, &sold(day1, 70_000)).unwrap();
        snapshots::insert_snapshot(&conn, &sold(day2, 72_000)).unwrap();
        for (day, price) in [
            ("2026-11-02T14:05:31Z", 64_000),
            ("2026-12-01T08:00:00Z", 69_999),
        ] {
            snapshots::insert_sale(
                &conn,
                &Sale {
                    set_num: falcon(),
                    source: Source::BrickLink,
                    condition: Condition::New,
                    unit_price: Money::new(price, CurrencyCode::EUR),
                    quantity: 1,
                    date_ordered: day.parse::<Timestamp>().unwrap(),
                    country: None,
                    collected_at: "2026-12-20T09:00:00Z".parse().unwrap(),
                },
            )
            .unwrap();
        }

        let page = load(&conn, &falcon()).unwrap().unwrap();
        assert_eq!(page.set.name, "Millennium Falcon");
        assert_eq!(page.latest.len(), 1, "one key: BrickLink / new / sold");
        assert_eq!(page.latest[0].observed_at, day2);
        assert_eq!(page.history.len(), 2);
        assert_eq!(page.history[0].day, day1);
        assert_eq!(
            page.recent_sales[0].unit_price.minor_units, 69_999,
            "newest first"
        );
        assert_eq!(page.watch, None);

        let json = serde_json::to_value(&page).unwrap();
        assert_eq!(json["set"]["setNum"], "75192-1");
        assert_eq!(json["history"][0]["day"], "2026-12-19");
        assert_eq!(json["latest"][0]["kind"], "sold");
        assert_eq!(json["latest"][0]["source"], "bricklink");
    }
}
