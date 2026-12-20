//! `brickstreet search <query>`: find sets in the local catalog.
//!
//! To be written by the catalog agent (sprint 1), on top of
//! `brickstreet_store::repo::catalog`.

use anyhow::bail;
use clap::Args;

use crate::commands::NOT_IMPLEMENTED;
use crate::context::AppContext;

#[derive(Debug, Args)]
pub struct SearchArgs {
    /// Set number (`75192`) or words of the name (`millennium falcon`).
    pub query: String,
    /// Maximum number of results.
    #[arg(long, default_value_t = 20)]
    pub limit: usize,
}

pub fn run(ctx: &AppContext, args: SearchArgs) -> anyhow::Result<()> {
    let SearchArgs { query, limit } = args;
    let _ = (ctx, query, limit);
    bail!(NOT_IMPLEMENTED)
}
