//! Progressive federal income tax: brackets, standard deduction and the
//! long-term capital-gains tiers.
//!
//! The figures live in a [`TaxTable`], which is plain data: the published
//! federal tables are built in as defaults, and a plan can carry its own in
//! `settings.taxTable`.  Every table says which year it is stated for.  The
//! law indexes every threshold to inflation, so for any other year they are
//! scaled by the plan's inflation rate from that year — the brackets keep
//! their real width instead of slowly dragging the same real income into
//! higher rates.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// How income tax is worked out
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TaxMode {
    /// One rate on all ordinary income and one on all capital gains
    #[default]
    Flat,
    /// Brackets and standard deduction from the tax table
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
    /// Social Security combined-income thresholds.  Unlike the tax tables
    /// these are fixed in statute and never indexed.
    pub fn ssa_breakpoints(self) -> (f64, f64) {
        match self {
            FilingStatus::Single => (25_000.0, 34_000.0),
            FilingStatus::MarriedJoint => (32_000.0, 44_000.0),
        }
    }
}

/// One tier of a tax schedule: `rate` percent on taxable income up to `up_to`
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaxBracket {
    /// Top of the tier in taxable income; None for the last tier
    pub up_to: Option<f64>,
    /// Rate as a percent
    pub rate: f64,
}

/// The figures income tax is worked out from in bracket mode
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaxTable {
    /// The year these figures are stated for.  Dollar amounts are raised
    /// (or lowered) with inflation from this year.
    pub year: u32,
    /// Standard deduction
    pub standard_deduction: f64,
    /// Extra standard deduction for each person aged 65 or over
    #[serde(default)]
    pub senior_deduction: f64,
    /// Ordinary-income brackets, lowest first
    pub brackets: Vec<TaxBracket>,
    /// Long-term capital-gains tiers, lowest first.  Gains sit on top of
    /// ordinary taxable income, which uses up the lower tiers first.
    pub capital_gains: Vec<TaxBracket>,
}

/// Published federal figures: (year, [single, married filing jointly]),
/// each as (standard deduction, upper bounds of the 10/12/22/24/32/35%
/// brackets, end of the 0% and of the 15% capital-gains tiers).
///
/// Sources: IRS Rev. Proc. 2024-40 as amended by the 2025 budget act
/// (2025), Rev. Proc. 2025-32 (2026) and Rev. Proc. 2026-35 (2027).  Add a
/// row when a new year is published.
type Published = (f64, [f64; 6], (f64, f64));
const FEDERAL: [(u32, [Published; 2]); 3] = [
    (
        2025,
        [
            (
                15_750.0,
                [
                    11_925.0, 48_475.0, 103_350.0, 197_300.0, 250_525.0, 626_350.0,
                ],
                (48_350.0, 533_400.0),
            ),
            (
                31_500.0,
                [
                    23_850.0, 96_950.0, 206_700.0, 394_600.0, 501_050.0, 751_600.0,
                ],
                (96_700.0, 600_050.0),
            ),
        ],
    ),
    (
        2026,
        [
            (
                16_100.0,
                [
                    12_400.0, 50_400.0, 105_700.0, 201_775.0, 256_225.0, 640_600.0,
                ],
                (49_450.0, 545_500.0),
            ),
            (
                32_200.0,
                [
                    24_800.0, 100_800.0, 211_400.0, 403_550.0, 512_450.0, 768_700.0,
                ],
                (98_900.0, 613_700.0),
            ),
        ],
    ),
    (
        2027,
        [
            (
                16_600.0,
                [
                    12_800.0, 52_025.0, 109_125.0, 208_325.0, 264_550.0, 661_375.0,
                ],
                (51_050.0, 563_200.0),
            ),
            (
                33_200.0,
                [
                    25_600.0, 104_050.0, 218_250.0, 416_650.0, 529_100.0, 793_650.0,
                ],
                (102_100.0, 633_600.0),
            ),
        ],
    ),
];
/// Extra standard deduction per person aged 65 or over, for the years of
/// `FEDERAL`: (single, married filing jointly), from the same revenue
/// procedures.
const FEDERAL_SENIOR: [(f64, f64); 3] =
    [(2_000.0, 1_600.0), (2_050.0, 1_650.0), (2_100.0, 1_700.0)];
const FEDERAL_RATES: [f64; 7] = [10.0, 12.0, 22.0, 24.0, 32.0, 35.0, 37.0];
const FEDERAL_GAINS_RATES: [f64; 3] = [0.0, 15.0, 20.0];

static FEDERAL_TABLES: LazyLock<Vec<[TaxTable; 2]>> = LazyLock::new(|| {
    FEDERAL
        .iter()
        .zip(FEDERAL_SENIOR)
        .map(|((year, statuses), senior)| {
            let mut tables =
                statuses.map(
                    |(standard_deduction, bounds, (zero_to, fifteen_to))| TaxTable {
                        year: *year,
                        standard_deduction,
                        senior_deduction: 0.0,
                        brackets: FEDERAL_RATES
                            .iter()
                            .enumerate()
                            .map(|(i, rate)| TaxBracket {
                                up_to: bounds.get(i).copied(),
                                rate: *rate,
                            })
                            .collect(),
                        capital_gains: [Some(zero_to), Some(fifteen_to), None]
                            .into_iter()
                            .zip(FEDERAL_GAINS_RATES)
                            .map(|(up_to, rate)| TaxBracket { up_to, rate })
                            .collect(),
                    },
                );
            tables[0].senior_deduction = senior.0;
            tables[1].senior_deduction = senior.1;
            tables
        })
        .collect()
});

impl TaxTable {
    /// The published federal table for `status`: the one for `year`, or the
    /// nearest year there is one for
    pub fn federal(status: FilingStatus, year: u32) -> &'static TaxTable {
        let (first, last) = (FEDERAL[0].0, FEDERAL[FEDERAL.len() - 1].0);
        let row = (year.clamp(first, last) - first) as usize;
        let column = match status {
            FilingStatus::Single => 0,
            FilingStatus::MarriedJoint => 1,
        };
        &FEDERAL_TABLES[row.min(FEDERAL_TABLES.len() - 1)][column]
    }

    /// The years there is a published federal table for
    pub fn federal_years() -> Vec<u32> {
        FEDERAL.iter().map(|(year, _)| *year).collect()
    }

    /// Taxable income (after the standard deduction) at which the bracket
    /// taxed at `rate` percent ends, in the table's own year.  None when no
    /// bracket has that rate or it is the last one.
    pub fn bracket_top(&self, rate: f64) -> Option<f64> {
        self.brackets
            .iter()
            .find(|bracket| (bracket.rate - rate).abs() < 1e-9)
            .and_then(|bracket| bracket.up_to)
    }

    /// Check the table makes sense; the message says what does not
    pub fn validate(&self) -> Result<(), String> {
        if !(self.senior_deduction >= 0.0 && self.senior_deduction.is_finite()) {
            return Err(format!(
                "the extra deduction from 65 must not be negative (got {})",
                self.senior_deduction
            ));
        }
        if !(self.standard_deduction >= 0.0 && self.standard_deduction.is_finite()) {
            return Err(format!(
                "the standard deduction must not be negative (got {})",
                self.standard_deduction
            ));
        }
        Self::validate_tiers(&self.brackets, "income tax brackets")?;
        Self::validate_tiers(&self.capital_gains, "capital-gains tiers")
    }
    fn validate_tiers(tiers: &[TaxBracket], what: &str) -> Result<(), String> {
        let Some((last, rest)) = tiers.split_last() else {
            return Err(format!("the {what} need at least one tier"));
        };
        if last.up_to.is_some() {
            return Err(format!("the last of the {what} must have no upper limit"));
        }
        let mut lower = 0_f64;
        for tier in rest {
            match tier.up_to {
                Some(up_to) if up_to.is_finite() && up_to > lower => lower = up_to,
                _ => {
                    return Err(format!(
                        "the {what} must each end above the one before, and only the last may have no upper limit"
                    ));
                }
            }
        }
        if tiers.iter().any(|tier| !(0.0..=100.0).contains(&tier.rate)) {
            return Err(format!(
                "the rates of the {what} must be between 0 and 100 percent"
            ));
        }
        Ok(())
    }
}

/// Tax on the part of `[from, from + amount)` that falls in each tier.
/// `index` scales the tier boundaries.
fn tiered_tax(tiers: &[TaxBracket], index: f64, from: f64, amount: f64) -> f64 {
    let to = from + amount;
    let mut tax = 0_f64;
    let mut lower = 0_f64;
    for tier in tiers {
        let upper = tier.up_to.map_or(f64::INFINITY, |up_to| up_to * index);
        let taxed = to.min(upper) - from.max(lower);
        if taxed > 0_f64 {
            tax += taxed * tier.rate / 100_f64;
        }
        lower = upper;
    }
    tax
}

/// Tax on `ordinary` income and `capital_gains` (both before the standard
/// deduction).  `index` scales every dollar threshold from the table's year.
///
/// The deduction comes off ordinary income first and any remainder off
/// gains.  Gains are stacked on top of ordinary taxable income, so the lower
/// gains tiers are used up by ordinary income first — as on the IRS worksheet.
#[cfg(test)]
pub fn bracket_tax(table: &TaxTable, index: f64, ordinary: f64, capital_gains: f64) -> f64 {
    bracket_tax_for(table, index, ordinary, capital_gains, 0, 0_f64)
}

/// As `bracket_tax`, for a household with `seniors` people aged 65 or over,
/// each of whom adds the table's extra deduction.  `extra_deduction` is a
/// further deduction in the year's own dollars (it is not indexed).
pub fn bracket_tax_for(
    table: &TaxTable,
    index: f64,
    ordinary: f64,
    capital_gains: f64,
    seniors: u32,
    extra_deduction: f64,
) -> f64 {
    let ordinary = ordinary.max(0_f64);
    let gains = capital_gains.max(0_f64);
    let deduction = (table.standard_deduction + table.senior_deduction * seniors as f64) * index
        + extra_deduction;
    let ordinary_taxable = (ordinary - deduction).max(0_f64);
    let gains_taxable = (gains - (deduction - ordinary).max(0_f64)).max(0_f64);

    tiered_tax(&table.brackets, index, 0_f64, ordinary_taxable)
        + tiered_tax(&table.capital_gains, index, ordinary_taxable, gains_taxable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 0.01
    }
    fn single() -> &'static TaxTable {
        TaxTable::federal(FilingStatus::Single, 2025)
    }
    fn joint() -> &'static TaxTable {
        TaxTable::federal(FilingStatus::MarriedJoint, 2025)
    }

    #[test]
    fn single_filer_ordinary_income() {
        // 100,000 less the 15,750 deduction is 84,250 taxable:
        // 11,925 @ 10% + 36,550 @ 12% + 35,775 @ 22% = 13,449
        let tax = bracket_tax(single(), 1.0, 100_000.0, 0.0);
        assert!(close(tax, 13_449.0), "{tax}");
        // income inside the deduction owes nothing
        assert_eq!(bracket_tax(single(), 1.0, 15_000.0, 0.0), 0.0);
        assert_eq!(bracket_tax(single(), 1.0, -5_000.0, 0.0), 0.0);
    }

    #[test]
    fn joint_filers_ordinary_income() {
        // 100,000 less 31,500 is 68,500 taxable: 23,850 @ 10% + 44,650 @ 12%
        let tax = bracket_tax(joint(), 1.0, 100_000.0, 0.0);
        assert!(close(tax, 7_743.0), "{tax}");
    }

    #[test]
    fn top_bracket_has_no_upper_limit() {
        // 1,015,750 less the deduction is 1,000,000 taxable; the tax on the
        // first 626,350 is 188,769.75 and the rest is taxed at 37%
        let tax = bracket_tax(single(), 1.0, 1_015_750.0, 0.0);
        assert!(close(tax, 188_769.75 + 373_650.0 * 0.37), "{tax}");
    }

    #[test]
    fn gains_stack_on_top_of_ordinary_income() {
        // Ordinary income exactly uses the deduction, so 60,000 of gains fill
        // the 0% tier (48,350) and the remaining 11,650 is taxed at 15%.
        let tax = bracket_tax(single(), 1.0, 15_750.0, 60_000.0);
        assert!(close(tax, 1_747.5), "{tax}");
        // With 84,250 of ordinary taxable income the 0% tier is already used
        // up: all 10,000 of gains are taxed at 15% on top of 13,449.
        let tax = bracket_tax(single(), 1.0, 100_000.0, 10_000.0);
        assert!(close(tax, 14_949.0), "{tax}");
        // unused deduction shelters gains
        let tax = bracket_tax(single(), 1.0, 0.0, 15_750.0);
        assert_eq!(tax, 0.0);
        // gains reaching past the 15% tier: no ordinary income, 615,750 of
        // gains is 600,000 taxable — 48,350 @ 0, 485,050 @ 15%, 66,600 @ 20%
        let tax = bracket_tax(single(), 1.0, 0.0, 615_750.0);
        assert!(close(tax, 485_050.0 * 0.15 + 66_600.0 * 0.20), "{tax}");
    }

    #[test]
    fn thresholds_scale_with_the_index() {
        // Doubling both the income and the index doubles the tax: the
        // brackets keep their real width.
        let base = bracket_tax(single(), 1.0, 100_000.0, 20_000.0);
        let scaled = bracket_tax(single(), 2.0, 200_000.0, 40_000.0);
        assert!(close(scaled, base * 2.0), "{scaled} vs {base}");
    }

    #[test]
    fn federal_tables_are_picked_by_year() {
        assert_eq!(TaxTable::federal(FilingStatus::Single, 2025).year, 2025);
        assert_eq!(TaxTable::federal(FilingStatus::Single, 2026).year, 2026);
        assert_eq!(TaxTable::federal(FilingStatus::Single, 2027).year, 2027);
        // outside the published years: the nearest
        assert_eq!(TaxTable::federal(FilingStatus::Single, 1990).year, 2025);
        assert_eq!(TaxTable::federal(FilingStatus::Single, 2040).year, 2027);

        let table = TaxTable::federal(FilingStatus::MarriedJoint, 2026);
        assert_eq!(table.standard_deduction, 32_200.0);
        assert_eq!(table.brackets.len(), 7);
        assert_eq!(
            table.brackets[0],
            TaxBracket {
                up_to: Some(24_800.0),
                rate: 10.0
            }
        );
        assert_eq!(
            table.brackets[5],
            TaxBracket {
                up_to: Some(768_700.0),
                rate: 35.0
            }
        );
        assert_eq!(
            table.brackets[6],
            TaxBracket {
                up_to: None,
                rate: 37.0
            }
        );
        assert_eq!(
            table.capital_gains,
            vec![
                TaxBracket {
                    up_to: Some(98_900.0),
                    rate: 0.0
                },
                TaxBracket {
                    up_to: Some(613_700.0),
                    rate: 15.0
                },
                TaxBracket {
                    up_to: None,
                    rate: 20.0
                },
            ]
        );
        let single = TaxTable::federal(FilingStatus::Single, 2027);
        assert_eq!(single.standard_deduction, 16_600.0);
        assert_eq!(single.brackets[2].up_to, Some(109_125.0));
        // every built-in table is valid
        for year in 2025..=2027 {
            for status in [FilingStatus::Single, FilingStatus::MarriedJoint] {
                TaxTable::federal(status, year).validate().unwrap();
            }
        }
    }

    #[test]
    fn a_table_of_your_own_is_used_as_given() {
        // a flat 10% above a 10,000 deduction, gains at 5%
        let table = TaxTable {
            year: 2030,
            standard_deduction: 10_000.0,
            senior_deduction: 0.0,
            brackets: vec![TaxBracket {
                up_to: None,
                rate: 10.0,
            }],
            capital_gains: vec![TaxBracket {
                up_to: None,
                rate: 5.0,
            }],
        };
        table.validate().unwrap();
        assert!(close(
            bracket_tax(&table, 1.0, 60_000.0, 20_000.0),
            5_000.0 + 1_000.0
        ));
        // it reads and writes as camelCase JSON, with null for "no limit"
        let json = serde_json::to_value(&table).unwrap();
        assert_eq!(json["standardDeduction"], 10_000.0);
        assert!(json["brackets"][0]["upTo"].is_null());
        assert_eq!(serde_json::from_value::<TaxTable>(json).unwrap(), table);
    }

    #[test]
    fn tables_that_make_no_sense_are_rejected() {
        let good = single().clone();
        let mut table = good.clone();
        table.standard_deduction = -1.0;
        assert!(table.validate().is_err());

        let mut table = good.clone();
        table.brackets.clear();
        assert!(table.validate().is_err());

        // the last tier must be open-ended
        let mut table = good.clone();
        table.brackets.last_mut().unwrap().up_to = Some(1e9);
        assert!(table.validate().is_err());

        // tiers must rise
        let mut table = good.clone();
        table.brackets[1].up_to = Some(5_000.0);
        assert!(table.validate().is_err());

        // only the last may be open-ended
        let mut table = good.clone();
        table.capital_gains[0].up_to = None;
        assert!(table.validate().is_err());

        let mut table = good;
        table.brackets[0].rate = 140.0;
        assert!(table.validate().is_err());
    }
}
