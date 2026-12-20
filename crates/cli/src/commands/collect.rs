//! `brickstreet collect`: one daily collection run (what the OS scheduler calls).
//!
//! To be written by the collector agent (sprint 1), on top of
//! `brickstreet_collector::collect` and [`crate::context::block_on`].

use anyhow::bail;
use clap::Args;

use crate::commands::NOT_IMPLEMENTED;
use crate::context::AppContext;

#[derive(Debug, Args)]
pub struct CollectArgs {
    /// Plan the run and print it, without any network call or database write.
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(ctx: &AppContext, args: CollectArgs) -> anyhow::Result<()> {
    let CollectArgs { dry_run } = args;
    let _ = (ctx, dry_run);
    bail!(NOT_IMPLEMENTED)
}
