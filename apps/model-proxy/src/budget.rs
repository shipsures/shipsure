//! Prices and budgets (decision 0045 §6; TM-025, 0033). Amounts are whole
//! micro-dollars (USD 1 = 1,000,000) so no floating point is involved.

use shipsure_db::model::Spend;
use shipsure_providers::TokenUsage;

/// A model's price, micro-dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Price {
    /// Input.
    pub input: u64,
    /// Output.
    pub output: u64,
}

impl Price {
    /// Cost of `usage`, rounded up to a whole micro-dollar per side.
    #[must_use]
    pub fn cost(self, usage: TokenUsage) -> (u64, u64) {
        let side = |tokens: u64, per_million: u64| {
            let micro = u128::from(tokens) * u128::from(per_million);
            u64::try_from(micro.div_ceil(1_000_000)).unwrap_or(u64::MAX)
        };
        (
            side(usage.input, self.input),
            side(usage.output, self.output),
        )
    }
}

/// Parse a decimal amount of US dollars (`"0.45"`, `"5"`, `"1.80"`) into
/// micro-dollars. At most six decimals; no sign, no exponent.
#[must_use]
pub fn parse_usd(text: &str) -> Option<u64> {
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty()
        || frac.len() > 6
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || !frac.bytes().all(|b| b.is_ascii_digit())
        || (text.contains('.') && frac.is_empty())
    {
        return None;
    }
    let whole: u64 = whole.parse().ok()?;
    let frac: u64 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<6}").parse().ok()?
    };
    whole.checked_mul(1_000_000)?.checked_add(frac)
}

/// The three spend limits, micro-dollars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budgets {
    /// Per session, all time.
    pub session: u64,
    /// Per workspace, per calendar month.
    pub workspace: u64,
    /// The whole platform, per calendar month (the hard cap).
    pub platform: u64,
}

/// Which limit a call would pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// The session's.
    Session,
    /// The workspace's this month.
    Workspace,
    /// The platform's this month.
    Platform,
}

impl Limit {
    /// The value in problem details and metrics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Workspace => "workspace",
            Self::Platform => "platform",
        }
    }
}

impl Budgets {
    /// The first limit `spend` plus `worst_case` would pass, platform first.
    /// Negative sums (never expected) count as zero.
    #[must_use]
    pub fn exceeded(self, spend: Spend, worst_case: u64) -> Option<Limit> {
        let over = |spent: i64, limit: u64| {
            u64::try_from(spent.max(0))
                .unwrap_or(0)
                .saturating_add(worst_case)
                > limit
        };
        if over(spend.platform, self.platform) {
            Some(Limit::Platform)
        } else if over(spend.workspace, self.workspace) {
            Some(Limit::Workspace)
        } else if over(spend.session, self.session) {
            Some(Limit::Session)
        } else {
            None
        }
    }
}

/// The first instant of the calendar month (UTC) containing `unix_secs`,
/// as RFC 3339.
#[must_use]
pub fn month_start(unix_secs: u64) -> String {
    // Civil-from-days (Howard Hinnant's algorithm), for the year and month.
    let days = i64::try_from(unix_secs / 86_400).unwrap_or(0);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-01T00:00:00Z")
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const QWEN: Price = Price {
        input: 450_000,
        output: 1_800_000,
    };

    #[test]
    fn prices_parse_without_floating_point() {
        assert_eq!(parse_usd("0.45"), Some(450_000));
        assert_eq!(parse_usd("1.80"), Some(1_800_000));
        assert_eq!(parse_usd("5"), Some(5_000_000));
        assert_eq!(parse_usd("0.000001"), Some(1));
        for bad in ["", ".5", "5.", "-1", "1e3", "0.0000001", "1,5", " 1"] {
            assert_eq!(parse_usd(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_typical_step_costs_about_a_cent() {
        let (i, o) = QWEN.cost(TokenUsage {
            input: 20_000,
            output: 1_000,
        });
        assert_eq!((i, o), (9_000, 1_800));
        // Rounded up: one token is never free.
        assert_eq!(
            QWEN.cost(TokenUsage {
                input: 1,
                output: 1
            }),
            (1, 2)
        );
        assert_eq!(QWEN.cost(TokenUsage::default()), (0, 0));
    }

    #[test]
    fn the_platform_cap_is_checked_first() {
        let b = Budgets {
            session: 1_000_000,
            workspace: 2_000_000,
            platform: 5_000_000,
        };
        let spend = |s, w, p| Spend {
            session: s,
            workspace: w,
            platform: p,
        };
        assert_eq!(b.exceeded(spend(0, 0, 0), 60_000), None);
        assert_eq!(
            b.exceeded(spend(950_000, 0, 0), 60_000),
            Some(Limit::Session)
        );
        assert_eq!(
            b.exceeded(spend(950_000, 1_950_000, 0), 60_000),
            Some(Limit::Workspace)
        );
        assert_eq!(
            b.exceeded(spend(950_000, 1_950_000, 4_950_000), 60_000),
            Some(Limit::Platform)
        );
        // Exactly at the limit is allowed; one more is not.
        assert_eq!(b.exceeded(spend(940_000, 0, 0), 60_000), None);
        assert_eq!(
            b.exceeded(spend(940_001, 0, 0), 60_000),
            Some(Limit::Session)
        );
        assert_eq!(b.exceeded(spend(-5, 0, 0), 60_000), None);
    }

    #[test]
    fn months_start_on_the_first_in_utc() {
        assert_eq!(month_start(0), "1970-01-01T00:00:00Z");
        // 2026-12-24T12:00:00Z
        assert_eq!(month_start(1_798_113_600), "2026-12-01T00:00:00Z");
        // 2027-01-01T00:00:00Z and one second before.
        assert_eq!(month_start(1_798_761_600), "2027-01-01T00:00:00Z");
        assert_eq!(month_start(1_798_761_599), "2026-12-01T00:00:00Z");
        // 2028-02-29T23:59:59Z (leap year).
        assert_eq!(month_start(1_835_481_599), "2028-02-01T00:00:00Z");
    }

    proptest! {
        #[test]
        fn cost_never_falls_when_usage_grows(a in 0u64..10_000_000, b in 0u64..10_000_000) {
            let (lo, hi) = (a.min(b), a.max(b));
            let c = |n| QWEN.cost(TokenUsage { input: n, output: n });
            prop_assert!(c(lo).0 <= c(hi).0 && c(lo).1 <= c(hi).1);
        }
    }
}
