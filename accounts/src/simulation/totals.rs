//! Types used during the analysis / simulation

use log::error;
use serde::{Deserialize, Serialize};

use super::Table;
use crate::Error;
use crate::inputs::Settings;

/// How the results of the simulation of an account impact a YearlyTotal
///
/// Savings and HSA balances are not part of this delta: the runner recomputes
/// those totals each year as the sum of the relevant account balances, which
/// keeps them consistent with historical (pre-seeded) balance overrides.
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
pub struct YearlyImpact {
    /// Expenses get pulled out of net (dollars we already paid tax on)
    pub expense: f64,
    /// Healthcare costs that can be paid for with hsa dollars
    pub healthcare_expense: f64,
    /// Impact to cost of living (tracks to total of the 'expense' account type)
    pub col: f64,
    /// Taxable income (taxed at the income tax rate)
    pub income_taxable: f64,
    /// Earnings taxed as capital gains (taxed at the capital gains rate)
    pub capital_gains: f64,
    /// Total income (taxable + non-taxable)
    pub income: f64,
    /// Earned income (wages) — the base for percent-of-income contributions
    pub earned_income: f64,
    /// Social Security benefits received.  Their taxable portion is worked
    /// out once per year for the whole household, at settlement.
    pub ssa_benefit: f64,
    /// Education costs that college accounts can pay (negative when paid)
    pub education_expense: f64,
    /// Tax penalties (such as the 10% on early retirement withdrawals)
    pub penalty: f64,
    /// A contribution that counts against a limit its owner's accounts
    /// share: the slot (see `LimitGroup::slot`) and the amount
    #[serde(skip)]
    pub limited_contribution: Option<(u8, f64)>,
}

/// Set of YearlyTotal tracked over multiple years
#[derive(Debug, Default, Clone, Deserialize, Serialize)]
pub struct YearlyTotals {
    /// Overall cash account that all money flows in and out of (the value of this account rolls over from year to year)
    pub net: Table,
    /// total expenses for a year
    pub expense: Table,
    /// outstanding healthcare costs not yet paid (zeroed each year after HSA + net settlement)
    pub healthcare_expense: Table,
    /// gross healthcare costs for the year before HSA/net settlement — use this for reporting
    pub healthcare_expense_total: Table,
    /// cost of living
    pub col: Table,
    /// total value of all savings & retirement accounts (set by the runner from account balances each year)
    pub saving: Table,
    /// total value of all hsa accounts (set by the runner from account balances each year)
    pub hsa: Table,
    /// total taxable income for a year
    pub income_taxable: Table,
    /// total earnings taxed as capital gains for a year
    pub capital_gains: Table,
    /// total income for a year
    pub income: Table,
    /// amount of income tax paid for a year
    pub tax_burden: Table,
    /// earned income (wages) for a year
    pub earned_income: Table,
    /// total Social Security benefits received in a year
    pub ssa_benefit: Table,
    /// portion of the year's Social Security benefits that was taxable
    pub ssa_taxable: Table,
    /// after-tax cash still needed in a year once income, expenses and spare
    /// cash are accounted for — what shortfall-driven withdrawals must cover
    pub shortfall: Table,
    /// opening balance of all accounts sharing that year's shortfall
    pub withdrawal_pool: Table,
    /// outstanding education costs not yet paid (zeroed after settlement)
    pub education_expense: Table,
    /// gross education costs for the year, before college accounts pay
    pub education_expense_total: Table,
    /// tax penalties charged in a year (included in tax_burden)
    pub penalty: Table,
    /// Social Security and Medicare tax on wages (included in tax_burden)
    #[serde(default)]
    pub payroll_tax: Table,
    /// state income tax (included in tax_burden)
    #[serde(default)]
    pub state_tax: Table,
    /// healthcare costs paid from cash (what no HSA covered)
    #[serde(default)]
    pub healthcare_from_cash: Table,
    /// education costs paid from cash (what no college account covered)
    #[serde(default)]
    pub education_from_cash: Table,
    /// cash moved into savings by the sweep
    #[serde(default)]
    pub swept: Table,
    /// total value of all college accounts
    pub college: Table,
    /// total outstanding loan and mortgage balances
    pub debt: Table,
    /// total value of homes
    pub home_value: Table,
    /// cash + savings + hsa + college + homes - debt
    pub net_worth: Table,
    /// Contributions made so far against each shared limit, by (year, slot)
    #[serde(skip)]
    limit_used: std::collections::BTreeMap<(u32, u8), f64>,
}

/// Headline results of a projection
#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct PlanSummary {
    /// First year the cash balance is negative, if it ever is
    pub first_negative_cash_year: Option<u32>,
    /// First year savings and retirement accounts are empty after holding money
    pub savings_depleted_year: Option<u32>,
    /// Final simulated year
    pub end_year: u32,
    /// Cash at the end of the plan
    pub end_cash: f64,
    /// Savings and retirement balances at the end of the plan
    pub end_savings: f64,
    /// Net worth at the end of the plan
    pub end_net_worth: f64,
    /// Largest savings and retirement total reached
    pub peak_savings: f64,
    /// The year that peak was reached
    pub peak_savings_year: u32,
    /// Tax paid over the whole plan
    pub lifetime_tax: f64,
    /// Income received over the whole plan
    pub lifetime_income: f64,
}

impl PlanSummary {
    /// True when the plan never runs out of cash
    pub fn is_funded(&self) -> bool {
        self.first_negative_cash_year.is_none()
    }
}

impl YearlyTotals {
    /// Initiate a new object with an empty hashmap
    pub fn new() -> YearlyTotals {
        YearlyTotals::default()
    }
    /// Initialize a new year and pull forward net when told to
    pub fn add_year(&mut self, year: u32, pull_value_forward: bool) -> Result<(), Error> {
        match self.net.0.contains_key(&year) {
            true => Err(Error::internal("year already exists")),
            false => {
                self.net.insert(year, 0_f64);
                self.expense.insert(year, 0_f64);
                self.healthcare_expense.insert(year, 0_f64);
                self.healthcare_expense_total.insert(year, 0_f64);
                self.col.insert(year, 0_f64);
                self.saving.insert(year, 0_f64);
                self.hsa.insert(year, 0_f64);
                self.income_taxable.insert(year, 0_f64);
                self.capital_gains.insert(year, 0_f64);
                self.income.insert(year, 0_f64);
                self.tax_burden.insert(year, 0_f64);
                self.earned_income.insert(year, 0_f64);
                self.ssa_benefit.insert(year, 0_f64);
                self.ssa_taxable.insert(year, 0_f64);
                self.shortfall.insert(year, 0_f64);
                self.withdrawal_pool.insert(year, 0_f64);
                self.education_expense.insert(year, 0_f64);
                self.education_expense_total.insert(year, 0_f64);
                self.penalty.insert(year, 0_f64);
                self.payroll_tax.insert(year, 0_f64);
                self.state_tax.insert(year, 0_f64);
                self.healthcare_from_cash.insert(year, 0_f64);
                self.education_from_cash.insert(year, 0_f64);
                self.swept.insert(year, 0_f64);
                self.college.insert(year, 0_f64);
                self.debt.insert(year, 0_f64);
                self.home_value.insert(year, 0_f64);
                self.net_worth.insert(year, 0_f64);
                if pull_value_forward {
                    // net rolls over year to year (savings & hsa totals are
                    // recomputed from account balances by the runner instead)
                    self.net.pull_value_forward(year);
                }
                Ok(())
            }
        }
    }
    /// Update the data for a specified year
    ///
    /// Check if self get_years contains year.  If so then update that year.  If not create it then update it.
    pub fn update(&mut self, year: u32, update: YearlyImpact) {
        match self.net.0.contains_key(&year) {
            true => {
                self.expense.update(year, update.expense);
                self.healthcare_expense
                    .update(year, update.healthcare_expense);
                if update.healthcare_expense > 0.0 {
                    self.healthcare_expense_total
                        .update(year, update.healthcare_expense);
                }
                self.col.update(year, update.col);
                self.income_taxable.update(year, update.income_taxable);
                self.capital_gains.update(year, update.capital_gains);
                self.income.update(year, update.income);
                self.earned_income.update(year, update.earned_income);
                self.ssa_benefit.update(year, update.ssa_benefit);
                self.education_expense
                    .update(year, update.education_expense);
                if update.education_expense > 0.0 {
                    self.education_expense_total
                        .update(year, update.education_expense);
                }
                self.penalty.update(year, update.penalty);
                if let Some((slot, amount)) = update.limited_contribution {
                    *self.limit_used.entry((year, slot)).or_default() += amount;
                }
            }
            false => {
                error!("Updating a year that does not exist.  Previous values not pulled forward");
                if self.add_year(year, false).is_ok() {
                    self.update(year, update);
                }
            }
        }
    }
    /// Record the total savings & retirement balance for the year
    pub fn set_saving(&mut self, year: u32, value: f64) {
        self.saving.insert(year, value);
    }
    /// Record the total hsa balance for the year
    pub fn set_hsa(&mut self, year: u32, value: f64) {
        self.hsa.insert(year, value);
    }
    /// Add income to net
    pub fn deposit_income_in_net(&mut self, year: u32) {
        self.net
            .update(year, self.income.get(year).unwrap_or_default());
    }
    /// Work out how much of the year's Social Security is taxable and add it
    /// to taxable income.  Run after every account has been simulated, so the
    /// calculation sees the household's complete taxable income and the
    /// combined benefits of every SSA account.  Safe to run again after
    /// taxable income changes: the previous result is replaced, not stacked.
    pub fn settle_ssa_tax(&mut self, year: u32, settings: &Settings) {
        let benefits = self.ssa_benefit.get(year).unwrap_or_default();
        let ordinary = self.ordinary_before_ssa(year);
        let gains = self.capital_gains.get(year).unwrap_or_default().max(0_f64);
        let taxable = settings.ssa.taxable_benefit(ordinary + gains, benefits);
        self.income_taxable.insert(year, ordinary + taxable);
        self.ssa_taxable.insert(year, taxable);
    }
    /// Ordinary taxable income excluding the taxable part of Social Security
    pub fn ordinary_before_ssa(&self, year: u32) -> f64 {
        self.income_taxable.get(year).unwrap_or_default()
            - self.ssa_taxable.get(year).unwrap_or_default()
    }
    /// Record what shortfall-driven withdrawals have to cover this year.
    ///
    /// Call after every account that does not use the strategy has been
    /// simulated.  The shortfall is this year's expenses (including
    /// healthcare no HSA covered) plus the tax due on income so far, less
    /// income already received and any cash held above `buffer`.  `pool` is
    /// the combined opening balance of the accounts that will share it.
    pub fn snapshot_shortfall(&mut self, year: u32, settings: &Settings, pool: f64) {
        let outflow = self.expense.get(year).unwrap_or_default()
            + self
                .healthcare_expense
                .get(year)
                .unwrap_or_default()
                .max(0_f64)
            + self
                .education_expense
                .get(year)
                .unwrap_or_default()
                .max(0_f64)
            + self.penalty.get(year).unwrap_or_default()
            + self.payroll_tax.get(year).unwrap_or_default();
        let tax = settings.tax_with_ssa(
            year,
            self.ordinary_before_ssa(year),
            self.capital_gains.get(year).unwrap_or_default(),
            self.ssa_benefit.get(year).unwrap_or_default(),
        );
        let spare_cash = (self.net.get(year).unwrap_or_default() - settings.cash.buffer).max(0_f64);
        let shortfall = outflow + tax - self.income.get(year).unwrap_or_default() - spare_cash;
        self.shortfall.insert(year, shortfall.max(0_f64));
        self.withdrawal_pool.insert(year, pool.max(0_f64));
    }
    /// Pay income and capital gains tax for the year
    ///
    /// Taxable totals are floored at zero: deductions (negative taxable income
    /// from pretax contributions) can offset other income for the year but a
    /// negative total does not produce a refund.
    pub fn pay_income_tax_from_net(&mut self, year: u32, settings: &Settings) {
        let tax_burden = self.total_tax(year, settings);
        // log what income was after paying taxes
        self.tax_burden.insert(year, tax_burden);
        self.state_tax
            .insert(year, self.state_tax_due(year, settings));

        // take income tax payment out of net
        self.net.update(year, -tax_burden);
    }
    /// Record a withdrawal made at settlement to cover a cash shortfall: the
    /// money arrives in net as income, and the year's tax (including the
    /// taxable share of Social Security) is worked out again, with any
    /// increase paid from net.
    pub fn record_shortfall_withdrawal(
        &mut self,
        year: u32,
        amount: f64,
        taxable: bool,
        settings: &Settings,
    ) {
        self.record_shortfall_withdrawal_with_gain(year, amount, taxable, 0_f64, settings)
    }
    /// As `record_shortfall_withdrawal`, when `gain` of the amount is a
    /// realised capital gain
    pub fn record_shortfall_withdrawal_with_gain(
        &mut self,
        year: u32,
        amount: f64,
        taxable: bool,
        gain: f64,
        settings: &Settings,
    ) {
        self.income.update(year, amount);
        self.net.update(year, amount);
        if taxable {
            self.income_taxable.update(year, amount);
        }
        if gain > 0_f64 {
            self.capital_gains.update(year, gain);
        }
        if taxable || gain > 0_f64 || self.penalty.get(year).unwrap_or_default() > 0_f64 {
            self.settle_ssa_tax(year, settings);
            let tax = self.total_tax(year, settings);
            let already_paid = self.tax_burden.insert(year, tax).unwrap_or_default();
            self.state_tax
                .insert(year, self.state_tax_due(year, settings));
            self.net.update(year, already_paid - tax);
        }
    }
    /// Put the cash held at the start of the plan into its first year
    pub fn add_starting_cash(&mut self, year: u32, amount: f64) {
        self.net.update(year, amount);
    }
    /// Record the year's Social Security and Medicare tax on wages.  Call
    /// before the shortfall is worked out and the year's tax is paid.
    pub fn set_payroll_tax(&mut self, year: u32, amount: f64) {
        self.payroll_tax.insert(year, amount);
    }
    fn state_tax_due(&self, year: u32, settings: &Settings) -> f64 {
        settings.state_tax(
            self.ordinary_before_ssa(year),
            self.capital_gains.get(year).unwrap_or_default(),
        )
    }
    /// What has been contributed so far in `year` against the shared limit
    /// in `slot`
    pub fn get_limit_used(&self, year: u32, slot: u8) -> f64 {
        self.limit_used
            .get(&(year, slot))
            .copied()
            .unwrap_or_default()
    }
    /// Add a penalty charged at settlement.  Call before the withdrawal that
    /// caused it is recorded, so the tax worked out then includes it.
    pub fn add_penalty(&mut self, year: u32, amount: f64) {
        self.penalty.update(year, amount);
    }
    /// Federal and state income tax, capital-gains tax, payroll tax and
    /// penalties due on the year's totals
    fn total_tax(&self, year: u32, settings: &Settings) -> f64 {
        settings.income_tax(
            year,
            self.income_taxable.get(year).unwrap_or_default(),
            self.capital_gains.get(year).unwrap_or_default(),
        ) + self.state_tax_due(year, settings)
            + self.payroll_tax.get(year).unwrap_or_default()
            + self.penalty.get(year).unwrap_or_default()
    }
    /// Move cash out of net into a savings account (the amount is not an
    /// expense: it stays part of the household's assets)
    pub fn sweep_from_net(&mut self, year: u32, amount: f64) {
        self.swept.update(year, amount);
        self.net.update(year, -amount);
    }
    /// Pay for expenses for the year
    pub fn pay_expenses_from_net(&mut self, year: u32) {
        self.net
            .update(year, -self.expense.get(year).unwrap_or_default());
    }
    /// Remove healthcare expenses from net (these could also be covered by HSA accounts)
    pub fn pay_healthcare_expenses_from_net(&mut self, year: u32) {
        if self.healthcare_expense.get(year).unwrap_or_default() > 0_f64 {
            let outstanding = self.healthcare_expense.get(year).unwrap_or_default();
            self.net.update(year, -outstanding);
            self.healthcare_from_cash.update(year, outstanding);
            self.healthcare_expense.insert(year, 0_f64);
        }
    }

    /// Pay education costs that no college account covered
    pub fn pay_education_expenses_from_net(&mut self, year: u32) {
        let outstanding = self.education_expense.get(year).unwrap_or_default();
        if outstanding > 0_f64 {
            self.net.update(year, -outstanding);
            self.education_from_cash.update(year, outstanding);
            self.education_expense.insert(year, 0_f64);
        }
    }
    /// Record the year-end balance sheet and the net worth it implies.
    /// Call after the savings and hsa totals have been set.
    pub fn set_balance_sheet(&mut self, year: u32, college: f64, debt: f64, home_value: f64) {
        self.college.insert(year, college);
        self.debt.insert(year, debt);
        self.home_value.insert(year, home_value);
        let net_worth = self.net.get(year).unwrap_or_default()
            + self.saving.get(year).unwrap_or_default()
            + self.hsa.get(year).unwrap_or_default()
            + college
            + home_value
            - debt;
        self.net_worth.insert(year, net_worth);
    }
    /// Headline results: does the money last, and what is left
    pub fn summary(&self) -> PlanSummary {
        let mut summary = PlanSummary {
            first_negative_cash_year: self
                .net
                .iter()
                .find(|(_, cash)| *cash < -0.5)
                .map(|(year, _)| year),
            lifetime_tax: self.tax_burden.values().iter().sum(),
            lifetime_income: self.income.values().iter().sum(),
            ..Default::default()
        };
        let mut had_savings = false;
        for (year, saving) in self.saving.iter() {
            if saving > summary.peak_savings {
                summary.peak_savings = saving;
                summary.peak_savings_year = year;
            }
            if saving > 0.5 {
                had_savings = true;
            } else if had_savings && summary.savings_depleted_year.is_none() {
                summary.savings_depleted_year = Some(year);
            }
        }
        if let Some(year) = self.years().last().copied() {
            summary.end_year = year;
            summary.end_cash = self.net.get(year).unwrap_or_default();
            summary.end_savings = self.saving.get(year).unwrap_or_default();
            summary.end_net_worth = self.net_worth.get(year).unwrap_or_default();
        }
        summary
    }
    /// The year-by-year totals as CSV text, one row per simulated year
    pub fn to_csv(&self) -> String {
        self.to_csv_with(|_, value| value)
    }
    /// The year-by-year totals as CSV text with every amount passed through
    /// `convert(year, amount)`, e.g. to take inflation out
    pub fn to_csv_with(&self, convert: impl Fn(u32, f64) -> f64) -> String {
        let columns: [(&str, &Table); 21] = [
            ("income", &self.income),
            ("earned_income", &self.earned_income),
            ("social_security", &self.ssa_benefit),
            ("social_security_taxable", &self.ssa_taxable),
            ("taxable_income", &self.income_taxable),
            ("capital_gains", &self.capital_gains),
            ("tax", &self.tax_burden),
            ("payroll_tax", &self.payroll_tax),
            ("state_tax", &self.state_tax),
            ("penalties", &self.penalty),
            ("expenses", &self.expense),
            ("healthcare", &self.healthcare_expense_total),
            ("education", &self.education_expense_total),
            ("cost_of_living", &self.col),
            ("cash", &self.net),
            ("savings", &self.saving),
            ("hsa", &self.hsa),
            ("college", &self.college),
            ("home_value", &self.home_value),
            ("debt", &self.debt),
            ("net_worth", &self.net_worth),
        ];
        let mut out = String::from("year");
        for (name, _) in &columns {
            out.push(',');
            out.push_str(name);
        }
        out.push('\n');
        for year in self.years() {
            out.push_str(&year.to_string());
            for (_, table) in &columns {
                let value = convert(year, table.get(year).unwrap_or_default());
                out.push_str(&format!(",{:.2}", value));
            }
            out.push('\n');
        }
        out
    }
    /// Get the outstanding (not yet covered) education expense for the year
    pub fn get_education_expense(&self, year: u32) -> f64 {
        self.education_expense.get(year).unwrap_or_default()
    }

    /// Get the cost of living for the specified year
    ///
    /// If the year is not found then zero is returned
    pub fn get_col(&self, year: u32) -> f64 {
        self.col.get(year).unwrap_or_default()
    }
    /// Get the income for the specified year
    ///
    /// If the year is not found then zero is returned
    pub fn get_income(&self, year: u32) -> f64 {
        self.income.get(year).unwrap_or_default()
    }
    /// Get the earned (wage) income for the specified year
    ///
    /// If the year is not found then zero is returned
    pub fn get_earned_income(&self, year: u32) -> f64 {
        self.earned_income.get(year).unwrap_or_default()
    }
    /// Get the savings total for the specified year
    ///
    /// If the year is not found then zero is returned
    pub fn get_saving(&self, year: u32) -> f64 {
        self.saving.get(year).unwrap_or_default()
    }
    /// After-tax cash that shortfall-driven withdrawals must cover this year
    pub fn get_shortfall(&self, year: u32) -> f64 {
        self.shortfall.get(year).unwrap_or_default()
    }
    /// Combined opening balance of the accounts sharing this year's shortfall
    pub fn get_withdrawal_pool(&self, year: u32) -> f64 {
        self.withdrawal_pool.get(year).unwrap_or_default()
    }
    /// Get the outstanding (not yet covered) healthcare_expense for the specified year
    ///
    /// If the year is not found then zero is returned
    pub fn get_healthcare_expense(&self, year: u32) -> f64 {
        self.healthcare_expense.get(year).unwrap_or_default()
    }
    /// Get the gross healthcare expense for the specified year, before any
    /// HSA coverage
    ///
    /// If the year is not found then zero is returned
    pub fn get_healthcare_expense_total(&self, year: u32) -> f64 {
        self.healthcare_expense_total.get(year).unwrap_or_default()
    }
    /// Return a sorted list of keys (years)
    ///
    /// There should not be a way for the elements of self to contain
    /// different key sets so we just pull the keys from net.
    pub fn years(&self) -> Vec<u32> {
        self.net.years()
    }
    /// Check if this year already exists
    pub fn contains_year(&self, year: u32) -> bool {
        self.net.0.contains_key(&year)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;

    #[test]
    fn net_rolls_forward_including_debt() {
        // Regression test for A1 at the totals level.
        let mut totals = YearlyTotals::new();
        totals.add_year(2020, true).unwrap();
        totals.net.insert(2020, -500.0);
        totals.add_year(2021, true).unwrap();
        assert_eq!(totals.net.get(2021), Some(-500.0));
    }

    #[test]
    fn negative_taxable_income_is_not_a_refund() {
        // Regression test for B5: deductions floor at zero total tax.
        let mut totals = YearlyTotals::new();
        totals.add_year(2020, true).unwrap();
        totals.update(
            2020,
            YearlyImpact {
                income_taxable: -5000.0,
                ..Default::default()
            },
        );
        totals.pay_income_tax_from_net(2020, &test_settings_values());
        assert_eq!(totals.tax_burden.get(2020), Some(0.0));
        assert_eq!(totals.net.get(2020), Some(0.0));
    }

    #[test]
    fn capital_gains_taxed_at_capital_gains_rate() {
        // Regression test for B4: capital gains use their own rate.
        let mut totals = YearlyTotals::new();
        totals.add_year(2020, true).unwrap();
        totals.update(
            2020,
            YearlyImpact {
                income_taxable: 1000.0,
                capital_gains: 2000.0,
                ..Default::default()
            },
        );
        totals.pay_income_tax_from_net(2020, &test_settings_values());
        // 1000 * 20% + 2000 * 10% = 400
        assert_eq!(totals.tax_burden.get(2020), Some(400.0));
    }

    fn year_with(impacts: &[YearlyImpact]) -> YearlyTotals {
        let mut totals = YearlyTotals::new();
        totals.add_year(2020, true).unwrap();
        for impact in impacts {
            totals.update(2020, *impact);
        }
        totals
    }

    #[test]
    fn summary_reports_whether_the_money_lasts() {
        let mut totals = YearlyTotals::new();
        for (year, cash, saving, tax) in [
            (2020, 1000.0, 50000.0, 100.0),
            (2021, 500.0, 20000.0, 200.0),
            (2022, 0.0, 0.0, 300.0),
            (2023, -4000.0, 0.0, 0.0),
        ] {
            totals.add_year(year, false).unwrap();
            totals.net.insert(year, cash);
            totals.set_saving(year, saving);
            totals.tax_burden.insert(year, tax);
            totals.set_balance_sheet(year, 0.0, 1000.0, 0.0);
        }
        let summary = totals.summary();
        assert_eq!(summary.first_negative_cash_year, Some(2023));
        assert_eq!(summary.savings_depleted_year, Some(2022));
        assert!(!summary.is_funded());
        assert_eq!(summary.end_year, 2023);
        assert_eq!(summary.end_cash, -4000.0);
        assert_eq!(summary.end_net_worth, -5000.0);
        assert_eq!(summary.peak_savings, 50000.0);
        assert_eq!(summary.peak_savings_year, 2020);
        assert_eq!(summary.lifetime_tax, 600.0);
    }

    #[test]
    fn csv_has_a_header_and_a_row_per_year() {
        let mut totals = year_with(&[YearlyImpact {
            income: 1234.5,
            ..Default::default()
        }]);
        totals.add_year(2021, true).unwrap();
        let csv = totals.to_csv();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("year,income,earned_income,"));
        assert!(lines[0].ends_with(",net_worth"));
        assert!(lines[1].starts_with("2020,1234.50,"));
        assert_eq!(lines[1].split(',').count(), lines[0].split(',').count());
    }

    #[test]
    fn penalties_are_part_of_the_tax_bill() {
        let mut totals = year_with(&[YearlyImpact {
            income_taxable: 1000.0,
            penalty: 50.0,
            ..Default::default()
        }]);
        totals.pay_income_tax_from_net(2020, &test_settings_values());
        // 20% of 1000 plus the 50 penalty
        assert_eq!(totals.tax_burden.get(2020), Some(250.0));
    }

    #[test]
    fn ssa_tax_is_settled_once_for_the_household() {
        // Two benefits of 24k and 12k with 30k of wages (test breakpoints
        // 30k/40k, tiers 50%/80%): provisional = 30000 + 18000 = 48000
        // taxable = min(80% * 8000 + min(5000, 18000), 80% * 36000) = 11400
        let mut totals = year_with(&[
            YearlyImpact {
                income: 30000.0,
                income_taxable: 30000.0,
                ..Default::default()
            },
            YearlyImpact {
                income: 24000.0,
                ssa_benefit: 24000.0,
                ..Default::default()
            },
            YearlyImpact {
                income: 12000.0,
                ssa_benefit: 12000.0,
                ..Default::default()
            },
        ]);
        totals.settle_ssa_tax(2020, &test_settings_values());
        assert_eq!(totals.ssa_taxable.get(2020), Some(11400.0));
        assert_eq!(totals.income_taxable.get(2020), Some(41400.0));
    }

    #[test]
    fn ssa_tax_ignores_untaxed_income_and_counts_gains() {
        // 60k of untaxed (Roth / principal) withdrawals do not make a 10k
        // benefit taxable ...
        let mut totals = year_with(&[
            YearlyImpact {
                income: 60000.0,
                ..Default::default()
            },
            YearlyImpact {
                income: 10000.0,
                ssa_benefit: 10000.0,
                ..Default::default()
            },
        ]);
        totals.settle_ssa_tax(2020, &test_settings_values());
        assert_eq!(totals.ssa_taxable.get(2020), Some(0.0));

        // ... but 60k of realised gains does, with no withdrawal at all
        let mut totals = year_with(&[
            YearlyImpact {
                capital_gains: 60000.0,
                ..Default::default()
            },
            YearlyImpact {
                income: 10000.0,
                ssa_benefit: 10000.0,
                ..Default::default()
            },
        ]);
        totals.settle_ssa_tax(2020, &test_settings_values());
        assert_eq!(totals.ssa_taxable.get(2020), Some(8000.0));
    }

    #[test]
    fn shortfall_nets_income_tax_and_spare_cash() {
        // 60k of expenses against 30k of wages taxed at 20%:
        // shortfall = 60000 + 6000 tax - 30000 income = 36000
        let impacts = [
            YearlyImpact {
                income: 30000.0,
                income_taxable: 30000.0,
                ..Default::default()
            },
            YearlyImpact {
                expense: 60000.0,
                ..Default::default()
            },
        ];
        let mut totals = year_with(&impacts);
        totals.snapshot_shortfall(2020, &test_settings_values(), 500000.0);
        assert_eq!(totals.get_shortfall(2020), 36000.0);
        assert_eq!(totals.get_withdrawal_pool(2020), 500000.0);

        // cash already on hand is spent first
        let mut totals = year_with(&impacts);
        totals.net.insert(2020, 10000.0);
        totals.snapshot_shortfall(2020, &test_settings_values(), 500000.0);
        assert_eq!(totals.get_shortfall(2020), 26000.0);

        // a surplus year has no shortfall
        let mut totals = year_with(&impacts[..1]);
        totals.snapshot_shortfall(2020, &test_settings_values(), 500000.0);
        assert_eq!(totals.get_shortfall(2020), 0.0);
    }
}
