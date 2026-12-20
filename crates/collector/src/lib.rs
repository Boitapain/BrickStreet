//! Daily collection, catch-up and price alerts (PRD §4 "Collecte quotidienne").
//!
//! The collector is a short-lived process: the OS scheduler (launchd on macOS,
//! Task Scheduler on Windows, a systemd user timer on Linux) runs
//! `brickstreet collect` once a day, even when the screen is locked. It shares
//! this crate with the Tauri app, so both collect the same way.
//!
//! - [`collect`]: one collection run (snapshots for watched sets, catch-up of
//!   missed days, price alerts), within each source's daily call budget.
//! - [`schedule`]: install, remove and inspect the OS scheduled task.
//!
//! To be written by the collector agent (sprint 1).

pub mod collect;
pub mod schedule;
