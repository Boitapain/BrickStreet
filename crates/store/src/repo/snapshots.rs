//! Market data repository: `price_snapshots`, `sales` and `retail_prices`.
//!
//! To be written by the collector agent (sprint 1). Planned content:
//!
//! - write one aggregated price snapshot per set / source / condition / kind /
//!   day (the `UNIQUE` constraint makes re-running the collector safe);
//! - write individual dated sales (BrickLink `date_ordered`), without duplicates;
//! - write official retail prices per region (Brickset);
//! - read them back: latest snapshot per set, price history for charts,
//!   sales over a period.
//!
//! Money columns are integer minor units plus a currency code: convert with
//! [`Money`](brickstreet_core::Money), never with floats.
