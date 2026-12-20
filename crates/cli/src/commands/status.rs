//! `brickstreet status`: data health (catalog size, watched sets, freshness, gaps).
//!
//! To be written in sprint 1, on top of `brickstreet_store::repo::status`.

use anyhow::bail;
use clap::Args;

use crate::commands::NOT_IMPLEMENTED;
use crate::context::AppContext;

#[derive(Debug, Args)]
pub struct StatusArgs {}

pub fn run(ctx: &AppContext, args: StatusArgs) -> anyhow::Result<()> {
    let StatusArgs {} = args;
    let _ = ctx;
    bail!(NOT_IMPLEMENTED)
}
