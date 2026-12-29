//! Aggregate various accounts into yearly impact on financial standing

use serde::{Deserialize, Serialize};

mod table;
mod table_groups;
mod totals;

pub use table::*;
pub use table_groups::*;
pub use totals::*;

/// Defines a time range with start and end values
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
pub struct YearRange {
    /// Beginning of the time range
    pub start: u32,
    /// End of the time range
    pub end: u32,
}

impl YearRange {
    /// Determine if the specified year is within the time range (inclusive)
    pub fn contains(self, year: u32) -> bool {
        (year >= self.start) && (year <= self.end)
    }
}

/// Set of year ranges used for analysis
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
pub struct Dates {
    /// Time range when the account has positive cashflow
    pub year_in: Option<YearRange>,
    /// Time range when the account has negative cashflow
    pub year_out: Option<YearRange>,
}

impl Dates {
    /// The in-flow range.  An error (not a panic) if `init` has not resolved
    /// the account's dates yet — `init` must run before `simulate`.
    pub(crate) fn require_in(&self) -> Result<YearRange, crate::Error> {
        self.year_in.ok_or_else(|| {
            crate::Error::internal("account dates not resolved: init() must run before simulate()")
        })
    }
    /// The out-flow range.  An error (not a panic) if `init` has not resolved
    /// the account's dates yet — `init` must run before `simulate`.
    pub(crate) fn require_out(&self) -> Result<YearRange, crate::Error> {
        self.year_out.ok_or_else(|| {
            crate::Error::internal("account dates not resolved: init() must run before simulate()")
        })
    }
}

/// Data point used in UI plotting
#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
pub struct PlotDataPoint {
    pub x: u32,
    pub y: f64,
}

/// Data point used in UI plotting
#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq)]
pub struct PlotDataSet {
    pub label: String,
    pub data: Vec<PlotDataPoint>,
}

/// One year of a loan paid in equal instalments
#[derive(Debug, Default, Copy, Clone, PartialEq)]
pub struct YearAmortization {
    /// Interest charged over the year
    pub interest: f64,
    /// Total paid toward principal and interest over the year
    pub paid: f64,
    /// Balance at the end of the year
    pub balance: f64,
}

/// Run a debt through one year of `periods` equal instalments.
///
/// Each period charges interest at `annual_rate_pct / periods` on the balance
/// outstanding at that point and then applies one instalment, the way a lender
/// does.  Charging a whole year of interest on the opening balance before any
/// payment would overstate the interest by several percent.  The final
/// instalment is capped at the balance, so `paid` is what was really paid in
/// the payoff year.
pub fn amortize_year(
    balance: f64,
    annual_rate_pct: f64,
    periods: u32,
    annual_payment: f64,
) -> YearAmortization {
    let periods = periods.max(1);
    let rate = annual_rate_pct / 100_f64 / periods as f64;
    let instalment = annual_payment.max(0_f64) / periods as f64;
    let mut out = YearAmortization {
        balance,
        ..Default::default()
    };
    for _ in 0..periods {
        if out.balance <= 0_f64 {
            break;
        }
        let interest = out.balance * rate;
        out.interest += interest;
        out.balance += interest;
        let paid = instalment.min(out.balance);
        out.paid += paid;
        out.balance -= paid;
    }
    // clear floating point dust left by the final instalment
    if out.balance < 0.0001 {
        out.balance = 0_f64;
    }
    out
}

#[cfg(test)]
mod amortization_tests {
    use super::*;

    #[test]
    fn thirty_year_mortgage_pays_off_on_schedule() {
        // 300,000 at 6.5% over 360 months: the standard payment is 1,896.20,
        // first-year interest 19,401 and the balance after one year 296,647.
        let mut balance = 300000.0;
        let mut first_year = YearAmortization::default();
        let mut total_paid = 0.0;
        for year in 0..30 {
            let result = amortize_year(balance, 6.5, 12, 1896.204 * 12.0);
            if year == 0 {
                first_year = result;
            }
            balance = result.balance;
            total_paid += result.paid;
        }
        assert!(
            (first_year.interest - 19401.0).abs() < 2.0,
            "{first_year:?}"
        );
        assert!(
            (first_year.balance - 296647.0).abs() < 2.0,
            "{first_year:?}"
        );
        assert!(balance < 1.0, "balance after 30 years: {balance}");
        assert!((total_paid - 682633.0).abs() < 2.0, "{total_paid}");
    }

    #[test]
    fn payoff_year_pays_only_what_is_owed() {
        let result = amortize_year(500.0, 0.0, 12, 1200.0);
        assert_eq!(result.paid, 500.0);
        assert_eq!(result.balance, 0.0);
    }

    #[test]
    fn interest_compounds_when_nothing_is_paid() {
        // 12% APR compounded monthly on 1000 with no payments
        let result = amortize_year(1000.0, 12.0, 12, 0.0);
        assert!((result.balance - 1126.825).abs() < 0.001);
        assert_eq!(result.paid, 0.0);
    }
}
