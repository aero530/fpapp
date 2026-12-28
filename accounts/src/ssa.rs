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

fn default_cola() -> PercentInput {
    PercentInput::Calculate(crate::inputs::PercentSuggestions::InflationBase)
}

impl Ssa {
    /// The benefit paid in `year`: the base amount in year_start dollars,
    /// raised by the cost-of-living adjustment for every year since.
    fn benefit(&self, year: u32, settings: &Settings) -> f64 {
        let years = year.saturating_sub(settings.year_start()) as f64;
        self.base * f64::powf(1_f64 + self.cola.value(settings) / 100_f64, years)
    }
}

impl Account for Ssa {
    fn type_id(&self) -> AccountType {
        AccountType::Ssa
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
        require_non_negative(self.base, "base benefit")?;
        require_rate_above_neg_100(self.cola.value(settings), "cost-of-living adjustment")?;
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

        if self.analysis.value.get(year).is_none() {
            self.analysis.add_year(year, false)?;
        }

        // Calculate earnings
        if year_in.contains(year) {
            result.earning = self.benefit(year, settings);
        }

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
            notes: None,
            analysis: SingleTable::default(),
            dates: Dates::default(),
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
}
