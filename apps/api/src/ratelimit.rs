//! Per-endpoint rate limits (TM-013). Every route in the route table
//! declares a [`Limit`]. Signed-in callers are counted per person and route;
//! anonymous requests share one count per route, set above the WAF's
//! per-address limit so that one address cannot use up the route for
//! everyone. The WAF limits each address (decision 0030). Counts are kept per
//! API task in fixed one-minute windows.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Length of a counting window.
pub const WINDOW: Duration = Duration::from_secs(60);

/// Above this many tracked keys, keys from earlier windows are dropped.
const PRUNE_ABOVE: usize = 10_000;

/// How many requests a route accepts per window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    /// For each signed-in caller.
    pub per_caller: u32,
    /// For all anonymous callers together.
    pub anonymous: u32,
}

impl Limit {
    /// A route signed-in callers use: `per_caller` each, and a small
    /// anonymous allowance (they are refused anyway, but cheaply).
    #[must_use]
    pub const fn signed_in(per_caller: u32) -> Self {
        Self {
            per_caller,
            anonymous: 600,
        }
    }

    /// A public route with `anonymous` requests a minute in total.
    #[must_use]
    pub const fn public(anonymous: u32) -> Self {
        Self {
            per_caller: anonymous,
            anonymous,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    route: usize,
    caller: Option<String>,
}

#[derive(Debug, Clone, Copy)]
struct Count {
    window: u64,
    used: u32,
}

/// Fixed-window counters shared by every worker of one API process.
#[derive(Debug)]
pub struct Limiter {
    started: Instant,
    counts: Mutex<HashMap<Key, Count>>,
}

impl Default for Limiter {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            counts: Mutex::new(HashMap::new()),
        }
    }
}

impl Limiter {
    /// Count one request to `route` from `caller` (a subject, or `None` for
    /// an anonymous request) at `now`. `false` means the limit is reached
    /// and the request must be refused.
    pub fn check(&self, route: usize, caller: Option<&str>, limit: Limit, now: Instant) -> bool {
        let window = (now.saturating_duration_since(self.started).as_secs()) / WINDOW.as_secs();
        let allowed = if caller.is_some() {
            limit.per_caller
        } else {
            limit.anonymous
        };
        // A poisoned lock means another thread panicked mid-update; counting
        // stops being reliable, so refuse (fail closed).
        let Ok(mut counts) = self.counts.lock() else {
            return false;
        };
        if counts.len() > PRUNE_ABOVE {
            counts.retain(|_, c| c.window == window);
        }
        let count = counts
            .entry(Key {
                route,
                caller: caller.map(str::to_owned),
            })
            .or_insert(Count { window, used: 0 });
        if count.window != window {
            *count = Count { window, used: 0 };
        }
        if count.used >= allowed {
            return false;
        }
        count.used += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Limit = Limit {
        per_caller: 3,
        anonymous: 2,
    };

    #[test]
    fn each_caller_has_their_own_count_per_route() {
        let limiter = Limiter::default();
        let now = Instant::now();
        for _ in 0..3 {
            assert!(limiter.check(0, Some("a"), LIMIT, now));
        }
        assert!(!limiter.check(0, Some("a"), LIMIT, now));
        assert!(limiter.check(0, Some("b"), LIMIT, now), "another caller");
        assert!(limiter.check(1, Some("a"), LIMIT, now), "another route");
    }

    #[test]
    fn anonymous_callers_share_one_count() {
        let limiter = Limiter::default();
        let now = Instant::now();
        assert!(limiter.check(0, None, LIMIT, now));
        assert!(limiter.check(0, None, LIMIT, now));
        assert!(!limiter.check(0, None, LIMIT, now));
        assert!(limiter.check(0, Some("a"), LIMIT, now));
    }

    #[test]
    fn the_count_starts_again_in_the_next_window() {
        let limiter = Limiter::default();
        let now = Instant::now();
        for _ in 0..3 {
            assert!(limiter.check(0, Some("a"), LIMIT, now));
        }
        assert!(!limiter.check(0, Some("a"), LIMIT, now));
        assert!(limiter.check(0, Some("a"), LIMIT, now + WINDOW + WINDOW));
    }

    #[test]
    fn old_keys_are_dropped_when_there_are_many() {
        let limiter = Limiter::default();
        let now = Instant::now();
        for i in 0..=PRUNE_ABOVE {
            assert!(limiter.check(0, Some(&i.to_string()), LIMIT, now));
        }
        let later = now + WINDOW + WINDOW;
        assert!(limiter.check(0, Some("fresh"), LIMIT, later));
        let kept = limiter.counts.lock().map(|c| c.len()).unwrap_or(usize::MAX);
        assert!(kept <= 2, "kept {kept}");
    }

    #[test]
    fn helpers_set_the_counts() {
        assert_eq!(Limit::public(9).anonymous, 9);
        assert_eq!(Limit::signed_in(4).per_caller, 4);
    }
}
