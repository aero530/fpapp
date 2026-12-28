//! Generic savings account

use serde::{Deserialize, Serialize};

use super::*;

/// Generic savings account
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Savings {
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
    /// What was paid for the holdings behind the starting balance, for an
    /// account whose gains are taxed when sold.  None means the whole
    /// starting balance: no gain so far.
    #[serde(default)]
    cost_basis: Option<f64>,
    /// A return that changes with age (your own: a savings account has no
    /// owner of its own)
    #[serde(default)]
    return_glide: Option<crate::inputs::Glide>,
    /// General information to store with this account
    notes: Option<String>,
    // The following items are used when running the program and are not stored with the user data
    /// Tables used to store simulation results
    #[serde(skip)]
    analysis: SavingsTables,
    /// What has been paid in and not yet taken out again
    #[serde(skip)]
    basis: f64,
    /// Gain realised by the last settlement withdrawal, until collected
    #[serde(skip)]
    pending_gain: f64,
    /// Calculated date values as a year based on input values
    #[serde(skip)]
    dates: Dates,
}

impl Savings {
    fn tracks_basis(&self) -> bool {
        self.tax_status == TaxStatus::ContributeTaxedGainsTaxedWhenSold
    }
    /// Take `amount` out of a balance of `balance` and return the gain in
    /// it: every dollar withdrawn carries the account's average share of
    /// growth.  A loss is not carried anywhere.
    fn realize(&mut self, amount: f64, balance: f64) -> f64 {
        if !self.tracks_basis() || amount <= 0_f64 || balance <= 0_f64 {
            return 0_f64;
        }
        let share = (amount / balance).min(1_f64);
        let basis_out = self.basis * share;
        self.basis -= basis_out;
        (amount - basis_out).max(0_f64)
    }
}

impl Account for Savings {
    fn type_id(&self) -> AccountType {
        AccountType::Savings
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
        require_non_negative(self.contribution_value, "contribution value")?;
        require_non_negative(self.withdrawal_value, "withdrawal value")?;
        require_rate_above_neg_100(self.yearly_return.value(settings), "yearly return")?;
        if self.withdrawal_type == WithdrawalOptions::EducationExpenses {
            return Err(Error::config(
                "the 'education expenses' withdrawal type is only for college accounts",
            ));
        }
        self.table.validate_non_negative()?;
        warn_if_stale(&self.table, &self.name, settings);
        if let Some(glide) = &self.return_glide {
            glide.validate()?;
        }
        if let Some(basis) = self.cost_basis {
            require_non_negative(basis, "cost basis")?;
        }
        // the starting balance is the latest one recorded before the plan
        let opening = self
            .table
            .most_recent_value_before(settings.year_start())
            .unwrap_or_default();
        self.basis = self.cost_basis.unwrap_or(opening);
        self.pending_gain = 0_f64;

        self.analysis = SavingsTables::new(
            &self.table,
            &self.contributions,
            &None,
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
        self.analysis.get_plot_data()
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
    fn withdraw_extra(&mut self, year: u32, amount: f64) -> f64 {
        let balance = self.analysis.value.get(year).unwrap_or_default();
        let taken = amount.min(balance).max(0_f64);
        if taken > 0_f64 {
            self.pending_gain += self.realize(taken, balance);
            self.analysis.withdrawals.update(year, taken);
            self.analysis.value.update(year, -taken);
        }
        taken
    }
    fn take_realized_gain(&mut self) -> f64 {
        std::mem::take(&mut self.pending_gain)
    }
    fn deposit(&mut self, year: u32, amount: f64) -> Result<(), Error> {
        if self.analysis.value.get(year).is_none() {
            self.analysis.add_year(year, true)?;
        }
        self.analysis.contributions.update(year, amount);
        self.analysis.value.update(year, amount);
        self.basis += amount;
        Ok(())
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
            return Err(Error::internal("savings account value is negative"));
        }

        let opening_balance = self.analysis.value.get(year).unwrap();

        // Calculate earnings
        let expected = match &self.return_glide {
            Some(glide) => glide.apply(
                self.yearly_return.value(settings),
                settings.age_of(Owner::Primary, year),
            ),
            None => self.yearly_return.value(settings),
        };
        result.earning = self.analysis.value.get(year).unwrap()
            * (settings.investment_return(expected, year) / 100.0);

        // Add earnings to earnings table & increase account value by earnings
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
        }

        // Add contribution to contribution table & increase account value by contribution
        self.analysis
            .contributions
            .insert(year, result.contribution);
        self.analysis.value.update(year, result.contribution);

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

        // What is paid in is not taxed again when it comes out; the growth is
        self.basis += result.contribution;
        let balance_before_withdrawal = self.analysis.value.get(year).unwrap_or_default();
        let realized = self.realize(result.withdrawal, balance_before_withdrawal);

        // Add withdrawal to withdrawal table and subtract from value tables
        self.analysis.withdrawals.insert(year, result.withdrawal);
        self.analysis.value.update(year, -result.withdrawal);

        let (income_taxable, capital_gains) = match self.tax_status {
            TaxStatus::ContributeTaxedGainsTaxedWhenSold => (0_f64, realized),
            TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed => (0_f64, 0_f64),
            TaxStatus::ContributeTaxedEarningsTaxed => (0_f64, result.earning),
            // a loss is not a deduction against wages (as with gains,
            // which the tax calculation floors at zero)
            TaxStatus::ContributeTaxedEarningsTaxedAsIncome => (result.earning.max(0_f64), 0_f64),
            TaxStatus::ContributePretaxTaxedWhenUsed => {
                (result.withdrawal - result.contribution, 0_f64)
            }
            TaxStatus::ContributePretaxUntaxedWhenUsed => (0_f64 - result.contribution, 0_f64),
        };
        Ok(YearlyImpact {
            expense: result.contribution,
            healthcare_expense: 0_f64,
            col: 0_f64,
            income_taxable,
            capital_gains,
            income: result.withdrawal,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_account() -> Savings {
        Savings {
            name: "Savings".into(),
            table: Table([(2000, 1000.0)].into_iter().collect()),
            contributions: None,
            earnings: None,
            withdrawals: None,
            start_in: YearInput::ConstantInt(2000),
            end_in: YearInput::ConstantInt(2010),
            start_out: YearInput::ConstantInt(2011),
            end_out: YearInput::ConstantInt(2080),
            contribution_value: 100.0,
            contribution_type: ContributionOptions::Fixed,
            yearly_return: PercentInput::ConstantFloat(10.0),
            withdrawal_type: WithdrawalOptions::Other,
            withdrawal_value: 0.0,
            tax_status: TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed,
            cost_basis: None,
            return_glide: None,
            basis: 0.0,
            pending_gain: 0.0,
            notes: None,
            analysis: SavingsTables::default(),
            dates: Dates::default(),
        }
    }

    #[test]
    fn savings_accumulates_earnings_and_contributions() {
        let mut account = test_account();
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();

        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        // 1000 + 10% earnings + 100 contribution
        assert_approx_eq!(f64, account.get_value(2000).unwrap(), 1200.0);
        assert_approx_eq!(f64, impact.expense, 100.0);
        assert_approx_eq!(f64, impact.income_taxable, 0.0);

        totals.add_year(2001, true).unwrap();
        account.simulate(2001, &totals, &settings, None).unwrap();
        // 1200 + 120 earnings + 100 contribution
        assert_approx_eq!(f64, account.get_value(2001).unwrap(), 1420.0);

        // settlement moves: a sweep adds to the balance, a shortfall
        // withdrawal takes at most what is there
        account.deposit(2001, 80.0).unwrap();
        assert_approx_eq!(f64, account.get_value(2001).unwrap(), 1500.0);
        assert_approx_eq!(f64, account.withdraw_extra(2001, 2000.0), 1500.0);
        assert_approx_eq!(f64, account.get_value(2001).unwrap(), 0.0);
    }

    #[test]
    fn recorded_flows_are_replaced_not_added_to() {
        // A historical contribution recorded for a simulated year is replaced
        // by the computed amount rather than summed with it.
        let mut account = test_account();
        account.contributions = Some(Table([(2000, 42.0)].into_iter().collect()));
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(
            f64,
            account.analysis.contributions.get(2000).unwrap(),
            100.0
        );
    }

    #[test]
    fn interest_can_be_taxed_as_ordinary_income() {
        let mut account = test_account();
        account.tax_status = TaxStatus::ContributeTaxedEarningsTaxedAsIncome;
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let mut totals = YearlyTotals::new();
        totals.add_year(2000, false).unwrap();
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income_taxable, 100.0);
        assert_approx_eq!(f64, impact.capital_gains, 0.0);
    }
}
