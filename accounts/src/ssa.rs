//! Social Security Account

use serde::{Deserialize, Serialize};

use super::*;
use crate::ssa_estimate::{IndexedYear, career_profile, primary_insurance, wage_index};

/// Years of covered work needed to qualify for a retirement benefit (40
/// credits at up to four a year)
const YEARS_TO_QUALIFY: usize = 10;

/// Where a Social Security account's benefit comes from
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BenefitSource {
    /// The benefit is the figure entered in `base`
    #[default]
    Manual,
    /// The benefit is worked out from the owner's earnings
    Estimate,
    /// No benefit is paid (a what-if; the account's settings are kept)
    Off,
}

/// Where one year of an earnings record came from
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum EarningsSource {
    /// The account's own earnings record
    Recorded,
    /// The owner's income accounts in the plan
    Plan,
    /// Assumed: pay kept pace with average wages
    Assumed,
}

/// One year of the earnings behind an estimate
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct EarningsYear {
    pub source: EarningsSource,
    #[serde(flatten)]
    pub indexed: IndexedYear,
}

/// A benefit worked out from an earnings record
#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct SsaEstimate {
    /// Yearly benefit at full retirement age in today's (year_start)
    /// dollars: the figure that stands in for `base`
    pub annual_benefit_today: f64,
    /// The same benefit in today's buying power: the age-62 figure with
    /// inflation, not the cost-of-living adjustment, taken out.  This is
    /// the figure to show; it equals `annual_benefit_today` whenever the
    /// adjustment is inflation, and does not move when the adjustment does.
    pub annual_benefit_real: f64,
    /// Monthly benefit at full retirement age, in the dollars of the year
    /// the owner turns 62
    pub monthly_at_62: f64,
    /// Average indexed monthly earnings
    pub aime: f64,
    /// Year the owner turns 62
    pub eligibility_year: u32,
    /// Years taken from the account's own earnings record
    pub recorded_years: u32,
    /// Years taken from the plan's income accounts
    pub plan_years: u32,
    /// Past years filled in by assuming pay kept pace with average wages
    pub assumed_years: u32,
    /// Year the owner turns 60: earlier earnings are indexed to its wages
    pub index_year: u32,
    /// The two bend points of the benefit formula for the eligibility year
    pub bend_points: (f64, f64),
    /// Age the benefit is claimed at
    pub claim_age: u32,
    /// Full retirement age the claiming adjustment is measured from
    pub full_retirement_age: f64,
    /// Share of the full benefit paid at that claiming age
    pub claim_factor: f64,
    /// Monthly benefit in today's dollars for each claiming age from 62 to
    /// 70, from the same earnings
    pub monthly_by_claim_age: Vec<(u32, f64)>,
    /// Every year of earnings that went into the formula, in year order
    pub years: Vec<EarningsYear>,
}

fn default_work_start_age() -> u32 {
    22
}

/// Social Security Account
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ssa {
    /// String describing this account
    name: String,
    /// Annual benefit in today's (year_start) dollars.  Used when
    /// `benefit_source` is manual; kept, but not used, otherwise.
    base: f64,
    /// Enter the benefit, estimate it from earnings, or switch it off
    #[serde(default)]
    benefit_source: BenefitSource,
    /// For an estimate: the age the owner started working.  Past years from
    /// then on with no earnings on record are assumed to have paid the same
    /// share of the average wage as the owner earns now.
    #[serde(default = "default_work_start_age")]
    work_start_age: u32,
    /// For an estimate: the owner's Social Security earnings record by year
    /// (the "taxed Social Security earnings" column of the SSA statement).
    /// Takes precedence over the plan's income accounts for those years.
    #[serde(default)]
    earnings: Table,
    /// Yearly cost-of-living adjustment as a percent.  Benefits are indexed
    /// to inflation by law, so this defaults to the base inflation rate.
    #[serde(default = "default_cola")]
    cola: PercentInput,
    /// Calendar year when SSA benefits start
    start_in: YearInput,
    /// Calendar year when SSA benefits end
    end_in: YearInput,
    /// Whose benefit this is
    #[serde(default)]
    owner: Owner,
    /// Age the benefit is claimed at.  When set, `base` is the benefit at
    /// full retirement age (from the SSA statement), benefits start in the
    /// year the owner reaches this age (instead of `start_in`), and the
    /// early / delayed claiming adjustment is applied.
    #[serde(default)]
    claim_age: Option<u32>,
    /// Full retirement age (67 for anyone born in 1960 or later)
    #[serde(default = "default_full_retirement_age")]
    full_retirement_age: f64,
    /// The spouse's Social Security account, for spousal and survivor benefits
    #[serde(default)]
    spouse_link: Option<String>,
    /// Income account whose wages reduce benefits claimed before full
    /// retirement age (the retirement earnings test)
    #[serde(default)]
    income_link: Option<String>,
    /// For an estimate: the income accounts whose pay counts toward this
    /// benefit.  None means every income account with the same owner.
    #[serde(default)]
    earnings_accounts: Option<Vec<String>>,
    /// Work the estimate out the way the Social Security statement does:
    /// pay stays at its latest level until the benefit starts and average
    /// wages do not grow, which gives the figure in today's dollars.
    #[serde(default)]
    statement_mode: bool,
    /// General information to store with this account
    notes: Option<String>,
    // The following items are used when running the program and are not stored with the user data
    /// Tables used to store simulation results
    #[serde(skip)]
    analysis: SingleTable,
    /// Calculated date values as a year based on input values
    #[serde(skip)]
    dates: Dates,
    /// The linked spouse's benefit, handed over by the runner after init
    #[serde(skip)]
    spouse: Option<SsaSummary>,
    /// The benefit worked out from earnings, when the source is an estimate
    #[serde(skip)]
    estimate: Option<SsaEstimate>,
    /// For an estimate whose owner works after claiming: how much larger
    /// the benefit is from each later year on, once that work is counted
    /// (a year of higher pay replaces a lower one among the 35 averaged)
    #[serde(skip)]
    recomputed: BTreeMap<u32, f64>,
}

/// What a spouse's Social Security account needs to know about this one
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct SsaSummary {
    /// Benefit at full retirement age, in year_start dollars
    pub full_benefit: f64,
    /// Share of the full benefit actually paid, given the claiming age
    pub factor: f64,
    /// Cost-of-living adjustment as a percent
    pub cola: f64,
    /// First year the benefit is paid
    pub start_year: u32,
    /// Last year the benefit is paid (the owner's final year)
    pub end_year: u32,
}

fn default_full_retirement_age() -> f64 {
    67.0
}

fn default_cola() -> PercentInput {
    PercentInput::Calculate(crate::inputs::PercentSuggestions::InflationBase)
}

impl Ssa {
    /// Growth of a year_start-dollar amount by `year` at a yearly `cola` percent
    fn growth(cola: f64, year: u32, settings: &Settings) -> f64 {
        let years = year.saturating_sub(settings.year_start()) as f64;
        f64::powf(1_f64 + cola / 100_f64, years)
    }
    /// The benefit at full retirement age in year_start dollars: entered,
    /// estimated from earnings, or nothing
    fn full_benefit(&self) -> f64 {
        match self.benefit_source {
            BenefitSource::Manual => self.base,
            BenefitSource::Estimate => self
                .estimate
                .as_ref()
                .map(|estimate| estimate.annual_benefit_today)
                .unwrap_or_default(),
            BenefitSource::Off => 0_f64,
        }
    }
    /// Share of the full benefit paid given the claiming age.
    ///
    /// An entered benefit with no claiming age is taken to be the benefit
    /// as actually claimed.  An estimate is always the benefit at full
    /// retirement age, so without a claiming age the adjustment follows from
    /// the age at which the benefit starts.
    fn own_factor(&self, settings: &Settings) -> f64 {
        match self.effective_claim_age(settings) {
            Some(age) => rules::claiming_factor(age as f64, self.full_retirement_age),
            None => 1_f64,
        }
    }
    /// The age the claiming adjustment is worked out for, if there is one:
    /// the claiming age given, or for an estimate the owner's age in the
    /// year the benefit starts
    fn effective_claim_age(&self, settings: &Settings) -> Option<u32> {
        match (self.claim_age, self.benefit_source) {
            (Some(age), _) => Some(age),
            (None, BenefitSource::Estimate) => self.dates.year_in.map(|window| {
                window
                    .start
                    .saturating_sub(settings.year_born_of(self.owner))
                    .clamp(rules::SSA_EARLIEST_CLAIM_AGE, 70)
            }),
            (None, _) => None,
        }
    }
    /// First year of benefits: set by the claiming age when there is one
    fn start_year(&self, settings: &Settings, linked_dates: Option<Dates>) -> u32 {
        match self.claim_age {
            Some(age) => settings.year_born_of(self.owner) + age,
            None => self
                .start_in
                .value(settings, linked_dates, YearEvalType::StartIn),
        }
    }
    /// The benefit paid in `year`, in that year's dollars.
    ///
    /// The owner's own benefit is the base raised by the cost-of-living
    /// adjustment for every year since year_start, times the claiming
    /// factor.  With a linked spouse it is topped up to the spousal benefit
    /// (half the spouse's full benefit, once the spouse has claimed) and,
    /// after the spouse's death, to the benefit the spouse was receiving.
    /// Wages from the linked income account above the earnings-test limit
    /// withhold $1 of benefit for every $2 until full retirement age.
    fn benefit(&self, year: u32, settings: &Settings, linked_income: Option<f64>) -> f64 {
        let Some(window) = self.dates.year_in else {
            return 0_f64;
        };
        if !window.contains(year) {
            return 0_f64;
        }
        let cola = self.cola.value(settings);
        // work after claiming raises the owner's own benefit from the
        // following year
        let recomputed = self.recomputed.get(&year).copied().unwrap_or(1_f64);
        let mut benefit = self.full_benefit()
            * recomputed
            * self.own_factor(settings)
            * Self::growth(cola, year, settings);

        if let Some(spouse) = &self.spouse {
            let growth = Self::growth(spouse.cola, year, settings);
            if year > spouse.end_year {
                // Survivor: step up to what the spouse was receiving (their
                // full benefit when they died before claiming)
                let factor = if spouse.start_year > spouse.end_year {
                    1_f64
                } else {
                    spouse.factor
                };
                benefit = benefit.max(spouse.full_benefit * factor * growth);
            } else if year >= spouse.start_year {
                // the age this benefit started at, within the range a benefit
                // can be claimed
                let claim_age = window
                    .start
                    .saturating_sub(settings.year_born_of(self.owner))
                    .clamp(rules::SSA_EARLIEST_CLAIM_AGE, 70);
                let factor = rules::spousal_factor(claim_age as f64, self.full_retirement_age);
                // The spousal benefit is paid on top of the owner's own: the
                // amount by which half the spouse's full benefit exceeds the
                // owner's own full benefit, reduced for an early claim.
                let own_full =
                    self.full_benefit() * recomputed * Self::growth(cola, year, settings);
                let excess = (0.5 * spouse.full_benefit * growth - own_full).max(0_f64);
                benefit += excess * factor;
            }
        }

        if let Some(wages) = linked_income
            && (settings.age_of(self.owner, year) as f64) < self.full_retirement_age
        {
            // the limit rises with average wages
            let limit = rules::SSA_EARNINGS_TEST_LIMIT_2025
                * f64::powf(
                    1_f64 + settings.wage_growth(),
                    year as f64 - rules::SSA_EARNINGS_TEST_BASE_YEAR as f64,
                );
            benefit = (benefit - (wages - limit).max(0_f64) / 2_f64).max(0_f64);
        }

        if let Some(cut_year) = settings.ssa.benefit_cut_year
            && year >= cut_year
        {
            benefit *= 1_f64 - settings.ssa.benefit_cut_percent / 100_f64;
        }
        benefit
    }
}

impl Account for Ssa {
    fn type_id(&self) -> AccountType {
        AccountType::Ssa
    }
    fn link_id(&self) -> Option<String> {
        self.income_link.clone()
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn init(&mut self, linked_dates: Option<Dates>, settings: &Settings) -> Result<(), Error> {
        require_non_negative(self.base, "base benefit")?;
        require_rate_above_neg_100(self.cola.value(settings), "cost-of-living adjustment")?;
        if !(rules::SSA_EARLIEST_CLAIM_AGE as f64..=rules::SSA_LATEST_CLAIM_AGE)
            .contains(&self.full_retirement_age)
        {
            return Err(Error::config(format!(
                "full retirement age must be between 62 and 70 (got {})",
                self.full_retirement_age
            )));
        }
        if let Some(age) = self.claim_age
            && !(rules::SSA_EARLIEST_CLAIM_AGE as f64..=rules::SSA_LATEST_CLAIM_AGE)
                .contains(&(age as f64))
        {
            return Err(Error::config(format!(
                "claiming age must be between 62 and 70 (got {age})"
            )));
        }
        if self.owner == Owner::Spouse && settings.spouse.is_none() {
            log::warn!(
                "Social Security account '{}' belongs to a spouse, but no spouse is set up in Settings — using your own age",
                self.name
            );
        }
        if !(14..=70).contains(&self.work_start_age) {
            return Err(Error::config(format!(
                "the age work started must be between 14 and 70 (got {})",
                self.work_start_age
            )));
        }
        self.earnings.validate_non_negative()?;
        self.spouse = None;
        self.estimate = None;
        self.analysis = SingleTable::default();
        self.dates = Dates {
            year_in: self.get_range_in(settings, linked_dates),
            year_out: self.get_range_out(settings, linked_dates),
        };
        Ok(())
    }
    fn get_value(&self, year: u32) -> Option<f64> {
        self.analysis.value.get(year)
    }
    fn get_range_in(&self, settings: &Settings, linked_dates: Option<Dates>) -> Option<YearRange> {
        Some(YearRange {
            start: self.start_year(settings, linked_dates),
            end: self
                .end_in
                .value(settings, linked_dates, YearEvalType::EndIn),
        })
    }
    fn get_range_out(
        &self,
        _settings: &Settings,
        _linked_dates: Option<Dates>,
    ) -> Option<YearRange> {
        None
    }
    fn get_plot_data(&self) -> Vec<PlotDataSet> {
        self.analysis.get_plot_data()
    }
    fn ssa_summary(&self, settings: &Settings) -> Option<SsaSummary> {
        let window = self.dates.year_in?;
        Some(SsaSummary {
            full_benefit: self.full_benefit(),
            factor: self.own_factor(settings),
            cola: self.cola.value(settings),
            start_year: window.start,
            end_year: window.end,
        })
    }
    fn owner(&self) -> Owner {
        self.owner
    }
    fn earnings_accounts(&self) -> Option<&[String]> {
        self.earnings_accounts.as_deref()
    }
    fn wants_earnings_record(&self) -> bool {
        self.benefit_source == BenefitSource::Estimate
    }
    fn set_earnings_record(&mut self, plan: BTreeMap<u32, f64>, settings: &Settings) {
        let Some(window) = self.dates.year_in else {
            return;
        };
        let year_born = settings.year_born_of(self.owner);
        let growth = if self.statement_mode {
            0_f64
        } else {
            settings.wage_growth()
        };
        let first = year_born + self.work_start_age;
        // earnings count up to the year before the benefit starts
        let last = window.start.saturating_sub(1);

        // Past years with nothing on record are assumed to have paid the
        // same share of the average wage as the first year the plan knows:
        // the first simulated year with pay, else the latest recorded year.
        let anchor = (settings.year_start()..=last)
            .find_map(|year| {
                let pay = plan.get(&year).copied().unwrap_or_default();
                (pay > 0_f64).then_some((year, pay))
            })
            .or_else(|| {
                self.earnings
                    .iter()
                    .filter(|(year, pay)| *year < settings.year_start() && *pay > 0_f64)
                    .last()
            });

        // The statement assumes pay carries on at the latest level on record
        // (or this year's, when nothing is recorded)
        let level_pay = if self.statement_mode {
            self.earnings
                .iter()
                .filter(|(year, pay)| *year < settings.year_start() && *pay > 0_f64)
                .last()
                .or(anchor)
                .map(|(_, pay)| pay)
        } else {
            None
        };

        let mut record: BTreeMap<u32, f64> = BTreeMap::new();
        let mut sources: BTreeMap<u32, EarningsSource> = BTreeMap::new();
        let mut estimate = SsaEstimate::default();
        for year in first..=last {
            let (source, pay) = if let Some(recorded) = self.earnings.get(year) {
                estimate.recorded_years += 1;
                (EarningsSource::Recorded, recorded)
            } else if let Some(pay) = plan.get(&year) {
                estimate.plan_years += 1;
                match level_pay {
                    Some(level) if *pay > 0_f64 && year >= settings.year_start() => {
                        (EarningsSource::Plan, level)
                    }
                    _ => (EarningsSource::Plan, *pay),
                }
            } else if year < settings.year_start()
                && let Some((anchor_year, anchor_pay)) = anchor
            {
                estimate.assumed_years += 1;
                // the same share of the average wage as in the anchor year,
                // shaped by how pay typically changes with age
                let shape = career_profile(year.saturating_sub(year_born))
                    / career_profile(anchor_year.saturating_sub(year_born));
                (
                    EarningsSource::Assumed,
                    anchor_pay * shape * wage_index(year, growth) / wage_index(anchor_year, growth),
                )
            } else {
                continue;
            };
            record.insert(year, pay);
            sources.insert(year, source);
        }

        let mut insurance = primary_insurance(year_born, &record, growth);

        // Work after claiming: the benefit is worked out again each year
        // with the earnings to date, and can only rise
        self.recomputed.clear();
        if insurance.monthly > 0_f64 {
            let mut later = record.clone();
            let mut ratio = 1_f64;
            for year in window.start..window.end {
                let pay = self.earnings.get(year).or_else(|| {
                    let pay = plan.get(&year).copied()?;
                    Some(match level_pay {
                        Some(level) if pay > 0_f64 => level,
                        _ => pay,
                    })
                });
                if let Some(pay) = pay.filter(|pay| *pay > 0_f64) {
                    later.insert(year, pay);
                    ratio = ratio.max(
                        primary_insurance(year_born, &later, growth).monthly / insurance.monthly,
                    );
                }
                if ratio > 1_f64 {
                    self.recomputed.insert(year + 1, ratio);
                }
            }
        }
        // Ten years of covered work are needed to qualify at all
        let worked = record.values().filter(|pay| **pay > 0_f64).count();
        if worked > 0 && worked < YEARS_TO_QUALIFY {
            log::warn!(
                "Social Security account '{}': only {} years of earnings are counted, fewer than the {} needed to qualify for a retirement benefit — no benefit is paid. Add earlier years to the earnings record if there were any.",
                self.name,
                worked,
                YEARS_TO_QUALIFY
            );
            insurance.monthly = 0_f64;
        }
        // The formula gives the benefit in the dollars of the year the owner
        // turns 62, with cost-of-living adjustments from then on.  Benefits
        // here grow by the adjustment from year_start, so restate it in
        // year_start dollars (taking adjustments out, or adding the ones
        // already received by someone past 62).
        let cola = self.cola.value(settings) / 100_f64;
        let years = settings.year_start() as f64 - insurance.eligibility_year as f64;
        estimate.annual_benefit_today = insurance.monthly * 12_f64 * f64::powf(1_f64 + cola, years);
        // For showing: someone not yet 62 has the age-62 figure deflated by
        // inflation.  Someone past 62 has already had the adjustments, so
        // what they receive now is in today's dollars as it stands.
        estimate.annual_benefit_real = if years < 0_f64 {
            let inflation = settings.inflation_base / 100_f64;
            insurance.monthly * 12_f64 * f64::powf(1_f64 + inflation, years)
        } else {
            estimate.annual_benefit_today
        };
        if self.statement_mode && years < 0_f64 {
            // with no wage growth the formula's answer is already in
            // today's dollars
            estimate.annual_benefit_today = insurance.monthly * 12_f64;
            estimate.annual_benefit_real = estimate.annual_benefit_today;
        }
        estimate.monthly_at_62 = insurance.monthly;
        estimate.aime = insurance.aime;
        estimate.eligibility_year = insurance.eligibility_year;
        estimate.index_year = insurance.index_year;
        estimate.bend_points = insurance.bend_points;
        estimate.full_retirement_age = self.full_retirement_age;
        estimate.claim_age = self
            .effective_claim_age(settings)
            .unwrap_or(self.full_retirement_age.round() as u32);
        estimate.claim_factor = self.own_factor(settings);
        let monthly_today = estimate.annual_benefit_real / 12_f64;
        estimate.monthly_by_claim_age = (rules::SSA_EARLIEST_CLAIM_AGE..=70)
            .map(|age| {
                let factor = rules::claiming_factor(age as f64, self.full_retirement_age);
                (age, monthly_today * factor)
            })
            .collect();
        estimate.years = insurance
            .years
            .iter()
            .map(|indexed| EarningsYear {
                source: sources[&indexed.year],
                indexed: *indexed,
            })
            .collect();
        if insurance.years_counted == 0 {
            log::warn!(
                "Social Security account '{}' estimates its benefit from earnings, but its owner has no earnings in the plan — add an income account or an earnings record, or enter the benefit yourself",
                self.name
            );
        }
        self.estimate = Some(estimate);
    }
    fn ssa_estimate(&self) -> Option<SsaEstimate> {
        self.estimate.clone()
    }
    fn spouse_ssa_link(&self) -> Option<String> {
        self.spouse_link.clone()
    }
    fn set_spouse_ssa(&mut self, spouse: SsaSummary) {
        self.spouse = Some(spouse);
    }
    fn simulate(
        &mut self,
        year: u32,
        _totals: &YearlyTotals,
        settings: &Settings,
        linked_value: Option<f64>,
    ) -> Result<YearlyImpact, Error> {
        self.dates.require_in()?;
        let mut result = WorkingValues::default();

        if self.analysis.value.get(year).is_none() {
            self.analysis.add_year(year, false)?;
        }

        // Calculate earnings
        result.earning = self.benefit(year, settings, linked_value);

        // Add earnings to value tables
        self.analysis.value.update(year, result.earning);

        // The benefit arrives as income.  How much of it is taxable depends
        // on the household's whole year — every other SSA account and all
        // other taxable income — so that is settled once per year by the
        // runner (YearlyTotals::settle_ssa_tax), not here.
        Ok(YearlyImpact {
            income: result.earning,
            ssa_benefit: result.earning,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_account() -> Ssa {
        Ssa {
            name: "SSA".into(),
            base: 10000.0,
            benefit_source: BenefitSource::Manual,
            work_start_age: 22,
            earnings: Table::default(),
            cola: default_cola(),
            start_in: YearInput::ConstantInt(2000),
            end_in: YearInput::ConstantInt(2080),
            owner: Owner::Primary,
            claim_age: None,
            full_retirement_age: 67.0,
            spouse_link: None,
            income_link: None,
            earnings_accounts: None,
            statement_mode: false,
            notes: None,
            analysis: SingleTable::default(),
            dates: Dates::default(),
            spouse: None,
            estimate: None,
            recomputed: BTreeMap::new(),
        }
    }

    /// An account that estimates its benefit, starting at 67 (2047 for the
    /// test owner born in 1980), handed `pay` for every year from 2000
    fn estimating(pay: f64) -> (Ssa, BTreeMap<u32, f64>) {
        let mut account = test_account();
        account.benefit_source = BenefitSource::Estimate;
        account.start_in = YearInput::ConstantInt(2047);
        let plan = (2000..=2079).map(|year| (year, pay)).collect();
        (account, plan)
    }

    #[test]
    fn estimate_replaces_the_entered_benefit() {
        let settings = test_settings_values();
        let (mut account, plan) = estimating(40000.0);
        account.init(None, &settings).unwrap();
        account.set_earnings_record(plan.clone(), &settings);

        // work from 22 (2002) to the year before the benefit starts (2046)
        let record: BTreeMap<u32, f64> = plan
            .into_iter()
            .filter(|(year, _)| (2002..=2046).contains(year))
            .collect();
        let insurance = primary_insurance(1980, &record, settings.wage_growth());
        assert!(insurance.monthly > 0.0);
        let estimate = account.ssa_estimate().unwrap();
        assert_eq!(estimate.eligibility_year, 2042);
        assert_eq!(estimate.plan_years, 45);
        assert_eq!(estimate.recorded_years + estimate.assumed_years, 0);
        // restated from age-62 (2042) dollars to year_start (2000) dollars
        // at the 5% cost-of-living adjustment
        let today = insurance.monthly * 12.0 / f64::powi(1.05, 42);
        assert_approx_eq!(f64, estimate.annual_benefit_today, today, epsilon = 0.001);

        // claimed at 67, the full retirement age: paid in full, with the
        // adjustment from year_start — the entered 10000 plays no part
        let impact = account
            .simulate(2047, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_approx_eq!(
            f64,
            impact.ssa_benefit,
            today * f64::powi(1.05, 47),
            epsilon = 0.01
        );
    }

    #[test]
    fn estimate_is_reduced_when_the_benefit_starts_early() {
        let settings = test_settings_values();
        let (mut full, plan) = estimating(40000.0);
        full.init(None, &settings).unwrap();
        full.set_earnings_record(plan.clone(), &settings);

        // starting at 62 with no claiming age given: 70% of the full benefit
        let (mut early, _) = estimating(40000.0);
        early.start_in = YearInput::ConstantInt(2042);
        early.init(None, &settings).unwrap();
        // identical earnings, so only the claiming reduction differs
        let through_61: BTreeMap<u32, f64> = plan.iter().map(|(year, pay)| (*year, *pay)).collect();
        early.set_earnings_record(through_61, &settings);
        assert_approx_eq!(f64, early.own_factor(&settings), 0.7, epsilon = 1e-9);
        assert_approx_eq!(f64, full.own_factor(&settings), 1.0, epsilon = 1e-9);
        let paid = early
            .simulate(2042, &YearlyTotals::new(), &settings, None)
            .unwrap()
            .ssa_benefit;
        let estimate = early.ssa_estimate().unwrap().annual_benefit_today;
        assert_approx_eq!(
            f64,
            paid,
            estimate * 0.7 * f64::powi(1.05, 42),
            epsilon = 0.01
        );
    }

    #[test]
    fn earnings_record_takes_precedence_and_the_past_is_assumed() {
        let settings = test_settings_values();
        let (mut account, plan) = estimating(40000.0);
        // started at 18: 1998 and 1999 are before the plan starts (2000)
        account.work_start_age = 18;
        // one of them is on record, and so is a plan year
        account.earnings = Table(BTreeMap::from([(1999, 12000.0), (2005, 0.0)]));
        account.init(None, &settings).unwrap();
        account.set_earnings_record(plan, &settings);
        let estimate = account.ssa_estimate().unwrap();
        assert_eq!(estimate.recorded_years, 2);
        assert_eq!(estimate.assumed_years, 1);
        assert_eq!(estimate.plan_years, 46);

        // the working shows each year, where it came from and whether it
        // is one of the 35 averaged
        assert_eq!(estimate.years.len(), 49);
        let year = |y: u32| estimate.years.iter().find(|e| e.indexed.year == y).unwrap();
        assert_eq!(year(1998).source, EarningsSource::Assumed);
        assert_eq!(year(1999).source, EarningsSource::Recorded);
        assert_eq!(year(1999).indexed.earnings, 12000.0);
        assert_eq!(year(2005).source, EarningsSource::Recorded);
        assert!(!year(2005).indexed.counted);
        assert_eq!(year(2020).source, EarningsSource::Plan);
        assert_eq!(
            estimate.years.iter().filter(|e| e.indexed.counted).count(),
            35
        );
        // earnings before 60 are indexed to that year's wages; later ones not
        assert_eq!(estimate.index_year, 2040);
        assert!(year(2020).indexed.indexed > 40000.0);
        assert_eq!(year(2041).indexed.indexed, 40000.0);
        // the averaged years add up to the AIME
        let total: f64 = estimate
            .years
            .iter()
            .filter(|e| e.indexed.counted)
            .map(|e| e.indexed.indexed)
            .sum();
        assert_eq!((total / 420.0 + 1e-6).floor(), estimate.aime);
        // and the benefit is shown for every claiming age
        assert_eq!(estimate.claim_age, 67);
        assert_eq!(estimate.claim_factor, 1.0);
        let by_age = &estimate.monthly_by_claim_age;
        assert_eq!(by_age.len(), 9);
        let full = estimate.annual_benefit_real / 12.0;
        assert_approx_eq!(f64, by_age[0].1, full * 0.7, epsilon = 1e-6);
        assert_approx_eq!(f64, by_age[5].1, full, epsilon = 1e-6);
        assert_approx_eq!(f64, by_age[8].1, full * 1.24, epsilon = 1e-6);

        // a zero on record really is a zero: the estimate can only fall
        let (mut plain, plan) = estimating(40000.0);
        plain.work_start_age = 18;
        plain.init(None, &settings).unwrap();
        plain.set_earnings_record(plan, &settings);
        assert!(
            estimate.annual_benefit_today <= plain.ssa_estimate().unwrap().annual_benefit_today
        );
    }

    #[test]
    fn statement_mode_holds_pay_level_and_answers_in_todays_dollars() {
        let mut settings = test_settings_values();
        settings.year_start = 2025;
        let (mut account, _) = estimating(0.0);
        account.statement_mode = true;
        account.earnings = Table((2002..=2024).map(|year| (year, 50000.0)).collect());
        // the plan has pay rising 5% a year; the statement ignores the rises
        let plan: BTreeMap<u32, f64> = (2025..=2079)
            .map(|year| (year, 60000.0 * f64::powi(1.05, year as i32 - 2025)))
            .collect();
        account.init(None, &settings).unwrap();
        account.set_earnings_record(plan, &settings);
        let estimate = account.ssa_estimate().unwrap();

        let level: BTreeMap<u32, f64> = (2002..=2046).map(|year| (year, 50000.0)).collect();
        let insurance = primary_insurance(1980, &level, 0.0);
        assert_approx_eq!(
            f64,
            estimate.annual_benefit_real,
            insurance.monthly * 12.0,
            epsilon = 1e-6
        );
        assert_eq!(estimate.annual_benefit_real, estimate.annual_benefit_today);
        assert_eq!((estimate.recorded_years, estimate.plan_years), (23, 22));
    }

    #[test]
    fn cost_of_living_adjustment_does_not_move_the_figure_shown() {
        let settings = test_settings_values();
        let (mut indexed, plan) = estimating(40000.0);
        indexed.init(None, &settings).unwrap();
        indexed.set_earnings_record(plan.clone(), &settings);
        let indexed = indexed.ssa_estimate().unwrap();
        // with the adjustment at inflation the two figures are one
        assert_approx_eq!(
            f64,
            indexed.annual_benefit_real,
            indexed.annual_benefit_today,
            epsilon = 1e-6
        );

        let (mut flat, _) = estimating(40000.0);
        flat.cola = PercentInput::ConstantFloat(0.0);
        flat.init(None, &settings).unwrap();
        flat.set_earnings_record(plan, &settings);
        let shown = flat.ssa_estimate().unwrap();
        // the benefit at 62 and its buying power today are unchanged...
        assert_eq!(shown.monthly_at_62, indexed.monthly_at_62);
        assert_approx_eq!(
            f64,
            shown.annual_benefit_real,
            indexed.annual_benefit_real,
            epsilon = 1e-6
        );
        assert_approx_eq!(
            f64,
            shown.monthly_by_claim_age[5].1,
            indexed.annual_benefit_real / 12.0,
            epsilon = 1e-6
        );
        // ...while the figure the plan grows by the adjustment is the age-62
        // amount itself, since no adjustment is applied on the way there
        assert_approx_eq!(
            f64,
            shown.annual_benefit_today,
            shown.monthly_at_62 * 12.0,
            epsilon = 1e-6
        );
        // so the first payment at 67 is the age-62 amount, as it should be
        let paid = flat
            .simulate(2047, &YearlyTotals::new(), &settings, None)
            .unwrap()
            .ssa_benefit;
        assert_approx_eq!(f64, paid, shown.monthly_at_62 * 12.0, epsilon = 0.01);
    }

    #[test]
    fn no_earnings_gives_no_benefit() {
        let settings = test_settings_values();
        let (mut account, _) = estimating(0.0);
        account.init(None, &settings).unwrap();
        account.set_earnings_record(BTreeMap::new(), &settings);
        assert_eq!(account.ssa_estimate().unwrap().annual_benefit_today, 0.0);
        let impact = account
            .simulate(2050, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_eq!(impact.ssa_benefit, 0.0);
    }

    #[test]
    fn switched_off_pays_nothing_and_keeps_its_settings() {
        let settings = test_settings_values();
        let mut account = test_account();
        account.benefit_source = BenefitSource::Off;
        account.init(None, &settings).unwrap();
        assert!(!account.wants_earnings_record());
        let impact = account
            .simulate(2010, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_eq!(impact.ssa_benefit, 0.0);
        assert_eq!(account.base, 10000.0);
        // nothing for a spouse to draw on either
        assert_eq!(account.ssa_summary(&settings).unwrap().full_benefit, 0.0);
    }

    #[test]
    fn work_start_age_is_validated() {
        let settings = test_settings_values();
        let mut account = test_account();
        account.work_start_age = 5;
        assert!(account.init(None, &settings).is_err());
    }

    #[test]
    fn older_files_default_to_an_entered_benefit() {
        let account: Ssa = serde_json::from_str(
            r#"{"name": "SSA", "base": 12000.0, "startIn": 2047, "endIn": 2070}"#,
        )
        .unwrap();
        assert_eq!(account.benefit_source, BenefitSource::Manual);
        assert_eq!(account.work_start_age, 22);
        assert!(!account.wants_earnings_record());
    }

    #[test]
    fn benefit_is_income_and_left_untaxed_for_settlement() {
        let mut account = test_account();
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let impact = account
            .simulate(2000, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_approx_eq!(f64, impact.income, 10000.0);
        assert_approx_eq!(f64, impact.ssa_benefit, 10000.0);
        assert_approx_eq!(f64, impact.income_taxable, 0.0);
    }

    #[test]
    fn benefit_keeps_pace_with_inflation() {
        // The base is in year_start (2000) dollars and the test inflation
        // rate is 5%: ten years on the benefit is 10000 * 1.05^10.
        let mut account = test_account();
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let impact = account
            .simulate(2010, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_approx_eq!(f64, impact.income, 16288.946, epsilon = 0.001);
    }

    #[test]
    fn explicit_cola_overrides_inflation() {
        let mut account = test_account();
        account.cola = PercentInput::ConstantFloat(0.0);
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let impact = account
            .simulate(2010, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_approx_eq!(f64, impact.income, 10000.0);
    }

    #[test]
    fn no_benefit_outside_the_claiming_window() {
        let mut account = test_account();
        account.start_in = YearInput::ConstantInt(2030);
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let impact = account
            .simulate(2010, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_approx_eq!(f64, impact.income, 0.0);
    }

    #[test]
    fn simulate_before_init_is_an_error_not_a_panic() {
        // Regression test: dates unresolved must produce an error.
        let mut account = test_account();
        let settings = test_settings_values();
        let totals = YearlyTotals::new();
        assert!(account.simulate(2010, &totals, &settings, None).is_err());
    }

    /// An account with no cost-of-living growth, claimed at `claim_age`
    fn claimed_at(claim_age: u32) -> Ssa {
        let mut account = test_account();
        account.cola = PercentInput::ConstantFloat(0.0);
        account.claim_age = Some(claim_age);
        account
    }

    fn benefit_in(account: &mut Ssa, year: u32, settings: &Settings, wages: Option<f64>) -> f64 {
        account
            .simulate(year, &YearlyTotals::new(), settings, wages)
            .unwrap()
            .ssa_benefit
    }

    #[test]
    fn claiming_age_sets_the_start_year_and_the_adjustment() {
        // born 1980, full retirement age 67, full benefit 10000
        let settings = test_settings_values();

        let mut early = claimed_at(62);
        early.init(None, &settings).unwrap();
        assert_approx_eq!(f64, benefit_in(&mut early, 2041, &settings, None), 0.0);
        assert_approx_eq!(f64, benefit_in(&mut early, 2042, &settings, None), 7000.0);

        let mut full = claimed_at(67);
        full.init(None, &settings).unwrap();
        assert_approx_eq!(f64, benefit_in(&mut full, 2046, &settings, None), 0.0);
        assert_approx_eq!(f64, benefit_in(&mut full, 2047, &settings, None), 10000.0);

        let mut late = claimed_at(70);
        late.init(None, &settings).unwrap();
        assert_approx_eq!(f64, benefit_in(&mut late, 2049, &settings, None), 0.0);
        assert_approx_eq!(f64, benefit_in(&mut late, 2050, &settings, None), 12400.0);
    }

    #[test]
    fn claiming_age_outside_62_to_70_is_rejected() {
        let settings = test_settings_values();
        assert!(claimed_at(61).init(None, &settings).is_err());
        assert!(claimed_at(71).init(None, &settings).is_err());
        let mut account = test_account();
        account.full_retirement_age = 50.0;
        assert!(account.init(None, &settings).is_err());
    }

    fn spouse_summary(start_year: u32, end_year: u32) -> SsaSummary {
        SsaSummary {
            full_benefit: 30000.0,
            factor: 1.24,
            cola: 0.0,
            start_year,
            end_year,
        }
    }

    #[test]
    fn spousal_benefit_tops_up_a_smaller_own_benefit() {
        // own benefit 10000 at 67; the spouse's full benefit is 30000
        let settings = test_settings_values();
        let mut account = claimed_at(67);
        account.init(None, &settings).unwrap();
        account.set_spouse_ssa(spouse_summary(2050, 2070));
        // before the spouse claims there is no spousal benefit
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2049, &settings, None),
            10000.0
        );
        // afterwards: half the spouse's full benefit (delay credits excluded)
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2050, &settings, None),
            15000.0
        );
    }

    #[test]
    fn spousal_benefit_is_reduced_for_an_early_claim_and_never_cuts_own() {
        let settings = test_settings_values();
        // claimed at 62: 70% of the owner's own 10000, plus 65% of the 5000
        // by which the 15000 spousal benefit exceeds it
        let mut early = claimed_at(62);
        early.init(None, &settings).unwrap();
        early.set_spouse_ssa(spouse_summary(2040, 2070));
        assert_approx_eq!(
            f64,
            benefit_in(&mut early, 2042, &settings, None),
            7000.0 + 3250.0
        );

        // a larger own benefit is kept
        let mut high = claimed_at(67);
        high.base = 40000.0;
        high.init(None, &settings).unwrap();
        high.set_spouse_ssa(spouse_summary(2040, 2070));
        assert_approx_eq!(f64, benefit_in(&mut high, 2050, &settings, None), 40000.0);
    }

    #[test]
    fn survivor_steps_up_to_the_spouses_benefit() {
        let settings = test_settings_values();
        let mut account = claimed_at(67);
        account.init(None, &settings).unwrap();
        account.set_spouse_ssa(spouse_summary(2050, 2060));
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2060, &settings, None),
            15000.0
        );
        // the spouse's last year was 2060: from 2061 the survivor receives
        // what the spouse was being paid (30000 x 1.24)
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2061, &settings, None),
            37200.0
        );

        // a spouse who died before claiming leaves their full benefit
        let mut widowed = claimed_at(67);
        widowed.init(None, &settings).unwrap();
        widowed.set_spouse_ssa(spouse_summary(2050, 2045));
        assert_approx_eq!(
            f64,
            benefit_in(&mut widowed, 2047, &settings, None),
            30000.0
        );
    }

    #[test]
    fn earnings_test_withholds_benefits_before_full_retirement_age() {
        let settings = test_settings_values();
        let mut account = claimed_at(62);
        account.init(None, &settings).unwrap();
        // the limit is worked out here and in the engine, and the two can
        // differ in the last bit from one platform to the next, so amounts
        // are compared to within a millionth of a dollar
        // the limit rises with wages: inflation plus real wage growth
        let limit = rules::SSA_EARNINGS_TEST_LIMIT_2025
            * f64::powi(1.0 + settings.wage_growth(), 2042 - 2025);
        // under the limit: paid in full
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2042, &settings, Some(limit)),
            7000.0,
            epsilon = 1e-6
        );
        // 4000 over: 2000 withheld
        let mut account = claimed_at(62);
        account.init(None, &settings).unwrap();
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2042, &settings, Some(limit + 4000.0)),
            5000.0,
            epsilon = 1e-6
        );
        // far over: withheld entirely, never negative
        let mut account = claimed_at(62);
        account.init(None, &settings).unwrap();
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2042, &settings, Some(1e7)),
            0.0,
            epsilon = 1e-6
        );
        // from full retirement age (2047) wages no longer matter
        let mut account = claimed_at(62);
        account.init(None, &settings).unwrap();
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2047, &settings, Some(1e7)),
            7000.0,
            epsilon = 1e-6
        );
    }

    #[test]
    fn benefit_cut_applies_from_its_year() {
        let mut settings = test_settings_values();
        settings.ssa.benefit_cut_year = Some(2045);
        settings.ssa.benefit_cut_percent = 20.0;
        let mut account = claimed_at(62);
        account.init(None, &settings).unwrap();
        assert_approx_eq!(f64, benefit_in(&mut account, 2044, &settings, None), 7000.0);
        assert_approx_eq!(f64, benefit_in(&mut account, 2045, &settings, None), 5600.0);
    }

    #[test]
    fn spouse_owned_account_uses_the_spouses_age() {
        let mut settings = test_settings_values();
        settings.spouse = Some(crate::inputs::Person {
            year_born: 1985,
            age_retire: 60,
            age_die: 90,
        });
        let mut account = claimed_at(67);
        account.owner = Owner::Spouse;
        account.init(None, &settings).unwrap();
        assert_approx_eq!(f64, benefit_in(&mut account, 2051, &settings, None), 0.0);
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2052, &settings, None),
            10000.0
        );
    }

    #[test]
    fn work_after_claiming_raises_the_benefit_from_the_next_year() {
        let settings = test_settings_values();
        let (mut account, mut plan) = estimating(40000.0);
        // four years at the taxable maximum after claiming in 2047
        for year in 2047..=2050 {
            plan.insert(year, 10_000_000.0);
        }
        for year in 2051..=2079 {
            plan.remove(&year);
        }
        account.init(None, &settings).unwrap();
        account.set_earnings_record(plan.clone(), &settings);
        assert!(!account.recomputed.contains_key(&2047));
        let first = account.recomputed[&2048];
        assert!(first > 1.0);
        // each further year replaces another low one, and the gain is kept
        assert!(account.recomputed[&2051] > first);
        assert_eq!(account.recomputed[&2060], account.recomputed[&2051]);

        let totals = YearlyTotals::new();
        let claimed = account.simulate(2047, &totals, &settings, None).unwrap();
        let later = account.simulate(2048, &totals, &settings, None).unwrap();
        assert_approx_eq!(
            f64,
            later.ssa_benefit,
            claimed.ssa_benefit * 1.05 * first,
            epsilon = 0.01
        );

        // someone who stops work when they claim gets no such rise
        for year in 2047..=2050 {
            plan.remove(&year);
        }
        account.set_earnings_record(plan, &settings);
        assert!(account.recomputed.is_empty());
    }
}
