//! User input withdrawal and tax status values

use serde::{Deserialize, Serialize};

use super::{Settings, fixed_with_inflation};
#[cfg(test)]
use crate::simulation::YearlyImpact;
use crate::simulation::{Table, YearRange, YearlyTotals};

/// used to populate account dropdown for withdrawal type selection
#[derive(Debug, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum WithdrawalOptions {
    /// fixed dollar amount
    Fixed,
    /// fixed dollar amount compensated for inflation from year start (ie dollar amount is in current dollars)
    FixedWithInflation,
    /// spread the balance over the years remaining: each year withdraws
    /// balance / years left, so the account is empty at endOut
    EndAtZero,
    /// cover the year's cash shortfall, shared between the accounts using
    /// this strategy in proportion to their opening balances
    /// (the data-file name predates the shortfall calculation)
    ColFracOfSavings,
    /// pay the year's outstanding education expenses (college accounts only)
    EducationExpenses,
    /// Withdrawals are manually calculated or are none
    Other,
}

impl WithdrawalOptions {
    /// The withdrawal amount for the year, capped by the account balance for
    /// that year (so the account can not become overdrawn).
    ///
    /// `opening_balance` is the account's balance at the start of the year,
    /// before this year's earnings and contributions.
    #[allow(clippy::too_many_arguments)]
    pub fn value(
        &self,
        withdrawal_value: f64,
        year: u32,
        settings: &Settings,
        year_out: Option<YearRange>,
        value_table: &Table,
        totals: &YearlyTotals,
        tax_status: TaxStatus,
        opening_balance: f64,
    ) -> f64 {
        let output = match self {
            // education withdrawals are worked out by the college account itself
            WithdrawalOptions::Other | WithdrawalOptions::EducationExpenses => 0_f64,
            WithdrawalOptions::Fixed => withdrawal_value,
            WithdrawalOptions::FixedWithInflation => {
                fixed_with_inflation(withdrawal_value, year, settings)
            }
            WithdrawalOptions::EndAtZero => match year_out {
                // withdraw the fraction of the account balance that empties it by end_out
                Some(range) if year <= range.end => {
                    let account_value = value_table.get(year).unwrap_or_default();
                    account_value / (range.end - year + 1) as f64
                }
                _ => 0_f64,
            },
            WithdrawalOptions::ColFracOfSavings => {
                // The runner records the year's shortfall (expenses and tax
                // not covered by income or spare cash) and the pool of
                // balances sharing it before any of these accounts runs.
                let pool = totals.get_withdrawal_pool(year);
                if pool > 0_f64 && opening_balance > 0_f64 {
                    let share = totals.get_shortfall(year) * (opening_balance / pool).min(1_f64);
                    match tax_status {
                        // withdraw extra to cover the tax the withdrawal causes
                        TaxStatus::ContributePretaxTaxedWhenUsed => settings.gross_up(
                            year,
                            totals.ordinary_before_ssa(year),
                            totals.capital_gains.get(year).unwrap_or_default(),
                            totals.ssa_benefit.get(year).unwrap_or_default(),
                            share,
                        ),
                        _ => share,
                    }
                } else {
                    0_f64
                }
            }
        };

        // cap the withdrawal at the account balance so the account can not go negative
        let account_value = value_table.get(year).unwrap_or_default();
        output.min(account_value)
    }
}

/// used to populate account dropdown for tax status selection
// variant names are stable identifiers in the user data file format
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TaxStatus {
    /// Paid with taxed income, earnings are not taxed, withdrawals are not taxed
    ///
    /// Contributions count as an expense (will be subtracted from net for the year).
    /// Contributions do not impact taxable income (as they are made with dollars that have already been taxed).
    /// Withdrawals count as income but do not to taxable income.
    /// aka 0
    /// contribute_taxed_earnings_untaxed_when_used
    ContributeTaxedEarningsUntaxedWhenUsed,
    /// Paid with taxed income, earnings are taxed in year earned as capital gains, withdrawals are not taxed (tax free as long as used for intended purpose)
    ///
    /// Contributions count as an expense (will be subtracted from net for the year).
    /// Contributions do not impact taxable income (as they are made with dollars that have already been taxed).
    /// Withdrawals count as income but do not to taxable income.
    /// aka 1
    ContributeTaxedEarningsTaxed,
    /// Paid with taxed income, earnings are taxed in year earned as ordinary
    /// income (bank interest, bond coupons), withdrawals are not taxed
    ContributeTaxedEarningsTaxedAsIncome,
    /// Paid with taxed income; nothing is taxed while the money grows, and
    /// the growth in each withdrawal is taxed as a capital gain when it is
    /// taken out (a brokerage account that is bought and held).  Savings
    /// accounts only: they keep track of what was paid in.
    ContributeTaxedGainsTaxedWhenSold,
    /// Paid with pretax income and taxed in year of use as income
    ///
    /// Contributions count as an expense (will be subtracted from net for the year).
    /// Contributions reduce taxable income (they are a deduction).
    /// Withdrawals count as income and add to taxable income.
    /// aka 3
    /// contribute_pretax_taxed_when_used
    ContributePretaxTaxedWhenUsed,
    /// Paid with pretax income and not taxed as income (use with HSA)
    ///
    /// Contributions count as an expense (will be subtracted from net for the year).
    /// Contributions reduce taxable income (they are a deduction).
    /// Withdrawals count as income but do not add to taxable income.
    /// aka 4
    /// contribute_pretax_untaxed_when_used
    ContributePretaxUntaxedWhenUsed,
}

#[cfg(test)]
mod tests {
    use super::super::test_fixtures::test_settings_values;
    use super::*;
    use float_cmp::assert_approx_eq;

    fn value_table(entries: &[(u32, f64)]) -> Table {
        Table(entries.iter().copied().collect())
    }

    #[test]
    fn withdrawal_fixed() {
        let settings = test_settings_values();
        let table = value_table(&[(2010, 10000.0)]);
        let totals = YearlyTotals::new();
        assert_approx_eq!(
            f64,
            WithdrawalOptions::Fixed.value(
                500_f64,
                2010,
                &settings,
                None,
                &table,
                &totals,
                TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed,
                10000_f64
            ),
            500_f64
        );
        // capped by an empty balance
        let empty = value_table(&[(2010, 0.0)]);
        assert_approx_eq!(
            f64,
            WithdrawalOptions::Fixed.value(
                500_f64,
                2010,
                &settings,
                None,
                &empty,
                &totals,
                TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed,
                10000_f64
            ),
            0_f64
        );
    }

    #[test]
    fn withdrawal_fixed_with_inflation() {
        let settings = test_settings_values();
        let table = value_table(&[(2010, 10000.0)]);
        let totals = YearlyTotals::new();
        // 500 * 1.05^10
        assert_approx_eq!(
            f64,
            WithdrawalOptions::FixedWithInflation.value(
                500_f64,
                2010,
                &settings,
                None,
                &table,
                &totals,
                TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed,
                10000_f64
            ),
            814.447,
            epsilon = 0.001
        );
    }

    #[test]
    fn withdrawal_end_at_zero() {
        let settings = test_settings_values();
        let table = value_table(&[(2010, 10000.0)]);
        let totals = YearlyTotals::new();
        let range = Some(YearRange {
            start: 2010,
            end: 2014,
        });
        // 10000 over 5 remaining years
        assert_approx_eq!(
            f64,
            WithdrawalOptions::EndAtZero.value(
                0_f64,
                2010,
                &settings,
                range,
                &table,
                &totals,
                TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed,
                10000_f64
            ),
            2000_f64
        );
    }

    /// Totals for a year with a recorded shortfall and withdrawal pool
    fn shortfall_totals(shortfall: f64, pool: f64) -> YearlyTotals {
        let mut totals = YearlyTotals::new();
        totals.add_year(2010, false).unwrap();
        totals.update(
            2010,
            YearlyImpact {
                expense: shortfall,
                ..Default::default()
            },
        );
        totals.snapshot_shortfall(2010, &test_settings_values(), pool);
        totals
    }

    fn shortfall_withdrawal(
        table: &Table,
        totals: &YearlyTotals,
        tax_status: TaxStatus,
        opening_balance: f64,
    ) -> f64 {
        WithdrawalOptions::ColFracOfSavings.value(
            0_f64,
            2010,
            &test_settings_values(),
            None,
            table,
            totals,
            tax_status,
            opening_balance,
        )
    }

    #[test]
    fn withdrawal_covers_share_of_shortfall() {
        let table = value_table(&[(2010, 10000.0)]);
        // this account holds half of the pool sharing a 1000 shortfall
        let totals = shortfall_totals(1000.0, 20000.0);
        assert_approx_eq!(
            f64,
            shortfall_withdrawal(
                &table,
                &totals,
                TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed,
                10000.0
            ),
            500_f64
        );
        // grossed up for 20% income tax: 500 / 0.8 = 625
        assert_approx_eq!(
            f64,
            shortfall_withdrawal(
                &table,
                &totals,
                TaxStatus::ContributePretaxTaxedWhenUsed,
                10000.0
            ),
            625_f64,
            epsilon = 0.01
        );
    }

    #[test]
    fn withdrawal_is_zero_without_a_shortfall_or_pool() {
        let table = value_table(&[(2010, 10000.0)]);
        let roth = TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed;
        // income covers everything
        let totals = shortfall_totals(0.0, 20000.0);
        assert_approx_eq!(
            f64,
            shortfall_withdrawal(&table, &totals, roth, 10000.0),
            0_f64
        );
        // no pool recorded (the runner never snapshotted this year)
        let totals = YearlyTotals::new();
        assert_approx_eq!(
            f64,
            shortfall_withdrawal(&table, &totals, roth, 10000.0),
            0_f64
        );
    }

    #[test]
    fn withdrawal_for_shortfall_is_capped_at_the_balance() {
        let table = value_table(&[(2010, 300.0)]);
        let totals = shortfall_totals(1000.0, 300.0);
        assert_approx_eq!(
            f64,
            shortfall_withdrawal(
                &table,
                &totals,
                TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed,
                300.0
            ),
            300_f64
        );
    }

    #[test]
    fn withdrawal_other() {
        let settings = test_settings_values();
        let table = value_table(&[(2010, 10000.0)]);
        let totals = YearlyTotals::new();
        assert_approx_eq!(
            f64,
            WithdrawalOptions::Other.value(
                500_f64,
                2010,
                &settings,
                None,
                &table,
                &totals,
                TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed,
                10000_f64
            ),
            0_f64
        );
    }
}
