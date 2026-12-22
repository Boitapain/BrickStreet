//! `brickstreet schedule`: install, remove or inspect the daily collection task.
//!
//! macOS (launchd), Linux (systemd user timer) and Windows (Task Scheduler).

use std::io::{BufRead, IsTerminal, Write};

use anyhow::{Context, bail};
use brickstreet_collector::schedule::{DailyJob, Platform, Scheduler, SystemRunner};
use brickstreet_store::repo::network_log;
use clap::Subcommand;

use crate::context::{AppContext, default_data_dir};

#[derive(Debug, Subcommand)]
pub enum ScheduleCommand {
    /// Install the daily task (launchd, systemd user timer or Task Scheduler).
    Install {
        /// Local time of the daily run, as HH:MM.
        #[arg(long, default_value = "09:00")]
        at: String,
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Remove the daily task.
    Uninstall,
    /// Tell whether the daily task is installed, and when it last ran.
    Status,
}

pub fn run(ctx: &AppContext, command: ScheduleCommand) -> anyhow::Result<()> {
    let runner = SystemRunner;
    let scheduler = Scheduler::for_current_os(ctx.data_dir(), &runner)?;

    match command {
        ScheduleCommand::Install { at, yes } => {
            let (hour, minute) = parse_time(&at)?;
            let job = DailyJob {
                program: std::env::current_exe()
                    .context("cannot find the path of the brickstreet binary")?,
                data_dir: ctx.data_dir().to_path_buf(),
                hour,
                minute,
            };
            println!("This will:");
            for file in scheduler.files() {
                println!("  - write {}", file.display());
            }
            println!(
                "  - run `{} collect` every day at {hour:02}:{minute:02} (local time)",
                job.program.display()
            );
            if scheduler.platform != Platform::Windows {
                println!("  - write its logs in {}", job.log_dir().display());
            }
            println!(
                "  - register it with {}",
                scheduler.platform.scheduler_name()
            );
            if !yes && !confirm()? {
                println!("Nothing installed.");
                return Ok(());
            }
            scheduler.install(&job, &default_data_dir()?)?;
            println!("Installed. Remove it any time with `brickstreet schedule uninstall`.");
        }
        ScheduleCommand::Uninstall => {
            if scheduler.uninstall()? {
                println!("Daily task removed.");
            } else {
                println!("No daily task was installed.");
            }
        }
        ScheduleCommand::Status => {
            let state = scheduler.state();
            println!(
                "Daily task ({}): {}",
                scheduler.platform.scheduler_name(),
                match (state.installed, state.loaded) {
                    (true, true) => "installed and active",
                    (true, false) =>
                        "installed but not loaded (run `brickstreet schedule install` again)",
                    (false, true) => "registered, but its file is missing (reinstall it)",
                    (false, false) => "not installed",
                }
            );
            let db = ctx.db()?;
            let runs = network_log::latest_runs(db.connection())?;
            match runs.iter().map(|run| run.started_at).max() {
                Some(last) => println!("Last collection: {last}"),
                None => println!("Last collection: never"),
            }
        }
    }
    Ok(())
}

/// Parses "HH:MM" (24-hour clock).
fn parse_time(text: &str) -> anyhow::Result<(u8, u8)> {
    let parsed = text
        .split_once(':')
        .and_then(|(h, m)| Some((h.parse::<u8>().ok()?, m.parse::<u8>().ok()?)));
    match parsed {
        Some((hour, minute)) if hour < 24 && minute < 60 => Ok((hour, minute)),
        _ => bail!("invalid time {text:?}: expected HH:MM, e.g. 09:00"),
    }
}

/// Asks "Install? [y/N]". Without a terminal, answers no.
fn confirm() -> anyhow::Result<bool> {
    if !std::io::stdin().is_terminal() {
        println!("Not a terminal: re-run with --yes to install.");
        return Ok(false);
    }
    print!("Install? [y/N] ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(matches!(answer.trim(), "y" | "Y" | "yes" | "oui" | "o"))
}

#[cfg(test)]
mod tests {
    use super::parse_time;

    #[test]
    fn parses_valid_times_only() {
        assert_eq!(parse_time("09:00").unwrap(), (9, 0));
        assert_eq!(parse_time("23:59").unwrap(), (23, 59));
        assert!(parse_time("24:00").is_err());
        assert!(parse_time("9h").is_err());
    }
}
