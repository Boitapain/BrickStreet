//! Network journal repository: the `network_log` table (PRD principle 1).
//!
//! To be written by the collector agent (sprint 1). Planned content:
//!
//! - persist the `NetworkEvent`s reported by `brickstreet_sources` (an
//!   observer that writes each event as one row: time, host, method, redacted
//!   path, status, purpose). Paths are already redacted by the sources crate;
//!   never store anything else from the request;
//! - read the latest events for the "Network log" screen;
//! - prune old rows.
