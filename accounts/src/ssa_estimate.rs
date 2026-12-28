//! Estimating a Social Security retirement benefit from an earnings record.
//!
//! This is the benefit formula in the Social Security Act, as described by
//! the SSA actuary's pages on the PIA formula and indexing:
//!
//! 1. Each year's earnings are capped at that year's taxable maximum.
//! 2. Earnings up to the year the worker turns 60 are scaled by the growth
//!    in the national average wage index (AWI) from the year they were
//!    earned to the year the worker turned 60.  Later earnings count at face
//!    value.
//! 3. The highest 35 years are added up and divided by 420 months: the
//!    average indexed monthly earnings (AIME), rounded down to a dollar.
//! 4. The primary insurance amount (PIA) — the monthly benefit at full
//!    retirement age — is 90% of the AIME up to the first bend point, 32%
//!    up to the second and 15% above it, rounded down to a dime.  The bend
//!    points are $180 and $1,085 (their 1979 values) scaled by the AWI of
//!    the year the worker turned 60 over the AWI of 1977.
//!
//! The PIA is stated in the dollars of the year the worker turns 62;
//! cost-of-living adjustments apply from then on.
//!
//! The tables here are published figures.  Years beyond them are projected
//! with the plan's wage-growth assumption.

use std::collections::BTreeMap;

use serde::Serialize;

/// First year of the wage index table
const AWI_FIRST_YEAR: u32 = 1951;

/// National average wage index, 1951 through 2024
const AWI: [f64; 74] = [
    2799.16, 2973.32, 3139.44, 3155.64, 3301.44, 3532.36, 3641.72, 3673.80,
    3855.80, // 1951-59
    4007.12, 4086.76, 4291.40, 4396.64, 4576.32, 4658.72, 4938.36, 5213.44, 5571.76,
    5893.76, // 1960-69
    6186.24, 6497.08, 7133.80, 7580.16, 8030.76, 8630.92, 9226.48, 9779.44, 10556.03,
    11479.46, // 1970-79
    12513.46, 13773.10, 14531.34, 15239.24, 16135.07, 16822.51, 17321.82, 18426.51, 19334.04,
    20099.55, // 1980-89
    21027.98, 21811.60, 22935.42, 23132.67, 23753.53, 24705.66, 25913.90, 27426.00, 28861.44,
    30469.84, // 1990-99
    32154.82, 32921.92, 33252.09, 34064.95, 35648.55, 36952.94, 38651.41, 40405.48, 41334.97,
    40711.61, // 2000-09
    41673.83, 42979.61, 44321.67, 44888.16, 46481.52, 48098.63, 48642.15, 50321.89, 52145.80,
    54099.99, // 2010-19
    55628.60, 60575.07, 63795.13, 66621.80, 69846.57, // 2020-24
];

/// First year of the taxable-maximum table
const TAXABLE_MAX_FIRST_YEAR: u32 = 1998;

/// Contribution and benefit base (the most earnings taxed, and counted
/// toward benefits, in a year), 1998 through 2027
const TAXABLE_MAX: [f64; 30] = [
    68_400.0, 72_600.0, // 1998-99
    76_200.0, 80_400.0, 84_900.0, 87_000.0, 87_900.0, 90_000.0, 94_200.0, 97_500.0, 102_000.0,
    106_800.0, // 2000-09
    106_800.0, 106_800.0, 110_100.0, 113_700.0, 117_000.0, 118_500.0, 118_500.0, 127_200.0,
    128_400.0, 132_900.0, // 2010-19
    137_700.0, 142_800.0, 147_000.0, 160_200.0, 168_600.0, 176_100.0, 184_500.0,
    192_300.0, // 2020-27
];

/// Bend points of the 1979 formula, and the wage-index year they are stated for
const BEND_POINTS_1979: (f64, f64) = (180.0, 1085.0);
const BEND_POINT_BASE_YEAR: u32 = 1977;

/// Years of earnings that count toward the average
const COMPUTATION_YEARS: usize = 35;

/// Age of first eligibility for retirement benefits
const ELIGIBILITY_AGE: u32 = 62;

/// First and last year the wage index is on file for
pub fn wage_index_years() -> (u32, u32) {
    (AWI_FIRST_YEAR, AWI_FIRST_YEAR + AWI.len() as u32 - 1)
}

/// First and last year the taxable maximum is on file for
pub fn taxable_maximum_years() -> (u32, u32) {
    (
        TAXABLE_MAX_FIRST_YEAR,
        TAXABLE_MAX_FIRST_YEAR + TAXABLE_MAX.len() as u32 - 1,
    )
}

/// The national average wage index for `year`.  Years after the table are
/// projected at `growth` (a fraction: 0.04 for 4% a year); years before it
/// use its first entry.
pub fn wage_index(year: u32, growth: f64) -> f64 {
    let last_year = AWI_FIRST_YEAR + AWI.len() as u32 - 1;
    if year > last_year {
        AWI[AWI.len() - 1] * f64::powf(1.0 + growth, (year - last_year) as f64)
    } else {
        AWI[year.saturating_sub(AWI_FIRST_YEAR) as usize]
    }
}

/// The most earnings that count toward benefits in `year`.
///
/// The published table covers 1998 to 2027.  By law the figure follows the
/// wage index with a two-year lag, so other years are scaled from the
/// nearest end of the table that way: later years exactly as the law will
/// (given the wage-growth assumption), earlier years to within a few
/// percent of the historical figure.
pub fn taxable_maximum(year: u32, growth: f64) -> f64 {
    let last_year = TAXABLE_MAX_FIRST_YEAR + TAXABLE_MAX.len() as u32 - 1;
    let lagged = |y: u32| wage_index(y.saturating_sub(2), growth);
    if year < TAXABLE_MAX_FIRST_YEAR {
        TAXABLE_MAX[0] * lagged(year) / lagged(TAXABLE_MAX_FIRST_YEAR)
    } else if year > last_year {
        TAXABLE_MAX[TAXABLE_MAX.len() - 1] * lagged(year) / lagged(last_year)
    } else {
        TAXABLE_MAX[(year - TAXABLE_MAX_FIRST_YEAR) as usize]
    }
}

/// The two bend points of the benefit formula for a worker first eligible
/// (turning 62) in `eligibility_year`, rounded to the nearest dollar.
pub fn bend_points(eligibility_year: u32, growth: f64) -> (f64, f64) {
    let ratio = wage_index(eligibility_year.saturating_sub(2), growth)
        / wage_index(BEND_POINT_BASE_YEAR, growth);
    (
        (BEND_POINTS_1979.0 * ratio).round(),
        (BEND_POINTS_1979.1 * ratio).round(),
    )
}

/// Typical earnings by age, as a share of the national average wage, for
/// someone whose career averages about the average wage.  Used only for
/// its shape: past years with nothing on record are assumed to follow it,
/// so pay at 22 is taken to have been a smaller share of the average wage
/// than pay at 45.  Approximate, after the pattern of the Social Security
/// actuaries' scaled-worker factors.
const CAREER_PROFILE: [(u32, f64); 12] = [
    (18, 0.20),
    (21, 0.33),
    (25, 0.60),
    (30, 0.84),
    (35, 0.97),
    (40, 1.04),
    (45, 1.07),
    (50, 1.06),
    (55, 1.01),
    (60, 0.93),
    (65, 0.80),
    (70, 0.70),
];

/// The career profile at `age`, interpolated between its points
pub fn career_profile(age: u32) -> f64 {
    let (first, last) = (CAREER_PROFILE[0], CAREER_PROFILE[CAREER_PROFILE.len() - 1]);
    if age <= first.0 {
        return first.1;
    }
    if age >= last.0 {
        return last.1;
    }
    for pair in CAREER_PROFILE.windows(2) {
        let ((low_age, low), (high_age, high)) = (pair[0], pair[1]);
        if age <= high_age {
            let share = (age - low_age) as f64 / (high_age - low_age) as f64;
            return low + (high - low) * share;
        }
    }
    last.1
}

/// What the formula made of one year of earnings
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct IndexedYear {
    pub year: u32,
    /// Earnings as given, in that year's dollars
    pub earnings: f64,
    /// The most that counted that year
    pub taxable_maximum: f64,
    /// Earnings after the cap, indexed to the average wage of the year the
    /// worker turns 60 (years from 60 on count at face value)
    pub indexed: f64,
    /// Whether this is one of the highest 35 years, which are averaged
    pub counted: bool,
}

/// The result of running an earnings record through the benefit formula
#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct PrimaryInsurance {
    /// Year the worker turns 62; the benefit is in this year's dollars
    pub eligibility_year: u32,
    /// Average indexed monthly earnings
    pub aime: f64,
    /// Monthly benefit at full retirement age
    pub monthly: f64,
    /// Years with earnings among the 35 that were averaged
    pub years_counted: u32,
    /// Year the worker turns 60: earlier earnings are indexed to its wages
    pub index_year: u32,
    /// The two bend points of the benefit formula for the eligibility year
    pub bend_points: (f64, f64),
    /// Every year of the record, in year order
    pub years: Vec<IndexedYear>,
}

/// Work out the primary insurance amount for someone born in `year_born`
/// from their earnings by calendar year (in the dollars of each year, before
/// the taxable maximum is applied).  `growth` projects the wage index and
/// taxable maximum beyond the published tables.
pub fn primary_insurance(
    year_born: u32,
    earnings: &BTreeMap<u32, f64>,
    growth: f64,
) -> PrimaryInsurance {
    let eligibility_year = year_born + ELIGIBILITY_AGE;
    let index_year = eligibility_year - 2;
    let index = wage_index(index_year, growth);

    let mut years: Vec<IndexedYear> = earnings
        .iter()
        .map(|(&year, &amount)| {
            let taxable_maximum = taxable_maximum(year, growth);
            let capped = amount.clamp(0.0, taxable_maximum);
            IndexedYear {
                year,
                earnings: amount,
                taxable_maximum,
                indexed: if year < index_year {
                    capped * index / wage_index(year, growth)
                } else {
                    capped
                },
                counted: false,
            }
        })
        .collect();
    // the highest 35 years with earnings are the ones averaged
    let mut ranked: Vec<usize> = (0..years.len())
        .filter(|&i| years[i].indexed > 0.0)
        .collect();
    ranked.sort_by(|&a, &b| years[b].indexed.total_cmp(&years[a].indexed));
    ranked.truncate(COMPUTATION_YEARS);
    for &i in &ranked {
        years[i].counted = true;
    }
    let indexed: Vec<f64> = ranked.iter().map(|&i| years[i].indexed).collect();

    // rounded down to the dollar (the epsilon keeps an average that is a
    // whole number of dollars from dropping one through binary rounding)
    let aime = (indexed.iter().sum::<f64>() / (COMPUTATION_YEARS * 12) as f64 + 1e-6).floor();
    let (first, second) = bend_points(eligibility_year, growth);
    let pia = 0.90 * aime.min(first)
        + 0.32 * (aime.min(second) - first).max(0.0)
        + 0.15 * (aime - second).max(0.0);
    PrimaryInsurance {
        eligibility_year,
        aime,
        // rounded down to the dime (the small epsilon keeps a value that is
        // an exact dime in decimal from dropping one through binary rounding)
        monthly: ((pia + 1e-9) * 10.0).floor() / 10.0,
        years_counted: indexed.len() as u32,
        index_year,
        bend_points: (first, second),
        years,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_cover_the_years_they_claim() {
        assert_eq!(wage_index(1951, 0.0), 2799.16);
        assert_eq!(wage_index(1977, 0.0), 9779.44);
        assert_eq!(wage_index(2024, 0.0), 69846.57);
        // before the table: its first entry; after it: projected
        assert_eq!(wage_index(1940, 0.0), 2799.16);
        assert!((wage_index(2026, 0.04) - 69846.57 * 1.04 * 1.04).abs() < 1e-6);
        assert_eq!(taxable_maximum(1998, 0.0), 68_400.0);
        assert_eq!(taxable_maximum(2025, 0.0), 176_100.0);
        assert_eq!(taxable_maximum(2027, 0.0), 192_300.0);
    }

    #[test]
    fn taxable_maximum_outside_the_table_follows_the_wage_index() {
        // 2029 over 2027 is the wage index of 2027 over that of 2025, both
        // projected at 4% from 2024: two years of growth
        let ratio = taxable_maximum(2029, 0.04) / taxable_maximum(2027, 0.04);
        assert!((ratio - 1.04 * 1.04).abs() < 1e-9);
        // back-cast years land near the historical figures (1990: $51,300)
        let estimate = taxable_maximum(1990, 0.0);
        assert!((estimate / 51_300.0 - 1.0).abs() < 0.05, "{estimate}");
    }

    #[test]
    fn bend_points_match_the_published_ones() {
        // published for eligibility in 2023, 2025 and 2026
        assert_eq!(bend_points(2023, 0.0), (1115.0, 6721.0));
        assert_eq!(bend_points(2025, 0.0), (1226.0, 7391.0));
        assert_eq!(bend_points(2026, 0.0), (1286.0, 7749.0));
        // and the formula's own base year
        assert_eq!(bend_points(1979, 0.0), (180.0, 1085.0));
    }

    /// The same earnings every year from `first` to `last`
    fn level(first: u32, last: u32, amount: f64) -> BTreeMap<u32, f64> {
        (first..=last).map(|year| (year, amount)).collect()
    }

    #[test]
    fn formula_applies_the_three_tiers() {
        // Born 1963: eligible in 2025, indexed to 2023, bend points 1226 and
        // 7391.  Thirty-five years of exactly the 2023 average wage, once
        // indexed, are 35 x 66621.80: an AIME of 66621.80 / 12 = 5551.
        let earnings: BTreeMap<u32, f64> = (1988..=2022)
            .map(|year| (year, wage_index(year, 0.0)))
            .collect();
        let result = primary_insurance(1963, &earnings, 0.0);
        assert_eq!(result.eligibility_year, 2025);
        assert_eq!(result.years_counted, 35);
        assert_eq!(result.aime, 5551.0);
        // 0.9 x 1226 + 0.32 x (5551 - 1226) = 1103.4 + 1384.0
        assert_eq!(result.monthly, 2487.4);
    }

    #[test]
    fn low_earnings_stay_in_the_first_tier_and_high_reach_the_third() {
        // 1000 a month in 2023 wage terms for 35 years: all in the 90% tier
        let low: BTreeMap<u32, f64> = (1988..=2022)
            .map(|year| {
                (
                    year,
                    12_000.0 * wage_index(year, 0.0) / wage_index(2023, 0.0),
                )
            })
            .collect();
        let result = primary_insurance(1963, &low, 0.0);
        assert_eq!(result.aime, 1000.0);
        assert_eq!(result.monthly, 900.0);

        // the taxable maximum every year from 22 to 61
        let high: BTreeMap<u32, f64> = (1985..=2024)
            .map(|year| (year, taxable_maximum(year, 0.0)))
            .collect();
        let result = primary_insurance(1963, &high, 0.0);
        assert!(result.aime > 7391.0);
        let expected = 0.9 * 1226.0 + 0.32 * (7391.0 - 1226.0) + 0.15 * (result.aime - 7391.0);
        assert!((result.monthly - expected).abs() < 0.1);
        // Sanity check against the published maximum for retiring at 62 in
        // 2025 ($2,831 a month, which is 70% of the PIA): about $4,044.
        assert!(
            (result.monthly / 4044.0 - 1.0).abs() < 0.02,
            "{}",
            result.monthly
        );
    }

    #[test]
    fn earnings_above_the_taxable_maximum_do_not_count() {
        let capped = primary_insurance(1963, &level(1985, 2024, 1e9), 0.0);
        let at_max: BTreeMap<u32, f64> = (1985..=2024)
            .map(|year| (year, taxable_maximum(year, 0.0)))
            .collect();
        let at_max = primary_insurance(1963, &at_max, 0.0);
        assert_eq!((capped.aime, capped.monthly), (at_max.aime, at_max.monthly));
        // the working keeps what was earned beside what counted
        assert_eq!(capped.years[20].earnings, 1e9);
        assert_eq!(capped.years[20].indexed, at_max.years[20].indexed);
        assert_eq!(capped.years.iter().filter(|y| y.counted).count(), 35);
    }

    #[test]
    fn only_the_best_35_years_count_and_missing_years_are_zeros() {
        // forty level years in wage-index terms: the extra five change nothing
        let wage = |year: u32| 50_000.0 * wage_index(year, 0.0) / wage_index(2023, 0.0);
        let thirty_five: BTreeMap<u32, f64> = (1988..=2022).map(|y| (y, wage(y))).collect();
        let forty: BTreeMap<u32, f64> = (1983..=2022).map(|y| (y, wage(y))).collect();
        let full = primary_insurance(1963, &thirty_five, 0.0);
        let forty = primary_insurance(1963, &forty, 0.0);
        assert_eq!((full.aime, full.monthly), (forty.aime, forty.monthly));
        assert_eq!(forty.years.len(), 40);
        assert_eq!(forty.years.iter().filter(|y| y.counted).count(), 35);

        // seventeen and a half years' worth of earnings halves the average
        let half: BTreeMap<u32, f64> = (1988..=2022).map(|y| (y, wage(y) / 2.0)).collect();
        let twenty: BTreeMap<u32, f64> = (2003..=2022).map(|y| (y, wage(y))).collect();
        assert_eq!(
            primary_insurance(1963, &half, 0.0).aime,
            (full.aime / 2.0).floor()
        );
        let short = primary_insurance(1963, &twenty, 0.0);
        assert_eq!(short.years_counted, 20);
        assert!((short.aime - full.aime * 20.0 / 35.0).abs() <= 1.0);
    }

    #[test]
    fn earnings_after_60_count_at_face_value() {
        // Born 1963, indexed to 2023.  A dollar earned in 2024 counts as a
        // dollar; a dollar earned in 2022 is scaled up to 2023 wages.
        let late = primary_insurance(1963, &level(2024, 2024, 42_000.0), 0.0);
        assert_eq!(late.aime, (42_000.0_f64 / 420.0).floor());
        let early = primary_insurance(1963, &level(2022, 2022, 42_000.0), 0.0);
        let scaled = 42_000.0 * 66621.80 / 63795.13;
        assert_eq!(early.aime, (scaled / 420.0_f64).floor());
    }

    #[test]
    fn no_earnings_means_no_benefit() {
        let result = primary_insurance(1980, &BTreeMap::new(), 0.04);
        assert_eq!(result.monthly, 0.0);
        assert_eq!(result.years_counted, 0);
    }

    #[test]
    fn future_cohorts_use_projected_wages() {
        // Someone earning the average wage every year keeps the same
        // replacement rate however fast wages are assumed to grow.
        let growth = 0.04;
        let earnings: BTreeMap<u32, f64> = (2015..=2049)
            .map(|year| (year, wage_index(year, growth)))
            .collect();
        let result = primary_insurance(1990, &earnings, growth); // 62 in 2052
        let average_monthly = wage_index(2050, growth) / 12.0;
        assert!((result.aime - average_monthly).abs() < 1.5);
        let replacement = result.monthly / average_monthly;
        assert!(
            (replacement - 2487.4 / 5551.0).abs() < 0.002,
            "{replacement}"
        );
    }
}
