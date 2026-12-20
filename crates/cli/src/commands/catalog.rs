//! `brickstreet catalog sync`: download the Rebrickable catalog into the database.
//!
//! To be written by the catalog agent (sprint 1). Use
//! `brickstreet_store::repo::catalog` for the writes and
//! [`crate::context::block_on`] for the async download.

use anyhow::bail;
use clap::Subcommand;

use crate::commands::NOT_IMPLEMENTED;
use crate::context::AppContext;

#[derive(Debug, Subcommand)]
pub enum CatalogCommand {
    /// Download the Rebrickable catalog (at most once a day) and update the local sets.
    Sync {
        /// Download even if the catalog was synced less than a day ago.
        #[arg(long)]
        force: bool,
    },
}

pub fn run(ctx: &AppContext, command: CatalogCommand) -> anyhow::Result<()> {
    let _ = ctx;
    match command {
        CatalogCommand::Sync { force } => {
            let _ = force;
            bail!(NOT_IMPLEMENTED)
        }
    }
}
