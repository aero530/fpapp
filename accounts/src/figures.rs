//! Yearly figures set by law or published each year, other than the ones
//! that live beside the code that uses them (the wage index and taxable
//! maximum in `ssa_estimate`, the tax tables in `inputs::tax`, the HSA limits
//! in `rules`).  `built_in_figures` lists every one of them, with the year it
//! is for and where it came from, so they can be shown and checked in one
//! place.  Updating the app for a new year means adding a row here and in
//! those three tables.

use serde::Serialize;

use crate::inputs::{FilingStatus, TaxTable};
use crate::{HsaCoverage, federal_hsa_limit, ssa_estimate};

/// Employee contribution limits for one year
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct RetirementLimits {
    pub year: u32,
    /// 401(k), 403(b) and most 457 plans: employee deferral limit
    pub workplace: f64,
    /// Extra allowed from age 50
    pub workplace_catch_up: f64,
    /// Extra allowed at ages 60 to 63, in place of the age-50 amount
    pub workplace_catch_up_60_63: f64,
    /// Traditional and Roth IRA limit
    pub ira: f64,
    /// Extra allowed from age 50
    pub ira_catch_up: f64,
}

const RETIREMENT_LIMITS: &[RetirementLimits] = &[
    RetirementLimits {
        year: 2025,
        workplace: 23500.0,
        workplace_catch_up: 7500.0,
        workplace_catch_up_60_63: 11250.0,
        ira: 7000.0,
        ira_catch_up: 1000.0,
    },
    RetirementLimits {
        year: 2026,
        workplace: 24500.0,
        workplace_catch_up: 8000.0,
        workplace_catch_up_60_63: 11250.0,
        ira: 7500.0,
        ira_catch_up: 1100.0,
    },
    RetirementLimits {
        year: 2027,
        workplace: 25500.0,
        workplace_catch_up: 8500.0,
        workplace_catch_up_60_63: 11750.0,
        ira: 7500.0,
        ira_catch_up: 1100.0,
    },
];

/// The federal retirement contribution limits for `year`: the nearest year
/// on file when that one is not.
pub fn retirement_limits(year: u32) -> RetirementLimits {
    *RETIREMENT_LIMITS
        .iter()
        .min_by_key(|limits| limits.year.abs_diff(year))
        .expect("the limits table is not empty")
}

/// Social Security tax on wages, employee share, up to the taxable maximum
pub const SOCIAL_SECURITY_TAX_RATE: f64 = 0.062;
/// Medicare tax on all wages, employee share
pub const MEDICARE_TAX_RATE: f64 = 0.0145;
/// Additional Medicare tax on wages above the threshold
pub const ADDITIONAL_MEDICARE_RATE: f64 = 0.009;
/// Wages above which the additional Medicare tax is owed: by a single
/// filer, and by a couple filing jointly on their combined wages.  Set by
/// law and not indexed.
pub const ADDITIONAL_MEDICARE_THRESHOLD: f64 = 200_000.0;
pub const ADDITIONAL_MEDICARE_THRESHOLD_JOINT: f64 = 250_000.0;

/// Social Security and Medicare tax one employee pays on a year's wages.
/// The additional Medicare tax is worked out for the household
/// (`Settings::additional_medicare_tax`), since its threshold depends on
/// how the household files.
pub fn payroll_tax(wages: f64, taxable_maximum: f64) -> f64 {
    let wages = wages.max(0_f64);
    SOCIAL_SECURITY_TAX_RATE * wages.min(taxable_maximum) + MEDICARE_TAX_RATE * wages
}

/// The temporary deduction for each person aged 65 or over, the tax years
/// it applies to, the share of income above the threshold that reduces it,
/// and the thresholds.  Public Law 119-21; not indexed.
pub const SENIOR_BONUS: f64 = 6_000.0;
pub const SENIOR_BONUS_YEARS: std::ops::RangeInclusive<u32> = 2025..=2028;
pub const SENIOR_BONUS_PHASE_OUT: f64 = 0.06;
pub const SENIOR_BONUS_THRESHOLD_SINGLE: f64 = 75_000.0;
pub const SENIOR_BONUS_THRESHOLD_JOINT: f64 = 150_000.0;

/// Gain on the sale of a main home that is left out of income (Internal
/// Revenue Code section 121; not indexed)
pub const HOME_SALE_EXCLUSION_SINGLE: f64 = 250_000.0;
pub const HOME_SALE_EXCLUSION_JOINT: f64 = 500_000.0;

/// The year the Medicare figures below are for
pub const MEDICARE_YEAR: u32 = 2027;
/// Standard Part B premium, per person per month
pub const MEDICARE_PART_B: f64 = 209.4;
/// National base Part D premium, per person per month
pub const MEDICARE_PART_D: f64 = 41.33;
/// Income-related surcharges: income above the single threshold (joint
/// filers: twice it, except the last tier) adds these monthly amounts to
/// Part B and Part D.  (single threshold, joint threshold, Part B, Part D)
pub const MEDICARE_SURCHARGES: &[(f64, f64, f64, f64)] = &[
    (112_000.0, 224_000.0, 83.7, 15.4),
    (141_000.0, 282_000.0, 209.4, 39.7),
    (177_000.0, 354_000.0, 335.0, 64.0),
    (212_000.0, 424_000.0, 460.6, 88.3),
    (500_000.0, 750_000.0, 502.4, 96.4),
];
/// Age Medicare starts
pub const MEDICARE_AGE: u32 = 65;

/// One person's Medicare premiums for a year in `MEDICARE_YEAR` dollars,
/// given the household income (also in those dollars) the surcharge is
/// based on and whether they file jointly
pub fn medicare_premium(income: f64, joint: bool) -> f64 {
    let (extra_b, extra_d) = MEDICARE_SURCHARGES
        .iter()
        .rev()
        .find(|(single, married, _, _)| income > if joint { *married } else { *single })
        .map(|(_, _, b, d)| (*b, *d))
        .unwrap_or_default();
    12.0 * (MEDICARE_PART_B + MEDICARE_PART_D + extra_b + extra_d)
}

/// Total yearly returns of large US stocks (the S&P 500 with dividends), in
/// percent, starting in `MARKET_HISTORY_FIRST_YEAR` (NYU Stern, Damodaran,
/// Historical Returns on Stocks, Bonds and Bills).  Used only for
/// the shape of good and bad runs of years in the "replay history" analysis.
pub const MARKET_HISTORY_FIRST_YEAR: u32 = 1970;
pub const MARKET_HISTORY: &[f64] = &[
    3.56, 14.22, 18.76, -14.31, -25.90, 37.00, 23.83, -6.98, 6.51, 18.52, // 1970s
    31.74, -4.70, 20.42, 22.34, 6.15, 31.24, 18.49, 5.81, 16.54, 31.48, // 1980s
    -3.06, 30.23, 7.49, 9.97, 1.33, 37.20, 22.68, 33.10, 28.34, 20.89, // 1990s
    -9.03, -11.85, -21.97, 28.36, 10.74, 4.83, 15.61, 5.48, -36.55, 25.94, // 2000s
    14.82, 2.10, 15.89, 32.15, 13.52, 1.38, 11.77, 21.61, -4.23, 31.21, // 2010s
    18.02, 28.47, -18.04, 26.06, 24.88, 17.78, // 2020-2025
];

/// One group of built-in figures, for display
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FigureSet {
    /// What the figures are
    pub name: String,
    /// The year or years they are for
    pub years: String,
    /// Where they came from
    pub source: String,
    /// What the app does for years outside them
    pub beyond: String,
    /// (label, value) rows
    pub rows: Vec<(String, String)>,
}

fn dollars(value: f64) -> String {
    let whole = value.round() as i64;
    let digits = whole.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}${}", if whole < 0 { "-" } else { "" }, out)
}

/// Every figure built into the app, grouped, with its year and source
pub fn built_in_figures() -> Vec<FigureSet> {
    let mut sets = Vec::new();

    let (awi_first, awi_last) = ssa_estimate::wage_index_years();
    let (max_first, max_last) = ssa_estimate::taxable_maximum_years();
    sets.push(FigureSet {
        name: "Social Security: national average wage index".into(),
        years: format!("{}-{}", awi_first, awi_last),
        source: "Social Security Administration, national average wage index series".into(),
        beyond: "Later years grow with inflation plus the real wage growth in Settings".into(),
        rows: (awi_last.saturating_sub(4)..=awi_last)
            .map(|year| {
                (
                    year.to_string(),
                    dollars(ssa_estimate::wage_index(year, 0.0)),
                )
            })
            .collect(),
    });
    sets.push(FigureSet {
        name: "Social Security: taxable maximum (contribution and benefit base)".into(),
        years: format!("{}-{}", max_first, max_last),
        source: "Social Security Administration, contribution and benefit base (2025-2027 checked against IRS Publication 15 and Topic 751)".into(),
        beyond: "Later years follow the wage index, two years behind".into(),
        rows: (max_last.saturating_sub(4)..=max_last)
            .map(|year| {
                (
                    year.to_string(),
                    dollars(ssa_estimate::taxable_maximum(year, 0.0)),
                )
            })
            .collect(),
    });

    for year in TaxTable::federal_years() {
        let single = TaxTable::federal(FilingStatus::Single, year);
        let joint = TaxTable::federal(FilingStatus::MarriedJoint, year);
        let mut rows = vec![
            (
                "Standard deduction, single".to_string(),
                dollars(single.standard_deduction),
            ),
            (
                "Standard deduction, married filing jointly".to_string(),
                dollars(joint.standard_deduction),
            ),
            (
                "Extra deduction from 65, single".to_string(),
                dollars(single.senior_deduction),
            ),
            (
                "Extra deduction from 65, married (each)".to_string(),
                dollars(joint.senior_deduction),
            ),
        ];
        for (label, table) in [("single", single), ("joint", joint)] {
            for bracket in &table.brackets {
                rows.push((
                    format!("{}% bracket ends at, {}", bracket.rate, label),
                    bracket
                        .up_to
                        .map(dollars)
                        .unwrap_or_else(|| "no limit".into()),
                ));
            }
            for bracket in &table.capital_gains {
                rows.push((
                    format!("{}% capital gains ends at, {}", bracket.rate, label),
                    bracket
                        .up_to
                        .map(dollars)
                        .unwrap_or_else(|| "no limit".into()),
                ));
            }
        }
        sets.push(FigureSet {
            name: format!("Federal income tax, {}", year),
            years: year.to_string(),
            source: "IRS revenue procedures 2024-40 (as amended), 2025-32 and 2026-35".into(),
            beyond:
                "Other years use the nearest table, with every dollar figure moved by inflation"
                    .into(),
            rows,
        });
    }

    for limits in RETIREMENT_LIMITS {
        sets.push(FigureSet {
            name: format!("Retirement contribution limits, {}", limits.year),
            years: limits.year.to_string(),
            source: "IRS news releases IR-2024-285, IR-2025-111 and IR-2026-136".into(),
            beyond: "An account's limit is entered in today's dollars and rises with inflation"
                .into(),
            rows: vec![
                (
                    "401(k) / 403(b) employee limit".into(),
                    dollars(limits.workplace),
                ),
                (
                    "401(k) / 403(b) catch-up from 50".into(),
                    dollars(limits.workplace_catch_up),
                ),
                (
                    "401(k) / 403(b) catch-up at 60 to 63".into(),
                    dollars(limits.workplace_catch_up_60_63),
                ),
                ("IRA limit".into(), dollars(limits.ira)),
                ("IRA catch-up from 50".into(), dollars(limits.ira_catch_up)),
            ],
        });
    }

    for year in [2025, 2026, 2027] {
        let (self_only, catch_up) = federal_hsa_limit(HsaCoverage::SelfOnly, year);
        let (family, _) = federal_hsa_limit(HsaCoverage::Family, year);
        sets.push(FigureSet {
            name: format!("HSA contribution limits, {}", year),
            years: year.to_string(),
            source: "IRS revenue procedures 2024-25, 2025-19 and 2026-24".into(),
            beyond: "An account's limit is entered in today's dollars and rises with inflation; the catch-up does not"
                .into(),
            rows: vec![
                ("Self-only cover".into(), dollars(self_only)),
                ("Family cover".into(), dollars(family)),
                ("Catch-up from 55".into(), dollars(catch_up)),
            ],
        });
    }

    sets.push(FigureSet {
        name: "Payroll tax".into(),
        years: "current law".into(),
        source: "Internal Revenue Code (FICA rates); not indexed".into(),
        beyond: "The Social Security part stops at the taxable maximum above".into(),
        rows: vec![
            (
                "Social Security, employee share".into(),
                format!("{:.2}%", SOCIAL_SECURITY_TAX_RATE * 100.0),
            ),
            (
                "Medicare, employee share".into(),
                format!("{:.2}%", MEDICARE_TAX_RATE * 100.0),
            ),
            (
                format!(
                    "Additional Medicare above {} ({} for a couple's combined wages)",
                    dollars(ADDITIONAL_MEDICARE_THRESHOLD),
                    dollars(ADDITIONAL_MEDICARE_THRESHOLD_JOINT)
                ),
                format!("{:.1}%", ADDITIONAL_MEDICARE_RATE * 100.0),
            ),
        ],
    });
    sets.push(FigureSet {
        name: "Temporary deduction for people aged 65 or over".into(),
        years: format!(
            "{}-{}",
            SENIOR_BONUS_YEARS.start(),
            SENIOR_BONUS_YEARS.end()
        ),
        source: "Public Law 119-21 (2025); not indexed".into(),
        beyond: "Not applied in other years, or with your own tax figures".into(),
        rows: vec![
            ("Deduction, each person".into(), dollars(SENIOR_BONUS)),
            (
                format!(
                    "Reduced by, of income above {} single / {} joint",
                    dollars(SENIOR_BONUS_THRESHOLD_SINGLE),
                    dollars(SENIOR_BONUS_THRESHOLD_JOINT)
                ),
                format!("{:.0}%", SENIOR_BONUS_PHASE_OUT * 100.0),
            ),
        ],
    });
    sets.push(FigureSet {
        name: "Home sale: gain left out of income".into(),
        years: "current law".into(),
        source: "Internal Revenue Code section 121; not indexed".into(),
        beyond: "Gain above this is taxed as a capital gain in the year of the sale".into(),
        rows: vec![
            ("Single".into(), dollars(HOME_SALE_EXCLUSION_SINGLE)),
            (
                "Married filing jointly".into(),
                dollars(HOME_SALE_EXCLUSION_JOINT),
            ),
        ],
    });

    let mut medicare = vec![
        (
            "Part B premium, per month".to_string(),
            format!("${:.2}", MEDICARE_PART_B),
        ),
        (
            "Part D base premium, per month".to_string(),
            format!("${:.2}", MEDICARE_PART_D),
        ),
    ];
    for (single, joint, b, d) in MEDICARE_SURCHARGES {
        medicare.push((
            format!(
                "Income above {} single / {} joint adds, per month",
                dollars(*single),
                dollars(*joint)
            ),
            format!("${:.2} (B) + ${:.2} (D)", b, d),
        ));
    }
    sets.push(FigureSet {
        name: "Medicare premiums".into(),
        years: MEDICARE_YEAR.to_string(),
        source:
            "Centers for Medicare & Medicaid Services, 2027 premiums and income-related adjustments"
                .into(),
        beyond: "Premiums and income thresholds move with inflation from this year".into(),
        rows: medicare,
    });

    let last = MARKET_HISTORY_FIRST_YEAR + MARKET_HISTORY.len() as u32 - 1;
    sets.push(FigureSet {
        name: "Market history for the replay analysis".into(),
        years: format!("{}-{}", MARKET_HISTORY_FIRST_YEAR, last),
        source: "S&P 500 yearly returns with dividends: NYU Stern (Damodaran), Historical Returns on Stocks, Bonds and Bills".into(),
        beyond: "Only the order of good and bad years is used, not the level of return".into(),
        rows: (last - 4..=last)
            .map(|year| {
                (
                    year.to_string(),
                    format!(
                        "{:.1}%",
                        MARKET_HISTORY[(year - MARKET_HISTORY_FIRST_YEAR) as usize]
                    ),
                )
            })
            .collect(),
    });

    sets
}

#[cfg(test)]
mod tests {
    use super::*;
    use float_cmp::assert_approx_eq;

    #[test]
    fn payroll_tax_stops_at_the_taxable_maximum() {
        assert_approx_eq!(f64, payroll_tax(100_000.0, 176_100.0), 7650.0);
        // 6.2% of 176,100 + 1.45% of 300,000
        assert_approx_eq!(f64, payroll_tax(300_000.0, 176_100.0), 10918.2 + 4350.0);
        assert_eq!(payroll_tax(-5.0, 176_100.0), 0.0);
    }

    #[test]
    fn medicare_premium_rises_with_income() {
        let base = 12.0 * (209.4 + 41.33);
        assert_approx_eq!(f64, medicare_premium(50_000.0, false), base);
        assert_approx_eq!(f64, medicare_premium(112_000.0, false), base);
        assert_approx_eq!(
            f64,
            medicare_premium(120_000.0, false),
            base + 12.0 * (83.7 + 15.4)
        );
        // the same income is under the joint threshold
        assert_approx_eq!(f64, medicare_premium(120_000.0, true), base);
        assert_approx_eq!(
            f64,
            medicare_premium(800_000.0, true),
            base + 12.0 * (502.4 + 96.4)
        );
    }

    #[test]
    fn retirement_limits_use_the_nearest_year() {
        assert_eq!(retirement_limits(2025).workplace, 23500.0);
        assert_eq!(retirement_limits(2026).ira, 7500.0);
        assert_eq!(retirement_limits(2010).year, 2025);
        assert_eq!(retirement_limits(2040).year, 2027);
        assert_eq!(retirement_limits(2027).workplace, 25500.0);
    }

    #[test]
    fn every_built_in_figure_names_its_source() {
        let sets = built_in_figures();
        assert!(sets.len() >= 8);
        for set in sets {
            assert!(
                !set.source.is_empty() && !set.years.is_empty(),
                "{}",
                set.name
            );
            assert!(!set.rows.is_empty(), "{}", set.name);
        }
    }
}
