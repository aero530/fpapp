//! Progressive federal income tax: brackets, standard deduction and the
//! long-term capital-gains tiers.
//!
//! The tables are the 2025 federal figures.  The law indexes every threshold
//! here to inflation, so for any other year they are scaled by the plan's
//! inflation rate from 2025 — the brackets keep their real width instead of
//! slowly dragging the same real income into higher rates.

use serde::{Deserialize, Serialize};

/// The year the tables below are stated for
pub const BRACKET_BASE_YEAR: u32 = 2025;

/// How income tax is worked out
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TaxMode {
    /// One rate on all ordinary income and one on all capital gains
    #[default]
    Flat,
    /// Federal brackets and standard deduction for the filing status
    Brackets,
}

/// Federal filing status
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FilingStatus {
    #[default]
    Single,
    MarriedJoint,
}

impl FilingStatus {
    /// Standard deduction (2025)
    pub fn standard_deduction(self) -> f64 {
        match self {
            FilingStatus::Single => 15_750.0,
            FilingStatus::MarriedJoint => 31_500.0,
        }
    }
    /// Ordinary-income brackets (2025) as (upper bound of taxable income, rate)
    fn brackets(self) -> [(f64, f64); 7] {
        match self {
            FilingStatus::Single => [
                (11_925.0, 0.10),
                (48_475.0, 0.12),
                (103_350.0, 0.22),
                (197_300.0, 0.24),
                (250_525.0, 0.32),
                (626_350.0, 0.35),
                (f64::INFINITY, 0.37),
            ],
            FilingStatus::MarriedJoint => [
                (23_850.0, 0.10),
                (96_950.0, 0.12),
                (206_700.0, 0.22),
                (394_600.0, 0.24),
                (501_050.0, 0.32),
                (751_600.0, 0.35),
                (f64::INFINITY, 0.37),
            ],
        }
    }
    /// Taxable income up to which long-term gains are taxed at 0%, and up to
    /// which they are taxed at 15% (2025); above that the rate is 20%
    fn gains_thresholds(self) -> (f64, f64) {
        match self {
            FilingStatus::Single => (48_350.0, 533_400.0),
            FilingStatus::MarriedJoint => (96_700.0, 600_050.0),
        }
    }
    /// Social Security combined-income thresholds.  Unlike everything else
    /// here these are fixed in statute and never indexed.
    pub fn ssa_breakpoints(self) -> (f64, f64) {
        match self {
            FilingStatus::Single => (25_000.0, 34_000.0),
            FilingStatus::MarriedJoint => (32_000.0, 44_000.0),
        }
    }
}

/// Tax on `ordinary` income and `capital_gains` (both before the standard
/// deduction).  `index` scales every dollar threshold from the base year.
///
/// The deduction comes off ordinary income first and any remainder off
/// gains.  Gains are stacked on top of ordinary taxable income, so the 0% and
/// 15% tiers are used up by ordinary income first — as on the IRS worksheet.
pub fn bracket_tax(status: FilingStatus, index: f64, ordinary: f64, capital_gains: f64) -> f64 {
    let ordinary = ordinary.max(0_f64);
    let gains = capital_gains.max(0_f64);
    let deduction = status.standard_deduction() * index;
    let ordinary_taxable = (ordinary - deduction).max(0_f64);
    let gains_taxable = (gains - (deduction - ordinary).max(0_f64)).max(0_f64);

    let mut tax = 0_f64;
    let mut lower = 0_f64;
    for (upper, rate) in status.brackets() {
        let upper = upper * index;
        if ordinary_taxable > lower {
            tax += (ordinary_taxable.min(upper) - lower) * rate;
        }
        lower = upper;
    }

    let (zero_to, fifteen_to) = status.gains_thresholds();
    let (zero_to, fifteen_to) = (zero_to * index, fifteen_to * index);
    let at_zero = (zero_to - ordinary_taxable).max(0_f64).min(gains_taxable);
    let at_fifteen = (fifteen_to - ordinary_taxable.max(zero_to))
        .max(0_f64)
        .min(gains_taxable - at_zero);
    let at_twenty = gains_taxable - at_zero - at_fifteen;
    tax + at_fifteen * 0.15 + at_twenty * 0.20
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 0.01
    }

    #[test]
    fn single_filer_ordinary_income() {
        // 100,000 less the 15,750 deduction is 84,250 taxable:
        // 11,925 @ 10% + 36,550 @ 12% + 35,775 @ 22% = 13,449
        let tax = bracket_tax(FilingStatus::Single, 1.0, 100_000.0, 0.0);
        assert!(close(tax, 13_449.0), "{tax}");
        // income inside the deduction owes nothing
        assert_eq!(bracket_tax(FilingStatus::Single, 1.0, 15_000.0, 0.0), 0.0);
        assert_eq!(bracket_tax(FilingStatus::Single, 1.0, -5_000.0, 0.0), 0.0);
    }

    #[test]
    fn joint_filers_ordinary_income() {
        // 100,000 less 31,500 is 68,500 taxable: 23,850 @ 10% + 44,650 @ 12%
        let tax = bracket_tax(FilingStatus::MarriedJoint, 1.0, 100_000.0, 0.0);
        assert!(close(tax, 7_743.0), "{tax}");
    }

    #[test]
    fn gains_stack_on_top_of_ordinary_income() {
        // Ordinary income exactly uses the deduction, so 60,000 of gains fill
        // the 0% tier (48,350) and the remaining 11,650 is taxed at 15%.
        let tax = bracket_tax(FilingStatus::Single, 1.0, 15_750.0, 60_000.0);
        assert!(close(tax, 1_747.5), "{tax}");
        // With 84,250 of ordinary taxable income the 0% tier is already used
        // up: all 10,000 of gains are taxed at 15% on top of 13,449.
        let tax = bracket_tax(FilingStatus::Single, 1.0, 100_000.0, 10_000.0);
        assert!(close(tax, 14_949.0), "{tax}");
        // unused deduction shelters gains
        let tax = bracket_tax(FilingStatus::Single, 1.0, 0.0, 15_750.0);
        assert_eq!(tax, 0.0);
    }

    #[test]
    fn thresholds_scale_with_the_index() {
        // Doubling both the income and the index doubles the tax: the
        // brackets keep their real width.
        let base = bracket_tax(FilingStatus::Single, 1.0, 100_000.0, 20_000.0);
        let scaled = bracket_tax(FilingStatus::Single, 2.0, 200_000.0, 40_000.0);
        assert!(close(scaled, base * 2.0), "{scaled} vs {base}");
    }
}
