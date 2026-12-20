//! One collection run.
//!
//! For every watched set, once per UTC day and within each source's quota:
//!
//! | Source | What is saved |
//! |---|---|
//! | ECB | today's exchange rates (`exchange_rates`) |
//! | Brickset | retail price per region and launch/exit dates (`retail_prices`, `sets`) |
//! | BrickLink | price guide sold + stock, new + used (`price_snapshots`), and every dated sale of the last 6 months (`sales`) |
//! | Brick Owl | sold price history (`price_snapshots`) |
//!
//! Rules that make the run safe to repeat:
//! - **idempotent per day**: a second run on the same day skips what is already
//!   saved (`has_snapshot`, day markers in `collector_state`) and costs no call;
//! - **no duplicate sales**: the `sales_dedup` index drops a sale seen twice, so
//!   BrickLink's 6-month history fills the days the Mac was asleep (catch-up)
//!   without inventing anything for the days with no data;
//! - **a source never stops the others**: its error is recorded in
//!   `collection_runs` and the run goes on;
//! - **every request** lands in `network_log`, with secrets redacted.

use std::fmt;

use brickstreet_core::{Condition, CurrencyCode, Region, SetNum, Source};
use brickstreet_sources::bricklink::{GuideType, PriceGuideQuery};
use brickstreet_sources::brickset::GetSetsParams;
use brickstreet_sources::{BudgetDecision, CallBudget, Priority, Purpose, SourceError};
use brickstreet_store::repo::network_log::{self, NetworkEntry, RunOutcome};
use brickstreet_store::repo::snapshots::{self, PriceKind, RetailPrice, Sale, Snapshot};
use brickstreet_store::repo::watchlist::{self, WatchEntry};
use brickstreet_store::rusqlite::Connection;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::CollectError;
use crate::brickowl_parse;
use crate::clients::Clients;
use crate::state::{self, Budgets};

/// Brickset accepts many set numbers in one `getSets` call: we ask for up to
/// this many at once, so 100 watched sets cost 1 call of the 100 allowed per day.
const BRICKSET_BATCH: usize = 100;

/// What happened for one source during a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceReport {
    pub source: Source,
    pub outcome: RunOutcome,
    /// Requests sent to this source.
    pub calls: u32,
    /// Rows written (snapshots, sales, prices or rates).
    pub saved: u32,
    /// Why it was skipped, stopped early or failed, for people.
    pub detail: Option<String>,
}

impl fmt::Display for SourceReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:<10} {:<8} {:>3} calls  {:>4} rows saved",
            self.source.label(),
            self.outcome.as_str(),
            self.calls,
            self.saved
        )?;
        if let Some(detail) = &self.detail {
            write!(f, "  ({detail})")?;
        }
        Ok(())
    }
}

/// The result of [`run`]: one line per source, in a fixed order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub day: Date,
    pub watched_sets: usize,
    pub sources: Vec<SourceReport>,
}

/// What a run would do, without any call or write (`brickstreet collect --dry-run`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DryRun {
    pub watched_sets: Vec<SetNum>,
    /// For each source: `Ok(estimated calls)` or `Err(why it is skipped)`.
    pub sources: Vec<(Source, Result<u32, String>)>,
}

/// Plans a run: reads the watchlist and which keys exist. No network, no write.
pub fn dry_run(conn: &Connection, clients: &Clients) -> Result<DryRun, CollectError> {
    let watched: Vec<SetNum> = watchlist::list(conn)?
        .into_iter()
        .map(|entry| entry.set_num)
        .collect();
    let sets = watched.len() as u32;
    let estimate = |source: Source, calls: u32| match clients.skip_reason(source) {
        Some(reason) => (source, Err(reason.to_string())),
        None => (source, Ok(calls)),
    };
    let sources = vec![
        (Source::Ecb, Ok(1)),
        estimate(Source::Brickset, sets.div_ceil(BRICKSET_BATCH as u32)),
        // 2 guide types x 2 conditions per set.
        estimate(Source::BrickLink, sets * 4),
        // One id lookup the first time, then one price history call.
        estimate(Source::BrickOwl, sets * 2),
    ];
    Ok(DryRun {
        watched_sets: watched,
        sources,
    })
}

/// Runs one collection for the watched sets. `now` is injected for tests.
pub async fn run(
    conn: &Connection,
    clients: &Clients,
    now: Timestamp,
) -> Result<RunReport, CollectError> {
    let day = utc_day(now);
    let watched = watchlist::list(conn)?;
    let mut budgets = Budgets::load(conn)?;
    let mut reports = Vec::new();

    reports.push(
        collect_source(conn, clients, Source::Ecb, now, |ctx| {
            Box::pin(collect_ecb(ctx, day))
        })
        .await?,
    );

    for source in [Source::Brickset, Source::BrickLink, Source::BrickOwl] {
        if let Some(reason) = clients.skip_reason(source) {
            reports.push(record_skip(conn, source, now, reason)?);
            continue;
        }
        let report = match source {
            Source::Brickset => {
                collect_source(conn, clients, source, now, |ctx| {
                    Box::pin(collect_brickset(ctx, &watched, &mut budgets.brickset, day))
                })
                .await?
            }
            Source::BrickLink => {
                collect_source(conn, clients, source, now, |ctx| {
                    Box::pin(collect_bricklink(
                        ctx,
                        &watched,
                        &mut budgets.bricklink,
                        day,
                    ))
                })
                .await?
            }
            _ => {
                collect_source(conn, clients, source, now, |ctx| {
                    Box::pin(collect_brickowl(ctx, &watched, &mut budgets, day))
                })
                .await?
            }
        };
        reports.push(report);
    }

    budgets.save(conn, now)?;
    Ok(RunReport {
        day,
        watched_sets: watched.len(),
        sources: reports,
    })
}

// ----- One source -----

/// What a source collector needs.
struct Ctx<'a> {
    conn: &'a Connection,
    clients: &'a Clients,
    now: Timestamp,
}

/// What a source collector returns.
#[derive(Default)]
struct Outcome {
    saved: u32,
    /// Set when the source stopped before the end (quota...).
    stopped_early: Option<String>,
}

type SourceFuture<'f> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Outcome, SourceFailure>> + 'f>>;

/// An error that ends one source but not the run.
enum SourceFailure {
    /// The database failed: nothing more can be saved, stop the whole run.
    Fatal(CollectError),
    /// The source failed (network, parse, API error): record it and go on.
    Source(String),
}

impl From<CollectError> for SourceFailure {
    fn from(error: CollectError) -> Self {
        match error {
            CollectError::Source(error) => SourceFailure::Source(error.to_string()),
            other => SourceFailure::Fatal(other),
        }
    }
}

impl From<brickstreet_store::StoreError> for SourceFailure {
    fn from(error: brickstreet_store::StoreError) -> Self {
        SourceFailure::Fatal(error.into())
    }
}

impl From<SourceError> for SourceFailure {
    fn from(error: SourceError) -> Self {
        SourceFailure::Source(error.to_string())
    }
}

/// Runs one source collector between a `collection_runs` start and finish,
/// then moves its network events into `network_log`.
async fn collect_source<'a, F>(
    conn: &'a Connection,
    clients: &'a Clients,
    source: Source,
    now: Timestamp,
    collector: F,
) -> Result<SourceReport, CollectError>
where
    F: for<'c> FnOnce(&'c Ctx<'a>) -> SourceFuture<'c>,
{
    let run_id = network_log::start_run(conn, source, now)?;
    let ctx = Ctx { conn, clients, now };
    let result = collector(&ctx).await;
    let calls = save_network_events(conn, clients)?;

    let (outcome, saved, detail) = match result {
        Ok(Outcome {
            saved,
            stopped_early: None,
        }) => (RunOutcome::Ok, saved, None),
        Ok(Outcome {
            saved,
            stopped_early: Some(why),
        }) => (RunOutcome::Partial, saved, Some(why)),
        Err(SourceFailure::Source(why)) => (RunOutcome::Failed, 0, Some(why)),
        Err(SourceFailure::Fatal(error)) => {
            network_log::finish_run(
                conn,
                run_id,
                now,
                calls,
                RunOutcome::Failed,
                Some("database error"),
            )?;
            return Err(error);
        }
    };
    network_log::finish_run(conn, run_id, now, calls, outcome, detail.as_deref())?;
    Ok(SourceReport {
        source,
        outcome,
        calls,
        saved,
        detail,
    })
}

/// Records a source without keys as skipped.
fn record_skip(
    conn: &Connection,
    source: Source,
    now: Timestamp,
    reason: &str,
) -> Result<SourceReport, CollectError> {
    let run_id = network_log::start_run(conn, source, now)?;
    network_log::finish_run(conn, run_id, now, 0, RunOutcome::Skipped, Some(reason))?;
    Ok(SourceReport {
        source,
        outcome: RunOutcome::Skipped,
        calls: 0,
        saved: 0,
        detail: Some(reason.to_string()),
    })
}

/// Writes the pending network events to `network_log`; returns how many.
fn save_network_events(conn: &Connection, clients: &Clients) -> Result<u32, CollectError> {
    let events = clients.journal().take();
    for event in &events {
        network_log::record(
            conn,
            &NetworkEntry {
                at: event.at,
                host: event.host.clone(),
                method: event.method.clone(),
                path_redacted: event.redacted_path.clone(),
                status: event.status,
                purpose: event.purpose.to_string(),
            },
        )?;
    }
    Ok(events.len() as u32)
}

/// Asks the budget for one call. `Ok(())` = go; `Err(why)` = stop this source.
async fn acquire(budget: &mut CallBudget, now: Timestamp) -> Result<(), String> {
    loop {
        match budget.try_acquire(Priority::Watchlist, now) {
            BudgetDecision::Allowed => return Ok(()),
            // A per-second throttle: wait, then ask again.
            BudgetDecision::WaitFor(pause) => tokio::time::sleep(pause).await,
            BudgetDecision::ReservedForHigherPriority => {
                return Err(format!(
                    "{}: rest of today's quota is reserved",
                    budget.label
                ));
            }
            BudgetDecision::ExhaustedForToday => {
                return Err(format!(
                    "{}: daily quota used up, will continue tomorrow",
                    budget.label
                ));
            }
        }
    }
}

/// Turns "the server says quota exceeded" into a polite stop instead of a failure.
fn quota_stop(
    error: SourceError,
    budget: &mut CallBudget,
    now: Timestamp,
) -> Result<String, SourceFailure> {
    match error {
        SourceError::QuotaExceeded { .. } => {
            budget.mark_exhausted(now);
            Ok(format!(
                "{}: the server says today's quota is used up",
                budget.label
            ))
        }
        other => Err(other.into()),
    }
}

// ----- ECB -----

async fn collect_ecb(ctx: &Ctx<'_>, day: Date) -> Result<Outcome, SourceFailure> {
    const MARKER: &str = "ecb_checked";
    if state::done_on(ctx.conn, MARKER, day)? {
        return Ok(Outcome::default());
    }
    let rates = ctx.clients.ecb.fetch_daily().await?;
    let mut saved = 0;
    for currency in rates.currencies() {
        let Some(per_eur_e8) = rates.per_eur_e8(currency) else {
            continue;
        };
        let per_eur_e8 = i64::try_from(per_eur_e8).map_err(|_| {
            SourceFailure::Source(format!("ECB rate for {currency} is out of range"))
        })?;
        snapshots::insert_exchange_rate(
            ctx.conn,
            rates.date,
            currency,
            per_eur_e8,
            Source::Ecb,
            ctx.now,
        )?;
        saved += 1;
    }
    state::mark_done(ctx.conn, MARKER, day, ctx.now)?;
    Ok(Outcome {
        saved,
        stopped_early: None,
    })
}

// ----- Brickset -----

async fn collect_brickset(
    ctx: &Ctx<'_>,
    watched: &[WatchEntry],
    budget: &mut CallBudget,
    day: Date,
) -> Result<Outcome, SourceFailure> {
    let Some(client) = ctx.clients.brickset.as_ref() else {
        return Ok(Outcome::default());
    };
    let mut todo = Vec::new();
    for entry in watched {
        if !state::done_on(ctx.conn, &marker("brickset_checked", &entry.set_num), day)? {
            todo.push(entry.set_num.clone());
        }
    }

    let mut outcome = Outcome::default();
    for batch in todo.chunks(BRICKSET_BATCH) {
        if let Err(why) = acquire(budget, ctx.now).await {
            outcome.stopped_early = Some(why);
            break;
        }
        let params = GetSetsParams {
            set_numbers: batch.iter().map(|s| s.as_str().to_string()).collect(),
            page_size: Some(BRICKSET_BATCH as u32),
            ..GetSetsParams::default()
        };
        let page = match client.get_sets(&params, None, Purpose::PriceSnapshot).await {
            Ok(page) => page,
            Err(error) => {
                outcome.stopped_early = Some(quota_stop(error, budget, ctx.now)?);
                break;
            }
        };
        for set in &page.sets {
            let Ok(set_num) = SetNum::parse(&set.number) else {
                continue;
            };
            snapshots::update_set_dates(ctx.conn, &set_num, set.launch_date, set.exit_date)?;
            for region in Region::ALL {
                let info = match region {
                    Region::Us => &set.lego_com.us,
                    Region::Uk => &set.lego_com.uk,
                    Region::Ca => &set.lego_com.ca,
                    Region::De => &set.lego_com.de,
                };
                if let Some(price) = info.retail_price {
                    snapshots::upsert_retail_price(
                        ctx.conn,
                        &RetailPrice {
                            set_num: set_num.clone(),
                            region,
                            price,
                            first_available: info.date_first_available,
                            last_available: info.date_last_available,
                            source: Source::Brickset,
                        },
                    )?;
                    outcome.saved += 1;
                }
            }
        }
        // Mark the whole batch, found or not: a set Brickset does not know
        // must not cost a call every day.
        for set_num in batch {
            state::mark_done(ctx.conn, &marker("brickset_checked", set_num), day, ctx.now)?;
        }
    }
    Ok(outcome)
}

// ----- BrickLink -----

async fn collect_bricklink(
    ctx: &Ctx<'_>,
    watched: &[WatchEntry],
    budget: &mut CallBudget,
    day: Date,
) -> Result<Outcome, SourceFailure> {
    let Some(client) = ctx.clients.bricklink.as_ref() else {
        return Ok(Outcome::default());
    };
    let mut outcome = Outcome::default();
    'sets: for entry in watched {
        for condition in [Condition::New, Condition::Used] {
            for (guide_type, kind) in [
                (GuideType::Sold, PriceKind::Sold),
                (GuideType::Stock, PriceKind::Stock),
            ] {
                if snapshots::has_snapshot(
                    ctx.conn,
                    &entry.set_num,
                    Source::BrickLink,
                    condition,
                    kind,
                    day,
                )? {
                    continue;
                }
                if let Err(why) = acquire(budget, ctx.now).await {
                    outcome.stopped_early = Some(why);
                    break 'sets;
                }
                let query = PriceGuideQuery {
                    set_number: entry.set_num.as_str().to_string(),
                    guide_type,
                    condition,
                    currency: Some(entry.currency),
                    country_code: None,
                    region: None,
                };
                let guide = match client.price_guide(&query).await {
                    Ok(guide) => guide,
                    Err(error) => {
                        outcome.stopped_early = Some(quota_stop(error, budget, ctx.now)?);
                        break 'sets;
                    }
                };
                let inserted = snapshots::insert_snapshot(
                    ctx.conn,
                    &Snapshot {
                        set_num: entry.set_num.clone(),
                        source: Source::BrickLink,
                        condition,
                        kind,
                        currency: guide.currency,
                        min: Some(guide.min_price),
                        avg: Some(guide.avg_price),
                        max: Some(guide.max_price),
                        qty_avg: Some(guide.qty_avg_price),
                        sample_size: guide.unit_quantity,
                        observed_at: day,
                        collected_at: ctx.now,
                    },
                )?;
                outcome.saved += u32::from(inserted);
                if kind == PriceKind::Sold {
                    for detail in &guide.details {
                        // A sale without a date cannot be placed in the history.
                        let Some(date_ordered) = detail.date_ordered else {
                            continue;
                        };
                        let inserted = snapshots::insert_sale(
                            ctx.conn,
                            &Sale {
                                set_num: entry.set_num.clone(),
                                source: Source::BrickLink,
                                condition,
                                unit_price: detail.unit_price,
                                quantity: detail.quantity,
                                date_ordered,
                                country: detail.buyer_country_code.clone(),
                                collected_at: ctx.now,
                            },
                        )?;
                        outcome.saved += u32::from(inserted);
                    }
                }
            }
        }
    }
    Ok(outcome)
}

// ----- Brick Owl -----

async fn collect_brickowl(
    ctx: &Ctx<'_>,
    watched: &[WatchEntry],
    budgets: &mut Budgets,
    day: Date,
) -> Result<Outcome, SourceFailure> {
    let Some(client) = ctx.clients.brickowl.as_ref() else {
        return Ok(Outcome::default());
    };
    let mut outcome = Outcome::default();
    let mut unreadable = 0;
    for entry in watched {
        let set_marker = marker("brickowl_checked", &entry.set_num);
        if state::done_on(ctx.conn, &set_marker, day)? {
            continue;
        }

        // Brick Owl has its own ids (BOIDs): look it up once, then keep it.
        let boid = match snapshots::external_id(ctx.conn, &entry.set_num, Source::BrickOwl)? {
            Some(boid) => boid,
            None => {
                if let Err(why) = acquire(&mut budgets.brickowl_lookup, ctx.now).await {
                    outcome.stopped_early = Some(why);
                    break;
                }
                let boids = match client.lookup_set(entry.set_num.as_str()).await {
                    Ok(boids) => boids,
                    Err(error) => {
                        outcome.stopped_early =
                            Some(quota_stop(error, &mut budgets.brickowl_lookup, ctx.now)?);
                        break;
                    }
                };
                let Some(boid) = boids.into_iter().next() else {
                    // Unknown to Brick Owl: do not ask again today.
                    state::mark_done(ctx.conn, &set_marker, day, ctx.now)?;
                    continue;
                };
                snapshots::set_external_id(
                    ctx.conn,
                    &entry.set_num,
                    Source::BrickOwl,
                    &boid,
                    ctx.now,
                )?;
                boid
            }
        };

        if let Err(why) = acquire(&mut budgets.brickowl_history, ctx.now).await {
            outcome.stopped_early = Some(why);
            break;
        }
        let raw = match client.price_history(&boid).await {
            Ok(raw) => raw,
            Err(error) => {
                outcome.stopped_early =
                    Some(quota_stop(error, &mut budgets.brickowl_history, ctx.now)?);
                break;
            }
        };
        // The answer format is not documented: keep only what parses safely.
        match brickowl_parse::price_history(&raw.json) {
            Ok(aggregates) => {
                for aggregate in aggregates {
                    let Some(currency) = aggregate_currency(&aggregate) else {
                        continue;
                    };
                    let inserted = snapshots::insert_snapshot(
                        ctx.conn,
                        &Snapshot {
                            set_num: entry.set_num.clone(),
                            source: Source::BrickOwl,
                            condition: aggregate.condition,
                            kind: PriceKind::Sold,
                            currency,
                            min: aggregate.min,
                            avg: aggregate.avg,
                            max: aggregate.max,
                            qty_avg: aggregate.qty_avg,
                            sample_size: aggregate.sample_size,
                            observed_at: day,
                            collected_at: ctx.now,
                        },
                    )?;
                    outcome.saved += u32::from(inserted);
                }
            }
            Err(_) => unreadable += 1,
        }
        state::mark_done(ctx.conn, &set_marker, day, ctx.now)?;
    }
    if unreadable > 0 && outcome.stopped_early.is_none() {
        outcome.stopped_early = Some(format!(
            "{unreadable} price histories had an unknown format and were not saved"
        ));
    }
    Ok(outcome)
}

/// The currency of an aggregate, taken from its first known price.
fn aggregate_currency(aggregate: &brickowl_parse::Aggregate) -> Option<CurrencyCode> {
    [
        aggregate.avg,
        aggregate.min,
        aggregate.max,
        aggregate.qty_avg,
    ]
    .into_iter()
    .flatten()
    .map(|money| money.currency)
    .next()
}

// ----- Helpers -----

/// The UTC calendar day of `now`: snapshots are counted per UTC day, so a
/// run at 01:00 in Paris and one at 23:00 the same UTC day are the same day.
pub fn utc_day(now: Timestamp) -> Date {
    TimeZone::UTC.to_datetime(now).date()
}

/// The `collector_state` key of a per-set daily marker.
fn marker(prefix: &str, set_num: &SetNum) -> String {
    format!("{prefix}:{set_num}")
}
