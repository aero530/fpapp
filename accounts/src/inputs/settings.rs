//! Generic settings that impact the simulation / analysis results

use serde::{Deserialize, Serialize};

use crate::Error;

/// Generic span (something that has a min and max value)
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Span<T> {
    /// Minimum value
    pub low: T,
    /// Maximum value
    pub high: T,
}

/// Social Security span settings
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SsaSettings {
    /// SSA breakpoints to interpolate between
    pub breakpoints: Span<f64>,
    /// taxable_income_percentage
    pub taxable_income_percentage: Span<f64>,
}

impl SsaSettings {
    /// The portion of a year's Social Security benefits that is taxable.
    ///
    /// `other_income` is the household's other taxable income for the year
    /// (wages, traditional withdrawals, realised gains, less pre-tax
    /// deductions) and `benefits` is the total of ALL benefits received by the
    /// household.  This follows IRS Publication 915, Worksheet 1, using the
    /// configured breakpoints and tiers (federal defaults 50% / 85%):
    ///   provisional <= low:          nothing is taxable
    ///   low < provisional <= high:   pct_low of the excess over low,
    ///                                capped at pct_low of the benefits
    ///   provisional > high:          pct_high of the excess over high plus the
    ///                                middle-tier amount, capped at pct_high
    ///                                of the benefits
    pub fn taxable_benefit(&self, other_income: f64, benefits: f64) -> f64 {
        if benefits <= 0_f64 {
            return 0_f64;
        }
        let provisional = other_income.max(0_f64) + benefits / 2.0;
        let low = self.breakpoints.low;
        let high = self.breakpoints.high;
        let pct_low = self.taxable_income_percentage.low / 100_f64;
        let pct_high = self.taxable_income_percentage.high / 100_f64;
        if provisional <= low {
            0_f64
        } else if provisional <= high {
            (pct_low * (provisional - low)).min(pct_low * benefits)
        } else {
            (pct_high * (provisional - high) + (pct_low * (high - low)).min(pct_low * benefits))
                .min(pct_high * benefits)
        }
    }
}

/// How the cash balance is reconciled with savings at the end of each year
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CashSettings {
    /// Cash to keep on hand.  Only cash above this amount is swept, and
    /// shortfall-driven withdrawals leave this much untouched.
    pub buffer: f64,
    /// Savings account (uuid) that receives cash above the buffer each year
    pub sweep_to: Option<String>,
    /// When cash would go negative, withdraw the difference from savings
    pub cover_shortfalls: bool,
    /// Accounts (uuids) to draw from, in order, when covering a shortfall.
    /// Empty means savings accounts first, then retirement accounts, by name.
    pub shortfall_order: Vec<String>,
}

/// Analysis user settings
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Age you plan to retire at
    pub age_retire: u32,
    /// How long you plan to live
    pub age_die: u32,
    /// Year you were born in
    pub year_born: u32,
    /// Year to start the simulation
    pub year_start: u32,
    /// Base rate of inflation (percent)
    pub inflation_base: f64,
    /// Tax rate for your income bracket
    pub tax_income: f64,
    /// Tax rate for capital gains
    pub tax_capital_gains: f64,
    /// Fraction of current spending when retired (such as in retirement you will spend 80% of what you spend now)
    pub retirement_cost_of_living: f64,
    /// Social Security settings
    pub ssa: SsaSettings,
    /// Cash sweep / shortfall rules
    #[serde(default)]
    pub cash: CashSettings,
}

impl Settings {
    pub fn year_start(&self) -> u32 {
        self.year_start
    }
    pub fn year_retire(&self) -> u32 {
        self.year_born + self.age_retire
    }
    pub fn year_die(&self) -> u32 {
        self.year_born + self.age_die
    }
    pub fn year_end(&self) -> u32 {
        self.year_born + self.age_die
    }
    pub fn is_retired(&self, year: u32) -> bool {
        year >= self.year_retire()
    }
    /// Income tax plus capital-gains tax due on a year's taxable totals.
    /// Negative totals are floored at zero: deductions can offset other
    /// income but never produce a refund.
    pub fn income_tax(&self, _year: u32, ordinary: f64, capital_gains: f64) -> f64 {
        ordinary.max(0_f64) * (self.tax_income / 100_f64)
            + capital_gains.max(0_f64) * (self.tax_capital_gains / 100_f64)
    }
    /// Total tax for a year given ordinary taxable income *before* Social
    /// Security, realised gains, and the household's benefits (whose taxable
    /// portion depends on the other two).
    pub fn tax_with_ssa(&self, year: u32, ordinary: f64, capital_gains: f64, benefits: f64) -> f64 {
        let ssa_taxable = self
            .ssa
            .taxable_benefit(ordinary + capital_gains.max(0_f64), benefits);
        self.income_tax(year, ordinary + ssa_taxable, capital_gains)
    }
    /// The gross taxable withdrawal needed to leave `need` after the extra
    /// tax it causes — both the tax on the withdrawal itself and the tax on
    /// any Social Security it pushes into the taxable tiers.  `ordinary` is
    /// the taxable income accumulated so far, before Social Security.
    pub fn gross_up(
        &self,
        year: u32,
        ordinary: f64,
        capital_gains: f64,
        benefits: f64,
        need: f64,
    ) -> f64 {
        if need <= 0_f64 {
            return 0_f64;
        }
        let base_tax = self.tax_with_ssa(year, ordinary, capital_gains, benefits);
        // Fixed-point iteration: gross = need + extra tax caused by gross.
        // Converges geometrically at the marginal rate; a marginal rate at or
        // near 100% cannot be grossed up, so the result is bounded.
        let mut gross = need;
        for _ in 0..200 {
            let extra =
                self.tax_with_ssa(year, ordinary + gross, capital_gains, benefits) - base_tax;
            let next = (need + extra).min(need * 50_f64);
            let done = (next - gross).abs() < 0.001;
            gross = next;
            if done {
                break;
            }
        }
        gross
    }
    /// Reject configurations that would silently produce an empty or corrupt
    /// simulation.  Called once at the start of a run.
    pub fn validate(&self) -> Result<(), Error> {
        if self
            .year_born
            .checked_add(self.age_die.max(self.age_retire))
            .is_none()
        {
            return Err(Error::config(
                "year_born plus age_retire/age_die overflows a year value",
            ));
        }
        if self.year_start > self.year_end() {
            return Err(Error::config(format!(
                "year_start ({}) is after the end of the simulation ({}) — nothing to simulate",
                self.year_start,
                self.year_end()
            )));
        }
        if self.ssa.breakpoints.low > self.ssa.breakpoints.high {
            return Err(Error::config(format!(
                "SSA breakpoints are out of order: low ({}) must not exceed high ({})",
                self.ssa.breakpoints.low, self.ssa.breakpoints.high
            )));
        }
        if self.ssa.taxable_income_percentage.low > self.ssa.taxable_income_percentage.high {
            return Err(Error::config(format!(
                "SSA taxable percentages are out of order: low ({}) must not exceed high ({})",
                self.ssa.taxable_income_percentage.low, self.ssa.taxable_income_percentage.high
            )));
        }
        // Rates outside these bounds produce nonsense (negative tax as income,
        // >100% tax, negative inflation factors that alternate sign)
        if !(0.0..=100.0).contains(&self.tax_income) {
            return Err(Error::config(format!(
                "tax_income must be between 0 and 100 percent (got {})",
                self.tax_income
            )));
        }
        if !(0.0..=100.0).contains(&self.tax_capital_gains) {
            return Err(Error::config(format!(
                "tax_capital_gains must be between 0 and 100 percent (got {})",
                self.tax_capital_gains
            )));
        }
        if self.inflation_base <= -100.0 {
            return Err(Error::config(format!(
                "inflation_base must be greater than -100 percent (got {})",
                self.inflation_base
            )));
        }
        if self.cash.buffer < 0.0 {
            return Err(Error::config(format!(
                "cash buffer must not be negative (got {})",
                self.cash.buffer
            )));
        }
        if self.retirement_cost_of_living < 0.0 {
            return Err(Error::config(format!(
                "retirement_cost_of_living must not be negative (got {})",
                self.retirement_cost_of_living
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_fixtures::test_settings_values;

    #[test]
    fn years() {
        let settings = test_settings_values();
        assert_eq!(settings.year_start(), 2000);
        assert_eq!(settings.year_retire(), 2030);
        assert_eq!(settings.year_die(), 2080);
        assert_eq!(settings.year_end(), 2080);
    }

    #[test]
    fn retirement() {
        let settings = test_settings_values();
        assert!(!settings.is_retired(2010));
        assert!(settings.is_retired(2090));
        assert!(settings.is_retired(2040));
    }

    #[test]
    fn validate_accepts_sane_settings() {
        assert!(test_settings_values().validate().is_ok());
    }

    #[test]
    fn validate_rejects_misordered_ssa_breakpoints() {
        // Regression test: low > high used to feed a negative term into the
        // SSA taxable-benefit formula.
        let mut settings = test_settings_values();
        settings.ssa.breakpoints.low = 50000.0;
        assert!(settings.validate().is_err());

        let mut settings = test_settings_values();
        settings.ssa.taxable_income_percentage.low = 95.0;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn taxable_benefit_matches_irs_worksheet() {
        // Publication 915 worksheet with the test breakpoints 30k/40k and
        // tiers 50%/80%
        let ssa = test_settings_values().ssa;
        // provisional = 20000 + 5000 = 25000 <= 30000
        assert_eq!(ssa.taxable_benefit(20000.0, 10000.0), 0.0);
        // provisional = 32000; 50% of the 2000 excess
        assert_eq!(ssa.taxable_benefit(27000.0, 10000.0), 1000.0);
        // provisional = 55000; min(80% * 15000 + 5000, 80% * 10000)
        assert_eq!(ssa.taxable_benefit(50000.0, 10000.0), 8000.0);
        // provisional = 42000; 80% * 2000 + min(5000, 5000) = 6600
        assert_eq!(ssa.taxable_benefit(37000.0, 10000.0), 6600.0);
        // negative other income (deductions) is floored, no benefit means no tax
        assert_eq!(ssa.taxable_benefit(-5000.0, 10000.0), 0.0);
        assert_eq!(ssa.taxable_benefit(90000.0, 0.0), 0.0);
    }

    #[test]
    fn gross_up_covers_the_tax_it_causes() {
        // flat 20%: 800 after tax needs 1000 gross
        let settings = test_settings_values();
        let gross = settings.gross_up(2010, 50000.0, 0.0, 0.0, 800.0);
        assert!((gross - 1000.0).abs() < 0.05, "{gross}");
        assert_eq!(settings.gross_up(2010, 0.0, 0.0, 0.0, 0.0), 0.0);

        // With a 30k benefit the withdrawal also drags benefits into the
        // taxable tiers (breakpoints 30k/40k, tiers 50%/80%), so more is
        // needed: the result must leave exactly `need` after all extra tax.
        let gross = settings.gross_up(2010, 0.0, 0.0, 30000.0, 30000.0);
        let extra_tax = settings.tax_with_ssa(2010, gross, 0.0, 30000.0)
            - settings.tax_with_ssa(2010, 0.0, 0.0, 30000.0);
        assert!((gross - extra_tax - 30000.0).abs() < 0.05, "{gross}");
        assert!(gross > 37500.0, "{gross}");
    }

    #[test]
    fn validate_rejects_empty_year_range() {
        let mut settings = test_settings_values();
        settings.year_start = 2100; // after year_end (2080)
        assert!(settings.validate().is_err());
    }

    #[test]
    fn validate_rejects_year_overflow() {
        let mut settings = test_settings_values();
        settings.year_born = u32::MAX - 10;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn validate_rejects_nonsense_rates() {
        let mut settings = test_settings_values();
        settings.tax_income = 150.0;
        assert!(settings.validate().is_err());

        let mut settings = test_settings_values();
        settings.tax_capital_gains = -5.0;
        assert!(settings.validate().is_err());

        let mut settings = test_settings_values();
        settings.inflation_base = -150.0;
        assert!(settings.validate().is_err());

        let mut settings = test_settings_values();
        settings.retirement_cost_of_living = -10.0;
        assert!(settings.validate().is_err());
    }
}
