//! Generic retirement account type applicable for 401K, Roth IRA, IRA, etc.

use serde::{Deserialize, Serialize};

use super::*;
use crate::inputs::{Glide, TaxMode, fixed_with_inflation};

/// A yearly transfer to another retirement account: a Roth conversion when
/// it moves pre-tax money into a Roth account
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Conversion {
    /// The account (uuid) that receives the money
    pub to: String,
    /// Amount to move each year [in today's dollars]
    pub amount: f64,
    /// Instead of a fixed amount: each year move whatever fills the tax
    /// bracket with this rate (22 for "to the top of the 22% bracket").
    /// Needs bracket tax mode.
    #[serde(default)]
    pub fill_bracket: Option<f64>,
    /// First calendar year of the conversions
    pub start: YearInput,
    /// Last calendar year of the conversions
    pub end: YearInput,
}

/// A contribution limit that one person's accounts share
#[derive(Debug, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum LimitGroup {
    /// 401(k), 403(b) and similar workplace plans
    Workplace,
    /// Traditional and Roth IRAs
    Ira,
}

impl LimitGroup {
    /// Where `YearlyTotals` keeps what `owner` has contributed against this
    /// limit so far in a year
    fn slot(self, owner: Owner) -> u8 {
        let group = match self {
            LimitGroup::Workplace => 0,
            LimitGroup::Ira => 1,
        };
        match owner {
            Owner::Primary => group,
            Owner::Spouse => group + 2,
        }
    }
}

/// Ages at which the larger workplace catch-up applies
const SUPER_CATCH_UP_AGES: std::ops::RangeInclusive<u32> = 60..=63;

/// Generic retirement account type applicable for 401K, Roth IRA, IRA, etc.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Retirement {
    /// String describing this account
    name: String,
    /// Table of account balance
    table: Table,
    /// Table of contributions to this account
    contributions: Option<Table>,
    /// Table of account earnings
    earnings: Option<Table>,
    /// Table of withdrawals from this account
    withdrawals: Option<Table>,
    /// Table of employer contributions to this account [in today's dollars]
    employer_contributions: Option<Table>,
    /// Calendar year when money starts being added to this account
    start_in: YearInput,
    /// Calendar year when money is no longer added to this account (this value is inclusive and is often yearRetire-1)
    end_in: YearInput,
    /// Calendar year when money starts being withdrawn from this account
    start_out: YearInput,
    /// Calendar year when money stops being withdrawn from this account
    end_out: YearInput,
    /// Amount put into this account every year.  A dollar amount or a percentage, as the contribution type says. [dollar amounts in today's dollars]
    contribution_value: f64,
    /// Determines how to interpret the value in yearly_contribution
    contribution_type: ContributionOptions,
    /// Percent interest earned each year
    yearly_return: PercentInput,
    /// Determines how to interpret the value in withdrawal_value
    withdrawal_type: WithdrawalOptions,
    /// How much money should be take out per year (either as a percentage or a fixed dollar amount) [in today's dollars]
    withdrawal_value: f64,
    /// How cashflow in this account is treated for tax purposes
    tax_status: TaxStatus,
    /// Link to income account used with employer contributions and some contribution types
    income_link: Option<String>,
    /// Percent of your contribution that your employer matches
    matching: Option<EmployerMatch>,
    /// Whose account this is: sets the age used for catch-up contributions,
    /// required distributions and the early-withdrawal penalty
    #[serde(default)]
    owner: Owner,
    /// Yearly limit on your own contributions [in today's dollars]
    #[serde(default)]
    contribution_limit: Option<f64>,
    /// Extra contribution allowed from age 50 [in today's dollars]
    #[serde(default)]
    catch_up: Option<f64>,
    /// Extra contribution allowed at ages 60 to 63, in place of the age-50
    /// amount (workplace plans) [in today's dollars]
    #[serde(default)]
    catch_up_60_63: Option<f64>,
    /// The limit is one the owner's other accounts of the same kind share:
    /// what they have already contributed this year counts against it.
    /// None applies the limit to this account alone.
    #[serde(default)]
    limit_shared: Option<LimitGroup>,
    /// Yearly transfer to another retirement account (a Roth conversion)
    #[serde(default)]
    conversion: Option<Conversion>,
    /// A return that changes with the owner's age
    #[serde(default)]
    return_glide: Option<Glide>,
    /// General information to store with this account
    notes: Option<String>,
    // The following items are used when running the program and are not stored with the user data
    /// Tables used to store simulation results
    #[serde(skip)]
    analysis: SavingsTables,
    /// Calculated date values as a year based on input values
    #[serde(skip)]
    dates: Dates,
    /// Years the conversion runs for, resolved in init
    #[serde(skip)]
    conversion_years: Option<YearRange>,
    /// This year's conversion, waiting for the runner to deliver it
    #[serde(skip)]
    pending_transfer: Option<(String, f64)>,
}

impl Account for Retirement {
    fn type_id(&self) -> AccountType {
        AccountType::Retirement
    }
    fn link_id(&self) -> Option<String> {
        self.income_link.clone()
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn init(&mut self, linked_dates: Option<Dates>, settings: &Settings) -> Result<(), Error> {
        require_non_negative(self.contribution_value, "contribution value")?;
        require_non_negative(self.withdrawal_value, "withdrawal value")?;
        require_rate_above_neg_100(self.yearly_return.value(settings), "yearly return")?;
        if let Some(employer_match) = &self.matching {
            require_non_negative(
                employer_match.amount.value(settings),
                "employer match amount",
            )?;
            require_non_negative(employer_match.limit.value(settings), "employer match limit")?;
        }
        if let Some(limit) = self.contribution_limit {
            require_non_negative(limit, "contribution limit")?;
        }
        if let Some(catch_up) = self.catch_up {
            require_non_negative(catch_up, "catch-up contribution")?;
        }
        if let Some(catch_up) = self.catch_up_60_63 {
            require_non_negative(catch_up, "catch-up contribution at 60 to 63")?;
        }
        if self.withdrawal_type == WithdrawalOptions::EducationExpenses {
            return Err(Error::config(
                "the 'education expenses' withdrawal type is only for college accounts",
            ));
        }
        if self.tax_status == TaxStatus::ContributeTaxedGainsTaxedWhenSold {
            return Err(Error::config(
                "the 'gains taxed when sold' tax status is only for savings accounts",
            ));
        }
        if let Some(glide) = &self.return_glide {
            glide.validate()?;
        }
        self.conversion_years = match &self.conversion {
            Some(conversion) => {
                require_non_negative(conversion.amount, "conversion amount")?;
                if conversion.fill_bracket.is_some() && settings.tax_mode != TaxMode::Brackets {
                    log::warn!(
                        "account '{}': a conversion that fills a tax bracket needs the Federal brackets tax mode — nothing is converted",
                        self.name
                    );
                }
                Some(YearRange {
                    start: conversion
                        .start
                        .value(settings, linked_dates, YearEvalType::StartOut),
                    end: conversion
                        .end
                        .value(settings, linked_dates, YearEvalType::EndOut),
                })
            }
            None => None,
        };
        self.pending_transfer = None;
        self.table.validate_non_negative()?;
        warn_if_stale(&self.table, &self.name, settings);
        self.analysis = SavingsTables::new(
            &self.table,
            &self.contributions,
            &self.employer_contributions,
            &self.earnings,
            &self.withdrawals,
        );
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
        match &self.matching {
            Some(_) => self.analysis.get_matching_plot_data(),
            None => self.analysis.get_plot_data(),
        }
    }
    fn uses_shortfall_withdrawal(&self) -> bool {
        self.withdrawal_type == WithdrawalOptions::ColFracOfSavings
    }
    fn shortfall_pool_balance(&self, year: u32) -> Option<f64> {
        if !self.uses_shortfall_withdrawal() || !self.dates.year_out?.contains(year) {
            return None;
        }
        Some(
            self.analysis
                .value
                .get(year)
                .or_else(|| self.analysis.value.most_recent_value_before(year))
                .unwrap_or_default(),
        )
    }
    fn withdrawals_taxable(&self) -> bool {
        self.tax_status == TaxStatus::ContributePretaxTaxedWhenUsed
    }
    fn tax_status(&self) -> Option<TaxStatus> {
        Some(self.tax_status)
    }
    fn extra_withdrawal_penalty(&self, year: u32, settings: &Settings) -> f64 {
        if settings.rules.early_withdrawal_penalty
            && self.tax_status == TaxStatus::ContributePretaxTaxedWhenUsed
            && settings.age_of(self.owner, year) < rules::EARLY_WITHDRAWAL_AGE
        {
            rules::EARLY_WITHDRAWAL_PENALTY
        } else {
            0_f64
        }
    }
    fn withdraw_extra(&mut self, year: u32, amount: f64) -> f64 {
        let balance = self.analysis.value.get(year).unwrap_or_default();
        let taken = amount.min(balance).max(0_f64);
        if taken > 0_f64 {
            self.analysis.withdrawals.update(year, taken);
            self.analysis.value.update(year, -taken);
        }
        taken
    }
    fn deposit(&mut self, year: u32, amount: f64) -> Result<(), Error> {
        if self.analysis.value.get(year).is_none() {
            self.analysis.add_year(year, true)?;
        }
        self.analysis.contributions.update(year, amount);
        self.analysis.value.update(year, amount);
        Ok(())
    }
    fn transfer_target(&self) -> Option<String> {
        self.conversion.as_ref().map(|c| c.to.clone())
    }
    fn take_transfer(&mut self) -> Option<(String, f64)> {
        self.pending_transfer.take()
    }
    fn simulate(
        &mut self,
        year: u32,
        totals: &YearlyTotals,
        settings: &Settings,
        linked_value: Option<f64>,
    ) -> Result<YearlyImpact, Error> {
        let year_in = self.dates.require_in()?;
        let year_out = self.dates.require_out()?;
        let mut result = WorkingValues::default();
        let mut limited_contribution = None;

        // Init value table with previous year's value; skip for pre-seeded years (table has the starting balance)
        if self.analysis.value.get(year).is_none() {
            self.analysis.add_year(year, true)?;
        }

        if self.analysis.value.get(year).unwrap() < 0_f64 {
            return Err(Error::internal("retirement account value is negative"));
        }

        let opening_balance = self.analysis.value.get(year).unwrap();
        let age = settings.age_of(self.owner, year);
        let traditional = self.tax_status == TaxStatus::ContributePretaxTaxedWhenUsed;

        // Calculate earnings
        let expected = match &self.return_glide {
            Some(glide) => glide.apply(self.yearly_return.value(settings), age),
            None => self.yearly_return.value(settings),
        };
        result.earning = self.analysis.value.get(year).unwrap()
            * (settings.investment_return(expected, year) / 100.0);

        // Add earnings to earnings and value tables
        self.analysis.earnings.insert(year, result.earning);
        self.analysis.value.update(year, result.earning);

        // Calculate contribution
        if year_in.contains(year) {
            result.contribution = self.contribution_type.value(
                self.contribution_value,
                linked_value.unwrap_or_else(|| totals.get_earned_income(year)),
                year,
                settings,
            );
            // Statutory limit on your own contributions, with the catch-up
            // allowance from age 50
            if let Some(limit) = self.contribution_limit {
                let catch_up = match self.catch_up_60_63 {
                    // (zero is "not given": it must not take the ordinary
                    // catch-up away)
                    Some(larger) if larger > 0_f64 && SUPER_CATCH_UP_AGES.contains(&age) => larger,
                    _ if age >= rules::RETIREMENT_CATCH_UP_AGE => self.catch_up.unwrap_or_default(),
                    _ => 0_f64,
                };
                let mut room = fixed_with_inflation(limit + catch_up, year, settings);
                // a shared limit: less what the owner's other accounts of
                // the same kind have already put in this year
                if let Some(group) = self.limit_shared {
                    let slot = group.slot(self.owner);
                    room = (room - totals.get_limit_used(year, slot)).max(0_f64);
                    result.contribution = result.contribution.min(room);
                    limited_contribution = Some((slot, result.contribution));
                } else {
                    result.contribution = result.contribution.min(room);
                }
            }

            if let Some(employer_match) = &self.matching {
                // Employer matching requires a linked income account to compute contribution%.
                // If no link is configured, skip matching for this year rather than aborting.
                let link_income = match linked_value {
                    Some(v) => v,
                    None => {
                        log::warn!(
                            "Account '{}': employer matching configured but no income account is linked — skipping match",
                            self.name
                        );
                        0_f64
                    }
                };

                // Income account absent or inactive this year (e.g. outside its
                // date range): no income means no match
                if link_income > 0_f64 {
                    let contribution_pct = result.contribution / link_income * 100_f64;
                    result.employer_contribution =
                        if contribution_pct >= employer_match.limit.value(settings) {
                            // Employee has contributed at or above the match cap; employer contributes
                            // up to the limit percentage of income.
                            link_income
                                * (employer_match.limit.value(settings) / 100_f64)
                                * (employer_match.amount.value(settings) / 100_f64)
                        } else {
                            // Employee is below the cap; employer matches the full contribution.
                            result.contribution * (employer_match.amount.value(settings) / 100_f64)
                        };
                }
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

        // Calculate withdrawal
        if year_out.contains(year) {
            result.withdrawal = self.withdrawal_type.value(
                self.withdrawal_value,
                year,
                settings,
                self.dates.year_out,
                &self.analysis.value,
                totals,
                self.tax_status,
                opening_balance,
            );
        }

        // Required minimum distribution: the prior year-end balance divided
        // by the IRS distribution period, whatever the withdrawal strategy
        // (and whether or not the account's withdrawals have started)
        if settings.rules.rmd
            && traditional
            && age >= rules::rmd_start_age(settings.year_born_of(self.owner))
        {
            let required = (opening_balance / rules::rmd_divisor(age))
                .min(self.analysis.value.get(year).unwrap_or_default());
            result.withdrawal = result.withdrawal.max(required);
        }

        // Withdrawals before 59½ are penalised
        let penalty = if settings.rules.early_withdrawal_penalty
            && traditional
            && age < rules::EARLY_WITHDRAWAL_AGE
        {
            result.withdrawal * rules::EARLY_WITHDRAWAL_PENALTY
        } else {
            0_f64
        };

        // Add withdrawal to withdrawal table and subtract from value tables
        self.analysis.withdrawals.insert(year, result.withdrawal);
        self.analysis.value.update(year, -result.withdrawal);

        // Conversion: move money to another retirement account.  It leaves
        // this account now and the runner deposits it in the target at
        // year-end; it is never cash.  Conversions are not penalised.
        let mut converted = 0_f64;
        self.pending_transfer = None;
        if let (Some(conversion), Some(years)) = (&self.conversion, self.conversion_years)
            && years.contains(year)
        {
            let wanted = match conversion.fill_bracket {
                // what still fits under the top of the bracket, after the
                // income counted so far this year and this account's own
                Some(rate) => settings
                    .bracket_room(
                        year,
                        totals.ordinary_before_ssa(year)
                            + if traditional {
                                result.withdrawal - result.contribution
                            } else {
                                0_f64
                            },
                        totals.capital_gains.get(year).unwrap_or_default(),
                        totals.ssa_benefit.get(year).unwrap_or_default(),
                        rate,
                    )
                    .unwrap_or_default(),
                None => fixed_with_inflation(conversion.amount, year, settings),
            };
            converted = wanted
                .min(self.analysis.value.get(year).unwrap_or_default())
                .max(0_f64);
            if converted > 0_f64 {
                self.analysis.withdrawals.update(year, converted);
                self.analysis.value.update(year, -converted);
                self.pending_transfer = Some((conversion.to.clone(), converted));
            }
        }

        // Contributions always count as an expense (they are subtracted from
        // net for the year); the tax status determines how contributions,
        // earnings, and withdrawals hit taxable income
        let (income_taxable, capital_gains) = match self.tax_status {
            // Paid with taxed income, earnings are not taxed, withdrawals are not taxed (Roth)
            TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed
            | TaxStatus::ContributeTaxedGainsTaxedWhenSold => (0_f64, 0_f64),
            // Paid with taxed income, earnings are taxed in the year earned as capital gains
            TaxStatus::ContributeTaxedEarningsTaxed => (0_f64, result.earning),
            // Paid with taxed income, earnings are taxed in the year earned as ordinary income
            TaxStatus::ContributeTaxedEarningsTaxedAsIncome => (result.earning.max(0_f64), 0_f64),
            // Paid with pretax income (a deduction) and taxed in year of use as income (401k/IRA)
            // (401k/IRA) — a conversion out of it is taxed the same way
            TaxStatus::ContributePretaxTaxedWhenUsed => {
                (result.withdrawal + converted - result.contribution, 0_f64)
            }
            // Paid with pretax income and not taxed as income
            TaxStatus::ContributePretaxUntaxedWhenUsed => (0_f64 - result.contribution, 0_f64),
        };

        Ok(YearlyImpact {
            expense: result.contribution,
            healthcare_expense: 0_f64,
            col: 0_f64,
            income_taxable,
            capital_gains,
            income: result.withdrawal,
            penalty,
            limited_contribution,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_account(matching: Option<EmployerMatch>) -> Retirement {
        Retirement {
            name: "401k".into(),
            table: Table([(2000, 10000.0)].into_iter().collect()),
            contributions: None,
            earnings: None,
            withdrawals: None,
            employer_contributions: None,
            start_in: YearInput::ConstantInt(2000),
            end_in: YearInput::ConstantInt(2029),
            start_out: YearInput::ConstantInt(2030),
            end_out: YearInput::ConstantInt(2080),
            contribution_value: 5.0,
            contribution_type: ContributionOptions::PercentOfIncome,
            yearly_return: PercentInput::ConstantFloat(0.0),
            withdrawal_type: WithdrawalOptions::Other,
            withdrawal_value: 0.0,
            tax_status: TaxStatus::ContributePretaxTaxedWhenUsed,
            income_link: Some("income-uuid".into()),
            matching,
            owner: Owner::Primary,
            contribution_limit: None,
            catch_up: None,
            return_glide: None,
            catch_up_60_63: None,
            limit_shared: None,
            conversion: None,
            notes: None,
            analysis: SavingsTables::default(),
            dates: Dates::default(),
            conversion_years: None,
            pending_transfer: None,
        }
    }

    #[test]
    fn employer_match_below_cap_matches_full_contribution() {
        let mut account = test_account(Some(EmployerMatch {
            amount: PercentInput::ConstantFloat(50.0),
            limit: PercentInput::ConstantFloat(6.0),
        }));
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        let impact = account
            .simulate(2000, &totals, &settings, Some(100000.0))
            .unwrap();
        // contribution = 5% of 100k = 5000; below the 6% cap so employer matches 50%
        assert_approx_eq!(f64, impact.expense, 5000.0);
        let employer = account.analysis.employer_contributions.get(2000).unwrap();
        assert_approx_eq!(f64, employer, 2500.0);
        // pretax: contribution is a deduction
        assert_approx_eq!(f64, impact.income_taxable, -5000.0);
    }

    #[test]
    fn employer_match_at_cap_is_limited() {
        let mut account = test_account(Some(EmployerMatch {
            amount: PercentInput::ConstantFloat(50.0),
            limit: PercentInput::ConstantFloat(3.0),
        }));
        account.contribution_value = 10.0; // contribute 10%, above the 3% cap
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        account
            .simulate(2000, &totals, &settings, Some(100000.0))
            .unwrap();
        // employer match = income * 3% * 50% = 1500
        let employer = account.analysis.employer_contributions.get(2000).unwrap();
        assert_approx_eq!(f64, employer, 1500.0);
    }

    #[test]
    fn employer_match_without_income_is_skipped() {
        // Regression test for B8: inactive/absent income means no match (and no
        // divide-by-zero), rather than relying on exact float equality.
        let mut account = test_account(Some(EmployerMatch {
            amount: PercentInput::ConstantFloat(50.0),
            limit: PercentInput::ConstantFloat(6.0),
        }));
        account.contribution_type = ContributionOptions::Fixed;
        account.contribution_value = 1000.0;
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        account.simulate(2000, &totals, &settings, None).unwrap();
        let employer = account.analysis.employer_contributions.get(2000).unwrap();
        assert_approx_eq!(f64, employer, 0.0);
    }

    #[test]
    fn earnings_taxed_as_capital_gains() {
        // Regression test for B4: ContributeTaxedEarningsTaxed earnings are
        // reported as capital gains, not ordinary income.
        let mut account = test_account(None);
        account.tax_status = TaxStatus::ContributeTaxedEarningsTaxed;
        account.yearly_return = PercentInput::ConstantFloat(10.0);
        account.contribution_type = ContributionOptions::Fixed;
        account.contribution_value = 0.0;
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.capital_gains, 1000.0);
        assert_approx_eq!(f64, impact.income_taxable, 0.0);
    }

    /// A traditional account holding 10000 with no contributions or growth,
    /// and settings without inflation
    fn idle_account() -> (Retirement, Settings) {
        let mut account = test_account(None);
        account.contribution_type = ContributionOptions::Fixed;
        account.contribution_value = 0.0;
        let settings = Settings {
            inflation_base: 0.0,
            ..test_settings_values()
        };
        (account, settings)
    }

    #[test]
    fn contributions_stop_at_the_limit_with_catch_up_from_50() {
        let (mut account, settings) = idle_account();
        account.contribution_value = 50000.0;
        account.end_in = YearInput::ConstantInt(2040);
        account.contribution_limit = Some(3000.0);
        account.catch_up = Some(1000.0);
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        // born 1980: 49 in 2029, 50 in 2030
        let impact = account.simulate(2029, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 3000.0);
        let impact = account.simulate(2030, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 4000.0);
    }

    #[test]
    fn contribution_limit_rises_with_inflation() {
        let (mut account, _) = idle_account();
        let settings = test_settings_values(); // 5% inflation from 2000
        account.contribution_value = 50000.0;
        account.contribution_limit = Some(3000.0);
        account.init(None, &settings).unwrap();
        let impact = account
            .simulate(2010, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_approx_eq!(f64, impact.expense, 4886.684, epsilon = 0.001);
    }

    #[test]
    fn required_distributions_start_at_75_for_those_born_in_1980() {
        let (mut account, mut settings) = idle_account();
        settings.rules.rmd = true;
        // no withdrawals of its own, and outside its withdrawal window
        account.start_out = YearInput::ConstantInt(2079);
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let impact = account.simulate(2054, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 0.0);
        // age 75: 10000 / 24.6
        let impact = account.simulate(2055, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 406.504, epsilon = 0.001);
        assert_approx_eq!(f64, impact.income_taxable, 406.504, epsilon = 0.001);
        // age 76: the reduced balance / 23.7
        let impact = account.simulate(2056, &totals, &settings, None).unwrap();
        assert_approx_eq!(
            f64,
            impact.income,
            (10000.0 - 406.504) / 23.7,
            epsilon = 0.001
        );
    }

    #[test]
    fn required_distributions_do_not_apply_to_roth_or_reduce_larger_withdrawals() {
        let (mut roth, mut settings) = idle_account();
        settings.rules.rmd = true;
        roth.tax_status = TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed;
        roth.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let impact = roth.simulate(2055, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 0.0);

        let (mut account, _) = idle_account();
        account.withdrawal_type = WithdrawalOptions::Fixed;
        account.withdrawal_value = 2000.0;
        account.init(None, &settings).unwrap();
        let impact = account.simulate(2055, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 2000.0);

        // and nothing is forced when the rule is switched off
        let (mut account, settings) = idle_account();
        account.init(None, &settings).unwrap();
        let impact = account.simulate(2055, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 0.0);
    }

    #[test]
    fn early_withdrawals_are_penalised_until_60() {
        let (mut account, mut settings) = idle_account();
        settings.rules.early_withdrawal_penalty = true;
        account.withdrawal_type = WithdrawalOptions::Fixed;
        account.withdrawal_value = 1000.0;
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        // age 50
        let impact = account.simulate(2030, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.penalty, 100.0);
        // age 60
        let impact = account.simulate(2040, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.penalty, 0.0);

        // Roth withdrawals are not penalised (contributions come out first)
        let (mut roth, _) = idle_account();
        roth.tax_status = TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed;
        roth.withdrawal_type = WithdrawalOptions::Fixed;
        roth.withdrawal_value = 1000.0;
        roth.init(None, &settings).unwrap();
        let impact = roth.simulate(2030, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.penalty, 0.0);
    }

    #[test]
    fn conversion_leaves_the_account_and_is_taxed_but_is_not_cash() {
        let (mut account, mut settings) = idle_account();
        settings.rules.early_withdrawal_penalty = true;
        account.conversion = Some(Conversion {
            to: "roth-uuid".into(),
            amount: 2000.0,
            fill_bracket: None,
            start: YearInput::ConstantInt(2000),
            end: YearInput::ConstantInt(2001),
        });
        account.init(None, &settings).unwrap();
        assert_eq!(account.transfer_target(), Some("roth-uuid".into()));
        let totals = YearlyTotals::new();
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income_taxable, 2000.0);
        assert_approx_eq!(f64, impact.income, 0.0);
        assert_approx_eq!(f64, impact.penalty, 0.0);
        assert_approx_eq!(f64, account.get_value(2000).unwrap(), 8000.0);
        assert_eq!(account.take_transfer(), Some(("roth-uuid".into(), 2000.0)));
        assert_eq!(account.take_transfer(), None);
        // outside the conversion years nothing moves
        account.simulate(2001, &totals, &settings, None).unwrap();
        account.take_transfer();
        let impact = account.simulate(2002, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income_taxable, 0.0);
        assert_eq!(account.take_transfer(), None);
        assert_approx_eq!(f64, account.get_value(2002).unwrap(), 6000.0);
    }

    #[test]
    fn conversion_can_fill_a_tax_bracket() {
        use crate::inputs::FilingStatus;
        let (mut account, mut settings) = idle_account();
        account.table = Table([(2000, 500000.0)].into_iter().collect());
        settings.tax_mode = TaxMode::Brackets;
        settings.filing_status = FilingStatus::Single;
        settings.inflation_base = 0.0;
        settings.year_start = 2025;
        account.conversion = Some(Conversion {
            to: "roth-uuid".into(),
            amount: 0.0,
            fill_bracket: Some(12.0),
            start: YearInput::ConstantInt(2025),
            end: YearInput::ConstantInt(2026),
        });
        account.init(None, &settings).unwrap();
        // 20,000 of other income this year: the 12% bracket ends at 48,475
        // of taxable income, which is 64,225 before the 15,750 deduction
        let mut totals = YearlyTotals::new();
        totals.add_year(2025, false).unwrap();
        totals.update(
            2025,
            YearlyImpact {
                income_taxable: 20000.0,
                ..Default::default()
            },
        );
        account.simulate(2025, &totals, &settings, None).unwrap();
        let (_, converted) = account.take_transfer().unwrap();
        assert_approx_eq!(f64, converted, 44225.0, epsilon = 0.01);
    }

    #[test]
    fn conversion_is_capped_by_the_balance() {
        let (mut account, settings) = idle_account();
        account.conversion = Some(Conversion {
            to: "roth-uuid".into(),
            amount: 25000.0,
            fill_bracket: None,
            start: YearInput::ConstantInt(2000),
            end: YearInput::ConstantInt(2010),
        });
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        account.simulate(2000, &totals, &settings, None).unwrap();
        assert_eq!(account.take_transfer(), Some(("roth-uuid".into(), 10000.0)));
        account.simulate(2001, &totals, &settings, None).unwrap();
        assert_eq!(account.take_transfer(), None);
    }

    #[test]
    fn deposit_adds_to_the_balance() {
        let (mut account, settings) = idle_account();
        account.init(None, &settings).unwrap();
        account
            .simulate(2000, &YearlyTotals::new(), &settings, None)
            .unwrap();
        account.deposit(2000, 2500.0).unwrap();
        assert_approx_eq!(f64, account.get_value(2000).unwrap(), 12500.0);
    }

    #[test]
    fn returns_follow_the_years_market_shock() {
        let (mut account, mut settings) = idle_account();
        account.yearly_return = PercentInput::ConstantFloat(5.0);
        settings.return_shocks.insert(2000, 1.0); // +1 sd: 5% + 2 x 5%
        settings.return_shocks.insert(2001, -1.0); // -1 sd: 5% - 2 x 5%
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, account.get_value(2000).unwrap(), 11500.0);
        account.simulate(2001, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, account.get_value(2001).unwrap(), 11500.0 * 0.95);
    }
}
