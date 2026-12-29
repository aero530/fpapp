//! Loan type specifically tailored for mortgages

use serde::{Deserialize, Serialize};

use super::*;
use crate::inputs::fixed_with_inflation;
use crate::simulation::amortize_year;

fn default_true() -> bool {
    true
}

fn default_appreciation() -> PercentInput {
    PercentInput::ConstantFloat(0_f64)
}

fn default_selling_costs() -> f64 {
    6_f64
}

/// Loan type specifically tailored for mortgages
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mortgage {
    /// String describing this account
    name: String,
    /// Table of outstanding mortgage balance
    table: Table,
    /// Calendar year when payments to this account start
    start_out: YearInput,
    /// Calendar year when payments to this account stop
    end_out: YearInput,
    /// Determines how to interpret payment_value
    payment_type: PaymentOptions,
    /// How much money should be payed each year (either as a percentage or a fixed dollar amount) [in today's dollars]
    payment_value: f64,
    /// Interest rate on borrowed money. This is an APR this is then compounded based on the compound time setting.  Used for LOAN and MORTGAGE account types.
    rate: PercentInput,
    /// Number of times per year that interest is compounded. (1=yearly, 12=monthly)
    compound_time: f64,
    /// Mortgage insurance payment expressed as a yearly fixed number [in today's dollars]
    mortgage_insurance: f64,
    /// Loan to Value amount when mortgage insurance is no longer pulled from payment.  Since monthly payment does not change over time, after the insurance is done there is more money going to the principal each payment
    ltv_limit: f64,
    /// Amount of money going into escrow every year to pay for property tax
    /// and homeowner's insurance [in today's dollars].  The yearly payment is
    /// assumed to include this amount; the cost itself rises with inflation.
    escrow_value: f64,
    /// Keep paying property tax and insurance once the mortgage is paid off
    /// (they are owed for as long as the home is owned).  Defaults to true.
    #[serde(default = "default_true")]
    escrow_after_payoff: bool,
    /// Current value of the home.  This is used to compute loan to value [in today's dollars]
    home_value: f64,
    /// Yearly change in the home's value as a percent
    #[serde(default = "default_appreciation")]
    home_appreciation: PercentInput,
    /// Cash paid toward the home in the year the mortgage starts [in
    /// today's dollars].  Zero for a home already owned.
    #[serde(default)]
    down_payment: f64,
    /// Closing costs paid in the year the mortgage starts [in today's dollars]
    #[serde(default)]
    closing_costs: f64,
    /// Year the home is sold: the mortgage is paid off from the proceeds,
    /// the rest goes to cash, and property costs stop.  None keeps the home.
    #[serde(default)]
    sale_year: Option<YearInput>,
    /// Cost of selling as a percent of the sale price (agents, fees)
    #[serde(default = "default_selling_costs")]
    selling_costs: f64,
    /// What the home cost, with improvements, in the dollars paid: the
    /// basis for the gain when it is sold.  None uses the home's value in
    /// the year the mortgage starts (for a home bought during the plan) or
    /// at year_start (for one already owned).
    #[serde(default)]
    purchase_price: Option<f64>,
    /// General information to store with this account
    notes: Option<String>,
    // The following items are used when running the program and are not stored with the user data
    /// Tables used to store simulation results
    #[serde(skip)]
    analysis: LoanTables,
    /// The sale year, resolved
    #[serde(skip)]
    sold_in: Option<u32>,
    /// Calculated date values as a year based on input values
    #[serde(skip)]
    dates: Dates,
}

impl Mortgage {
    /// The home's value in `year`, grown from year_start at the configured rate
    fn home_value_in(&self, year: u32, settings: &Settings) -> f64 {
        let years = year.saturating_sub(settings.year_start()) as f64;
        self.home_value
            * f64::powf(
                1_f64 + self.home_appreciation.value(settings) / 100_f64,
                years,
            )
    }
    /// Instalments per year: the compounding frequency, as a whole number
    fn periods(&self) -> u32 {
        (self.compound_time.round() as u32).clamp(1, 366)
    }
}

impl Account for Mortgage {
    fn type_id(&self) -> AccountType {
        AccountType::Mortgage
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
        // Fail fast on inputs that would otherwise produce NaN in the interest math
        // (the runner adds the account name as context)
        if self.compound_time <= 0_f64 {
            return Err(Error::config(format!(
                "compound_time must be greater than zero (got {})",
                self.compound_time
            )));
        }
        require_non_negative(self.payment_value, "payment value")?;
        require_non_negative(self.mortgage_insurance, "mortgage insurance")?;
        require_non_negative(self.escrow_value, "escrow value")?;
        require_non_negative(self.home_value, "home value")?;
        require_non_negative(self.ltv_limit, "LTV limit")?;
        require_non_negative(self.down_payment, "down payment")?;
        require_non_negative(self.closing_costs, "closing costs")?;
        if !(0.0..=100.0).contains(&self.selling_costs) {
            return Err(Error::config(format!(
                "selling costs must be between 0 and 100 percent (got {})",
                self.selling_costs
            )));
        }
        self.sold_in = self
            .sale_year
            .as_ref()
            .map(|year| year.value(settings, linked_dates, YearEvalType::EndOut));
        require_rate_above_neg_100(self.rate.value(settings), "interest rate")?;
        require_rate_above_neg_100(self.home_appreciation.value(settings), "home appreciation")?;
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
        self.analysis.get_mortgage_plot_data()
    }
    fn home_value(&self, year: u32, settings: &Settings) -> Option<f64> {
        // the home counts from the year the mortgage starts, and stays an
        // asset after the mortgage is paid off
        let owned_from = self.dates.year_out?.start;
        let sold = self.sold_in.is_some_and(|sold_in| year >= sold_in);
        (year >= owned_from && !sold && self.home_value > 0_f64)
            .then(|| self.home_value_in(year, settings))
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
            return Err(Error::internal("mortgage account value is negative"));
        }

        let opening_balance = self.analysis.value.get(year).unwrap();

        // Sold: the proceeds pay the selling costs and what is still owed,
        // and the rest arrives as cash.  Nothing is paid from then on.  The
        // gain over what the home cost, beyond the amount the law leaves
        // out for a main home, is a capital gain.
        if let Some(sold_in) = self.sold_in
            && year >= sold_in
        {
            let selling = year == sold_in && year >= year_out.start;
            let after_costs =
                self.home_value_in(year, settings) * (1_f64 - self.selling_costs / 100_f64);
            let proceeds = if selling {
                after_costs - opening_balance
            } else {
                0_f64
            };
            let taxable_gain = if selling {
                let paid = self.purchase_price.filter(|price| *price > 0_f64);
                let basis = paid.unwrap_or_else(|| {
                    self.home_value_in(year_out.start.max(settings.year_start()), settings)
                });
                (after_costs - basis - settings.home_sale_exclusion(year)).max(0_f64)
            } else {
                0_f64
            };
            self.analysis.interest.update(year, 0_f64);
            self.analysis.insurance.update(year, 0_f64);
            self.analysis.escrow.update(year, 0_f64);
            self.analysis
                .payments
                .update(year, opening_balance.max(0_f64));
            self.analysis.value.insert(year, 0_f64);
            return Ok(YearlyImpact {
                income: proceeds.max(0_f64),
                expense: (-proceeds).max(0_f64),
                capital_gains: taxable_gain,
                ..Default::default()
            });
        }

        // Buying: the down payment and closing costs leave cash in the year
        // the mortgage starts
        let purchase_costs = if year == year_out.start {
            fixed_with_inflation(self.down_payment + self.closing_costs, year, settings)
        } else {
            0_f64
        };
        let paying = year_out.contains(year) && opening_balance > 0_f64;

        // Property tax and insurance rise with inflation.  They are owed
        // while the mortgage is being paid and, unless turned off, for as
        // long as the home is owned afterwards.
        let escrow_now = fixed_with_inflation(self.escrow_value, year, settings);
        let escrow_due = paying || (self.escrow_after_payoff && year >= year_out.start);
        let escrow_payment = if escrow_due { escrow_now } else { 0_f64 };

        // Mortgage insurance applies while the loan-to-value ratio is above
        // the configured limit.  A home value of zero means LTV can't be
        // computed; treat it as no insurance rather than dividing by zero.
        let home_value = self.home_value_in(year, settings);
        let insurance_payment = if paying
            && home_value > 0_f64
            && opening_balance / home_value * 100_f64 > self.ltv_limit
        {
            self.mortgage_insurance
        } else {
            0_f64
        };

        // The scheduled payment covers insurance and escrow (at today's
        // level) first; the rest pays principal and interest in instalments.
        // Interest accrues regardless of the payment window.
        let principal_and_interest = if paying {
            let scheduled = self.payment_type.value(self.payment_value, year, settings);
            // A fixed payment covers escrow at today's level, and the rise
            // in escrow is paid on top.  A payment that rises with inflation
            // already includes that rise, so this year's escrow comes out.
            let escrow_in_payment = match self.payment_type {
                PaymentOptions::FixedWithInflation => escrow_now,
                _ => self.escrow_value,
            };
            (scheduled - insurance_payment - escrow_in_payment).max(0_f64)
        } else {
            0_f64
        };
        let amortized = amortize_year(
            opening_balance,
            self.rate.value(settings),
            self.periods(),
            principal_and_interest,
        );
        result.interest = amortized.interest;
        // What is actually paid: in the payoff year only the remaining
        // balance, and any rise in escrow since year_start on top
        result.payment = amortized.paid + insurance_payment + escrow_payment;

        self.analysis.interest.update(year, result.interest);
        self.analysis.insurance.update(year, insurance_payment);
        self.analysis.escrow.update(year, escrow_payment);
        self.analysis.payments.update(year, result.payment);
        self.analysis.value.insert(year, amortized.balance);

        // Surface a payment that cannot keep up with the interest —
        // otherwise the balance grows silently
        if paying && amortized.balance > opening_balance {
            log::warn!(
                "mortgage '{}': the payment left after insurance and escrow does not cover the interest — the balance is growing (negative amortization)",
                self.name
            );
        }

        // Surface debt that outlives its payment window
        let end_balance = self.analysis.value.get(year).unwrap();
        if year == year_out.end && end_balance > 0.01 {
            log::warn!(
                "mortgage '{}': payments end in {} with ${:.0} still outstanding — increase the payment or extend the end year",
                self.name,
                year,
                end_balance
            );
        }

        Ok(YearlyImpact {
            expense: result.payment + purchase_costs,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_account(balance: f64) -> Mortgage {
        Mortgage {
            name: "Mortgage".into(),
            table: Table([(2000, balance)].into_iter().collect()),
            start_out: YearInput::ConstantInt(2000),
            end_out: YearInput::ConstantInt(2030),
            payment_type: PaymentOptions::Fixed,
            payment_value: 600.0,
            rate: PercentInput::ConstantFloat(0.0),
            compound_time: 12.0,
            mortgage_insurance: 50.0,
            ltv_limit: 0.0, // insurance always applies while a balance remains
            escrow_value: 50.0,
            escrow_after_payoff: false,
            home_value: 100000.0,
            home_appreciation: default_appreciation(),
            down_payment: 0.0,
            closing_costs: 0.0,
            sale_year: None,
            selling_costs: 6.0,
            purchase_price: None,
            sold_in: None,
            notes: None,
            analysis: LoanTables::default(),
            dates: Dates::default(),
        }
    }

    /// Test settings with inflation turned off, so escrow stays level
    fn level_settings() -> Settings {
        Settings {
            inflation_base: 0.0,
            ..test_settings_values()
        }
    }

    #[test]
    fn mortgage_payoff_reaches_zero() {
        // Regression test for A4: the final payment must retire the balance even
        // though part of each payment goes to insurance and escrow.
        let mut account = test_account(1000.0);
        let settings = level_settings();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();

        // Year 1: 600 payment - 50 insurance - 50 escrow = 500 principal
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 600.0, epsilon = 1e-6);
        assert_approx_eq!(f64, account.get_value(2000).unwrap(), 500.0, epsilon = 1e-6);

        // Year 2: payment capped at 500 + 100 fees = 600; principal reaches zero
        let impact = account.simulate(2001, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 600.0, epsilon = 1e-6);
        assert_approx_eq!(f64, account.get_value(2001).unwrap(), 0.0);

        // Year 3: nothing left to pay
        let impact = account.simulate(2002, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 0.0);
        assert_approx_eq!(f64, account.get_value(2002).unwrap(), 0.0);
    }

    #[test]
    fn a_payment_that_rises_with_inflation_covers_the_risen_escrow() {
        // 600 a year in 2000 dollars, 5% inflation, one year on: the payment
        // is 630 and escrow 52.50, so 630 - 50 - 52.50 goes to the loan and
        // nothing is paid on top
        let mut account = test_account(100000.0);
        account.payment_type = PaymentOptions::FixedWithInflation;
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        account.simulate(2000, &totals, &settings, None).unwrap();
        let before = account.get_value(2000).unwrap();
        let impact = account.simulate(2001, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 630.0, epsilon = 1e-6);
        assert_approx_eq!(
            f64,
            before - account.get_value(2001).unwrap(),
            527.5,
            epsilon = 1e-6
        );
    }

    #[test]
    fn selling_pays_off_the_loan_and_stops_the_costs() {
        let mut account = test_account(40000.0);
        account.escrow_after_payoff = true;
        account.sale_year = Some(YearInput::ConstantInt(2002));
        let settings = level_settings();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        account.simulate(2000, &totals, &settings, None).unwrap();
        account.simulate(2001, &totals, &settings, None).unwrap();
        let owed = account.get_value(2001).unwrap();
        assert_eq!(account.home_value(2001, &settings), Some(100000.0));
        // 100000 less 6% selling costs less what is owed
        let sale = account.simulate(2002, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, sale.income, 94000.0 - owed, epsilon = 1e-6);
        assert_approx_eq!(f64, sale.expense, 0.0);
        assert_eq!(account.get_value(2002), Some(0.0));
        assert_eq!(account.home_value(2002, &settings), None);
        let after = account.simulate(2003, &totals, &settings, None).unwrap();
        assert_eq!((after.income, after.expense), (0.0, 0.0));
    }

    #[test]
    fn buying_takes_the_down_payment_and_closing_costs_out_of_cash() {
        let mut account = test_account(1000.0);
        account.table = Table([(2005, 1000.0)].into_iter().collect());
        account.start_out = YearInput::ConstantInt(2005);
        account.down_payment = 20000.0;
        account.closing_costs = 3000.0;
        let settings = level_settings();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let before = account.simulate(2004, &totals, &settings, None).unwrap();
        assert_eq!(before.expense, 0.0);
        assert_eq!(account.home_value(2004, &settings), None);
        let bought = account.simulate(2005, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, bought.expense, 600.0 + 23000.0, epsilon = 1e-6);
        let next = account.simulate(2006, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, next.expense, 600.0, epsilon = 1e-6);
    }

    #[test]
    fn property_costs_continue_after_payoff_and_rise_with_inflation() {
        // With escrow_after_payoff, property tax and insurance are still owed
        // once the loan is gone — and past the end of the payment window.
        let mut account = test_account(400.0);
        account.escrow_after_payoff = true;
        account.end_out = YearInput::ConstantInt(2001);
        let settings = test_settings_values(); // 5% inflation from 2000
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();

        // 2000: 400 principal + 50 insurance + 50 escrow
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 500.0);
        assert_approx_eq!(f64, account.get_value(2000).unwrap(), 0.0);
        // 2001: paid off, escrow only, one year of inflation
        let impact = account.simulate(2001, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 52.5);
        // 2010: after the payment window, ten years of inflation
        let impact = account.simulate(2010, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.expense, 81.4447, epsilon = 0.001);
    }

    #[test]
    fn mortgage_interest_follows_the_lenders_schedule() {
        // 300,000 at 6.5% paid monthly: first-year interest is 19,401, not the
        // 20,092 a full year of interest on the opening balance would give.
        let mut account = test_account(300000.0);
        account.rate = PercentInput::ConstantFloat(6.5);
        account.payment_value = 1896.204 * 12.0;
        account.mortgage_insurance = 0.0;
        account.escrow_value = 0.0;
        account.home_value = 400000.0;
        account.end_out = YearInput::ConstantInt(2040);
        let settings = level_settings();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(
            f64,
            account.analysis.interest.get(2000).unwrap(),
            19401.0,
            epsilon = 2.0
        );
        for year in 2001..=2029 {
            account.simulate(year, &totals, &settings, None).unwrap();
        }
        // paid off after exactly 30 years
        assert!(account.get_value(2028).unwrap() > 20000.0);
        assert!(account.get_value(2029).unwrap() < 1.0);
    }

    #[test]
    fn appreciation_ends_mortgage_insurance_sooner() {
        // LTV starts at 90% against an 80% limit.  With 20% appreciation the
        // home is worth enough a year later for insurance to stop.
        let mut account = test_account(90000.0);
        account.ltv_limit = 80.0;
        account.payment_value = 100.0; // escrow + insurance only
        account.home_appreciation = PercentInput::ConstantFloat(20.0);
        let settings = level_settings();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, account.analysis.insurance.get(2000).unwrap(), 50.0);
        account.simulate(2001, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, account.analysis.insurance.get(2001).unwrap(), 0.0);
    }

    #[test]
    fn mortgage_rejects_zero_compound_time() {
        // Regression test for B7: fail fast instead of producing NaN.
        let mut account = test_account(1000.0);
        account.compound_time = 0.0;
        let settings = test_settings_values();
        assert!(account.init(None, &settings).is_err());
    }

    #[test]
    fn mortgage_zero_home_value_means_no_insurance() {
        // Regression test for B7: no divide-by-zero on LTV.
        let mut account = test_account(1000.0);
        account.home_value = 0.0;
        let settings = level_settings();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, account.analysis.insurance.get(2000).unwrap(), 0.0);
        // full payment minus escrow goes to principal
        assert_approx_eq!(
            f64,
            account.get_value(2000).unwrap(),
            1000.0 - 550.0,
            epsilon = 1e-6
        );
    }

    #[test]
    fn home_counts_as_an_asset_from_the_first_mortgage_year() {
        let mut account = test_account(1000.0);
        account.start_out = YearInput::ConstantInt(2005);
        account.home_appreciation = PercentInput::ConstantFloat(10.0);
        let settings = level_settings();
        account.init(None, &settings).unwrap();
        assert_eq!(account.home_value(2004, &settings), None);
        // 100000 in year_start (2000) dollars, five years at 10%
        assert_approx_eq!(
            f64,
            account.home_value(2005, &settings).unwrap(),
            161051.0,
            epsilon = 1e-6
        );
        // still owned long after the mortgage ends
        assert!(account.home_value(2060, &settings).unwrap() > 161051.0);
    }

    #[test]
    fn a_sale_taxes_the_gain_above_the_exclusion() {
        let settings = level_settings();
        let totals = YearlyTotals::new();
        let sell = |purchase_price: Option<f64>| {
            let mut account = test_account(40000.0);
            account.home_value = 1_000_000.0;
            account.purchase_price = purchase_price;
            account.sale_year = Some(YearInput::ConstantInt(2001));
            account.init(None, &settings).unwrap();
            account.simulate(2000, &totals, &settings, None).unwrap();
            account.simulate(2001, &totals, &settings, None).unwrap()
        };
        // 940,000 after costs, less the 300,000 paid and the 250,000 a
        // single filer leaves out
        assert_approx_eq!(f64, sell(Some(300_000.0)).capital_gains, 390_000.0);
        // with no price given the basis is today's value: no gain
        assert_approx_eq!(f64, sell(None).capital_gains, 0.0);
        // a small gain is excluded altogether
        assert_approx_eq!(f64, sell(Some(800_000.0)).capital_gains, 0.0);
    }
}
