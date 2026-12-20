//! Collector state kept between runs, in the `collector_state` table.
//!
//! The collector is a short-lived process started once a day by the OS, so
//! anything it must remember lives in the database:
//!
//! | Key | Value |
//! |---|---|
//! | `budgets` | the daily call budgets of every source, as JSON ([`Budgets`]) |
//! | `brickset_checked:<set>` | UTC day Brickset was last asked about the set |
//! | `brickowl_checked:<set>` | UTC day Brick Owl was last asked about the set |
//! | `ecb_checked` | UTC day the ECB rates were last downloaded |

use brickstreet_sources::CallBudget;
use brickstreet_store::rusqlite::{Connection, OptionalExtension, params};
use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::CollectError;

/// Reads a value, or `None` if the key was never written.
pub fn get(conn: &Connection, key: &str) -> Result<Option<String>, CollectError> {
    Ok(conn
        .query_row(
            "SELECT value FROM collector_state WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .map_err(brickstreet_store::StoreError::from)?)
}

/// Writes (or replaces) a value.
pub fn set(conn: &Connection, key: &str, value: &str, now: Timestamp) -> Result<(), CollectError> {
    let now = Timestamp::from_second(now.as_second()).unwrap_or(now);
    conn.execute(
        "INSERT INTO collector_state (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, now],
    )
    .map_err(brickstreet_store::StoreError::from)?;
    Ok(())
}

/// True if the marker `key` holds `day` (the work was already done that day).
pub fn done_on(conn: &Connection, key: &str, day: Date) -> Result<bool, CollectError> {
    Ok(get(conn, key)?.as_deref() == Some(day.to_string().as_str()))
}

/// Marks the work behind `key` as done on `day`.
pub fn mark_done(
    conn: &Connection,
    key: &str,
    day: Date,
    now: Timestamp,
) -> Result<(), CollectError> {
    set(conn, key, &day.to_string(), now)
}

/// The daily call budget of each quota bucket (see `brickstreet_sources::budget`).
///
/// Saved after every run, so two runs on the same day (the scheduled one and
/// a manual `brickstreet collect`) share one quota.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budgets {
    pub brickset: CallBudget,
    pub bricklink: CallBudget,
    pub brickowl_lookup: CallBudget,
    pub brickowl_history: CallBudget,
    pub brickowl_availability: CallBudget,
}

impl Default for Budgets {
    /// The documented quotas of each source (PRD §4).
    fn default() -> Self {
        Budgets {
            brickset: CallBudget::brickset_get_sets(),
            bricklink: CallBudget::bricklink(),
            brickowl_lookup: CallBudget::brickowl_id_lookup(),
            brickowl_history: CallBudget::brickowl_price_history(),
            brickowl_availability: CallBudget::brickowl_availability(),
        }
    }
}

const BUDGETS_KEY: &str = "budgets";

impl Budgets {
    /// Loads the saved budgets. A missing or unreadable value gives the
    /// defaults: losing today's count only means trusting the server's own
    /// "quota exceeded" answer, which the collector handles.
    pub fn load(conn: &Connection) -> Result<Budgets, CollectError> {
        Ok(get(conn, BUDGETS_KEY)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default())
    }

    /// Saves the budgets for the next run.
    pub fn save(&self, conn: &Connection, now: Timestamp) -> Result<(), CollectError> {
        let json = serde_json::to_string(self)
            .map_err(|e| CollectError::Internal(format!("cannot save budgets: {e}")))?;
        set(conn, BUDGETS_KEY, &json, now)
    }
}
