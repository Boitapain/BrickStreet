//! Data health repository: what `brickstreet status` and the "Data health"
//! screen show.
//!
//! To be written in sprint 1 (status command). Planned content:
//!
//! - counts: sets in the catalog, watched sets, snapshots, sales;
//! - freshness: last successful run per source (`collection_runs`), age of the
//!   latest snapshot per watched set;
//! - gaps: days without a snapshot for a watched set (for the catch-up step).
