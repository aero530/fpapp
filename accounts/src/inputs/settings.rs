//! Generic settings that impact the simulation / analysis results

use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use super::tax::{FilingStatus, TaxMode, TaxTable, bracket_tax_for};
use crate::Error;
use crate::figures;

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
    /// First year of an across-the-board benefit cut (a what-if for the
    /// trust-fund shortfall).  None means benefits are paid in full.
    #[serde(default)]
    pub benefit_cut_year: Option<u32>,
    /// Size of that cut as a percent of the benefit
    #[serde(default)]
    pub benefit_cut_percent: f64,
    /// How much faster than inflation average wages grow, as a percent a
    /// year.  Used to project the wage index and taxable maximum when a
    /// benefit is estimated from earnings.
    #[serde(default = "default_wage_growth")]
    pub wage_growth: f64,
}

fn default_wage_growth() -> f64 {
    1.0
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

/// A second member of the household
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    /// Year they were born in
    pub year_born: u32,
    /// Age they plan to retire at
    pub age_retire: u32,
    /// How long they plan to live
    pub age_die: u32,
}

/// Which member of the household an account belongs to
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
pub enum Owner {
    /// The person described by the main settings
    #[default]
    #[serde(rename = "self")]
    Primary,
    /// The spouse / partner, when one is configured
    #[serde(rename = "spouse")]
    Spouse,
}

/// Age-based account rules that can be switched on
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountRules {
    /// Force required minimum distributions from Traditional retirement accounts
    pub rmd: bool,
    /// Charge 10% on withdrawals from Traditional retirement accounts before 59½
    pub early_withdrawal_penalty: bool,
    /// The temporary deduction for people aged 65 or over in tax years
    /// 2025 to 2028 (bracket mode with the built-in federal figures only)
    pub senior_bonus_deduction: bool,
}

impl Default for AccountRules {
    fn default() -> Self {
        AccountRules {
            rmd: false,
            early_withdrawal_penalty: false,
            senior_bonus_deduction: true,
        }
    }
}

/// A what-if: one bad year for the stock market
#[derive(Debug, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarketDrop {
    /// The year it happens
    pub year: u32,
    /// How far stocks fall that year, as a percent
    pub percent: f64,
}

/// The expected return, in percent, at and above which an account is taken
/// to be all in stocks for a market drop.  One expecting half this is taken
/// to be half in stocks, and falls half as far.
pub const STOCK_RETURN: f64 = 7.0;

/// Where the variable-return analysis gets its good and bad years from
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MonteCarloMode {
    /// Independent random years
    #[default]
    Random,
    /// The order of years in market history, one run starting at each year
    /// on file (so crashes, recoveries and long booms come as they did)
    History,
}

/// Settings for the variable-return (Monte Carlo) analysis
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MonteCarloSettings {
    /// Random years or a replay of market history
    pub mode: MonteCarloMode,
    /// Number of randomised runs
    pub trials: u32,
    /// Yearly volatility of each account as a multiple of its expected
    /// return: 2 gives a 7% account a 14% standard deviation and a 2% account 4%
    pub volatility_ratio: f64,
}

impl Default for MonteCarloSettings {
    fn default() -> Self {
        MonteCarloSettings {
            mode: MonteCarloMode::Random,
            trials: 500,
            volatility_ratio: 2.0,
        }
    }
}

/// Which accounts a cash shortfall is covered from first
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ShortfallStrategy {
    /// The accounts in `shortfall_order`, then the rest by name
    #[default]
    Listed,
    /// After-tax savings, then pre-tax accounts, then Roth accounts
    TaxableFirst,
    /// Pre-tax accounts, then after-tax savings, then Roth accounts
    PretaxFirst,
    /// Every account in proportion to its balance
    Proportional,
}

/// Health insurance premiums the plan adds on its own
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HealthcareSettings {
    /// Charge Medicare Part B and D premiums, with the income-related
    /// surcharge, for each person from 65
    pub medicare_premiums: bool,
    /// Yearly cost of private health insurance for each retired person
    /// under 65 [in today's dollars]
    pub pre65_premium: f64,
}

/// How the cash balance is reconciled with savings at the end of each year
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CashSettings {
    /// Cash held at the start of the plan
    pub starting: f64,
    /// Which accounts a shortfall is covered from first
    pub shortfall_strategy: ShortfallStrategy,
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
    /// Spouse / partner, when planning for two people
    #[serde(default)]
    pub spouse: Option<Person>,
    /// Flat rates or federal brackets
    #[serde(default)]
    pub tax_mode: TaxMode,
    /// Filing status used by the brackets
    #[serde(default)]
    pub filing_status: FilingStatus,
    /// Your own brackets, standard deduction and capital-gains tiers for
    /// bracket mode.  None uses the published federal figures for the
    /// filing status and the plan's first year.
    #[serde(default)]
    pub tax_table: Option<TaxTable>,
    /// Charge Social Security and Medicare tax on wages
    #[serde(default)]
    pub payroll_tax: bool,
    /// State income tax as a flat percent of taxable income (Social
    /// Security benefits are left out, as most states do)
    #[serde(default)]
    pub state_tax_rate: f64,
    /// Health insurance premiums added by the plan
    #[serde(default)]
    pub healthcare: HealthcareSettings,
    /// Age-based account rules
    #[serde(default)]
    pub rules: AccountRules,
    /// Variable-return analysis settings
    #[serde(default)]
    pub monte_carlo: MonteCarloSettings,
    /// A what-if market fall in one year
    #[serde(default)]
    pub market_drop: Option<MarketDrop>,
    /// Per-year return shocks, in standard deviations, for one Monte Carlo
    /// trial.  Empty for the ordinary (expected-return) projection.
    #[serde(skip)]
    pub return_shocks: BTreeMap<u32, f64>,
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
    /// The last simulated year: when the longer-lived member of the household dies
    pub fn year_end(&self) -> u32 {
        self.year_die().max(self.spouse_year_die())
    }
    /// When the spouse plans to retire (your own retirement year without a spouse)
    pub fn spouse_year_retire(&self) -> u32 {
        match &self.spouse {
            Some(spouse) => spouse.year_born + spouse.age_retire,
            None => self.year_retire(),
        }
    }
    /// When the spouse's plan ends (your own without a spouse)
    pub fn spouse_year_die(&self) -> u32 {
        match &self.spouse {
            Some(spouse) => spouse.year_born + spouse.age_die,
            None => self.year_die(),
        }
    }
    /// Birth year of an account's owner (your own when no spouse is configured)
    pub fn year_born_of(&self, owner: Owner) -> u32 {
        match (owner, &self.spouse) {
            (Owner::Spouse, Some(spouse)) => spouse.year_born,
            _ => self.year_born,
        }
    }
    /// The owner's age at the end of `year`
    pub fn age_of(&self, owner: Owner, year: u32) -> u32 {
        year.saturating_sub(self.year_born_of(owner))
    }
    /// The last year the owner is alive
    pub fn year_die_of(&self, owner: Owner) -> u32 {
        match owner {
            Owner::Primary => self.year_die(),
            Owner::Spouse => self.spouse_year_die(),
        }
    }
    /// An investment account's return for `year`: the expected return, moved
    /// by that year's shock when a Monte Carlo trial is running.  Volatility
    /// scales with the expected return, so a savings account barely moves
    /// while a stock fund swings widely.
    pub fn investment_return(&self, expected: f64, year: u32) -> f64 {
        // a market drop replaces the year's return on the share of the
        // account taken to be in stocks
        let expected = match self.market_drop {
            Some(drop) if drop.year == year => {
                let stocks = (expected / STOCK_RETURN).clamp(0_f64, 1_f64);
                expected * (1_f64 - stocks) - drop.percent * stocks
            }
            _ => expected,
        };
        match self.return_shocks.get(&year) {
            Some(shock) => {
                (expected + shock * self.monte_carlo.volatility_ratio * expected.abs()).max(-99_f64)
            }
            None => expected,
        }
    }
    /// Assumed yearly growth of average wages, as a fraction: inflation plus
    /// the real wage growth set for Social Security estimates
    pub fn wage_growth(&self) -> f64 {
        (self.inflation_base + self.ssa.wage_growth) / 100_f64
    }
    pub fn is_retired(&self, year: u32) -> bool {
        year >= self.year_retire()
    }
    /// Income tax plus capital-gains tax due on a year's taxable totals.
    /// Negative totals are floored at zero: deductions can offset other
    /// income but never produce a refund.
    pub fn income_tax(&self, year: u32, ordinary: f64, capital_gains: f64) -> f64 {
        match self.tax_mode {
            TaxMode::Flat => {
                ordinary.max(0_f64) * (self.tax_income / 100_f64)
                    + capital_gains.max(0_f64) * (self.tax_capital_gains / 100_f64)
            }
            TaxMode::Brackets => {
                let table = self.tax_table_in(year);
                bracket_tax_for(
                    table,
                    self.index_from(table.year, year),
                    ordinary,
                    capital_gains,
                    self.seniors_in(year),
                    self.senior_bonus(year, ordinary, capital_gains),
                )
            }
        }
    }
    /// The temporary extra deduction for people aged 65 or over (tax years
    /// 2025 to 2028): a set amount each, reduced by 6% of the household's
    /// income above a threshold.  The amounts are fixed in law, not indexed.
    /// Applies with the built-in federal figures only; a plan's own table
    /// is taken as it stands.
    pub fn senior_bonus(&self, year: u32, ordinary: f64, capital_gains: f64) -> f64 {
        if !self.rules.senior_bonus_deduction
            || self.tax_table.is_some()
            || !figures::SENIOR_BONUS_YEARS.contains(&year)
        {
            return 0_f64;
        }
        let threshold = match self.filing_status_in(year) {
            FilingStatus::MarriedJoint => figures::SENIOR_BONUS_THRESHOLD_JOINT,
            FilingStatus::Single => figures::SENIOR_BONUS_THRESHOLD_SINGLE,
        };
        let income = ordinary.max(0_f64) + capital_gains.max(0_f64);
        let each = (figures::SENIOR_BONUS
            - figures::SENIOR_BONUS_PHASE_OUT * (income - threshold).max(0_f64))
        .max(0_f64);
        each * self.seniors_in(year) as f64
    }
    /// The additional Medicare tax on a household's combined wages: 0.9%
    /// above a threshold that depends on how it files
    pub fn additional_medicare_tax(&self, year: u32, wages: f64) -> f64 {
        let threshold = match self.filing_status_in(year) {
            FilingStatus::MarriedJoint => figures::ADDITIONAL_MEDICARE_THRESHOLD_JOINT,
            FilingStatus::Single => figures::ADDITIONAL_MEDICARE_THRESHOLD,
        };
        figures::ADDITIONAL_MEDICARE_RATE * (wages - threshold).max(0_f64)
    }
    /// The home-sale gain a household can leave out of its income in `year`
    pub fn home_sale_exclusion(&self, year: u32) -> f64 {
        match self.filing_status_in(year) {
            FilingStatus::MarriedJoint => figures::HOME_SALE_EXCLUSION_JOINT,
            FilingStatus::Single => figures::HOME_SALE_EXCLUSION_SINGLE,
        }
    }
    /// True while `owner` is alive in `year`.  The spouse counts only when
    /// one is configured.
    pub fn is_alive(&self, owner: Owner, year: u32) -> bool {
        match owner {
            Owner::Primary => year <= self.year_die(),
            Owner::Spouse => self.spouse.is_some() && year <= self.spouse_year_die(),
        }
    }
    /// How the household files in `year`: jointly while both of a couple are
    /// alive (and for the year of the first death), single afterwards
    pub fn filing_status_in(&self, year: u32) -> FilingStatus {
        if self.filing_status == FilingStatus::MarriedJoint
            && self.spouse.is_some()
            && year > self.year_die().min(self.spouse_year_die())
        {
            FilingStatus::Single
        } else {
            self.filing_status
        }
    }
    /// People in the household who are alive and 65 or over in `year`
    pub fn seniors_in(&self, year: u32) -> u32 {
        [Owner::Primary, Owner::Spouse]
            .into_iter()
            .filter(|owner| self.is_alive(*owner, year) && self.age_of(*owner, year) >= 65)
            .count() as u32
    }
    /// The figures bracket mode uses in `year`: the plan's own, or the
    /// published federal ones for that year's filing status
    pub fn tax_table_in(&self, year: u32) -> &TaxTable {
        self.tax_table
            .as_ref()
            .unwrap_or_else(|| TaxTable::federal(self.filing_status_in(year), self.year_start()))
    }
    /// How much more ordinary income fits under the top of the bracket taxed
    /// at `rate` percent in `year`, given the ordinary income so far (before
    /// Social Security), gains and benefits.  Extra income can also make
    /// more of the benefits taxable, which is counted.  None in flat mode or
    /// when the table has no such bracket.
    pub fn bracket_room(
        &self,
        year: u32,
        ordinary: f64,
        capital_gains: f64,
        benefits: f64,
        rate: f64,
    ) -> Option<f64> {
        if self.tax_mode != TaxMode::Brackets {
            return None;
        }
        let table = self.tax_table_in(year);
        let index = self.index_from(table.year, year);
        let deduction =
            table.standard_deduction + table.senior_deduction * self.seniors_in(year) as f64;
        let ceiling = (table.bracket_top(rate)? + deduction) * index
            + self.senior_bonus(year, ordinary, capital_gains);
        let taxable_with = |extra: f64| {
            let ordinary = ordinary + extra;
            ordinary
                + self
                    .ssa
                    .taxable_benefit(ordinary + capital_gains.max(0_f64), benefits)
        };
        if taxable_with(0_f64) >= ceiling {
            return Some(0_f64);
        }
        // taxable income only rises with extra income, so halve the range
        let (mut low, mut high) = (0_f64, ceiling - ordinary.min(ceiling));
        for _ in 0..60 {
            let middle = (low + high) / 2_f64;
            if taxable_with(middle) > ceiling {
                high = middle;
            } else {
                low = middle;
            }
        }
        Some(low)
    }
    /// State income tax on ordinary income (before Social Security) and gains
    pub fn state_tax(&self, ordinary: f64, capital_gains: f64) -> f64 {
        (ordinary + capital_gains.max(0_f64)).max(0_f64) * self.state_tax_rate / 100_f64
    }
    /// Health insurance premiums the plan charges in `year`: Medicare from
    /// 65 and private cover for retired people under 65.  `income` is the
    /// household income the Medicare surcharge is based on (that of two
    /// years earlier), in that earlier year's dollars, when known.
    pub fn healthcare_premiums(&self, year: u32, income: Option<f64>) -> f64 {
        let people = [
            (Owner::Primary, self.year_retire()),
            (Owner::Spouse, self.spouse_year_retire()),
        ];
        let alive = people
            .iter()
            .filter(|(owner, _)| self.is_alive(*owner, year))
            .count();
        let mut total = 0_f64;
        for (owner, year_retire) in people {
            if !self.is_alive(owner, year) {
                continue;
            }
            let age = self.age_of(owner, year);
            if age >= figures::MEDICARE_AGE {
                if self.healthcare.medicare_premiums {
                    // the surcharge looks back two years; thresholds and
                    // premiums are stated in the figures' own year
                    let basis = income
                        .map(|income| {
                            income / self.index_from(figures::MEDICARE_YEAR, year.saturating_sub(2))
                        })
                        .unwrap_or_default();
                    total += figures::medicare_premium(basis, alive > 1)
                        * self.index_from(figures::MEDICARE_YEAR, year);
                }
            } else if year >= year_retire {
                total += self.healthcare.pre65_premium * self.index_from(self.year_start, year);
            }
        }
        total
    }
    /// The figures bracket mode uses: the plan's own, or the published
    /// federal ones for the filing status and the plan's first year
    pub fn tax_table(&self) -> &TaxTable {
        self.tax_table
            .as_ref()
            .unwrap_or_else(|| TaxTable::federal(self.filing_status, self.year_start()))
    }
    /// Growth factor of an inflation-indexed amount stated for `base_year`
    /// by `year` (below one for earlier years)
    pub fn index_from(&self, base_year: u32, year: u32) -> f64 {
        f64::powf(
            1_f64 + self.inflation_base / 100_f64,
            year as f64 - base_year as f64,
        )
    }
    /// Total tax for a year given ordinary taxable income *before* Social
    /// Security, realised gains, and the household's benefits (whose taxable
    /// portion depends on the other two).
    pub fn tax_with_ssa(&self, year: u32, ordinary: f64, capital_gains: f64, benefits: f64) -> f64 {
        let ssa_taxable = self
            .ssa
            .taxable_benefit(ordinary + capital_gains.max(0_f64), benefits);
        self.income_tax(year, ordinary + ssa_taxable, capital_gains)
            + self.state_tax(ordinary, capital_gains)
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
        self.gross_up_with(year, ordinary, capital_gains, benefits, need, 0_f64)
    }
    /// As `gross_up`, when the withdrawal also costs `surcharge` of itself
    /// (0.10 for the early-withdrawal penalty)
    pub fn gross_up_with(
        &self,
        year: u32,
        ordinary: f64,
        capital_gains: f64,
        benefits: f64,
        need: f64,
        surcharge: f64,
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
            let next = (need + extra + surcharge * gross).min(need * 50_f64);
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
        if let Some(spouse) = &self.spouse
            && spouse
                .year_born
                .checked_add(spouse.age_die.max(spouse.age_retire))
                .is_none()
        {
            return Err(Error::config(
                "spouse year_born plus age_retire/age_die overflows a year value",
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
        if !(0.0..=100.0).contains(&self.ssa.benefit_cut_percent) {
            return Err(Error::config(format!(
                "Social Security benefit cut must be between 0 and 100 percent (got {})",
                self.ssa.benefit_cut_percent
            )));
        }
        if let Some(drop) = self.market_drop
            && !(0.0..=99.0).contains(&drop.percent)
        {
            return Err(Error::config(format!(
                "a market drop must be between 0 and 99 percent (got {})",
                drop.percent
            )));
        }
        if let Some(table) = &self.tax_table {
            table
                .validate()
                .map_err(|problem| Error::config(format!("tax table: {problem}")))?;
        }
        if self.wage_growth() <= -1.0 {
            return Err(Error::config(format!(
                "real wage growth must keep wages from falling 100% a year (got {})",
                self.ssa.wage_growth
            )));
        }
        if self.monte_carlo.volatility_ratio < 0.0 {
            return Err(Error::config(format!(
                "Monte Carlo volatility must not be negative (got {})",
                self.monte_carlo.volatility_ratio
            )));
        }
        if !(0.0..=100.0).contains(&self.state_tax_rate) {
            return Err(Error::config(format!(
                "state tax rate must be between 0 and 100 percent (got {})",
                self.state_tax_rate
            )));
        }
        if !(self.cash.starting >= 0.0 && self.cash.starting.is_finite()) {
            return Err(Error::config(format!(
                "starting cash must not be negative (got {})",
                self.cash.starting
            )));
        }
        if !(self.healthcare.pre65_premium >= 0.0 && self.healthcare.pre65_premium.is_finite()) {
            return Err(Error::config(format!(
                "the health insurance premium before 65 must not be negative (got {})",
                self.healthcare.pre65_premium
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
    fn a_couple_files_jointly_until_the_year_after_the_first_death() {
        use super::super::tax::{FilingStatus, TaxMode};
        use super::Person;
        let mut settings = test_settings_values();
        settings.tax_mode = TaxMode::Brackets;
        settings.filing_status = FilingStatus::MarriedJoint;
        settings.inflation_base = 0.0;
        settings.year_start = 2025;
        settings.year_born = 1955; // 70 in 2025, dies at 100 in 2055
        settings.spouse = Some(Person {
            year_born: 1965, // 60 in 2025
            age_retire: 65,
            age_die: 65, // dies in 2030
        });
        assert_eq!(settings.filing_status_in(2030), FilingStatus::MarriedJoint);
        assert_eq!(settings.filing_status_in(2031), FilingStatus::Single);
        assert_eq!(settings.seniors_in(2025), 1);
        assert_eq!(settings.seniors_in(2030), 2);
        assert_eq!(settings.seniors_in(2031), 1);
        // joint with one senior: 100,000 - 31,500 - 1,600, and the
        // temporary 6,000 for 2025 to 2028, leaves 60,900 taxable
        let joint = 23_850.0 * 0.10 + (60_900.0 - 23_850.0) * 0.12;
        assert!((settings.income_tax(2025, 100_000.0, 0.0) - joint).abs() < 0.01);
        // single with one senior: 100,000 - 15,750 - 2,000 = 82,250 taxable
        let single = 11_925.0 * 0.10 + 36_550.0 * 0.12 + (82_250.0 - 48_475.0) * 0.22;
        assert!((settings.income_tax(2031, 100_000.0, 0.0) - single).abs() < 0.01);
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
    fn spouse_extends_the_plan_and_supplies_dates() {
        use super::{Owner, Person};
        let mut settings = test_settings_values();
        // without a spouse the spouse keywords fall back to your own dates
        assert_eq!(settings.spouse_year_retire(), 2030);
        assert_eq!(settings.year_born_of(Owner::Spouse), 1980);
        settings.spouse = Some(Person {
            year_born: 1985,
            age_retire: 60,
            age_die: 100,
        });
        assert_eq!(settings.spouse_year_retire(), 2045);
        assert_eq!(settings.spouse_year_die(), 2085);
        // the plan runs until the longer-lived person dies
        assert_eq!(settings.year_end(), 2085);
        assert_eq!(settings.year_die(), 2080);
        assert_eq!(settings.age_of(Owner::Spouse, 2050), 65);
        assert_eq!(settings.age_of(Owner::Primary, 2050), 70);
    }

    #[test]
    fn bracket_mode_uses_indexed_federal_brackets() {
        use super::{FilingStatus, TaxMode};
        let mut settings = test_settings_values();
        settings.tax_mode = TaxMode::Brackets;
        settings.filing_status = FilingStatus::Single;
        // 2025 is the table's base year: 100,000 of income owes 13,449
        assert!((settings.income_tax(2025, 100000.0, 0.0) - 13449.0).abs() < 0.01);
        // ten years of 5% inflation later the same nominal income owes less,
        // because every threshold has grown
        assert!(settings.income_tax(2035, 100000.0, 0.0) < 9000.0);
        // gross-up still leaves exactly the amount needed
        let gross = settings.gross_up(2025, 50000.0, 0.0, 0.0, 10000.0);
        let extra = settings.income_tax(2025, 50000.0 + gross, 0.0)
            - settings.income_tax(2025, 50000.0, 0.0);
        assert!((gross - extra - 10000.0).abs() < 0.05, "{gross}");
    }

    #[test]
    fn a_tax_table_in_the_plan_replaces_the_federal_one() {
        use super::super::tax::TaxBracket;
        use super::{FilingStatus, TaxMode, TaxTable};
        let mut settings = test_settings_values();
        settings.tax_mode = TaxMode::Brackets;
        // with none, the federal table for the status and the first year
        // (the test plan starts in 2000, before the first published year)
        assert_eq!(
            settings.tax_table(),
            TaxTable::federal(FilingStatus::Single, 2025)
        );

        // a flat 10% above a 10,000 deduction, stated for 2010
        settings.tax_table = Some(TaxTable {
            year: 2010,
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
        });
        settings.validate().unwrap();
        assert!((settings.income_tax(2010, 60_000.0, 20_000.0) - 6_000.0).abs() < 0.01);
        // a year later the deduction has grown by the 5% test inflation
        assert!((settings.income_tax(2011, 60_000.0, 0.0) - 4_950.0).abs() < 0.01);

        // a table that makes no sense stops the plan
        settings.tax_table.as_mut().unwrap().brackets.clear();
        assert!(settings.validate().is_err());
    }

    #[test]
    fn return_shocks_scale_with_the_expected_return() {
        let mut settings = test_settings_values();
        assert_eq!(settings.investment_return(7.0, 2010), 7.0);
        settings.return_shocks.insert(2010, -1.0);
        // one standard deviation down at a ratio of 2: 7 - 14 = -7
        assert_eq!(settings.investment_return(7.0, 2010), -7.0);
        assert_eq!(settings.investment_return(2.0, 2010), -2.0);
        // other years are unaffected, and a loss can never exceed the balance
        assert_eq!(settings.investment_return(7.0, 2011), 7.0);
        settings.return_shocks.insert(2012, -50.0);
        assert_eq!(settings.investment_return(7.0, 2012), -99.0);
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

    #[test]
    fn the_temporary_senior_deduction_fades_with_income_and_ends_in_2028() {
        use super::super::tax::{FilingStatus, TaxMode};
        let mut settings = test_settings_values();
        settings.tax_mode = TaxMode::Brackets;
        settings.filing_status = FilingStatus::Single;
        settings.year_start = 2025;
        settings.year_born = 1955; // 70 in 2025
        assert_eq!(settings.senior_bonus(2025, 50_000.0, 0.0), 6_000.0);
        // 6% of the 25,000 above the 75,000 threshold comes off
        assert_eq!(settings.senior_bonus(2026, 90_000.0, 10_000.0), 4_500.0);
        assert_eq!(settings.senior_bonus(2026, 175_000.0, 0.0), 0.0);
        assert_eq!(settings.senior_bonus(2029, 50_000.0, 0.0), 0.0);
        // not for someone under 65, and not when switched off
        settings.year_born = 1970;
        assert_eq!(settings.senior_bonus(2026, 50_000.0, 0.0), 0.0);
        settings.year_born = 1955;
        settings.rules.senior_bonus_deduction = false;
        assert_eq!(settings.senior_bonus(2026, 50_000.0, 0.0), 0.0);
    }

    #[test]
    fn additional_medicare_tax_uses_the_joint_threshold_for_a_couple() {
        use super::super::tax::FilingStatus;
        let mut settings = test_settings_values();
        settings.filing_status = FilingStatus::Single;
        assert!((settings.additional_medicare_tax(2025, 300_000.0) - 900.0).abs() < 1e-9);
        settings.filing_status = FilingStatus::MarriedJoint;
        assert!((settings.additional_medicare_tax(2025, 300_000.0) - 450.0).abs() < 1e-9);
        assert_eq!(settings.additional_medicare_tax(2025, 240_000.0), 0.0);
    }

    #[test]
    fn a_market_drop_hits_accounts_by_their_share_of_stocks() {
        use super::MarketDrop;
        let mut settings = test_settings_values();
        settings.market_drop = Some(MarketDrop {
            year: 2010,
            percent: 30.0,
        });
        assert_eq!(settings.investment_return(8.0, 2009), 8.0);
        // all in stocks: the whole fall
        assert_eq!(settings.investment_return(8.0, 2010), -30.0);
        // half in stocks: half the usual return and half the fall
        assert!((settings.investment_return(3.5, 2010) - (1.75 - 15.0)).abs() < 1e-9);
        // cash is untouched
        assert_eq!(settings.investment_return(0.0, 2010), 0.0);
        assert_eq!(settings.investment_return(8.0, 2011), 8.0);
        settings.market_drop = Some(MarketDrop {
            year: 2010,
            percent: 150.0,
        });
        assert!(settings.validate().is_err());
    }
}
