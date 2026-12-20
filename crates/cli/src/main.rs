//! `brickstreet` command-line entry point: parse the arguments, then dispatch.
//!
//! The commands themselves live in the `brickstreet_cli` library
//! (`src/commands/`), one module per subcommand.

use brickstreet_cli::AppContext;
use brickstreet_cli::commands::{catalog, collect, keys, schedule, search, status, watch};
use clap::{Parser, Subcommand};

/// BrickStreet: local market data and signals for LEGO collectors and resellers.
///
/// Everything stays on this computer: the database is encrypted and API keys
/// live in the OS keychain.
#[derive(Debug, Parser)]
// `version` without a value prints the crate version, which is the workspace version.
#[command(name = "brickstreet", version, propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Manage API keys and tokens in the OS keychain.
    #[command(subcommand)]
    Keys(keys::KeysCommand),
    /// Manage the local catalog of LEGO sets.
    #[command(subcommand)]
    Catalog(catalog::CatalogCommand),
    /// Search the local catalog by set number or name.
    Search(search::SearchArgs),
    /// Manage the watchlist and its price targets.
    #[command(subcommand)]
    Watch(watch::WatchCommand),
    /// Collect today's market data (normally run by the daily scheduled task).
    Collect(collect::CollectArgs),
    /// Install, remove or inspect the daily scheduled task.
    #[command(subcommand)]
    Schedule(schedule::ScheduleCommand),
    /// Show the health of the local data.
    Status(status::StatusArgs),
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let ctx = AppContext::from_env()?;
    match cli.command {
        Command::Keys(command) => keys::run(&ctx, command),
        Command::Catalog(command) => catalog::run(&ctx, command),
        Command::Search(args) => search::run(&ctx, args),
        Command::Watch(command) => watch::run(&ctx, command),
        Command::Collect(args) => collect::run(&ctx, args),
        Command::Schedule(command) => schedule::run(&ctx, command),
        Command::Status(args) => status::run(&ctx, args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// clap checks the whole command definition (duplicate flags, bad defaults...).
    #[test]
    fn command_line_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
