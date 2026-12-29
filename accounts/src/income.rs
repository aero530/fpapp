//! Source of income

use serde::{Deserialize, Serialize};

use super::*;

/// Account to represent sources of income
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Income {
    /// String describing this account
    name: String,
    /// Table of account income
    table: Table,
    /// Base pay (with bonuses) [in today's dollars]
    base: f64,
    /// Calendar year when money starts being earned by this account
    start_in: YearInput,
    /// Calendar year when money stops being earned by this account
    end_in: YearInput,
    /// Yearly increase in income as a percent
    raise: PercentInput,
    /// Whose income this is.  Decides whose Social Security earnings record
    /// it counts toward when a benefit is estimated.
    #[serde(default)]
    owner: Owner,
    /// General information to store with this account
    notes: Option<String>,
    // The following items are used when running the program and are not stored with the user data
    /// Tables used to store simulation results
    #[serde(skip)]
    analysis: SingleTable,
    /// Calculated date values as a year based on input values
    #[serde(skip)]
    dates: Dates,
}

impl Income {
    /// Pay for `year` from the base and raise, inside the working window.
    ///
    /// The base is in today's (year_start) dollars, so raises compound from
    /// the later of the job's start and the start of the simulation — a job
    /// that began years ago must not have its past raises applied a second
    /// time.
    fn computed(&self, year: u32, year_in: YearRange, settings: &Settings) -> f64 {
        if !year_in.contains(year) {
            return 0_f64;
        }
        let raise = self.raise.value(settings) / 100.0 + 1.0;
        let raises_from = year_in.start.max(settings.year_start());
        self.base * f64::powf(raise, year.saturating_sub(raises_from) as f64)
    }
}

impl Account for Income {
    fn type_id(&self) -> AccountType {
        AccountType::Income
    }
    fn owner(&self) -> Owner {
        self.owner
    }
    fn earnings_in(&self, year: u32, settings: &Settings) -> Option<f64> {
        // a recorded actual is what really happened; otherwise the projection
        // for years inside the simulation (the past is not projected)
        if let Some(actual) = self.table.get(year) {
            return Some(actual);
        }
        if year < settings.year_start() {
            return None;
        }
        Some(self.computed(year, self.dates.year_in?, settings))
    }
    fn link_id(&self) -> Option<String> {
        None
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn init(&mut self, linked_dates: Option<Dates>, settings: &Settings) -> Result<(), Error> {
        require_rate_above_neg_100(self.raise.value(settings), "yearly raise")?;
        if linked_dates.is_some() {
            return Err(Error::config("linked account dates provided but not used"));
        }
        if self.base < 0_f64 {
            return Err(Error::config(format!(
                "base pay must not be negative (got {})",
                self.base
            )));
        }
        // Unlike balance-holding accounts, income is a flow, not a balance —
        // there is no downstream invariant that requires it to be
        // non-negative, and a recorded net-loss year (e.g. a small business
        // or side income) is legitimate historical data.
        self.analysis = SingleTable::new(&self.table);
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
    fn simulate(
        &mut self,
        year: u32,
        _totals: &YearlyTotals,
        settings: &Settings,
        _linked_value: Option<f64>,
    ) -> Result<YearlyImpact, Error> {
        let year_in = self.dates.require_in()?;
        let mut result = WorkingValues::default();

        // If this year is pre-seeded from the historical table, use it as the
        // actual income — even outside the account's active date range, a
        // recorded actual is what really happened (this matches how Expense
        // treats its historical entries)
        if let Some(actual) = self.analysis.value.get(year) {
            return Ok(YearlyImpact {
                income: actual,
                income_taxable: actual,
                earned_income: actual,
                ..Default::default()
            });
        }

        self.analysis.add_year(year, false)?;

        // Calculate earnings
        result.earning = self.computed(year, year_in, settings);

        // Add earnings to value tables
        self.analysis.value.update(year, result.earning);

        Ok(YearlyImpact {
            income_taxable: result.earning,
            income: result.earning,
            earned_income: result.earning,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_account(table: Table) -> Income {
        Income {
            name: "Income".into(),
            table,
            base: 1000.0,
            start_in: YearInput::ConstantInt(2005),
            end_in: YearInput::ConstantInt(2020),
            raise: PercentInput::ConstantFloat(0.0),
            owner: Owner::Primary,
            notes: None,
            analysis: SingleTable::default(),
            dates: Dates::default(),
        }
    }

    #[test]
    fn income_uses_historical_actuals_even_outside_window() {
        // A recorded actual is what really happened — it counts as income even
        // when the year falls outside the account's start/end window, matching
        // how Expense treats its historical entries.
        let mut account = test_account(Table([(2002, 999.0)].into_iter().collect()));
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let impact = account.simulate(2002, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 999.0);
        assert_approx_eq!(f64, impact.income_taxable, 999.0);
    }

    #[test]
    fn income_outside_window_without_actual_is_zero() {
        let mut account = test_account(Table::default());
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let impact = account.simulate(2002, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 0.0);
    }

    #[test]
    fn raises_compound_from_the_simulation_start_for_an_existing_job() {
        // The job began in 1990 but the simulation (and the base, in today's
        // dollars) starts in 2000: the first simulated year pays the base.
        let mut account = test_account(Table::default());
        account.start_in = YearInput::ConstantInt(1990);
        account.raise = PercentInput::ConstantFloat(10.0);
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let impact = account.simulate(2000, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 1000.0);
        assert_approx_eq!(f64, impact.earned_income, 1000.0);
        let impact = account.simulate(2002, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 1210.0);
    }

    #[test]
    fn raises_compound_from_the_start_of_a_future_job() {
        let mut account = test_account(Table::default());
        account.raise = PercentInput::ConstantFloat(10.0);
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        // starts 2005
        let impact = account.simulate(2006, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 1100.0);
    }

    #[test]
    fn income_rejects_negative_base_at_init() {
        let mut account = test_account(Table::default());
        account.base = -5.0;
        let settings = test_settings_values();
        assert!(account.init(None, &settings).is_err());
    }

    #[test]
    fn income_allows_negative_historical_actual() {
        // A net-loss year (e.g. small-business or side income) is legitimate
        // historical data, not a config error — income is a flow, not a
        // balance, so there is no invariant it would violate downstream.
        let mut account = test_account(Table([(2010, -660.0)].into_iter().collect()));
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let impact = account.simulate(2010, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, -660.0);
        assert_approx_eq!(f64, impact.income_taxable, -660.0);
    }

    #[test]
    fn earnings_come_from_the_table_then_the_projection() {
        let settings = test_settings_values();
        let mut account: Income = serde_json::from_str(
            r#"{"name": "Job", "table": {"1998": 30000.0, "2001": 41000.0}, "base": 40000.0,
                "startIn": 2000, "endIn": 2010, "raise": 0.0}"#,
        )
        .unwrap();
        assert_eq!(account.owner(), Owner::Primary);
        account.init(None, &settings).unwrap();
        // a recorded year, whenever it was
        assert_eq!(account.earnings_in(1998, &settings), Some(30000.0));
        assert_eq!(account.earnings_in(2001, &settings), Some(41000.0));
        // nothing is known about an unrecorded past year
        assert_eq!(account.earnings_in(1999, &settings), None);
        // simulated years are projected inside the working window only
        assert_eq!(account.earnings_in(2005, &settings), Some(40000.0));
        assert_eq!(account.earnings_in(2011, &settings), Some(0.0));
    }
}
