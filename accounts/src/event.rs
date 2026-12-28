//! One-off events: a windfall received or a purchase made in a single year

use serde::{Deserialize, Serialize};

use super::*;
use crate::inputs::fixed_with_inflation;

fn default_true() -> bool {
    true
}

/// What kind of one-off event this is
#[derive(Debug, Default, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// Money received: an inheritance, a gift, the sale of an asset
    Windfall,
    /// Money spent: a car, a new roof, a wedding
    #[default]
    Purchase,
}

/// A single-year cash event
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// String describing this event
    name: String,
    /// Whether money comes in or goes out
    kind: EventKind,
    /// Calendar year the event happens in
    year: YearInput,
    /// Dollar amount [in today's dollars when `inflates` is set]
    amount: f64,
    /// Raise the amount with inflation from year_start to the event year
    #[serde(default = "default_true")]
    inflates: bool,
    /// A windfall that is taxed as ordinary income (a bonus or severance,
    /// not an inheritance or gift).  Ignored for purchases.
    #[serde(default)]
    taxable: bool,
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

impl Event {
    fn event_year(&self, settings: &Settings) -> YearRange {
        let year = self.year.value(settings, None, YearEvalType::StartOut);
        YearRange {
            start: year,
            end: year,
        }
    }
}

impl Account for Event {
    fn type_id(&self) -> AccountType {
        AccountType::Event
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
        require_non_negative(self.amount, "event amount")?;
        let when = self.event_year(settings).start;
        if when < settings.year_start() || when > settings.year_end() {
            log::warn!(
                "event '{}' is dated {}, outside the plan's years ({} to {}) — it will not happen",
                self.name,
                when,
                settings.year_start(),
                settings.year_end()
            );
        }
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
    fn get_range_in(&self, settings: &Settings, _linked_dates: Option<Dates>) -> Option<YearRange> {
        Some(self.event_year(settings))
    }
    fn get_range_out(
        &self,
        settings: &Settings,
        _linked_dates: Option<Dates>,
    ) -> Option<YearRange> {
        Some(self.event_year(settings))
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
        let when = self.dates.require_in()?;
        if self.analysis.value.get(year).is_none() {
            self.analysis.add_year(year, false)?;
        }
        if !when.contains(year) {
            return Ok(YearlyImpact::default());
        }
        let amount = if self.inflates {
            fixed_with_inflation(self.amount, year, settings)
        } else {
            self.amount
        };
        self.analysis.value.update(year, amount);
        Ok(match self.kind {
            EventKind::Windfall => YearlyImpact {
                income: amount,
                income_taxable: if self.taxable { amount } else { 0_f64 },
                ..Default::default()
            },
            EventKind::Purchase => YearlyImpact {
                expense: amount,
                ..Default::default()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inputs::test_fixtures::test_settings_values;
    use float_cmp::assert_approx_eq;

    fn test_event(kind: EventKind) -> Event {
        Event {
            name: "Event".into(),
            kind,
            year: YearInput::ConstantInt(2010),
            amount: 1000.0,
            inflates: false,
            taxable: false,
            notes: None,
            analysis: SingleTable::default(),
            dates: Dates::default(),
        }
    }

    #[test]
    fn purchase_is_an_expense_in_its_year_only() {
        let mut event = test_event(EventKind::Purchase);
        let settings = test_settings_values();
        event.init(None, &settings).unwrap();
        let totals = YearlyTotals::new();
        let before = event.simulate(2009, &totals, &settings, None).unwrap();
        assert_eq!(before, YearlyImpact::default());
        let during = event.simulate(2010, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, during.expense, 1000.0);
        assert_approx_eq!(f64, during.income, 0.0);
        let after = event.simulate(2011, &totals, &settings, None).unwrap();
        assert_eq!(after, YearlyImpact::default());
    }

    #[test]
    fn windfall_is_income_and_taxed_only_when_marked() {
        let settings = test_settings_values();
        let totals = YearlyTotals::new();

        let mut gift = test_event(EventKind::Windfall);
        gift.init(None, &settings).unwrap();
        let impact = gift.simulate(2010, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income, 1000.0);
        assert_approx_eq!(f64, impact.income_taxable, 0.0);
        // a windfall is not wages: it must not feed percent-of-income contributions
        assert_approx_eq!(f64, impact.earned_income, 0.0);

        let mut bonus = test_event(EventKind::Windfall);
        bonus.taxable = true;
        bonus.init(None, &settings).unwrap();
        let impact = bonus.simulate(2010, &totals, &settings, None).unwrap();
        assert_approx_eq!(f64, impact.income_taxable, 1000.0);
    }

    #[test]
    fn amount_in_todays_dollars_is_inflated_to_the_event_year() {
        // 5% inflation over the ten years from year_start (2000)
        let mut event = test_event(EventKind::Purchase);
        event.inflates = true;
        let settings = test_settings_values();
        event.init(None, &settings).unwrap();
        let impact = event
            .simulate(2010, &YearlyTotals::new(), &settings, None)
            .unwrap();
        assert_approx_eq!(f64, impact.expense, 1628.8946, epsilon = 0.001);
    }
}
