use accounts::{Table, YearlyTotals};
use eframe::egui;
use egui_plot::{Line, LineStyle, PlotPoints};

use serde_json::{Value, json};

use crate::app::FpApp;
use crate::widgets::{dollar_plot, fmt_dollars};

/// Something a dashboard button asked for, applied once the totals are no
/// longer borrowed for drawing.
enum Action {
    RunMonteCarlo,
    OpenComparison,
    ClearComparison,
    ExportCsv,
    ExportReport,
    GoalSeek,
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
                .on_hover_text(
                    "Save the year-by-year totals as a spreadsheet file, in today's dollars when that box is ticked",
                )
                .clicked()
            {
                action = Some(Action::ExportCsv);
            }
            if ui
                .button("Printable Report...")
                .on_hover_text(
                    "Save a web page with the assumptions, the main charts and the yearly table. Open it in a browser to print it or save it as a PDF.",
                )
                .clicked()
            {
                action = Some(Action::ExportReport);
            }
            if ui
                .button("Find Answers")
                .on_hover_text(
                    "Search for how much you can spend, the earliest you can retire and how much you need to save, by running the plan many times",
                )
                .clicked()
            {
                action = Some(Action::GoalSeek);
            }
        });
        if let Some(answers) = &app.goal_answers {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong("Answers");
                ui.label(format!("Spending: {}", answers.spending));
                ui.label(format!("Retirement: {}", answers.retirement));
                ui.label(format!("Saving: {}", answers.saving));
                ui.weak(
                    "Each answer changes one thing and leaves the rest of the plan as it is. \"Funded\" means cash never goes negative.",
                );
            });
        }
        if let Some(comparison) = comparison {
            ui.weak(format!("Dashed lines: {}", comparison.name));
        }
        ui.add_space(8.0);

        // the other plan's figures lose its own inflation from its own start
        let other_deflator = comparison
            .map(|c| Deflator::new(&c.settings, real_dollars))
            .unwrap_or(deflator);
        let dashed = |name: &str, table: &Table| {
            let label = comparison
                .map(|c| format!("{} ({})", name, c.name))
                .unwrap_or_default();
            Line::new(label, other_deflator.points(table)).style(LineStyle::dashed_loose())
        };

        // each scenario's line, with inflation taken out by its own settings
        let scenario_lines = |pick: fn(&YearlyTotals) -> &Table| -> Vec<Line<'static>> {
            app.scenarios
                .iter()
                .filter_map(|scenario| {
                    let totals = scenario.totals.as_ref().ok()?;
                    let deflator = Deflator::new(&scenario.settings, real_dollars);
                    Some(
                        Line::new(scenario.name.clone(), deflator.points(pick(totals)))
                            .style(LineStyle::dotted_loose()),
                    )
                })
                .collect()
        };

        ui.label("Cash / Income / Expense");
        dollar_plot("chart_nie", 440.0).show(ui, |plot_ui| {
            plot_ui.line(Line::new("Cash", deflator.points(&totals.net)));
            plot_ui.line(Line::new("Income", deflator.points(&totals.income)));
            plot_ui.line(Line::new("Expense", deflator.points(&totals.expense)));
            if let Some(other) = comparison {
                plot_ui.line(dashed("Cash", &other.totals.net));
            }
            for line in scenario_lines(|totals| &totals.net) {
                plot_ui.line(line);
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
            for line in scenario_lines(|totals| &totals.saving) {
                plot_ui.line(line);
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
            for line in scenario_lines(|totals| &totals.net_worth) {
                plot_ui.line(line);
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
    if app.yearly_totals.is_some() || !app.scenarios.is_empty() {
        ui.add_space(12.0);
        ui.separator();
        scenarios(app, ui);
    }
    match action {
        Some(Action::RunMonteCarlo) => app.run_monte_carlo(),
        Some(Action::OpenComparison) => app.file_io.open_comparison(),
        Some(Action::ClearComparison) => app.comparison = None,
        Some(Action::ExportCsv) => app.export_csv(),
        Some(Action::ExportReport) => app.export_report(),
        Some(Action::GoalSeek) => app.run_goal_seek(),
        None => {}
    }
}

/// Named variations of the plan, kept in the plan file and drawn on the
/// charts above as dotted lines
fn scenarios(app: &mut FpApp, ui: &mut egui::Ui) {
    ui.strong("Scenarios");
    ui.weak(
        "Variations of this plan, run alongside it and drawn on the charts above as dotted lines. They are saved with the plan.",
    );
    let count = app.data["scenarios"].as_array().map_or(0, Vec::len);
    let has_spouse = app.data["settings"]["spouse"].is_object();
    let plan_retire = app.data["settings"]["ageRetire"].as_u64().unwrap_or(65);
    let spouse_retire = app.data["settings"]["spouse"]["ageRetire"]
        .as_u64()
        .unwrap_or(65);
    let mut changed = false;
    let mut remove = None;

    // (label, field, speed, range, tooltip) for the plain number knobs
    // a market drop with no year given falls in the year you retire
    let drop_year = app.data["settings"]["yearBorn"].as_u64().unwrap_or(0)
        + app.data["settings"]["ageRetire"].as_u64().unwrap_or(0);
    type Knob = (&'static str, &'static str, f64, (f64, f64), &'static str);
    const KNOBS: [Knob; 5] = [
        (
            "Spending (%)",
            "spendingPercent",
            1.0,
            (0.0, 500.0),
            "Every Expense account as a percent of what is entered: 90 spends 10% less",
        ),
        (
            "Returns (+/- points)",
            "returnShift",
            0.1,
            (-20.0, 20.0),
            "Added to the yearly return of every account whose return is a number: -1 turns 6% into 5%",
        ),
        (
            "Inflation (+/- points)",
            "inflationShift",
            0.1,
            (-10.0, 20.0),
            "Added to the plan's inflation rate",
        ),
        (
            "Social Security cut (%)",
            "ssaCutPercent",
            1.0,
            (0.0, 100.0),
            "Reduce every benefit by this much, from the benefit-cut year in Settings (2034 when none is set)",
        ),
        (
            "Market drop (%)",
            "marketDropPercent",
            1.0,
            (0.0, 99.0),
            "Stocks fall this far in one year. An account expecting 7% or more takes the whole fall; one expecting less is taken to hold fewer stocks and falls in proportion.",
        ),
    ];

    for index in 0..count {
        let scenario = &mut app.data["scenarios"][index];
        if !scenario.is_object() {
            continue;
        }
        ui.add_space(6.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let mut name = scenario["name"].as_str().unwrap_or("").to_string();
                if ui
                    .add(egui::TextEdit::singleline(&mut name).desired_width(220.0))
                    .changed()
                {
                    scenario["name"] = json!(name);
                    changed = true;
                }
                if ui.small_button("Remove").clicked() {
                    remove = Some(index);
                }
            });
            ui.horizontal_wrapped(|ui| {
                let mut ages = vec![("Retire at", "retireAge", plan_retire)];
                if has_spouse {
                    ages.push(("Spouse retires at", "spouseRetireAge", spouse_retire));
                }
                for (label, field, plan_age) in ages {
                    let mut on = !scenario[field].is_null();
                    if ui
                        .checkbox(&mut on, label)
                        .on_hover_text("Tick to change the retirement age in this scenario")
                        .changed()
                    {
                        scenario[field] = if on { json!(plan_age) } else { Value::Null };
                        changed = true;
                    }
                    if on {
                        let mut age = scenario[field].as_u64().unwrap_or(plan_age);
                        if ui
                            .push_id((index, field), |ui| {
                                ui.add(egui::DragValue::new(&mut age).range(18..=100))
                            })
                            .inner
                            .changed()
                        {
                            scenario[field] = json!(age);
                            changed = true;
                        }
                    }
                    ui.separator();
                }
                for (label, field, speed, (low, high), tooltip) in KNOBS {
                    ui.label(label).on_hover_text(tooltip);
                    let default = if field == "spendingPercent" {
                        100.0
                    } else {
                        0.0
                    };
                    let mut value = scenario[field].as_f64().unwrap_or(default);
                    if ui
                        .push_id((index, field), |ui| {
                            ui.add(
                                egui::DragValue::new(&mut value)
                                    .speed(speed)
                                    .range(low..=high),
                            )
                        })
                        .inner
                        .changed()
                    {
                        scenario[field] = json!(value);
                        changed = true;
                    }
                    if field == "marketDropPercent" && value > 0.0 {
                        ui.label("in");
                        let mut year = scenario["marketDropYear"].as_u64().unwrap_or(drop_year);
                        if ui
                            .push_id((index, "marketDropYear"), |ui| {
                                ui.add(egui::DragValue::new(&mut year).speed(1).range(1900..=2200))
                            })
                            .inner
                            .on_hover_text("The year of the fall. It starts as the year you retire, when a fall does the most harm.")
                            .changed()
                        {
                            scenario["marketDropYear"] = json!(year);
                            changed = true;
                        }
                    }
                    ui.separator();
                }
            });
        });
    }
    ui.add_space(6.0);
    if ui
        .button("+ Add Scenario")
        .on_hover_text("Add a variation of this plan to compare with it")
        .clicked()
    {
        if !app.data["scenarios"].is_array() {
            app.data["scenarios"] = json!([]);
        }
        if let Some(list) = app.data["scenarios"].as_array_mut() {
            list.push(crate::whatif::new_scenario(count));
            changed = true;
        }
    }
    if let Some(index) = remove
        && let Some(list) = app.data["scenarios"].as_array_mut()
    {
        list.remove(index);
        changed = true;
    }
    if changed {
        app.dirty = true;
    }

    // How each one comes out beside the plan
    if !app.scenarios.is_empty()
        && let Some(totals) = &app.yearly_totals
    {
        ui.add_space(8.0);
        let good = egui::Color32::from_rgb(60, 160, 90);
        let bad = egui::Color32::from_rgb(220, 60, 60);
        let plan_deflator = Deflator::new(&app.data["settings"], app.real_dollars);
        egui::Grid::new("scenario_results")
            .striped(true)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                ui.strong("");
                ui.strong("Money lasts?");
                ui.strong("Savings at the end");
                ui.strong("Net worth at the end");
                ui.end_row();
                let line =
                    |ui: &mut egui::Ui, name: &str, totals: &YearlyTotals, deflator: &Deflator| {
                        let summary = totals.summary();
                        ui.label(name);
                        match summary.first_negative_cash_year {
                            None => ui.colored_label(good, "Yes"),
                            Some(year) => ui.colored_label(bad, format!("No, short in {}", year)),
                        };
                        ui.label(fmt_dollars(
                            deflator.apply(summary.end_year, summary.end_savings),
                        ));
                        ui.label(fmt_dollars(
                            deflator.apply(summary.end_year, summary.end_net_worth),
                        ));
                        ui.end_row();
                    };
                line(ui, "This plan", totals, &plan_deflator);
                for scenario in &app.scenarios {
                    match &scenario.totals {
                        Ok(totals) => {
                            let deflator = Deflator::new(&scenario.settings, app.real_dollars);
                            line(ui, &scenario.name, totals, &deflator);
                        }
                        Err(e) => {
                            ui.label(&scenario.name);
                            ui.colored_label(bad, format!("Could not be run: {}", e));
                            ui.end_row();
                        }
                    }
                }
            });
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
            // found on the figures as shown: with inflation taken out the
            // peak is usually earlier than the largest future-dollar balance
            let (peak_year, peak) = totals
                .saving
                .iter()
                .map(|(year, value)| (year, deflator.apply(year, value)))
                .fold((summary.peak_savings_year, 0.0), |best, next| {
                    if next.1 > best.1 { next } else { best }
                });
            ui.label(format!(
                "Savings peak: {} in {}",
                fmt_dollars(peak),
                peak_year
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
