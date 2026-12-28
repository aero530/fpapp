use accounts::{Table, YearlyTotals};
use eframe::egui;
use egui_plot::{Line, LineStyle, PlotPoints};

use crate::app::FpApp;
use crate::widgets::{dollar_plot, fmt_dollars};

/// Something a dashboard button asked for, applied once the totals are no
/// longer borrowed for drawing.
enum Action {
    RunMonteCarlo,
    OpenComparison,
    ClearComparison,
    ExportCsv,
}

/// Converts a year's dollars to today's (year_start) dollars when the
/// "today's dollars" view is on; the identity otherwise.
#[derive(Clone, Copy)]
pub(crate) struct Deflator {
    year_start: u32,
    /// Yearly inflation as a fraction; zero leaves values in future dollars
    inflation: f64,
}

impl Deflator {
    pub(crate) fn new(settings: &serde_json::Value, real_dollars: bool) -> Self {
        Deflator {
            year_start: settings["yearStart"].as_u64().unwrap_or(0) as u32,
            inflation: if real_dollars {
                settings["inflationBase"].as_f64().unwrap_or(0.0) / 100.0
            } else {
                0.0
            },
        }
    }

    pub(crate) fn apply(&self, year: u32, value: f64) -> f64 {
        let years = year as f64 - self.year_start as f64;
        value / f64::powf(1.0 + self.inflation, years)
    }

    fn points(&self, table: &Table) -> PlotPoints<'static> {
        table
            .iter()
            .map(|(year, value)| [year as f64, self.apply(year, value)])
            .collect()
    }

    fn series(&self, years: &[u32], values: &[f64]) -> PlotPoints<'static> {
        years
            .iter()
            .zip(values.iter())
            .map(|(&year, &value)| [year as f64, self.apply(year, value)])
            .collect()
    }
}

pub fn show(app: &mut FpApp, ui: &mut egui::Ui) {
    ui.heading("Dashboard");
    ui.add_space(8.0);

    let mut action = None;
    let mut real_dollars = app.real_dollars;

    if let Some(totals) = &app.yearly_totals {
        let deflator = Deflator::new(&app.data["settings"], real_dollars);
        let comparison = app.comparison.as_ref();

        plan_health(ui, totals, &deflator);

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut real_dollars, "Today's dollars")
                .on_hover_text(
                    "Show every amount with inflation taken out, so a figure decades away can be compared with what money buys today",
                );
            ui.separator();
            if ui
                .button("Run Monte Carlo")
                .on_hover_text(
                    "Run the plan many times with investment returns that vary from year to year, to see how often the money lasts",
                )
                .clicked()
            {
                action = Some(Action::RunMonteCarlo);
            }
            if ui
                .button("Compare With...")
                .on_hover_text(
                    "Open another plan file and draw its results on these charts as dashed lines",
                )
                .clicked()
            {
                action = Some(Action::OpenComparison);
            }
            if comparison.is_some() && ui.button("Clear Comparison").clicked() {
                action = Some(Action::ClearComparison);
            }
            if ui
                .button("Export CSV...")
                .on_hover_text("Save the year-by-year totals as a spreadsheet file")
                .clicked()
            {
                action = Some(Action::ExportCsv);
            }
        });
        if let Some(comparison) = comparison {
            ui.weak(format!("Dashed lines: {}", comparison.name));
        }
        ui.add_space(8.0);

        let dashed = |name: &str, table: &Table| {
            let label = comparison
                .map(|c| format!("{} ({})", name, c.name))
                .unwrap_or_default();
            Line::new(label, deflator.points(table)).style(LineStyle::dashed_loose())
        };

        ui.label("Cash / Income / Expense");
        dollar_plot("chart_nie", 440.0).show(ui, |plot_ui| {
            plot_ui.line(Line::new("Cash", deflator.points(&totals.net)));
            plot_ui.line(Line::new("Income", deflator.points(&totals.income)));
            plot_ui.line(Line::new("Expense", deflator.points(&totals.expense)));
            if let Some(other) = comparison {
                plot_ui.line(dashed("Cash", &other.totals.net));
            }
        });

        ui.add_space(12.0);
        ui.label("Savings & HSA");
        dollar_plot("chart_saving", 440.0).show(ui, |plot_ui| {
            plot_ui.line(Line::new("Savings", deflator.points(&totals.saving)));
            plot_ui.line(Line::new("HSA", deflator.points(&totals.hsa)));
            if let Some(other) = comparison {
                plot_ui.line(dashed("Savings", &other.totals.saving));
            }
        });

        if let Some(result) = &app.monte_carlo {
            ui.add_space(12.0);
            ui.label(format!(
                "Monte Carlo — cash plus savings across {} runs. The money lasted in {:.0}% of them.",
                result.trials,
                result.success_rate * 100.0
            ))
            .on_hover_text(
                "Each run draws a different market return for every year. Half the runs finish above the median line; one in ten finishes below the 10th-percentile line.",
            );
            dollar_plot("chart_monte_carlo", 440.0).show(ui, |plot_ui| {
                plot_ui.line(Line::new(
                    "90th percentile",
                    deflator.series(&result.years, &result.p90),
                ));
                plot_ui.line(Line::new(
                    "Median",
                    deflator.series(&result.years, &result.p50),
                ));
                plot_ui.line(Line::new(
                    "10th percentile",
                    deflator.series(&result.years, &result.p10),
                ));
                let expected: Vec<f64> = result
                    .years
                    .iter()
                    .map(|year| {
                        totals.net.get(*year).unwrap_or_default()
                            + totals.saving.get(*year).unwrap_or_default()
                    })
                    .collect();
                plot_ui.line(
                    Line::new(
                        "Expected returns",
                        deflator.series(&result.years, &expected),
                    )
                    .style(LineStyle::dashed_loose()),
                );
            });
        }

        ui.add_space(12.0);
        ui.label("Net Worth");
        dollar_plot("chart_net_worth", 440.0).show(ui, |plot_ui| {
            plot_ui.line(Line::new("Net Worth", deflator.points(&totals.net_worth)));
            plot_ui.line(Line::new("Home Value", deflator.points(&totals.home_value)));
            plot_ui.line(Line::new("Debt", deflator.points(&totals.debt)));
            plot_ui.line(Line::new("College", deflator.points(&totals.college)));
            if let Some(other) = comparison {
                plot_ui.line(dashed("Net Worth", &other.totals.net_worth));
            }
        });

        ui.add_space(12.0);
        ui.label("Cost of Living");
        dollar_plot("chart_col", 440.0).show(ui, |plot_ui| {
            plot_ui.line(Line::new("Cost of Living", deflator.points(&totals.col)));
            if let Some(other) = comparison {
                plot_ui.line(dashed("Cost of Living", &other.totals.col));
            }
        });

        ui.add_space(12.0);
        ui.label("Healthcare, Education & Tax");
        dollar_plot("chart_hc_tax", 440.0).show(ui, |plot_ui| {
            plot_ui.line(Line::new(
                "Healthcare",
                deflator.points(&totals.healthcare_expense_total),
            ));
            plot_ui.line(Line::new(
                "Education",
                deflator.points(&totals.education_expense_total),
            ));
            plot_ui.line(Line::new("Tax Burden", deflator.points(&totals.tax_burden)));
            if let Some(other) = comparison {
                plot_ui.line(dashed("Tax Burden", &other.totals.tax_burden));
            }
        });
    } else if app.error.is_none() {
        ui.centered_and_justified(|ui| {
            ui.label("Open a data file to see the dashboard.");
        });
    } else {
        ui.colored_label(
            egui::Color32::from_rgb(220, 60, 60),
            "Analysis error — check the error message in the sidebar.",
        );
    }

    app.real_dollars = real_dollars;
    match action {
        Some(Action::RunMonteCarlo) => app.run_monte_carlo(),
        Some(Action::OpenComparison) => app.file_io.open_comparison(),
        Some(Action::ClearComparison) => app.comparison = None,
        Some(Action::ExportCsv) => app.export_csv(),
        None => {}
    }
}

/// The headline answer: does the money last, and what is left
fn plan_health(ui: &mut egui::Ui, totals: &YearlyTotals, deflator: &Deflator) {
    let summary = totals.summary();
    let good = egui::Color32::from_rgb(60, 160, 90);
    let bad = egui::Color32::from_rgb(220, 60, 60);

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        match summary.first_negative_cash_year {
            None => ui.colored_label(
                good,
                egui::RichText::new(format!("✔ The plan is funded through {}", summary.end_year))
                    .strong(),
            ),
            Some(year) => ui.colored_label(
                bad,
                egui::RichText::new(format!("✖ Cash runs out in {}", year)).strong(),
            ),
        };
        if let Some(year) = summary.savings_depleted_year {
            ui.colored_label(
                bad,
                format!("Savings and retirement accounts are empty from {}", year),
            );
        }
        let dollars = |year: u32, value: f64| fmt_dollars(deflator.apply(year, value));
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "Net worth at the end: {}",
                dollars(summary.end_year, summary.end_net_worth)
            ));
            ui.separator();
            ui.label(format!(
                "Savings at the end: {}",
                dollars(summary.end_year, summary.end_savings)
            ));
            ui.separator();
            ui.label(format!(
                "Savings peak: {} in {}",
                dollars(summary.peak_savings_year, summary.peak_savings),
                summary.peak_savings_year
            ));
            ui.separator();
            let lifetime_tax: f64 = totals
                .tax_burden
                .iter()
                .map(|(year, tax)| deflator.apply(year, tax))
                .sum();
            ui.label(format!("Lifetime tax: {}", fmt_dollars(lifetime_tax)));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn deflator_takes_inflation_out_only_when_asked() {
        let settings = json!({ "yearStart": 2025, "inflationBase": 10.0 });
        let nominal = Deflator::new(&settings, false);
        assert_eq!(nominal.apply(2027, 1210.0), 1210.0);
        let real = Deflator::new(&settings, true);
        assert!((real.apply(2027, 1210.0) - 1000.0).abs() < 1e-9);
        assert_eq!(real.apply(2025, 500.0), 500.0);
    }
}
