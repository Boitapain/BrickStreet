//! Daily collection, catch-up and OS scheduling (PRD §4 "Collecte quotidienne").
//!
//! The collector is a short-lived process: the OS scheduler (launchd on macOS,
//! later Task Scheduler on Windows and a systemd user timer on Linux) runs
//! `brickstreet collect` once a day, even when the screen is locked.
//!
//! - [`collect`]: one collection run for the watched sets, within each
//!   source's daily call budget.
//! - [`schedule`]: install, remove and inspect the OS scheduled task.
//! - [`clients`]: API clients built from the keys the user saved.
//! - [`state`]: what the collector remembers between runs.

pub mod brickowl_parse;
pub mod clients;
pub mod collect;
pub mod schedule;
pub mod state;

use brickstreet_sources::SourceError;
use brickstreet_store::{SecretError, StoreError};

/// Everything that can stop a collection run.
///
/// Errors of a single source do not stop the run: they are recorded in
/// `collection_runs` and the other sources go on. Only database and
/// keychain errors end the run, because nothing could be saved anyway.
#[derive(Debug, thiserror::Error)]
pub enum CollectError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("scheduler: {0}")]
    Schedule(String),
    #[error("{0}")]
    Internal(String),
}
