//! Attempt limits for sign-in, sign-up and password reset: at most
//! [`ATTEMPTS_PER_WINDOW`] attempts per address and action each window, so
//! no one can guess a password or flood an inbox.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Attempts allowed per address and action in one window.
pub const ATTEMPTS_PER_WINDOW: u32 = 10;
/// Window length.
pub const WINDOW: Duration = Duration::from_secs(15 * 60);
const PRUNE_ABOVE: usize = 10_000;

/// An action and a lowercased address.
type Key = (&'static str, String);
/// When the window started, and attempts in it.
type Count = (Instant, u32);

/// Counts attempts in memory (per process).
#[derive(Debug, Default)]
pub struct Attempts {
    counts: Mutex<HashMap<Key, Count>>,
}

impl Attempts {
    /// Count one attempt; `false` when the limit is reached.
    pub fn allow(&self, action: &'static str, email: &str, now: Instant) -> bool {
        let Ok(mut counts) = self.counts.lock() else {
            return false;
        };
        if counts.len() > PRUNE_ABOVE {
            counts.retain(|_, (start, _)| now.saturating_duration_since(*start) < WINDOW);
        }
        let entry = counts
            .entry((action, email.to_lowercase()))
            .or_insert((now, 0));
        if now.saturating_duration_since(entry.0) >= WINDOW {
            *entry = (now, 0);
        }
        if entry.1 >= ATTEMPTS_PER_WINDOW {
            return false;
        }
        entry.1 += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_per_address_and_action_and_resets_after_the_window() {
        let a = Attempts::default();
        let now = Instant::now();
        let addr = |local: &str, domain: &str| format!("{local}{}{domain}", '@');
        for _ in 0..ATTEMPTS_PER_WINDOW {
            assert!(a.allow("sign-in", &addr("Ada", "x.se"), now));
        }
        assert!(
            !a.allow("sign-in", &addr("ada", "X.se"), now),
            "same address, any case"
        );
        assert!(a.allow("sign-in", &addr("bob", "x.se"), now));
        assert!(a.allow("reset", &addr("ada", "x.se"), now));
        assert!(a.allow("sign-in", &addr("ada", "x.se"), now + WINDOW));
    }
}
