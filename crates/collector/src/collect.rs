//! One collection run.
//!
//! To be written by the collector agent (sprint 1). Planned content:
//!
//! - read the work list from the store: collection, then watchlist, then
//!   "retiring soon" sets (`brickstreet_store::repo::watchlist`...);
//! - plan calls per source with `brickstreet_sources::CallBudget` (priorities,
//!   daily quotas), and persist the budgets between runs;
//! - fetch prices (BrickLink price guide sold + stock, Brick Owl), exchange
//!   rates (ECB) and write snapshots and sales
//!   (`brickstreet_store::repo::snapshots`);
//! - catch up missed days (machine asleep or off), within the 6 months of
//!   BrickLink sales history;
//! - record a `collection_runs` row per source and every request in the
//!   network journal (`brickstreet_store::repo::network_log`);
//! - evaluate watchlist targets and raise alerts;
//! - support a dry run (`brickstreet collect --dry-run`): plan and print,
//!   no network call, no write.
