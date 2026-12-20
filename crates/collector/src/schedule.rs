//! The OS scheduled task that runs `brickstreet collect` every day.
//!
//! To be written by the collector agent (sprint 1). Planned content:
//!
//! - macOS: a launchd agent in `~/Library/LaunchAgents` (`StartCalendarInterval`;
//!   launchd runs a missed job when the Mac wakes up);
//! - Windows: a Task Scheduler task ("run as soon as possible after a missed
//!   start");
//! - Linux: a systemd user service + timer with `Persistent=true`;
//! - `install`, `uninstall` and `status` for `brickstreet schedule ...`.
//!
//! Tests must never install a real task: generate the files/commands as
//! text and test that text.
