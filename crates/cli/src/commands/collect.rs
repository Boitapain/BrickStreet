//! `brickstreet collect`: one collection run for the watched sets.
//!
//! This is the command the OS scheduler runs every day (`brickstreet schedule
//! install`). It can also be run by hand: a second run on the same day only
//! fills what is missing and costs no extra call.

use brickstreet_collector::clients::{Clients, Endpoints};
use brickstreet_collector::collect;
use clap::Args;
use jiff::Timestamp;

use crate::context::{self, AppContext};

#[derive(Debug, Args)]
pub struct CollectArgs {
    /// Plan the run and print it, without any network call or database write.
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(ctx: &AppContext, args: CollectArgs) -> anyhow::Result<()> {
    let clients = Clients::from_secrets(ctx.secrets(), &endpoints_from_env())?;
    let db = ctx.db()?;
    let conn = db.connection();

    if args.dry_run {
        let plan = collect::dry_run(conn, &clients)?;
        println!("Dry run: no network call, nothing saved.");
        println!("Watched sets: {}", plan.watched_sets.len());
        for (source, estimate) in plan.sources {
            match estimate {
                Ok(calls) => println!("  {:<10} up to {calls} calls", source.label()),
                Err(reason) => println!("  {:<10} skipped: {reason}", source.label()),
            }
        }
        if plan.watched_sets.is_empty() {
            println!("Nothing to collect: add sets with `brickstreet watch add <set>`.");
        }
        return Ok(());
    }

    let report = context::block_on(collect::run(conn, &clients, Timestamp::now()))??;
    println!(
        "Collection of {} (UTC) for {} watched sets:",
        report.day, report.watched_sets
    );
    for source in &report.sources {
        println!("  {source}");
    }
    if report.watched_sets == 0 {
        println!(
            "Only exchange rates were collected: add sets with `brickstreet watch add <set>`."
        );
    }
    Ok(())
}

/// API addresses. Production by default; the `BRICKSTREET_*_URL` variables
/// exist only so tests can point the collector at local fake servers.
fn endpoints_from_env() -> Endpoints {
    let mut endpoints = Endpoints::default();
    let overrides = [
        ("BRICKSTREET_BRICKSET_URL", &mut endpoints.brickset),
        ("BRICKSTREET_BRICKLINK_URL", &mut endpoints.bricklink),
        ("BRICKSTREET_BRICKOWL_URL", &mut endpoints.brickowl),
        ("BRICKSTREET_ECB_URL", &mut endpoints.ecb),
    ];
    for (variable, slot) in overrides {
        if let Ok(url) = std::env::var(variable) {
            *slot = url;
        }
    }
    endpoints
}
