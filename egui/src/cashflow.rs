//! Where the money came from and went, year by year.

use accounts::{Table, YearlyTotals};
use eframe::egui;

use crate::app::{FpApp, Page};
use crate::dashboard::Deflator;
use crate::widgets::fmt_dollars;

/// One year's money in and out, from the totals
pub(crate) struct YearFlow {
    pub money_in: Vec<(&'static str, f64)>,
    pub money_out: Vec<(&'static str, f64)>,
    pub cash_start: f64,
    pub cash_end: f64,
}

impl YearFlow {
    pub fn total_in(&self) -> f64 {
        self.money_in.iter().map(|(_, amount)| amount).sum()
    }
    pub fn total_out(&self) -> f64 {
        self.money_out.iter().map(|(_, amount)| amount).sum()
    }
}

/// Break a year of the totals down.  Amounts are as the engine recorded
/// them (future dollars); the start-of-year cash is last year's closing
/// figure plus any starting cash.
pub(crate) fn year_flow(totals: &YearlyTotals, year: u32) -> YearFlow {
    let get = |table: &Table| table.get(year).unwrap_or_default();
    let wages = get(&totals.earned_income);
    let benefits = get(&totals.ssa_benefit);
    let state = get(&totals.state_tax);
    let payroll = get(&totals.payroll_tax);
    let penalty = get(&totals.penalty);
    let money_in = vec![
        ("Wages", wages),
        ("Social Security", benefits),
        (
            "Withdrawals, pensions and other income",
            get(&totals.income) - wages - benefits,
        ),
    ];
    let money_out = vec![
        (
            "Federal income tax",
            get(&totals.tax_burden) - state - payroll - penalty,
        ),
        ("State income tax", state),
        ("Payroll tax", payroll),
        ("Penalties", penalty),
        (
            "Expenses, loan payments and contributions",
            get(&totals.expense),
        ),
        (
            "Healthcare paid from cash",
            get(&totals.healthcare_from_cash),
        ),
        ("Education paid from cash", get(&totals.education_from_cash)),
        ("Moved into savings (sweep)", get(&totals.swept)),
    ];
    let flow = YearFlow {
        cash_end: get(&totals.net),
        cash_start: 0.0,
        money_in,
        money_out,
    };
    YearFlow {
        cash_start: flow.cash_end - flow.total_in() + flow.total_out(),
        ..flow
    }
}

pub fn show(app: &mut FpApp, ui: &mut egui::Ui) {
    ui.heading("Cash Flow");
    ui.add_space(8.0);
    let Some(totals) = &app.yearly_totals else {
        ui.label("There are no results to show: check the Checks page.");
        return;
    };
    let years = totals.years();
    let (Some(&first), Some(&last)) = (years.first(), years.last()) else {
        return;
    };
    app.cashflow_year = app.cashflow_year.clamp(first, last);
    let mut real_dollars = app.real_dollars;
    let mut year = app.cashflow_year;

    ui.horizontal(|ui| {
        ui.label("Year:");
        if ui
            .add_enabled(year > first, egui::Button::new("◀"))
            .clicked()
        {
            year -= 1;
        }
        ui.add(egui::Slider::new(&mut year, first..=last));
        if ui
            .add_enabled(year < last, egui::Button::new("▶"))
            .clicked()
        {
            year += 1;
        }
        ui.separator();
        ui.checkbox(&mut real_dollars, "Today's dollars")
            .on_hover_text("Show every amount with inflation taken out");
    });
    let settings = &app.data["settings"];
    let deflator = Deflator::new(settings, real_dollars);
    let born = settings["yearBorn"].as_u64().unwrap_or(0) as u32;
    ui.weak(format!(
        "You are {} in {}.",
        year.saturating_sub(born),
        year
    ));
    ui.add_space(8.0);

    let flow = year_flow(totals, year);
    let dollars = |value: f64| fmt_dollars(deflator.apply(year, value));
    ui.columns(2, |columns| {
        for (column, title, lines, total) in [
            (0, "Money in", &flow.money_in, flow.total_in()),
            (1, "Money out", &flow.money_out, flow.total_out()),
        ] {
            let ui = &mut columns[column];
            ui.strong(title);
            egui::Grid::new(("cashflow_side", column))
                .num_columns(2)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    for (label, amount) in lines {
                        if amount.abs() < 0.5 {
                            continue;
                        }
                        ui.label(*label);
                        ui.label(dollars(*amount));
                        ui.end_row();
                    }
                    ui.strong("Total");
                    ui.strong(dollars(total));
                    ui.end_row();
                });
        }
    });
    ui.add_space(6.0);
    ui.label(format!(
        "Cash: {} at the start of the year, {} at the end ({}{}).",
        dollars(flow.cash_start),
        dollars(flow.cash_end),
        if flow.cash_end >= flow.cash_start {
            "+"
        } else {
            ""
        },
        dollars(flow.cash_end - flow.cash_start)
    ));
    if flow.cash_end < -0.5 {
        ui.colored_label(
            egui::Color32::from_rgb(220, 60, 60),
            "Cash is negative: this year's spending is not covered.",
        );
    }

    // What each account did this year
    ui.add_space(12.0);
    ui.separator();
    ui.strong(format!("By account in {}", year));
    let mut go_to = None;
    let mut accounts: Vec<(String, String)> = app.data["accounts"]
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(uuid, account)| {
                    (
                        account["name"].as_str().unwrap_or("Unnamed").to_string(),
                        uuid.clone(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    accounts.sort();
    egui::Grid::new("cashflow_accounts")
        .num_columns(2)
        .striped(true)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for (name, uuid) in &accounts {
                let Some(sets) = app.plot_data.get(uuid) else {
                    continue;
                };
                let figures: Vec<String> = sets
                    .iter()
                    .filter_map(|set| {
                        let value = set.data.iter().find(|p| p.x == year)?.y;
                        (value.abs() >= 0.5).then(|| format!("{}: {}", set.label, dollars(value)))
                    })
                    .collect();
                if figures.is_empty() {
                    continue;
                }
                if ui.link(name).clicked() {
                    go_to = Some(uuid.clone());
                }
                ui.label(figures.join("   "));
                ui.end_row();
            }
        });

    // Every year at once
    ui.add_space(12.0);
    ui.separator();
    ui.strong("All years");
    let columns: [(&str, &Table); 9] = [
        ("Income", &totals.income),
        ("Wages", &totals.earned_income),
        ("Soc. Sec.", &totals.ssa_benefit),
        ("Tax", &totals.tax_burden),
        ("Expenses", &totals.expense),
        ("Healthcare", &totals.healthcare_expense_total),
        ("Cash", &totals.net),
        ("Savings", &totals.saving),
        ("Net worth", &totals.net_worth),
    ];
    egui::ScrollArea::horizontal()
        .id_salt("cashflow_table")
        .show(ui, |ui| {
            egui::Grid::new("cashflow_years")
                .striped(true)
                .spacing([14.0, 3.0])
                .show(ui, |ui| {
                    ui.strong("Year");
                    ui.strong("Age");
                    for (name, _) in &columns {
                        ui.strong(*name);
                    }
                    ui.end_row();
                    for &row_year in years.iter() {
                        if ui
                            .selectable_label(row_year == year, row_year.to_string())
                            .clicked()
                        {
                            year = row_year;
                        }
                        ui.label(row_year.saturating_sub(born).to_string());
                        for (_, table) in &columns {
                            let value = table.get(row_year).unwrap_or_default();
                            ui.label(fmt_dollars(deflator.apply(row_year, value)));
                        }
                        ui.end_row();
                    }
                });
        });

    app.cashflow_year = year;
    app.real_dollars = real_dollars;
    if let Some(uuid) = go_to {
        app.selected = Page::Account(uuid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_years_flows_add_up_to_the_change_in_cash() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../examples/sample_plan.json")).unwrap();
        let (_, totals) = crate::analyze::run_analysis(&data).unwrap();
        let years = totals.years();
        for pair in years.windows(2) {
            let flow = year_flow(&totals, pair[1]);
            let previous = totals.net.get(pair[0]).unwrap();
            assert!(
                (flow.cash_start - previous).abs() < 0.01,
                "{}: cash at the start {} is not last year's close {}",
                pair[1],
                flow.cash_start,
                previous
            );
        }
    }
}
