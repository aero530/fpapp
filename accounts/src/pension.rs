//! Pension or annuity: a yearly income for life from a start year

use serde::{Deserialize, Serialize};

use super::*;
use crate::inputs::fixed_with_inflation;

fn default_true() -> bool {
    true
}

fn default_cola() -> PercentInput {
    PercentInput::ConstantFloat(0_f64)
}

/// A pension or annuity.  Unlike an income account it is not wages: nothing
/// is contributed from it, no payroll tax is due on it and it does not count
/// toward a Social Security estimate.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pension {
    /// String describing this account
    name: String,
    /// Whose pension it is: it is paid until the end of their life
    #[serde(default)]
    owner: Owner,
    /// Yearly amount in the first year it is paid
    amount: f64,
    /// True when `amount` is in today's dollars and rises with inflation
    /// until payments start; false when it is the dollar figure that will
    /// actually be paid (a quoted annuity)
    #[serde(default = "default_true")]
    inflates_until_start: bool,
    /// Calendar year payments start
    start_in: YearInput,
    /// Yearly increase once payments have started, as a percent (zero for a
    /// level pension)
    #[serde(default = "default_cola")]
    cola: PercentInput,
    /// Percent of the payment that carries on to the other member of the
    /// household after the owner's death
    #[serde(default)]
    survivor_percent: f64,
    /// Whether payments are taxed as income
    #[serde(default = "default_true")]
    taxable: bool,
    /// General information to store with this account
    notes: Option<String>,
    // The following items are used when running the program and are not stored with the user data
    /// Payments by year
    #[serde(skip)]
    analysis: SingleTable,
    /// Calculated date values as a year based on input values
    #[serde(skip)]
    dates: Dates,
}

impl Pension {
    /// What the pension pays in `year`
    fn payment(&self, year: u32, start: u32, settings: &Settings) -> f64 {
        if year < start {
            return 0_f64;
        }
        let first = if self.inflates_until_start {
            fixed_with_inflation(self.amount, start, settings)
        } else {
            self.amount
        };
        let paid = first
            * f64::powf(
                1_f64 + self.cola.value(settings) / 100_f64,
                (year - start) as f64,
            );
        if year <= settings.year_die_of(self.owner) {
            return paid;
        }
        // after the owner's death the survivor's share is paid to the other
        // person for the rest of their life
        let other = match self.owner {
            Owner::Primary => Owner::Spouse,
            Owner::Spouse => Owner::Primary,
        };
        if settings.spouse.is_some() && settings.is_alive(other, year) {
            paid * self.survivor_percent / 100_f64
        } else {
            0_f64
        }
    }
}

impl Account for Pension {
    fn type_id(&self) -> AccountType {
        AccountType::Pension
    }
    fn owner(&self) -> Owner {
        self.owner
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
        require_non_negative(self.amount, "pension amount")?;
        require_rate_above_neg_100(self.cola.value(settings), "yearly increase")?;
        if !(0.0..=100.0).contains(&self.survivor_percent) {
            return Err(Error::config(format!(
                "survivor percentage must be between 0 and 100 (got {})",
                self.survivor_percent
            )));
        }
        self.analysis = SingleTable::default();
        self.dates = Dates {
            year_in: self.get_range_in(settings, linked_dates),
            year_out: None,
        };
        if let Some(range) = self.dates.year_in
            && range.start > settings.year_end()
        {
            log::warn!(
                "pension '{}' starts in {}, after the plan ends — it never pays",
                self.name,
                range.start
            );
        }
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
            end: settings.year_end(),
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
        let start = self.dates.require_in()?.start;
        let paid = self.payment(year, start, settings);
        self.analysis.add_year(year, false)?;
        self.analysis.value.update(year, paid);
        Ok(YearlyImpact {
            income: paid,
            income_taxable: if self.taxable { paid } else { 0_f64 },
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::Person;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_account() -> Pension {
        Pension {
            name: "Pension".into(),
            owner: Owner::Primary,
            amount: 1000.0,
            inflates_until_start: true,
            start_in: YearInput::ConstantInt(2010),
            cola: PercentInput::ConstantFloat(0.0),
            survivor_percent: 50.0,
            taxable: true,
            notes: None,
            analysis: SingleTable::default(),
            dates: Dates::default(),
        }
    }

    #[test]
    fn pension_starts_in_its_year_at_the_inflated_amount_and_stays_level() {
        let mut account = test_account();
        let settings = test_settings_values(); // 5% inflation from 2000
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let before = account.simulate(2009, &totals, &settings, None).unwrap();
        assert_eq!(before.income, 0.0);
        let first = account.simulate(2010, &totals, &settings, None).unwrap();
        let expected = 1000.0 * f64::powi(1.05, 10);
        assert_approx_eq!(f64, first.income, expected, epsilon = 1e-6);
        assert_approx_eq!(f64, first.income_taxable, expected, epsilon = 1e-6);
        assert_eq!(first.earned_income, 0.0);
        let later = account.simulate(2020, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, later.income, expected, epsilon = 1e-6);
    }

    #[test]
    fn a_quoted_annuity_pays_its_dollar_figure_with_its_own_increase() {
        let mut account = test_account();
        account.inflates_until_start = false;
        account.cola = PercentInput::ConstantFloat(2.0);
        account.taxable = false;
        let settings = test_settings_values();
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let first = account.simulate(2010, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, first.income, 1000.0);
        assert_eq!(first.income_taxable, 0.0);
        let third = account.simulate(2012, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, third.income, 1040.4, epsilon = 1e-6);
    }

    #[test]
    fn the_survivor_share_is_paid_after_the_owners_death() {
        let mut account = test_account();
        account.inflates_until_start = false;
        let mut settings = test_settings_values(); // owner dies in 2080
        settings.spouse = Some(Person {
            year_born: 1985,
            age_retire: 60,
            age_die: 100, // 2085
        });
        account.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let alive = account.simulate(2080, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, alive.income, 1000.0);
        let widowed = account.simulate(2081, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, widowed.income, 500.0);
        // nobody to pay without a spouse
        let mut single = test_account();
        let settings = test_settings_values();
        single.init(None, &settings).unwrap();
        assert_eq!(
            single
                .simulate(2081, &totals, &settings, None)
                .unwrap()
                .income,
            0.0
        );
    }
}
