//! Generic loan

use serde::{Deserialize, Serialize};

use super::*;
use crate::simulation::amortize_year;

/// Loan payments are modelled as monthly instalments
const LOAN_PERIODS_PER_YEAR: u32 = 12;

/// Generic loan
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loan {
    /// String describing this account
    name: String,
    /// Table of outstanding loan balance
    table: Table,
    /// Calendar year when payments to this account start
    start_out: YearInput,
    /// Calendar year when payments to this account stop
    end_out: YearInput,
    /// Determines how to interpret payment_value
    payment_type: PaymentOptions,
    /// How much money should be payed each year (either as a percentage or a fixed dollar amount) [in today's dollars]
    payment_value: f64,
    /// Interest rate on borrowed money, as an APR charged monthly
    rate: PercentInput,
    /// General information to store with this account
    notes: Option<String>,
    // The following items are used when running the program and are not stored with the user data
    /// Tables used to store simulation results
    #[serde(skip)]
    analysis: LoanTables,
    /// Calculated date values as a year based on input values
    #[serde(skip)]
    dates: Dates,
}

impl Account for Loan {
    fn type_id(&self) -> AccountType {
        AccountType::Loan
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
        require_non_negative(self.payment_value, "payment value")?;
        require_rate_above_neg_100(self.rate.value(settings), "interest rate")?;
        self.table.validate_non_negative()?;
        warn_if_stale(&self.table, &self.name, settings);

        self.analysis = LoanTables::new(
            &self.table,
            &Table::default(),
            &Table::default(),
            &Table::default(),
            &Table::default(),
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
    fn get_range_in(
        &self,
        _settings: &Settings,
        _linked_dates: Option<Dates>,
    ) -> Option<YearRange> {
        None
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
    fn simulate(
        &mut self,
        year: u32,
        _totals: &YearlyTotals,
        settings: &Settings,
        _linked_value: Option<f64>,
    ) -> Result<YearlyImpact, Error> {
        let year_out = self.dates.require_out()?;
        let mut result = WorkingValues::default();

        // Skip add_year for pre-seeded years; the table value is the starting balance
        if self.analysis.value.get(year).is_none() {
            self.analysis.add_year(year, true)?;
        }

        if self.analysis.value.get(year).unwrap() < 0_f64 {
            return Err(Error::internal("loan account value is negative"));
        }

        // Payments are made monthly: each month charges a twelfth of the APR
        // on what is still owed and then applies a twelfth of the yearly
        // payment.  Outside the payment window interest simply accrues.
        let opening_balance = self.analysis.value.get(year).unwrap();
        let scheduled = if year_out.contains(year) {
            self.payment_type.value(self.payment_value, year, settings)
        } else {
            0_f64
        };
        let amortized = amortize_year(
            opening_balance,
            self.rate.value(settings),
            LOAN_PERIODS_PER_YEAR,
            scheduled,
        );
        result.interest = amortized.interest;
        result.payment = amortized.paid;

        self.analysis.interest.update(year, result.interest);
        self.analysis.payments.update(year, result.payment);
        self.analysis.value.insert(year, amortized.balance);

        // Surface debt that is not actually being retired — otherwise the
        // balance grows (or lingers past the payment window) silently
        let balance = self.analysis.value.get(year).unwrap();
        if year_out.contains(year) && result.payment > 0_f64 && result.interest > result.payment {
            log::warn!(
                "loan '{}': the payment does not cover the interest — the balance is growing (negative amortization)",
                self.name
            );
        }
        if year == year_out.end && balance > 0.01 {
            log::warn!(
                "loan '{}': payments end in {} with ${:.0} still outstanding — increase the payment or extend the end year",
                self.name,
                year,
                balance
            );
        }

        Ok(YearlyImpact {
            expense: result.payment,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_account(payment_type: PaymentOptions, payment_value: f64, rate: f64) -> Loan {
        Loan {
            name: "Loan".into(),
            table: Table([(2000, 1000.0)].into_iter().collect()),
            start_out: YearInput::ConstantInt(2000),
            end_out: YearInput::ConstantInt(2030),
            payment_type,
            payment_value,
            rate: PercentInput::ConstantFloat(rate),
            notes: None,
            analysis: LoanTables::default(),
            dates: Dates::default(),
        }
    }

    #[test]
    fn loan_amortizes_monthly_and_stops_paying_at_zero() {
        // 1000 at 12% APR paying 600 a year (50 a month).  Month by month:
        // year 1 ends at 492.70 (not the 520 a year-end payment would leave),
        // and the loan is gone during year 2.
        let mut account = test_account(PaymentOptions::Fixed, 600.0, 12.0);
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();

        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 600.0);
        assert_approx_eq!(
            f64,
            account.get_value(2000).unwrap(),
            492.70,
            epsilon = 0.01
        );

        // payoff year: only what is still owed (plus its interest) is paid
        let impact = account.simulate(2001, &totals, &settings, None).unwrap();
        assert!(
            impact.expense > 492.70 && impact.expense < 530.0,
            "{}",
            impact.expense
        );
        assert_approx_eq!(f64, account.get_value(2001).unwrap(), 0.0);

        // nothing left to pay
        let impact = account.simulate(2002, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 0.0);
    }

    #[test]
    fn five_year_car_loan_pays_off_in_five_years() {
        // 20,000 at 6% over 60 months has a payment of 386.66
        let mut account = test_account(PaymentOptions::Fixed, 386.66 * 12.0, 6.0);
        account.table = Table([(2000, 20000.0)].into_iter().collect());
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        for year in 2000..=2003 {
            account.simulate(year, &totals, &settings, None).unwrap();
        }
        assert!(account.get_value(2003).unwrap() > 4000.0);
        account.simulate(2004, &totals, &settings, None).unwrap();
        assert!(account.get_value(2004).unwrap() < 1.0);
    }

    #[test]
    fn loan_inflation_adjusted_payment_grows() {
        // FixedWithInflation payments grow with the inflation setting (5%).
        let mut account = test_account(PaymentOptions::FixedWithInflation, 100.0, 0.0);
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();

        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 100.0);
        let impact = account.simulate(2001, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 105.0);
        let impact = account.simulate(2002, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 110.25, epsilon = 0.001);
    }
}
