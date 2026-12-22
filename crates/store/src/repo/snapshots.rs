//! Market data repository: `price_snapshots`, `sales`, `retail_prices`,
//! `exchange_rates` and `external_ids`.
//!
//! Written by the daily collector, read by the set page, the signals and the
//! advisor. Rules that hold for every function here:
//!
//! - **Re-running is safe.** Snapshots are unique per set / source /
//!   condition / kind / currency / day, sales are unique on all their fields
//!   (index `sales_dedup`, migration 2). Inserts that would duplicate a row
//!   are ignored and reported as `false`, never as an error.
//! - **Sold and asking prices are never mixed** ([`PriceKind`]).
//! - Money columns are integer minor units plus a currency code: convert with
//!   [`Money`], never with floats.

use brickstreet_core::{Condition, CurrencyCode, Money, Region, SetNum, Source};
use jiff::Timestamp;
use jiff::civil::Date;
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use super::{currency_column, ensure_set_exists, set_num_column};
use crate::StoreError;

/// Completed sales (`sold`) or current listings (`stock`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PriceKind {
    Sold,
    Stock,
}

impl PriceKind {
    /// The text of the `kind` column.
    pub fn as_str(self) -> &'static str {
        match self {
            PriceKind::Sold => "sold",
            PriceKind::Stock => "stock",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "sold" => Some(PriceKind::Sold),
            "stock" => Some(PriceKind::Stock),
            _ => None,
        }
    }
}

/// One aggregated price observation (a row of `price_snapshots`).
///
/// Prices are `None` when the source had nothing to aggregate (zero sales):
/// storing `0` would look like "free" on a chart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub set_num: SetNum,
    pub source: Source,
    pub condition: Condition,
    pub kind: PriceKind,
    pub currency: CurrencyCode,
    pub min: Option<Money>,
    pub avg: Option<Money>,
    pub max: Option<Money>,
    /// Average weighted by quantity.
    pub qty_avg: Option<Money>,
    /// Number of sales or lots behind the aggregate (PRD principle 2).
    pub sample_size: u32,
    /// The market day the data describes.
    pub observed_at: Date,
    /// When BrickStreet fetched it.
    pub collected_at: Timestamp,
}

/// One dated sale (a row of `sales`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sale {
    pub set_num: SetNum,
    pub source: Source,
    pub condition: Condition,
    pub unit_price: Money,
    pub quantity: u32,
    /// When the order was placed, as reported by the source.
    pub date_ordered: Timestamp,
    /// ISO 3166 code of the seller, if known.
    pub country: Option<String>,
    pub collected_at: Timestamp,
}

/// Official retail price of a set in one region (a row of `retail_prices`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetailPrice {
    pub set_num: SetNum,
    pub region: Region,
    pub price: Money,
    pub first_available: Option<Date>,
    pub last_available: Option<Date>,
    pub source: Source,
}

/// Stores a snapshot. Returns `false` (and changes nothing) if a snapshot
/// already exists for the same set, source, condition, kind, currency and day.
pub fn insert_snapshot(conn: &Connection, snapshot: &Snapshot) -> Result<bool, StoreError> {
    ensure_set_exists(conn, &snapshot.set_num)?;
    for money in [snapshot.min, snapshot.avg, snapshot.max, snapshot.qty_avg]
        .into_iter()
        .flatten()
    {
        check_amount(money, snapshot.currency)?;
    }
    let minor = |m: Option<Money>| m.map(|m| m.minor_units);
    let inserted = conn.execute(
        "INSERT INTO price_snapshots (set_num, source, condition, kind, currency,
             min_minor, avg_minor, max_minor, qty_avg_minor, sample_size, observed_at, collected_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT DO NOTHING",
        params![
            snapshot.set_num.as_str(),
            snapshot.source.as_str(),
            snapshot.condition.as_code(),
            snapshot.kind.as_str(),
            snapshot.currency.as_str(),
            minor(snapshot.min),
            minor(snapshot.avg),
            minor(snapshot.max),
            minor(snapshot.qty_avg),
            snapshot.sample_size,
            snapshot.observed_at,
            whole_seconds(snapshot.collected_at),
        ],
    )?;
    Ok(inserted > 0)
}

/// True if a snapshot exists for this combination and day, **in any
/// currency**. The collector asks this before calling a source, so a second
/// run on the same day spends no quota and writes nothing.
pub fn has_snapshot(
    conn: &Connection,
    set_num: &SetNum,
    source: Source,
    condition: Condition,
    kind: PriceKind,
    day: Date,
) -> Result<bool, StoreError> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM price_snapshots
             WHERE set_num = ?1 AND source = ?2 AND condition = ?3 AND kind = ?4
               AND observed_at = ?5
             LIMIT 1",
            params![
                set_num.as_str(),
                source.as_str(),
                condition.as_code(),
                kind.as_str(),
                day
            ],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

/// Every snapshot of a set, oldest day first (for charts).
pub fn snapshots_for_set(conn: &Connection, set_num: &SetNum) -> Result<Vec<Snapshot>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT set_num, source, condition, kind, currency, min_minor, avg_minor, max_minor,
                qty_avg_minor, sample_size, observed_at, collected_at
         FROM price_snapshots WHERE set_num = ?1
         ORDER BY observed_at, source, condition, kind",
    )?;
    let rows = stmt.query_map([set_num.as_str()], snapshot_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Stores a sale. Returns `false` if the very same sale is already stored
/// (BrickLink returns the last 6 months of sales on every call).
pub fn insert_sale(conn: &Connection, sale: &Sale) -> Result<bool, StoreError> {
    ensure_set_exists(conn, &sale.set_num)?;
    check_amount(sale.unit_price, sale.unit_price.currency)?;
    if sale.quantity == 0 {
        return Err(StoreError::InvalidInput("a sale needs a quantity".into()));
    }
    let inserted = conn.execute(
        "INSERT INTO sales (set_num, source, condition, unit_price_minor, currency, quantity,
             date_ordered, country, collected_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT DO NOTHING",
        params![
            sale.set_num.as_str(),
            sale.source.as_str(),
            sale.condition.as_code(),
            sale.unit_price.minor_units,
            sale.unit_price.currency.as_str(),
            sale.quantity,
            // Rounded to the second so the same sale always gives the same
            // text (the dedup index compares text).
            whole_seconds(sale.date_ordered),
            sale.country,
            whole_seconds(sale.collected_at),
        ],
    )?;
    Ok(inserted > 0)
}

/// Sales of a set in one condition, ordered on or after `since`, oldest first.
pub fn sales_since(
    conn: &Connection,
    set_num: &SetNum,
    condition: Condition,
    since: Date,
) -> Result<Vec<Sale>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT set_num, source, condition, unit_price_minor, currency, quantity,
                date_ordered, country, collected_at
         FROM sales
         WHERE set_num = ?1 AND condition = ?2 AND date_ordered >= ?3
         ORDER BY date_ordered, id",
    )?;
    let rows = stmt.query_map(
        params![set_num.as_str(), condition.as_code(), since],
        |row| {
            let currency = currency_column(row, 4)?;
            Ok(Sale {
                set_num: set_num_column(row, 0)?,
                source: parse_column(row, 1, |t| t.parse().ok())?,
                condition: parse_column(row, 2, Condition::from_code)?,
                unit_price: Money::new(row.get(3)?, currency),
                quantity: row.get(5)?,
                date_ordered: row.get(6)?,
                country: row.get(7)?,
                collected_at: row.get(8)?,
            })
        },
    )?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Inserts or replaces the retail price of a set in one region.
pub fn upsert_retail_price(conn: &Connection, price: &RetailPrice) -> Result<(), StoreError> {
    ensure_set_exists(conn, &price.set_num)?;
    check_amount(price.price, price.price.currency)?;
    conn.execute(
        "INSERT INTO retail_prices (set_num, region, amount_minor, currency,
             first_available, last_available, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (set_num, region, source) DO UPDATE SET
             amount_minor    = excluded.amount_minor,
             currency        = excluded.currency,
             first_available = excluded.first_available,
             last_available  = excluded.last_available",
        params![
            price.set_num.as_str(),
            price.region.as_code(),
            price.price.minor_units,
            price.price.currency.as_str(),
            price.first_available,
            price.last_available,
            price.source.as_str(),
        ],
    )?;
    Ok(())
}

/// Retail prices of a set, by region.
pub fn retail_prices(conn: &Connection, set_num: &SetNum) -> Result<Vec<RetailPrice>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT set_num, region, amount_minor, currency, first_available, last_available, source
         FROM retail_prices WHERE set_num = ?1 ORDER BY region, source",
    )?;
    let rows = stmt.query_map([set_num.as_str()], |row| {
        let currency = currency_column(row, 3)?;
        Ok(RetailPrice {
            set_num: set_num_column(row, 0)?,
            region: parse_column(row, 1, |t| t.parse().ok())?,
            price: Money::new(row.get(2)?, currency),
            first_available: row.get(4)?,
            last_available: row.get(5)?,
            source: parse_column(row, 6, |t| t.parse().ok())?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Writes Brickset's launch and exit dates into `sets` (migration 3).
/// Returns `false` if the set is not in the catalog.
pub fn update_set_dates(
    conn: &Connection,
    set_num: &SetNum,
    launch: Option<Date>,
    exit: Option<Date>,
) -> Result<bool, StoreError> {
    // COALESCE keeps a known date when Brickset sends none this time.
    let changed = conn.execute(
        "UPDATE sets SET launch_date = COALESCE(?2, launch_date),
                         exit_date   = COALESCE(?3, exit_date)
         WHERE set_num = ?1",
        params![set_num.as_str(), launch, exit],
    )?;
    Ok(changed > 0)
}

/// Launch and exit dates of a set, as last sent by Brickset.
/// `(None, None)` when unknown or when the set is not in the catalog.
pub fn set_dates(
    conn: &Connection,
    set_num: &SetNum,
) -> Result<(Option<Date>, Option<Date>), StoreError> {
    let dates = conn
        .query_row(
            "SELECT launch_date, exit_date FROM sets WHERE set_num = ?1",
            params![set_num.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(dates.unwrap_or((None, None)))
}

/// Stores one ECB rate: units of `currency` for 1 EUR, scaled by 10^8.
/// Returns `false` if that day's rate was already stored.
pub fn insert_exchange_rate(
    conn: &Connection,
    rate_date: Date,
    currency: CurrencyCode,
    per_eur_e8: i64,
    source: Source,
    collected_at: Timestamp,
) -> Result<bool, StoreError> {
    if per_eur_e8 <= 0 {
        return Err(StoreError::InvalidInput(format!(
            "exchange rate for {currency} must be positive"
        )));
    }
    let inserted = conn.execute(
        "INSERT INTO exchange_rates (rate_date, currency, per_eur_e8, source, collected_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT DO NOTHING",
        params![
            rate_date,
            currency.as_str(),
            per_eur_e8,
            source.as_str(),
            whole_seconds(collected_at)
        ],
    )?;
    Ok(inserted > 0)
}

/// The ECB rates of one day: the day, then units of each currency per EUR
/// scaled by 10^8.
pub type DailyRates = (Date, Vec<(CurrencyCode, i64)>);

/// The most recent day of stored rates and its rates (scaled by 10^8).
pub fn latest_exchange_rates(conn: &Connection) -> Result<Option<DailyRates>, StoreError> {
    let day: Option<Date> = conn
        .query_row("SELECT MAX(rate_date) FROM exchange_rates", [], |row| {
            row.get(0)
        })
        .optional()?
        .flatten();
    let Some(day) = day else {
        return Ok(None);
    };
    let mut stmt = conn.prepare(
        "SELECT currency, per_eur_e8 FROM exchange_rates WHERE rate_date = ?1 ORDER BY currency",
    )?;
    let rates = stmt
        .query_map([day], |row| Ok((currency_column(row, 0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(Some((day, rates)))
}

/// Remembers the identifier of a set on another site (e.g. a Brick Owl BOID).
pub fn set_external_id(
    conn: &Connection,
    set_num: &SetNum,
    source: Source,
    external_id: &str,
    looked_up_at: Timestamp,
) -> Result<(), StoreError> {
    ensure_set_exists(conn, set_num)?;
    conn.execute(
        "INSERT INTO external_ids (set_num, source, external_id, looked_up_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (set_num, source) DO UPDATE SET
             external_id = excluded.external_id, looked_up_at = excluded.looked_up_at",
        params![
            set_num.as_str(),
            source.as_str(),
            external_id,
            whole_seconds(looked_up_at)
        ],
    )?;
    Ok(())
}

/// The identifier of a set on another site, if it was looked up before.
pub fn external_id(
    conn: &Connection,
    set_num: &SetNum,
    source: Source,
) -> Result<Option<String>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT external_id FROM external_ids WHERE set_num = ?1 AND source = ?2",
            params![set_num.as_str(), source.as_str()],
            |row| row.get(0),
        )
        .optional()?)
}

/// Refuses negative amounts and amounts in the wrong currency.
fn check_amount(money: Money, currency: CurrencyCode) -> Result<(), StoreError> {
    if money.currency != currency {
        return Err(StoreError::InvalidInput(format!(
            "{money} is not in {currency}"
        )));
    }
    if money.minor_units < 0 {
        return Err(StoreError::InvalidInput(format!(
            "a price cannot be negative ({money})"
        )));
    }
    Ok(())
}

/// Drops sub-second precision, to match the documented timestamp text.
fn whole_seconds(at: Timestamp) -> Timestamp {
    Timestamp::from_second(at.as_second()).unwrap_or(at)
}

/// Reads a text column through `parse`, failing clearly on unknown values.
fn parse_column<T>(
    row: &Row<'_>,
    index: usize,
    parse: impl Fn(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    parse(&text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            Type::Text,
            format!("unexpected value {text:?}").into(),
        )
    })
}

/// Turns a row of the `SELECT` in [`snapshots_for_set`] into a [`Snapshot`].
fn snapshot_from_row(row: &Row<'_>) -> rusqlite::Result<Snapshot> {
    let currency = currency_column(row, 4)?;
    let money = |minor: Option<i64>| minor.map(|m| Money::new(m, currency));
    Ok(Snapshot {
        set_num: set_num_column(row, 0)?,
        source: parse_column(row, 1, |t| t.parse().ok())?,
        condition: parse_column(row, 2, Condition::from_code)?,
        kind: parse_column(row, 3, PriceKind::parse)?,
        currency,
        min: money(row.get(5)?),
        avg: money(row.get(6)?),
        max: money(row.get(7)?),
        qty_avg: money(row.get(8)?),
        sample_size: row.get(9)?,
        observed_at: row.get(10)?,
        collected_at: row.get(11)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::test_support::{insert_set, test_conn};

    const EUR: CurrencyCode = CurrencyCode::EUR;

    fn falcon() -> SetNum {
        SetNum::parse("75192-1").unwrap()
    }

    fn day() -> Date {
        jiff::civil::date(2026, 12, 20)
    }

    fn now() -> Timestamp {
        "2026-12-20T09:00:00Z".parse().unwrap()
    }

    fn setup() -> Connection {
        let conn = test_conn();
        insert_set(&conn, "75192-1", "Millennium Falcon");
        conn
    }

    fn snapshot(currency: CurrencyCode) -> Snapshot {
        Snapshot {
            set_num: falcon(),
            source: Source::BrickLink,
            condition: Condition::New,
            kind: PriceKind::Sold,
            currency,
            min: Some(Money::new(60_000, currency)),
            avg: Some(Money::new(70_000, currency)),
            max: Some(Money::new(80_000, currency)),
            qty_avg: Some(Money::new(69_000, currency)),
            sample_size: 12,
            observed_at: day(),
            collected_at: now(),
        }
    }

    #[test]
    fn snapshot_is_written_once_per_day() {
        let conn = setup();
        assert!(insert_snapshot(&conn, &snapshot(EUR)).unwrap());
        assert!(!insert_snapshot(&conn, &snapshot(EUR)).unwrap());
        let stored = snapshots_for_set(&conn, &falcon()).unwrap();
        assert_eq!(stored, vec![snapshot(EUR)]);
        assert!(
            has_snapshot(
                &conn,
                &falcon(),
                Source::BrickLink,
                Condition::New,
                PriceKind::Sold,
                day()
            )
            .unwrap()
        );
        assert!(
            !has_snapshot(
                &conn,
                &falcon(),
                Source::BrickLink,
                Condition::Used,
                PriceKind::Sold,
                day()
            )
            .unwrap()
        );
    }

    #[test]
    fn snapshot_without_prices_keeps_nulls() {
        let conn = setup();
        let mut empty = snapshot(EUR);
        (
            empty.min,
            empty.avg,
            empty.max,
            empty.qty_avg,
            empty.sample_size,
        ) = (None, None, None, None, 0);
        insert_snapshot(&conn, &empty).unwrap();
        assert_eq!(snapshots_for_set(&conn, &falcon()).unwrap(), vec![empty]);
    }

    #[test]
    fn mixed_currencies_are_refused() {
        let conn = setup();
        let mut bad = snapshot(EUR);
        bad.avg = Some(Money::new(1, CurrencyCode::USD));
        assert!(matches!(
            insert_snapshot(&conn, &bad),
            Err(StoreError::InvalidInput(_))
        ));
    }

    #[test]
    fn identical_sales_are_stored_once() {
        let conn = setup();
        let sale = Sale {
            set_num: falcon(),
            source: Source::BrickLink,
            condition: Condition::New,
            unit_price: Money::new(72_500, EUR),
            quantity: 1,
            date_ordered: "2026-11-02T14:05:31.250Z".parse().unwrap(),
            country: None,
            collected_at: now(),
        };
        assert!(insert_sale(&conn, &sale).unwrap());
        // Same sale seen again the next day: ignored, even without a country.
        let mut again = sale.clone();
        again.collected_at = "2026-12-21T09:00:00Z".parse().unwrap();
        assert!(!insert_sale(&conn, &again).unwrap());
        // A different price on the same day is another sale.
        let mut other = sale.clone();
        other.unit_price = Money::new(70_000, EUR);
        assert!(insert_sale(&conn, &other).unwrap());

        let stored = sales_since(
            &conn,
            &falcon(),
            Condition::New,
            jiff::civil::date(2026, 11, 1),
        )
        .unwrap();
        assert_eq!(stored.len(), 2);
        assert_eq!(
            stored[0].date_ordered,
            "2026-11-02T14:05:31Z".parse::<Timestamp>().unwrap()
        );
    }

    #[test]
    fn retail_prices_are_upserted() {
        let conn = setup();
        let mut price = RetailPrice {
            set_num: falcon(),
            region: Region::De,
            price: Money::new(84_999, EUR),
            first_available: Some(jiff::civil::date(2017, 10, 1)),
            last_available: None,
            source: Source::Brickset,
        };
        upsert_retail_price(&conn, &price).unwrap();
        price.last_available = Some(jiff::civil::date(2026, 12, 31));
        upsert_retail_price(&conn, &price).unwrap();
        assert_eq!(retail_prices(&conn, &falcon()).unwrap(), vec![price]);
    }

    #[test]
    fn set_dates_are_saved_and_kept_when_missing() {
        let conn = setup();
        let launch = jiff::civil::date(2017, 10, 1);
        let exit = jiff::civil::date(2026, 12, 31);
        assert_eq!(set_dates(&conn, &falcon()).unwrap(), (None, None));
        assert!(update_set_dates(&conn, &falcon(), Some(launch), Some(exit)).unwrap());
        // A later answer without dates must not erase what we know.
        assert!(update_set_dates(&conn, &falcon(), None, None).unwrap());
        assert_eq!(
            set_dates(&conn, &falcon()).unwrap(),
            (Some(launch), Some(exit))
        );

        let unknown = SetNum::parse("1-1").unwrap();
        assert!(!update_set_dates(&conn, &unknown, Some(launch), None).unwrap());
    }

    #[test]
    fn exchange_rates_and_external_ids_round_trip() {
        let conn = setup();
        let rate_day = jiff::civil::date(2026, 12, 18);
        let usd = CurrencyCode::USD;
        assert!(
            insert_exchange_rate(&conn, rate_day, usd, 107_040_000, Source::Ecb, now()).unwrap()
        );
        assert!(
            !insert_exchange_rate(&conn, rate_day, usd, 107_040_000, Source::Ecb, now()).unwrap()
        );
        assert_eq!(
            latest_exchange_rates(&conn).unwrap(),
            Some((rate_day, vec![(usd, 107_040_000)]))
        );

        assert_eq!(
            external_id(&conn, &falcon(), Source::BrickOwl).unwrap(),
            None
        );
        set_external_id(&conn, &falcon(), Source::BrickOwl, "123-45", now()).unwrap();
        assert_eq!(
            external_id(&conn, &falcon(), Source::BrickOwl).unwrap(),
            Some("123-45".to_string())
        );
    }
}
