//! Social Security Account

use serde::{Deserialize, Serialize};

use super::*;

/// Social Security Account
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ssa {
    /// String describing this account
    name: String,
    /// Annual benefit in today's (year_start) dollars
    base: f64,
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
    /// Share of the full benefit paid given the claiming age.  Without a
    /// claiming age `base` is taken to be the benefit as actually claimed.
    fn own_factor(&self) -> f64 {
        match self.claim_age {
            Some(age) => rules::claiming_factor(age as f64, self.full_retirement_age),
            None => 1_f64,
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
        let mut benefit = self.base * self.own_factor() * Self::growth(cola, year, settings);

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
                benefit = benefit.max(0.5 * spouse.full_benefit * factor * growth);
            }
        }

        if let Some(wages) = linked_income
            && (settings.age_of(self.owner, year) as f64) < self.full_retirement_age
        {
            let limit = rules::SSA_EARNINGS_TEST_LIMIT_2025
                * settings.index_from(rules::SSA_EARNINGS_TEST_BASE_YEAR, year);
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
        self.spouse = None;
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
            full_benefit: self.base,
            factor: self.own_factor(),
            cola: self.cola.value(settings),
            start_year: window.start,
            end_year: window.end,
        })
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
            cola: default_cola(),
            start_in: YearInput::ConstantInt(2000),
            end_in: YearInput::ConstantInt(2080),
            owner: Owner::Primary,
            claim_age: None,
            full_retirement_age: 67.0,
            spouse_link: None,
            income_link: None,
            notes: None,
            analysis: SingleTable::default(),
            dates: Dates::default(),
            spouse: None,
        }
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
        // claimed at 62: 65% of the 15000 spousal benefit beats 70% of 10000
        let mut early = claimed_at(62);
        early.init(None, &settings).unwrap();
        early.set_spouse_ssa(spouse_summary(2040, 2070));
        assert_approx_eq!(f64, benefit_in(&mut early, 2042, &settings, None), 9750.0);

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
        let limit = rules::SSA_EARNINGS_TEST_LIMIT_2025 * settings.index_from(2025, 2042);
        // under the limit: paid in full
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2042, &settings, Some(limit)),
            7000.0
        );
        // 4000 over: 2000 withheld
        let mut account = claimed_at(62);
        account.init(None, &settings).unwrap();
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2042, &settings, Some(limit + 4000.0)),
            5000.0
        );
        // far over: withheld entirely, never negative
        let mut account = claimed_at(62);
        account.init(None, &settings).unwrap();
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2042, &settings, Some(1e7)),
            0.0
        );
        // from full retirement age (2047) wages no longer matter
        let mut account = claimed_at(62);
        account.init(None, &settings).unwrap();
        assert_approx_eq!(
            f64,
            benefit_in(&mut account, 2047, &settings, Some(1e7)),
            7000.0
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
}
