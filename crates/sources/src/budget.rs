//! Daily call budgets, so we never exceed a source's quota.
//!
//! Several sources limit how many calls a key may make per day (Brickset:
//! 100 `getSets` per day, impossible to raise) or per second (Rebrickable:
//! about one request per second). The collector asks a [`CallBudget`] before
//! every call.
//!
//! Budgets are shared between **priorities**. The user's collection matters
//! most, then the watchlist, then the "retiring soon" board. A lower priority
//! may only spend part of the day's budget, so it can never starve a higher
//! one:
//!
//! | Priority     | May spend up to (default) |
//! |--------------|---------------------------|
//! | `Collection` | 100 % of the daily limit  |
//! | `Watchlist`  | 85 %                      |
//! | `Retiring`   | 60 %                      |
//!
//! This module is *pure logic*: it never reads the clock itself. The current
//! time is always passed in as `now`, which makes it easy to test.
//!
//! The day boundary is midnight **UTC**. Brick Owl documents a reset at
//! 00:00 UTC; Brickset and BrickLink do not say, so UTC is our assumption.

use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::Offset;
use serde::{Deserialize, Serialize};

/// What a call is for. Declared from most to least important, so
/// `Priority::Collection < Priority::Watchlist` (smaller = more important).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Priority {
    Collection,
    Watchlist,
    Retiring,
}

/// The answer to "may I make this call now?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetDecision {
    /// Go ahead (and, with `try_acquire`, the call has been counted).
    Allowed,
    /// Too soon after the previous call: wait this long, then ask again.
    WaitFor(Duration),
    /// The share of today's budget for this priority is used up; the rest
    /// is kept for more important work.
    ReservedForHigherPriority,
    /// Nothing left today. Try again after midnight UTC.
    ExhaustedForToday,
}

/// Demand for calls, per priority, used by [`CallBudget::plan`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Demand {
    pub collection: u32,
    pub watchlist: u32,
    pub retiring: u32,
}

/// How many calls each priority may make, as computed by [`CallBudget::plan`].
pub type Plan = Demand;

/// A quota bucket for one source (or one endpoint, when the source has
/// per-endpoint quotas like Brick Owl).
///
/// It derives `Serialize`/`Deserialize` so the store can save it between
/// runs: the collector is a short-lived process launched by the OS scheduler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallBudget {
    /// Human-readable name, e.g. `"Brickset getSets"`.
    pub label: String,
    /// Maximum calls per UTC day, or `None` when the source has no daily cap.
    daily_limit: Option<u32>,
    /// Minimum time between two calls (throttle), if any.
    min_interval: Option<Duration>,
    /// Percentage of the daily limit the `Watchlist` priority may use.
    watchlist_share: u8,
    /// Percentage of the daily limit the `Retiring` priority may use.
    retiring_share: u8,
    /// The UTC day `used` refers to.
    day: Option<Date>,
    used: u32,
    last_call: Option<Timestamp>,
}

impl CallBudget {
    /// A budget with the default priority shares (85 % / 60 %).
    pub fn new(
        label: impl Into<String>,
        daily_limit: Option<u32>,
        min_interval: Option<Duration>,
    ) -> Self {
        CallBudget {
            label: label.into(),
            daily_limit,
            min_interval,
            watchlist_share: 85,
            retiring_share: 60,
            day: None,
            used: 0,
            last_call: None,
        }
    }

    /// Brickset: 100 `getSets` calls per day, a hard limit (PRD §4).
    pub fn brickset_get_sets() -> Self {
        Self::new("Brickset getSets", Some(100), None)
    }

    /// BrickLink: about 5,000 calls per day (PRD §4, not in the API docs).
    pub fn bricklink() -> Self {
        Self::new("BrickLink", Some(5_000), None)
    }

    /// Brick Owl `catalog/price_history`: 8,000 per day (API docs).
    pub fn brickowl_price_history() -> Self {
        Self::new("Brick Owl price_history", Some(8_000), None)
    }

    /// Brick Owl `catalog/availability`: 2,000 per day (API docs).
    pub fn brickowl_availability() -> Self {
        Self::new("Brick Owl availability", Some(2_000), None)
    }

    /// Brick Owl `catalog/id_lookup`: 10,000 per day (API docs).
    pub fn brickowl_id_lookup() -> Self {
        Self::new("Brick Owl id_lookup", Some(10_000), None)
    }

    /// Rebrickable API: no published daily cap, but about one request per
    /// second, and the API is described as heavily overloaded.
    pub fn rebrickable() -> Self {
        Self::new("Rebrickable API", None, Some(Duration::from_secs(1)))
    }

    /// Changes the shares of the lower priorities (percentages, clamped to
    /// 0..=100). `retiring` is also capped by `watchlist` so the ordering of
    /// priorities always holds.
    pub fn with_shares(mut self, watchlist: u8, retiring: u8) -> Self {
        self.watchlist_share = watchlist.min(100);
        self.retiring_share = retiring.min(self.watchlist_share);
        self
    }

    /// The maximum number of calls *in total today* after which `priority`
    /// must stop. `None` means unlimited.
    pub fn cap_for(&self, priority: Priority) -> Option<u32> {
        let limit = self.daily_limit?;
        let share = match priority {
            Priority::Collection => 100,
            Priority::Watchlist => self.watchlist_share,
            Priority::Retiring => self.retiring_share,
        };
        // u64 avoids overflow for large limits; the result fits back in u32.
        Some((u64::from(limit) * u64::from(share) / 100) as u32)
    }

    /// Calls already made today (0 if the stored day is not today).
    pub fn used_today(&self, now: Timestamp) -> u32 {
        if self.day == Some(utc_day(now)) {
            self.used
        } else {
            0
        }
    }

    /// Calls left today for the highest priority, or `None` if unlimited.
    pub fn remaining_today(&self, now: Timestamp) -> Option<u32> {
        self.daily_limit
            .map(|limit| limit.saturating_sub(self.used_today(now)))
    }

    /// Answers "may I call now?" *without* counting the call.
    pub fn check(&self, priority: Priority, now: Timestamp) -> BudgetDecision {
        let used = self.used_today(now);
        if let Some(limit) = self.daily_limit
            && used >= limit
        {
            return BudgetDecision::ExhaustedForToday;
        }
        if let Some(cap) = self.cap_for(priority)
            && used >= cap
        {
            return BudgetDecision::ReservedForHigherPriority;
        }
        if let (Some(interval), Some(last)) = (self.min_interval, self.last_call) {
            // The conversion to `std::time::Duration` fails if `now` is before
            // `last` (the clock went back): treat that as "no time elapsed"
            // and ask to wait the full interval.
            let elapsed = Duration::try_from(now.duration_since(last)).unwrap_or(Duration::ZERO);
            if elapsed < interval {
                return BudgetDecision::WaitFor(interval - elapsed);
            }
        }
        BudgetDecision::Allowed
    }

    /// Like [`check`](Self::check), but when the answer is `Allowed` the call
    /// is counted immediately. Call this right before sending the request.
    pub fn try_acquire(&mut self, priority: Priority, now: Timestamp) -> BudgetDecision {
        let decision = self.check(priority, now);
        if decision == BudgetDecision::Allowed {
            let today = utc_day(now);
            if self.day != Some(today) {
                self.day = Some(today);
                self.used = 0;
            }
            self.used += 1;
            self.last_call = Some(now);
        }
        decision
    }

    /// The source said "quota exceeded" even though we thought we had calls
    /// left (another app may share the key). Trust the server: mark today's
    /// budget as fully used.
    pub fn mark_exhausted(&mut self, now: Timestamp) {
        if let Some(limit) = self.daily_limit {
            self.day = Some(utc_day(now));
            self.used = limit;
        }
    }

    /// Splits what is left of today's budget between the priorities, most
    /// important first, respecting each priority's share.
    ///
    /// Example: Brickset (100/day), nothing used yet, demand of 30 collection,
    /// 70 watchlist and 50 retiring calls -> plan of 30, 55, 0 (the watchlist
    /// stops at 85 calls in total; retiring would need total < 60).
    pub fn plan(&self, now: Timestamp, demand: Demand) -> Plan {
        let Some(_) = self.daily_limit else {
            return demand; // No daily cap: everybody gets what they asked.
        };
        let mut total = self.used_today(now);
        let mut grant = |priority: Priority, wanted: u32| -> u32 {
            let cap = self.cap_for(priority).unwrap_or(u32::MAX);
            let given = wanted.min(cap.saturating_sub(total));
            total += given;
            given
        };
        Plan {
            collection: grant(Priority::Collection, demand.collection),
            watchlist: grant(Priority::Watchlist, demand.watchlist),
            retiring: grant(Priority::Retiring, demand.retiring),
        }
    }
}

/// The calendar day of `now` in UTC (our quota day, see the module docs).
fn utc_day(now: Timestamp) -> Date {
    Offset::UTC.to_datetime(now).date()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::SignedDuration;

    fn at(day: i8, hour: i8, min: i8, sec: i8) -> Timestamp {
        let civil = jiff::civil::date(2026, 12, day).at(hour, min, sec, 0);
        Offset::UTC.to_timestamp(civil).unwrap()
    }

    #[test]
    fn priorities_are_ordered_most_important_first() {
        assert!(Priority::Collection < Priority::Watchlist);
        assert!(Priority::Watchlist < Priority::Retiring);
    }

    #[test]
    fn caps_follow_the_shares() {
        let b = CallBudget::brickset_get_sets();
        assert_eq!(b.cap_for(Priority::Collection), Some(100));
        assert_eq!(b.cap_for(Priority::Watchlist), Some(85));
        assert_eq!(b.cap_for(Priority::Retiring), Some(60));
        assert_eq!(CallBudget::rebrickable().cap_for(Priority::Retiring), None);
    }

    #[test]
    fn stops_at_the_daily_limit() {
        let mut b = CallBudget::new("test", Some(3), None);
        let now = at(20, 10, 0, 0);
        for _ in 0..3 {
            assert_eq!(
                b.try_acquire(Priority::Collection, now),
                BudgetDecision::Allowed
            );
        }
        assert_eq!(
            b.try_acquire(Priority::Collection, now),
            BudgetDecision::ExhaustedForToday
        );
        assert_eq!(b.remaining_today(now), Some(0));
    }

    #[test]
    fn lower_priorities_leave_room_for_higher_ones() {
        let mut b = CallBudget::brickset_get_sets();
        let now = at(20, 10, 0, 0);
        let mut retiring_calls = 0;
        while b.try_acquire(Priority::Retiring, now) == BudgetDecision::Allowed {
            retiring_calls += 1;
        }
        assert_eq!(retiring_calls, 60);
        assert_eq!(
            b.check(Priority::Retiring, now),
            BudgetDecision::ReservedForHigherPriority
        );
        // The watchlist can still use calls 61..=85, the collection up to 100.
        assert_eq!(b.check(Priority::Watchlist, now), BudgetDecision::Allowed);
        assert_eq!(b.check(Priority::Collection, now), BudgetDecision::Allowed);
    }

    #[test]
    fn budget_resets_at_utc_midnight() {
        let mut b = CallBudget::new("test", Some(1), None);
        assert_eq!(
            b.try_acquire(Priority::Collection, at(20, 23, 59, 59)),
            BudgetDecision::Allowed
        );
        assert_eq!(
            b.try_acquire(Priority::Collection, at(20, 23, 59, 59)),
            BudgetDecision::ExhaustedForToday
        );
        assert_eq!(
            b.try_acquire(Priority::Collection, at(21, 0, 0, 0)),
            BudgetDecision::Allowed
        );
    }

    #[test]
    fn throttle_asks_to_wait() {
        let mut b = CallBudget::rebrickable();
        let t0 = at(20, 10, 0, 0);
        assert_eq!(
            b.try_acquire(Priority::Collection, t0),
            BudgetDecision::Allowed
        );
        let t1 = t0 + SignedDuration::from_millis(400);
        assert_eq!(
            b.try_acquire(Priority::Collection, t1),
            BudgetDecision::WaitFor(Duration::from_millis(600))
        );
        let t2 = t0 + SignedDuration::from_secs(1);
        assert_eq!(
            b.try_acquire(Priority::Collection, t2),
            BudgetDecision::Allowed
        );
    }

    #[test]
    fn throttle_survives_clock_going_backwards() {
        let mut b = CallBudget::rebrickable();
        let t0 = at(20, 10, 0, 0);
        b.try_acquire(Priority::Collection, t0);
        let earlier = t0 - SignedDuration::from_secs(5);
        assert_eq!(
            b.check(Priority::Collection, earlier),
            BudgetDecision::WaitFor(Duration::from_secs(1))
        );
    }

    #[test]
    fn server_side_exhaustion_is_trusted() {
        let mut b = CallBudget::brickset_get_sets();
        let now = at(20, 10, 0, 0);
        b.mark_exhausted(now);
        assert_eq!(
            b.check(Priority::Collection, now),
            BudgetDecision::ExhaustedForToday
        );
    }

    #[test]
    fn plan_splits_by_priority() {
        let b = CallBudget::brickset_get_sets();
        let now = at(20, 10, 0, 0);
        let plan = b.plan(
            now,
            Demand {
                collection: 30,
                watchlist: 70,
                retiring: 50,
            },
        );
        assert_eq!(
            plan,
            Plan {
                collection: 30,
                watchlist: 55,
                retiring: 0
            }
        );

        let plan = b.plan(
            now,
            Demand {
                collection: 10,
                watchlist: 10,
                retiring: 50,
            },
        );
        assert_eq!(
            plan,
            Plan {
                collection: 10,
                watchlist: 10,
                retiring: 40
            }
        );
    }

    #[test]
    fn plan_accounts_for_calls_already_made() {
        let mut b = CallBudget::new("test", Some(10), None);
        let now = at(20, 10, 0, 0);
        for _ in 0..8 {
            b.try_acquire(Priority::Collection, now);
        }
        let plan = b.plan(
            now,
            Demand {
                collection: 5,
                watchlist: 5,
                retiring: 5,
            },
        );
        assert_eq!(
            plan,
            Plan {
                collection: 2,
                watchlist: 0,
                retiring: 0
            }
        );
    }

    #[test]
    fn shares_keep_priority_order() {
        let b = CallBudget::new("test", Some(100), None).with_shares(50, 90);
        assert_eq!(b.cap_for(Priority::Retiring), Some(50));
    }

    #[test]
    fn budget_state_survives_serialisation() {
        let mut b = CallBudget::bricklink();
        let now = at(20, 10, 0, 0);
        b.try_acquire(Priority::Watchlist, now);
        let json = serde_json::to_string(&b).unwrap();
        let restored: CallBudget = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.used_today(now), 1);
    }
}
