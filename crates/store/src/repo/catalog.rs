//! Catalog repository: the `sets` table (and themes, from migration 0002).
//!
//! To be written by the catalog agent (sprint 1). Planned content:
//!
//! - upsert sets read from the Rebrickable CSV dump (`sets.csv`) and from
//!   Brickset, in one transaction per sync (thousands of rows);
//! - upsert themes (migration `0002_catalog.sql`);
//! - search sets by number or name for `brickstreet search` and the app;
//! - look up one set by [`SetNum`](brickstreet_core::SetNum).
