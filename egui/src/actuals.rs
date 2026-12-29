//! Import Actuals: yearly spending and income worked out by the Ledger app,
//! and the cash held as the plan starts, brought into the plan after you have
//! looked them over.

use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::app::{FpApp, Page};
use crate::upkeep::is_closed;
use crate::widgets;

/// What the file says it is, and the newest layout this page can read
const FORMAT: &str = "fpapp-actuals";
const VERSION: u64 = 2;

/// What was earned or spent during a year
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Figure {
    account_id: String,
    account_name: String,
    year: u32,
    value: f64,
    #[serde(default)]
    source: String,
}

/// Everyday money on one day: bank accounts less what the cards owed
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cash {
    /// The day, as 2025-12-31
    as_of: String,
    value: f64,
    #[serde(default)]
    source: String,
}

/// An opened file, waiting to be looked over
#[derive(Debug, Clone)]
pub struct Actuals {
    file: String,
    generated: String,
    /// Each figure, with your choice to bring it in once you have made one
    figures: Vec<(Figure, Option<bool>)>,
    /// The cash to start the plan with, and your choice likewise
    cash: Option<(Cash, Option<bool>)>,
}

/// Read an actuals file.  The plan is not looked at yet: it can be edited, or
/// another opened, while the figures are on screen.
pub fn parse(file: &str, text: &str) -> Result<Actuals, String> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("it is not valid JSON ({e})"))?;
    if value["format"] != FORMAT {
        return Err(String::from(
            "it is not an actuals file. Save one from the Retirement plan page of the Ledger app",
        ));
    }
    if value["version"].as_u64() != Some(VERSION) {
        return Err(String::from(
            "it was saved by a different version of the Ledger app than this one can read",
        ));
    }
    let figures: Vec<Figure> = serde_json::from_value(value["figures"].clone())
        .map_err(|e| format!("its figures could not be read ({e})"))?;
    let cash: Option<Cash> = serde_json::from_value(value["cash"].clone())
        .map_err(|e| format!("its cash figure could not be read ({e})"))?;
    Ok(Actuals {
        file: file.to_string(),
        generated: value["generated"].as_str().unwrap_or_default().to_string(),
        figures: figures.into_iter().map(|f| (f, None)).collect(),
        cash: cash.map(|c| (c, None)),
    })
}

/// What the plan has for this account and year now
fn current(data: &Value, figure: &Figure) -> Option<f64> {
    data["accounts"][figure.account_id.as_str()]["table"][figure.year.to_string()].as_f64()
}

/// Why a figure cannot go into this plan, if it cannot
fn problem(data: &Value, figure: &Figure) -> Option<&'static str> {
    let account = &data["accounts"][figure.account_id.as_str()];
    if !account.is_object() {
        return Some("not in this plan");
    }
    if is_closed(account) {
        return Some("closed in this plan");
    }
    if !matches!(account["type"].as_str(), Some("income" | "expense")) {
        return Some("not an income or an expense in this plan");
    }
    // the engine refuses these, which would stop the whole projection
    let not_negative = account["isHealthcare"] == true || account["isEducation"] == true;
    if not_negative && figure.value < 0.0 {
        return Some("cannot be less than zero");
    }
    None
}

/// Whether the plan already has this amount, to the cent
fn same(current: Option<f64>, value: f64) -> bool {
    current.is_some_and(|c| (c - value).abs() < 0.005)
}

/// The cash the plan starts with now
fn cash_now(data: &Value) -> Option<f64> {
    data["settings"]["cash"]["starting"].as_f64()
}

/// Why the file's cash may not be what this plan starts with, if so: it
/// should be from the end of the year before the plan's first
fn cash_doubt(data: &Value, cash: &Cash) -> Option<String> {
    let start = data["settings"]["yearStart"].as_i64()?;
    let year: i64 = cash.as_of.get(..4)?.parse().ok()?;
    (year + 1 != start).then(|| format!("the plan starts in {start}"))
}

impl Actuals {
    /// The figures that would be written now: ones you ticked, and ones you
    /// have not touched that are new or different
    fn chosen<'a>(&'a self, data: &'a Value) -> impl Iterator<Item = &'a Figure> {
        self.figures
            .iter()
            .filter(|(f, choice)| {
                problem(data, f).is_none()
                    && !same(current(data, f), f.value)
                    && choice.unwrap_or(true)
            })
            .map(|(f, _)| f)
    }

    /// The cash that would be written now.  A figure from another year than
    /// the plan starts from is only written when you tick it.
    fn chosen_cash(&self, data: &Value) -> Option<&Cash> {
        let (cash, choice) = self.cash.as_ref()?;
        let wanted = choice.unwrap_or(cash_doubt(data, cash).is_none());
        (cash.value.is_finite() && !same(cash_now(data), cash.value) && wanted).then_some(cash)
    }

    /// How many figures would be written now
    fn count(&self, data: &Value) -> usize {
        self.chosen(data).count() + usize::from(self.chosen_cash(data).is_some())
    }

    /// Write the chosen figures into the plan.  Returns how many.
    fn apply(&self, data: &mut Value) -> usize {
        let cash = self.chosen_cash(data).map(|c| c.value);
        if let Some(value) = cash {
            let settings = &mut data["settings"];
            if !settings["cash"].is_object() {
                // as the Settings page makes it
                settings["cash"] = json!({
                    "buffer": 0.0, "sweepTo": null, "coverShortfalls": false, "shortfallOrder": []
                });
            }
            settings["cash"]["starting"] = json!(value);
        }
        let chosen: Vec<Figure> = self.chosen(data).cloned().collect();
        for figure in &chosen {
            let account = &mut data["accounts"][figure.account_id.as_str()];
            if !account["table"].is_object() {
                account["table"] = json!({});
            }
            account["table"][figure.year.to_string()] = json!(figure.value);
        }
        chosen.len() + usize::from(cash.is_some())
    }
}

pub fn show(app: &mut FpApp, ui: &mut egui::Ui) {
    ui.heading("Import Actuals");
    ui.add_space(4.0);
    ui.label(
        "Bring in what you really spent and earned in past years, and the cash you hold, from a file saved on the Retirement plan page of the Ledger app.",
    );
    ui.weak(
        "A recorded year replaces the plan's own calculation for that year. Nothing changes until you press the button below the list, and Undo takes it all back.",
    );
    ui.add_space(6.0);
    if ui.button("Open Actuals File…").clicked() {
        app.file_io.open_actuals();
    }
    // taken out while it is on screen, so the plan can be changed alongside
    let Some(mut actuals) = app.actuals.take() else {
        return;
    };
    ui.add_space(8.0);
    ui.label(format!("{}, saved {}", actuals.file, actuals.generated));
    if actuals.figures.is_empty() && actuals.cash.is_none() {
        ui.weak("The file has no figures in it.");
    }
    let mut go_to = None;
    let changed_color = egui::Color32::from_rgb(220, 150, 40);
    egui::Grid::new("import_actuals")
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for title in ["", "Account", "Year", "In the plan", "In the file", ""] {
                ui.strong(title);
            }
            ui.end_row();
            if let Some((cash, choice)) = &mut actuals.cash {
                let now = cash_now(&app.data);
                let done = same(now, cash.value);
                let doubt = cash_doubt(&app.data, cash);
                let usable = cash.value.is_finite() && !done;
                let mut on = usable && choice.unwrap_or(doubt.is_none());
                if ui
                    .add_enabled(usable, egui::Checkbox::without_text(&mut on))
                    .changed()
                {
                    *choice = Some(on);
                }
                if ui
                    .link("Cash Today")
                    .on_hover_text("Open Settings, where this is kept")
                    .clicked()
                {
                    go_to = Some(Page::Settings);
                }
                ui.label(format!("on {}", cash.as_of));
                match now {
                    Some(value) => ui.label(widgets::fmt_dollars(value)),
                    None => ui.weak("nothing"),
                };
                ui.label(widgets::fmt_dollars(cash.value))
                    .on_hover_text(format!("From {}", cash.source));
                match doubt {
                    _ if done => ui.weak("✔ already in the plan"),
                    Some(why) => ui.colored_label(
                        changed_color,
                        format!("From another year: {why}. Tick it to use it anyway"),
                    ),
                    None => ui.colored_label(changed_color, "will be replaced"),
                };
                ui.end_row();
            }
            for (i, (figure, choice)) in actuals.figures.iter_mut().enumerate() {
                let now = current(&app.data, figure);
                let trouble = problem(&app.data, figure);
                let done = same(now, figure.value);
                let usable = trouble.is_none() && !done;
                let mut on = usable && choice.unwrap_or(true);
                let tick = ui
                    .push_id(("actual", i), |ui| {
                        ui.add_enabled(usable, egui::Checkbox::without_text(&mut on))
                    })
                    .inner;
                if tick.changed() {
                    *choice = Some(on);
                }
                // the plan's own name, which may have changed since
                let account = &app.data["accounts"][figure.account_id.as_str()];
                match account["name"].as_str() {
                    Some(name) => {
                        if ui.link(name).on_hover_text("Open this account").clicked() {
                            go_to = Some(Page::Account(figure.account_id.clone()));
                        }
                    }
                    None => {
                        ui.label(&figure.account_name);
                    }
                }
                ui.label(figure.year.to_string());
                match now {
                    Some(value) => ui.label(widgets::fmt_dollars(value)),
                    None => ui.weak("nothing"),
                };
                ui.label(widgets::fmt_dollars(figure.value))
                    .on_hover_text(format!("From {}", figure.source));
                match trouble {
                    Some(why) => ui.colored_label(changed_color, format!("Left out: {why}")),
                    None if done => ui.weak("✔ already in the plan"),
                    None if now.is_some() => ui.colored_label(changed_color, "will be replaced"),
                    None => ui.label(""),
                };
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    let count = actuals.count(&app.data);
    let mut close = false;
    ui.horizontal(|ui| {
        let label = match count {
            1 => String::from("Put 1 Figure into the Plan"),
            n => format!("Put {n} Figures into the Plan"),
        };
        if ui
            .add_enabled(count > 0, egui::Button::new(label))
            .clicked()
        {
            let written = actuals.apply(&mut app.data);
            app.dirty = true;
            app.status = Some(format!("Imported {written} actuals from {}", actuals.file));
        }
        close = ui.button("Close File").clicked();
    });
    if !close {
        app.actuals = Some(actuals);
    }
    if let Some(page) = go_to {
        app.selected = page;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Value {
        json!({ "settings": { "yearStart": 2025 }, "accounts": {
            "food": { "type": "expense", "name": "Food", "table": { "2023": 4000.0 } },
            "care": { "type": "expense", "name": "Care", "isHealthcare": true },
            "job": { "type": "income", "name": "Job" },
            "bank": { "type": "savings", "name": "Bank", "table": {} },
            "old": { "type": "expense", "name": "Old", "closed": true, "table": {} }
        }})
    }

    fn figure(id: &str, year: u32, value: f64) -> Value {
        json!({ "accountId": id, "accountName": id, "year": year,
                "value": value, "source": "somewhere" })
    }

    fn file(figures: Vec<Value>) -> String {
        json!({ "format": FORMAT, "version": VERSION, "generated": "2026-01-02",
                "figures": figures })
        .to_string()
    }

    fn with_cash(as_of: &str, value: f64) -> String {
        json!({ "format": FORMAT, "version": VERSION, "generated": "2026-01-02", "figures": [],
                "cash": { "asOf": as_of, "value": value, "source": "Checking, Card" } })
        .to_string()
    }

    #[test]
    fn figures_fill_empty_years_and_replace_different_ones() {
        let mut data = plan();
        let actuals = parse(
            "a.json",
            &file(vec![
                figure("food", 2023, 4000.0),
                figure("food", 2024, 5120.55),
                // no table on this account yet
                figure("care", 2024, 300.0),
                figure("job", 2024, 90000.0),
            ]),
        )
        .unwrap();
        // the first is there already
        assert_eq!(actuals.apply(&mut data), 3);
        assert_eq!(data["accounts"]["food"]["table"]["2024"], json!(5120.55));
        assert_eq!(data["accounts"]["care"]["table"]["2024"], json!(300.0));
        assert_eq!(data["accounts"]["job"]["table"]["2024"], json!(90000.0));
        assert_eq!(data["accounts"]["food"]["table"]["2023"], json!(4000.0));
        // and a second time there is nothing left to do
        assert_eq!(actuals.apply(&mut data), 0);
    }

    #[test]
    fn figures_that_do_not_fit_the_plan_are_left_out() {
        let mut data = plan();
        let before = data.clone();
        let mut actuals = parse(
            "a.json",
            &file(vec![
                figure("gone", 2024, 1.0),
                figure("old", 2024, 1.0),
                // a balance is not a year's spending
                figure("bank", 2024, 1.0),
                figure("care", 2024, -1.0),
                figure("food", 2024, 1.0),
            ]),
        )
        .unwrap();
        actuals.figures[4].1 = Some(false); // unticked
        // a tick from another plan does not get past the checks
        actuals.figures[0].1 = Some(true);
        assert_eq!(actuals.apply(&mut data), 0);
        assert_eq!(data, before);
        // refunds can outweigh ordinary spending
        let refund = parse("a.json", &file(vec![figure("food", 2024, -5.0)])).unwrap();
        assert_eq!(refund.apply(&mut data), 1);
    }

    #[test]
    fn cash_becomes_what_the_plan_starts_with() {
        // no cash settings yet: they are made as the Settings page makes them
        let mut data = plan();
        let actuals = parse("a.json", &with_cash("2024-12-31", 1234.5)).unwrap();
        assert_eq!(actuals.count(&data), 1);
        assert_eq!(actuals.apply(&mut data), 1);
        assert_eq!(data["settings"]["cash"]["starting"], json!(1234.5));
        assert_eq!(data["settings"]["cash"]["coverShortfalls"], json!(false));
        assert_eq!(actuals.apply(&mut data), 0);

        // the rest of the cash settings are kept, and owing money is allowed
        data["settings"]["cash"]["buffer"] = json!(500.0);
        let owing = parse("a.json", &with_cash("2024-12-31", -20.0)).unwrap();
        assert_eq!(owing.apply(&mut data), 1);
        assert_eq!(
            data["settings"]["cash"],
            json!({
                "buffer": 500.0, "sweepTo": null, "coverShortfalls": false,
                "shortfallOrder": [], "starting": -20.0
            })
        );
    }

    #[test]
    fn cash_from_another_year_waits_to_be_ticked() {
        let mut data = plan();
        let before = data.clone();
        let mut early = parse("a.json", &with_cash("2023-06-30", 99.0)).unwrap();
        assert_eq!(early.apply(&mut data), 0);
        assert_eq!(data, before);
        early.cash.as_mut().unwrap().1 = Some(true);
        assert_eq!(early.apply(&mut data), 1);
        assert_eq!(cash_now(&data), Some(99.0));
        // and one from the right year can be left out
        let mut right = parse("a.json", &with_cash("2024-12-31", 5.0)).unwrap();
        right.cash.as_mut().unwrap().1 = Some(false);
        assert_eq!(right.apply(&mut data), 0);
    }

    #[test]
    fn other_files_are_refused_with_a_reason() {
        let reason = |text: &str| parse("a.json", text).unwrap_err();
        assert!(reason("nope").contains("not valid JSON"));
        assert!(reason(&plan().to_string()).contains("not an actuals file"));
        let older = file(vec![]).replace("\"version\":2", "\"version\":1");
        assert!(reason(&older).contains("different version"));
        let broken = file(vec![json!({ "accountId": "food" })]);
        assert!(reason(&broken).contains("could not be read"));
        let no_day = with_cash("x", 1.0).replace("asOf", "when");
        assert!(reason(&no_day).contains("cash figure could not be read"));
    }
}
