//! One module per subcommand.
//!
//! Each module owns its command-line arguments (a clap `Args` struct or
//! `Subcommand` enum) and exposes `pub fn run(ctx: &AppContext, ...) ->
//! anyhow::Result<()>`. Adding a flag to a command only touches its module.

pub mod catalog;
pub mod collect;
pub mod keys;
pub mod schedule;
pub mod search;
pub mod status;
pub mod watch;
