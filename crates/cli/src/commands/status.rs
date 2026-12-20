//! `brickstreet status`: data health (catalog size, watched sets, freshness, gaps).
//!
//! The numbers come from [`brickstreet_store::repo::status::summary`]; this
//! module only adds the keys (configured or not) and prints the result,
//! either as readable sections or as JSON (`--json`) for scripts.

use brickstreet_store::repo::status::{DataStatus, GAP_WINDOW_DAYS};
use brickstreet_store::repo::{self, now_utc};
use clap::Args;
use serde_json::{Value, json};

use crate::commands::keys;
use crate::context::AppContext;

#[derive(Debug, Args)]
pub struct StatusArgs {
    /// Print machine-readable JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

pub fn run(ctx: &AppContext, args: StatusArgs) -> anyhow::Result<()> {
    let keys = keys::key_statuses(ctx)?;
    let report = {
        let db = ctx.db()?;
        repo::status::summary(db.connection(), now_utc())?
    };

    if args.json {
        let output = to_json(ctx, &keys, &report);
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        print_text(ctx, &keys, &report);
    }
    Ok(())
}

/// The readable report, one section per topic.
fn print_text(
    ctx: &AppContext,
    keys: &[(brickstreet_store::SecretName, bool)],
    report: &DataStatus,
) {
    println!("Data folder: {}", ctx.data_dir().display());

    let configured = keys.iter().filter(|(_, is_set)| *is_set).count();
    println!(
        "Keys:        {configured}/{} configured in {} (details: brickstreet keys list)",
        keys.len(),
        keys::store_name()
    );
    println!("Catalog:     {} sets", report.catalog_sets);

    println!();
    println!("Watchlist ({} sets)", report.watched.len());
    if report.watched.is_empty() {
        println!("  No watched sets. Add one with: brickstreet watch add <SET>");
    }
    for set in &report.watched {
        let last = match set.last_snapshot {
            Some(day) => format!("last snapshot {day}"),
            None => "no snapshot yet".to_string(),
        };
        println!(
            "  {:<10} {:<30} {:>4} snapshots {:>5} sales  {last}, {} of {} days missing",
            set.set_num.as_str(),
            shorten(&set.set_name, 30),
            set.snapshots,
            set.sales,
            set.missing_days,
            set.window_days,
        );
    }

    println!();
    println!("Last collection runs");
    if report.last_runs.is_empty() {
        println!("  None yet. Run: brickstreet collect");
    }
    for run in &report.last_runs {
        let finished = match run.finished_at {
            Some(at) => format!("finished {at}"),
            None => format!("started {}, not finished", run.started_at),
        };
        println!(
            "  {:<12} {:<8} {finished}, {} calls",
            run.source.label(),
            run.status.as_str(),
            run.calls_used
        );
        if let Some(detail) = &run.detail {
            println!("  {:<12} {detail}", "");
        }
    }

    println!();
    println!("Network, last 24 hours");
    if report.network_last_24h.is_empty() {
        println!("  No requests.");
    }
    for host in &report.network_last_24h {
        println!("  {:<30} {:>5} requests", host.host, host.requests);
    }
}

/// The same report as JSON. Key values never appear: only `configured: bool`.
fn to_json(
    ctx: &AppContext,
    keys: &[(brickstreet_store::SecretName, bool)],
    report: &DataStatus,
) -> Value {
    json!({
        "data_dir": ctx.data_dir().display().to_string(),
        "keys": keys.iter().map(|(name, is_set)| json!({
            "name": name.as_str(),
            "label": name.label(),
            "source": name.source().as_str(),
            "configured": is_set,
        })).collect::<Vec<_>>(),
        "catalog_sets": report.catalog_sets,
        "gap_window_days": GAP_WINDOW_DAYS,
        "watched": report.watched.iter().map(|set| json!({
            "set_num": set.set_num.as_str(),
            "name": set.set_name,
            "snapshots": set.snapshots,
            "sales": set.sales,
            "last_snapshot": set.last_snapshot.map(|day| day.to_string()),
            "window_days": set.window_days,
            "missing_days": set.missing_days,
        })).collect::<Vec<_>>(),
        "last_runs": report.last_runs.iter().map(|run| json!({
            "source": run.source.as_str(),
            "status": run.status.as_str(),
            "started_at": run.started_at.to_string(),
            "finished_at": run.finished_at.map(|at| at.to_string()),
            "calls_used": run.calls_used,
            "detail": run.detail,
        })).collect::<Vec<_>>(),
        "network_last_24h": report.network_last_24h.iter().map(|host| json!({
            "host": host.host,
            "requests": host.requests,
        })).collect::<Vec<_>>(),
    })
}

/// Cuts a long set name so the columns stay aligned.
fn shorten(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max_chars - 1).collect();
        format!("{cut}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_are_shortened_on_a_char_boundary() {
        assert_eq!(shorten("Titanic", 30), "Titanic");
        assert_eq!(shorten("Échelle géante", 5), "Éche…");
    }
}
