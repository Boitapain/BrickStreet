//! `brickstreet schedule ...`: the daily OS task that runs `brickstreet collect`.
//!
//! To be written by the collector agent (sprint 1), on top of
//! `brickstreet_collector::schedule`.

use anyhow::bail;
use clap::Subcommand;

use crate::commands::NOT_IMPLEMENTED;
use crate::context::AppContext;

#[derive(Debug, Subcommand)]
pub enum ScheduleCommand {
    /// Install the daily task (launchd, Task Scheduler or systemd timer).
    Install,
    /// Remove the daily task.
    Uninstall,
    /// Tell whether the daily task is installed, and when it last ran.
    Status,
}

pub fn run(ctx: &AppContext, command: ScheduleCommand) -> anyhow::Result<()> {
    let _ = ctx;
    match command {
        ScheduleCommand::Install | ScheduleCommand::Uninstall | ScheduleCommand::Status => {
            bail!(NOT_IMPLEMENTED)
        }
    }
}
