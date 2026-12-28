//! Statutory rules that depend on a person's age: Social Security claiming
//! adjustments and required minimum distributions.

/// Earliest age at which retirement benefits can be claimed
pub const SSA_EARLIEST_CLAIM_AGE: u32 = 62;
/// Age after which delaying a claim earns no further credit
pub const SSA_LATEST_CLAIM_AGE: f64 = 70.0;
/// Earnings above this (2025, indexed) reduce benefits claimed before full
/// retirement age by $1 for every $2
pub const SSA_EARNINGS_TEST_LIMIT_2025: f64 = 23_400.0;
/// Year the earnings-test limit above is stated for
pub const SSA_EARNINGS_TEST_BASE_YEAR: u32 = 2025;
/// Withdrawals before this age (59½, rounded to whole years) are penalised
pub const EARLY_WITHDRAWAL_AGE: u32 = 60;
/// Penalty rate on early withdrawals from pre-tax retirement accounts
pub const EARLY_WITHDRAWAL_PENALTY: f64 = 0.10;
/// Age from which catch-up contributions to retirement accounts are allowed
pub const RETIREMENT_CATCH_UP_AGE: u32 = 50;
/// Age from which catch-up contributions to an HSA are allowed
pub const HSA_CATCH_UP_AGE: u32 = 55;
/// Extra HSA contribution allowed from that age (fixed in law, not indexed)
pub const HSA_CATCH_UP: f64 = 1000.0;
/// Federal HSA contribution limits by year: (year, self-only, family).
/// Add a row when the IRS publishes a new year's figures.
const HSA_LIMITS: [(u32, f64, f64); 3] = [
    (2025, 4300.0, 8550.0),
    (2026, 4400.0, 8750.0),
    (2027, 4500.0, 9000.0),
];

/// The federal HSA contribution limit for `year`, for self-only or family
/// cover.  Years outside the table use its nearest year: the limit is
/// entered in today's dollars and raised with inflation from there.
pub fn hsa_limit(family: bool, year: u32) -> f64 {
    let (first, last) = (HSA_LIMITS[0].0, HSA_LIMITS[HSA_LIMITS.len() - 1].0);
    let year = year.clamp(first, last);
    let (_, self_only, with_family) = HSA_LIMITS
        .iter()
        .find(|(table_year, _, _)| *table_year == year)
        .copied()
        .unwrap_or(HSA_LIMITS[HSA_LIMITS.len() - 1]);
    if family { with_family } else { self_only }
}

/// Full retirement age for someone born in `year_born`: 65 up to 1937,
/// rising two months a year to 66 for 1943-1954, then two months a year
/// again to 67 for 1960 and later.
pub fn full_retirement_age(year_born: u32) -> f64 {
    match year_born {
        0..=1937 => 65.0,
        1938..=1942 => 65.0 + (year_born - 1937) as f64 * 2.0 / 12.0,
        1943..=1954 => 66.0,
        1955..=1959 => 66.0 + (year_born - 1954) as f64 * 2.0 / 12.0,
        _ => 67.0,
    }
}

/// The share of the full-retirement-age benefit paid when a worker claims at
/// `claim_age`, given their full retirement age.
///
/// Early: 5/9 of 1% per month for the first 36 months, 5/12 of 1% per month
/// beyond that (70% at 62 for a full retirement age of 67).  Late: 2/3 of 1%
/// per month up to age 70 (124% at 70).
pub fn claiming_factor(claim_age: f64, full_retirement_age: f64) -> f64 {
    let months = ((claim_age - full_retirement_age) * 12.0).round();
    if months < 0.0 {
        let early = -months;
        1.0 - (early.min(36.0) * 5.0 / 9.0 + (early - 36.0).max(0.0) * 5.0 / 12.0) / 100.0
    } else {
        let max_months = ((SSA_LATEST_CLAIM_AGE - full_retirement_age) * 12.0).max(0.0);
        1.0 + months.min(max_months) * (2.0 / 3.0) / 100.0
    }
}

/// The share of a spouse's full benefit (which is half the worker's) paid when
/// the spouse claims at `claim_age`: 25/36 of 1% per month early for the
/// first 36 months, 5/12 of 1% beyond.  Delaying past full retirement age
/// earns nothing.
pub fn spousal_factor(claim_age: f64, full_retirement_age: f64) -> f64 {
    let early = ((full_retirement_age - claim_age) * 12.0).round().max(0.0);
    1.0 - (early.min(36.0) * 25.0 / 36.0 + (early - 36.0).max(0.0) * 5.0 / 12.0) / 100.0
}

/// Age at which required minimum distributions begin: 73 for those born
/// before 1960, 75 for those born in 1960 or later (SECURE 2.0).
pub fn rmd_start_age(year_born: u32) -> u32 {
    if year_born >= 1960 { 75 } else { 73 }
}

/// IRS Uniform Lifetime Table (2022 onward): the distribution period for an
/// account owner of the given age.  The year's required distribution is the
/// prior year-end balance divided by this.
pub fn rmd_divisor(age: u32) -> f64 {
    const TABLE: [f64; 49] = [
        27.4, 26.5, 25.5, 24.6, 23.7, 22.9, 22.0, 21.1, 20.2, 19.4, // 72-81
        18.5, 17.7, 16.8, 16.0, 15.2, 14.4, 13.7, 12.9, 12.2, 11.5, // 82-91
        10.8, 10.1, 9.5, 8.9, 8.4, 7.8, 7.3, 6.8, 6.4, 6.0, // 92-101
        5.6, 5.2, 4.9, 4.6, 4.3, 4.1, 3.9, 3.7, 3.5, 3.4, // 102-111
        3.3, 3.1, 3.0, 2.9, 2.8, 2.7, 2.5, 2.3, 2.0, // 112-120
    ];
    let index = age.clamp(72, 120) - 72;
    TABLE[index as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 1e-9
    }

    #[test]
    fn claiming_factors_match_the_published_schedule() {
        // full retirement age 67
        assert!(close(claiming_factor(62.0, 67.0), 0.70));
        assert!(close(claiming_factor(63.0, 67.0), 0.75));
        assert!(close(claiming_factor(65.0, 67.0), 1.0 - 24.0 * 5.0 / 900.0));
        assert!(close(claiming_factor(67.0, 67.0), 1.0));
        assert!(close(claiming_factor(70.0, 67.0), 1.24));
        // no credit for waiting past 70
        assert!(close(claiming_factor(72.0, 67.0), 1.24));
        // full retirement age 66: 75% at 62, 132% at 70
        assert!(close(claiming_factor(62.0, 66.0), 0.75));
        assert!(close(claiming_factor(70.0, 66.0), 1.32));
    }

    #[test]
    fn spousal_factors_match_the_published_schedule() {
        // a spouse claiming at 62 with full retirement age 67 gets 65% of the
        // spousal benefit (32.5% of the worker's)
        assert!(close(spousal_factor(62.0, 67.0), 0.65));
        assert!(close(spousal_factor(67.0, 67.0), 1.0));
        assert!(close(spousal_factor(70.0, 67.0), 1.0));
    }

    #[test]
    fn full_retirement_age_follows_the_birth_year() {
        assert_eq!(full_retirement_age(1930), 65.0);
        assert!(close(full_retirement_age(1940), 65.5));
        assert_eq!(full_retirement_age(1950), 66.0);
        assert!(close(full_retirement_age(1957), 66.5));
        assert!(close(full_retirement_age(1959), 66.0 + 10.0 / 12.0));
        assert_eq!(full_retirement_age(1960), 67.0);
        assert_eq!(full_retirement_age(1990), 67.0);
    }

    #[test]
    fn rmd_schedule() {
        assert_eq!(rmd_start_age(1955), 73);
        assert_eq!(rmd_start_age(1960), 75);
        assert_eq!(rmd_divisor(73), 26.5);
        assert_eq!(rmd_divisor(75), 24.6);
        assert_eq!(rmd_divisor(90), 12.2);
        assert_eq!(rmd_divisor(100), 6.4);
        assert_eq!(rmd_divisor(120), 2.0);
        assert_eq!(rmd_divisor(130), 2.0);
    }
}
