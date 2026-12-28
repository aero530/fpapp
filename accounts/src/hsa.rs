//! Health savings account

use serde::{Deserialize, Serialize};

use crate::inputs::fixed_with_inflation;

use super::*;

/// Who the health plan behind an HSA covers: sets the federal limit
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum HsaCoverage {
    #[default]
    SelfOnly,
    Family,
}

/// The federal contribution limit for that cover in `year`, and the
/// catch-up allowance from age 55
pub fn federal_hsa_limit(coverage: HsaCoverage, year: u32) -> (f64, f64) {
    (
        rules::hsa_limit(coverage == HsaCoverage::Family, year),
        rules::HSA_CATCH_UP,
    )
}

/// Health Savings Account
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hsa {
    /// String describing this account
    name: String,
    /// Table of account balance
    table: Table,
    /// Calendar year when money starts being added to this account
    start_in: YearInput,
    /// Calendar year when money is no longer added to this account (this value is inclusive)
    end_in: YearInput,
    /// Calendar year when money starts being withdrawn from this account
    start_out: YearInput,
    /// Calendar year when money stops being withdrawn from this account
    end_out: YearInput,
    /// Amount put into this account every year.  A dollar amount or a percentage, as the contribution type says. [dollar amounts in today's dollars]
    contribution_value: f64,
    /// Determines how to interpret yearly_contribution
    contribution_type: ContributionOptions,
    /// Employer contributions to this account as a dollar amount [in today's dollars]
    employer_contribution: f64,
    /// Percent interest earned each year
    yearly_return: PercentInput,
    /// How cashflow in this account is treated for tax purposes.
    /// Only contribute_pretax_untaxed_when_used (the actual HSA tax treatment)
    /// is supported; validated in init.
    tax_status: TaxStatus,
    /// Whose account this is: sets the age used for the catch-up allowance
    #[serde(default)]
    owner: Owner,
    /// Self-only or family cover.  The limit below is what is applied; this
    /// records which federal limit it is meant to follow.
    #[serde(default)]
    coverage: HsaCoverage,
    /// Yearly limit on contributions, yours and your employer's together
    /// [in today's dollars]
    #[serde(default)]
    contribution_limit: Option<f64>,
    /// Extra contribution allowed from age 55 [in today's dollars]
    #[serde(default)]
    catch_up: Option<f64>,
    /// General information to store with this account
    notes: Option<String>,
    // The following items are used when running the program and are not stored with the user data
    /// Tables used to store simulation results
    #[serde(skip)]
    analysis: SavingsTables,
    /// Calculated date values as a year based on input values
    #[serde(skip)]
    dates: Dates,
}

impl Account for Hsa {
    fn type_id(&self) -> AccountType {
        AccountType::Hsa
    }
    fn link_id(&self) -> Option<String> {
        None
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn init(&mut self, linked_dates: Option<Dates>, settings: &Settings) -> Result<(), Error> {
        if linked_dates.is_some() {
            return Err(Error::config("linked account dates provided but not used"));
        }
        // Fail fast: an HSA is by definition pretax-in / untaxed-when-used.
        // Other statuses would tax withdrawals that never arrive as income.
        // (the runner adds the account name as context)
        if self.tax_status != TaxStatus::ContributePretaxUntaxedWhenUsed {
            return Err(Error::config(
                "only tax status 'contribute_pretax_untaxed_when_used' is supported for HSA accounts",
            ));
        }
        require_non_negative(self.contribution_value, "contribution value")?;
        require_non_negative(self.employer_contribution, "employer contribution")?;
        if let Some(limit) = self.contribution_limit {
            require_non_negative(limit, "contribution limit")?;
            let (federal, _) = federal_hsa_limit(self.coverage, settings.year_start());
            if limit > federal + 0.5 {
                log::warn!(
                    "HSA account '{}' has a contribution limit of ${:.0}, above the federal limit of ${:.0} for {} cover",
                    self.name,
                    limit,
                    federal,
                    match self.coverage {
                        HsaCoverage::SelfOnly => "self-only",
                        HsaCoverage::Family => "family",
                    }
                );
            }
        }
        if let Some(catch_up) = self.catch_up {
            require_non_negative(catch_up, "catch-up contribution")?;
        }
        require_rate_above_neg_100(self.yearly_return.value(settings), "yearly return")?;
        self.table.validate_non_negative()?;
        warn_if_stale(&self.table, &self.name, settings);
        self.analysis = SavingsTables::new(&self.table, &None, &None, &None, &None);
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
            start: self
                .start_in
                .value(settings, linked_dates, YearEvalType::StartIn),
            end: self
                .end_in
                .value(settings, linked_dates, YearEvalType::EndIn),
        })
    }
    fn get_range_out(&self, settings: &Settings, linked_dates: Option<Dates>) -> Option<YearRange> {
        Some(YearRange {
            start: self
                .start_out
                .value(settings, linked_dates, YearEvalType::StartOut),
            end: self
                .end_out
                .value(settings, linked_dates, YearEvalType::EndOut),
        })
    }
    fn get_plot_data(&self) -> Vec<PlotDataSet> {
        self.analysis.get_matching_plot_data()
    }
    fn simulate(
        &mut self,
        year: u32,
        totals: &YearlyTotals,
        settings: &Settings,
        _linked_value: Option<f64>,
    ) -> Result<YearlyImpact, Error> {
        let year_in = self.dates.require_in()?;
        let year_out = self.dates.require_out()?;
        let mut result = WorkingValues::default();

        // Skip add_year for pre-seeded years; the table value is the starting balance
        if self.analysis.value.get(year).is_none() {
            self.analysis.add_year(year, true)?;
        }

        if self.analysis.value.get(year).unwrap() < 0_f64 {
            return Err(Error::internal("HSA account value is negative"));
        }

        // Calculate earnings
        result.earning = self.analysis.value.get(year).unwrap()
            * (settings.investment_return(self.yearly_return.value(settings), year) / 100.0);

        // Add earnings to earnings and value tables
        self.analysis.earnings.insert(year, result.earning);
        self.analysis.value.update(year, result.earning);

        // Calculate contribution
        if year_in.contains(year) {
            result.contribution = self.contribution_type.value(
                self.contribution_value,
                totals.get_earned_income(year),
                year,
                settings,
            );
            // The employer amount follows the same indexing as your own
            // contribution: it grows with inflation only when the
            // contribution type is Fixed + Inflation.
            result.employer_contribution = match self.contribution_type {
                ContributionOptions::FixedWithInflation => {
                    fixed_with_inflation(self.employer_contribution, year, settings)
                }
                _ => self.employer_contribution,
            };
            // The statutory limit covers both contributions; the employer's
            // comes first and yours fills what is left
            if let Some(limit) = self.contribution_limit {
                let catch_up = if settings.age_of(self.owner, year) >= rules::HSA_CATCH_UP_AGE {
                    self.catch_up.unwrap_or_default()
                } else {
                    0_f64
                };
                // the limit is indexed; the catch-up is fixed in law
                let cap = fixed_with_inflation(limit, year, settings) + catch_up;
                result.employer_contribution = result.employer_contribution.min(cap);
                result.contribution = result.contribution.min(cap - result.employer_contribution);
            }
        }

        // Add contribution to contribution and value tables
        self.analysis
            .contributions
            .insert(year, result.contribution);
        self.analysis
            .employer_contributions
            .insert(year, result.employer_contribution);
        self.analysis
            .value
            .update(year, result.contribution + result.employer_contribution);

        // Calculate withdrawal based on outstanding healthcare expenses
        // This account is used to cover as much of the healthcare expenses
        // as it can based on current account value.  Any remaining expenses
        // must be taken from net in the main loop of the simulation.
        // Unpaid healthcare_expenses are positive values (>0)
        let healthcare_expense = totals.get_healthcare_expense(year);
        if healthcare_expense < 0_f64 {
            return Err(Error::internal("negative healthcare expense"));
        }
        if year_out.contains(year) {
            result.withdrawal = healthcare_expense.min(self.analysis.value.get(year).unwrap());
        }

        // Add withdrawal to withdrawal table and subtract from value tables
        self.analysis.withdrawals.insert(year, result.withdrawal);
        self.analysis.value.update(year, -result.withdrawal);

        // HSA tax treatment (the only supported status, validated in init):
        // the employee contribution comes out of net and is a pretax deduction;
        // employer contributions are neither.  Withdrawals offset healthcare
        // expenses directly rather than flowing into income, and are untaxed.
        Ok(YearlyImpact {
            expense: result.contribution,
            healthcare_expense: -result.withdrawal, // reduce this years healthcare expense by the amount paid for from this account
            col: 0_f64,
            income_taxable: -result.contribution,
            capital_gains: 0_f64,
            income: 0_f64,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_account() -> Hsa {
        Hsa {
            name: "HSA".into(),
            table: Table([(2000, 1000.0)].into_iter().collect()),
            start_in: YearInput::ConstantInt(2000),
            end_in: YearInput::ConstantInt(2020),
            start_out: YearInput::ConstantInt(2000),
            end_out: YearInput::ConstantInt(2080),
            contribution_value: 500.0,
            contribution_type: ContributionOptions::Fixed,
            employer_contribution: 0.0,
            yearly_return: PercentInput::ConstantFloat(0.0),
            tax_status: TaxStatus::ContributePretaxUntaxedWhenUsed,
            owner: Owner::Primary,
            coverage: HsaCoverage::SelfOnly,
            contribution_limit: None,
            catch_up: None,
            notes: None,
            analysis: SavingsTables::default(),
            dates: Dates::default(),
        }
    }

    #[test]
    fn hsa_contribution_is_expense_and_deduction() {
        // Regression test for A5: HSA contributions must come out of net and
        // reduce taxable income.
        let mut account = test_account();
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 500.0);
        assert_approx_eq!(f64, impact.income_taxable, -500.0);
        assert_approx_eq!(f64, impact.income, 0.0);
    }

    #[test]
    fn hsa_withdrawal_covers_healthcare_expense() {
        let mut account = test_account();
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        totals.update(
            2000,
            YearlyImpact {
                healthcare_expense: 800.0,
                ..Default::default()
            },
        );
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        // withdrawal covers the full outstanding expense (balance is 1500)
        assert_approx_eq!(f64, impact.healthcare_expense, -800.0);
        // balance = 1000 + 500 contribution - 800 withdrawal
        assert_approx_eq!(f64, account.get_value(2000).unwrap(), 700.0);
    }

    #[test]
    fn hsa_employer_contribution_follows_the_contribution_type() {
        // 5% test inflation, one year after year_start
        let settings = test_settings_values();
        let mut totals = YearlyTotals::new();
        totals.add_year(2001, false).unwrap();

        let mut account = test_account();
        account.employer_contribution = 1000.0;
        account.init(None, &settings).unwrap();
        account.simulate(2001, &totals, &settings, None).unwrap();
        // Fixed: the employer amount stays nominal, and is kept out of the
        // employee contribution series
        assert_approx_eq!(
            f64,
            account.analysis.employer_contributions.get(2001).unwrap(),
            1000.0
        );
        assert_approx_eq!(
            f64,
            account.analysis.contributions.get(2001).unwrap(),
            500.0
        );

        let mut account = test_account();
        account.employer_contribution = 1000.0;
        account.contribution_type = ContributionOptions::FixedWithInflation;
        account.init(None, &settings).unwrap();
        account.simulate(2001, &totals, &settings, None).unwrap();
        assert_approx_eq!(
            f64,
            account.analysis.employer_contributions.get(2001).unwrap(),
            1050.0
        );
    }

    #[test]
    fn hsa_rejects_unsupported_tax_status_at_init() {
        // Only the real HSA tax treatment is supported; anything else would
        // tax withdrawals that never arrive as income.
        let mut account = test_account();
        account.tax_status = TaxStatus::ContributePretaxTaxedWhenUsed;
        let settings = test_settings_values();
        let err = account.init(None, &settings).unwrap_err();
        assert!(err.to_string().contains("HSA"));
    }

    #[test]
    fn contribution_limit_covers_employer_money_first() {
        let mut account = test_account();
        account.end_in = YearInput::ConstantInt(2040);
        account.employer_contribution = 300.0;
        account.contribution_limit = Some(600.0);
        account.catch_up = Some(1000.0);
        let settings = Settings {
            inflation_base: 0.0,
            ..test_settings_values()
        };
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        // 300 from the employer leaves room for 300 of the 500 wanted
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 300.0);
        assert_approx_eq!(f64, impact.income_taxable, -300.0);
        // born 1980: the catch-up from 55 (2035) makes room for all 500
        totals.add_year(2035, false).unwrap();
        let impact = account.simulate(2035, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 500.0);
    }

    #[test]
    fn federal_limits_follow_the_cover_and_the_year() {
        assert_eq!(
            federal_hsa_limit(HsaCoverage::SelfOnly, 2025),
            (4300.0, 1000.0)
        );
        assert_eq!(
            federal_hsa_limit(HsaCoverage::Family, 2025),
            (8550.0, 1000.0)
        );
        assert_eq!(
            federal_hsa_limit(HsaCoverage::SelfOnly, 2026),
            (4400.0, 1000.0)
        );
        assert_eq!(
            federal_hsa_limit(HsaCoverage::Family, 2026),
            (8750.0, 1000.0)
        );
        // outside the table: the nearest year
        assert_eq!(federal_hsa_limit(HsaCoverage::Family, 2000).0, 8550.0);
        assert_eq!(federal_hsa_limit(HsaCoverage::Family, 2040).0, 9000.0);
    }

    #[test]
    fn older_files_default_to_self_only_cover() {
        let account: Hsa = serde_json::from_str(
            r#"{"name": "HSA", "table": {}, "startIn": 2000, "endIn": 2010,
                "startOut": 2000, "endOut": 2020, "contributionValue": 100.0,
                "contributionType": "fixed", "employerContribution": 0.0,
                "yearlyReturn": 0.0,
                "taxStatus": "contribute_pretax_untaxed_when_used", "notes": null}"#,
        )
        .unwrap();
        assert_eq!(account.coverage, HsaCoverage::SelfOnly);
        assert_eq!(account.contribution_limit, None);
    }
}
