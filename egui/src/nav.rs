use eframe::egui;
use serde_json::json;
use uuid::Uuid;

use crate::app::{FpApp, Page, PendingAction};
use crate::platform::{self, SaveMode};

const ACCOUNT_TYPES: &[(&str, &str)] = &[
    ("income", "Income"),
    ("pension", "Pension / Annuity"),
    ("event", "One-off Events"),
    ("ssa", "SSA"),
    ("retirement", "Retirement"),
    ("hsa", "HSA"),
    ("college", "College"),
    ("expense", "Expense"),
    ("loan", "Loan"),
    ("mortgage", "Mortgage"),
    ("savings", "Savings"),
];

pub fn show_nav(app: &mut FpApp, ui: &mut egui::Ui) {
    egui::Panel::left("nav_panel")
        .exact_size(230.0)
        .show(ui, |ui| {
            ui.add_space(4.0);

            // Top-level nav links
            if ui
                .selectable_label(app.selected == Page::Dashboard, "📊  Dashboard")
                .clicked()
            {
                app.selected = Page::Dashboard;
            }
            if ui
                .selectable_label(app.selected == Page::CashFlow, "💰  Cash Flow")
                .clicked()
            {
                app.selected = Page::CashFlow;
            }
            let problems = app.warnings.len()
                + app.error.is_some() as usize
                + app.file_error.is_some() as usize;
            let checks_label = if problems > 0 {
                format!("⚠  Checks ({})", problems)
            } else {
                String::from("✔  Checks")
            };
            if ui
                .selectable_label(app.selected == Page::Checks, checks_label)
                .clicked()
            {
                app.selected = Page::Checks;
            }
            if ui
                .selectable_label(app.selected == Page::YearlyUpdate, "🗓  Yearly Update")
                .on_hover_text("Enter this year's balance for every account on one page")
                .clicked()
            {
                app.selected = Page::YearlyUpdate;
            }
            if ui
                .selectable_label(app.selected == Page::Settings, "⚙  Settings")
                .clicked()
            {
                app.selected = Page::Settings;
            }
            if ui
                .selectable_label(app.selected == Page::Figures, "📖  Built-in Figures")
                .clicked()
            {
                app.selected = Page::Figures;
            }

            ui.separator();

            // Footer with New / Open / Save and the messages, laid out first
            // so it always stays on screen; the account tree takes what is left
            egui::Panel::bottom("nav_footer")
                .resizable(false)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("New").clicked() {
                            request_new(app);
                        }
                        if ui.button("Open...").clicked() {
                            request_open(app);
                        }
                    });
                    let can_save = !app.data.is_null();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(can_save, egui::Button::new("Save"))
                            .clicked()
                        {
                            save_file(app);
                        }
                        if ui
                            .add_enabled(can_save, egui::Button::new("Save As..."))
                            .clicked()
                        {
                            save_file_as(app);
                        }
                    });

                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(app.can_undo(), egui::Button::new("Undo"))
                            .on_hover_text("Take back the last edit (Ctrl+Z)")
                            .clicked()
                        {
                            app.undo();
                        }
                        if ui
                            .add_enabled(app.can_redo(), egui::Button::new("Redo"))
                            .on_hover_text("Put back the edit Undo took away (Ctrl+Y)")
                            .clicked()
                        {
                            app.redo();
                        }
                    });

                    if app.modified {
                        ui.weak("● Unsaved changes");
                    }
                    if app.autosave_waiting {
                        ui.add_space(4.0);
                        ui.colored_label(
                            egui::Color32::from_rgb(220, 150, 40),
                            "Edits from an earlier session were never saved.",
                        );
                        ui.horizontal(|ui| {
                            if ui
                                .button("Restore")
                                .on_hover_text("Load those edits. The file itself changes only when you Save.")
                                .clicked()
                            {
                                app.restore_autosave();
                            }
                            if ui
                                .button("Discard")
                                .on_hover_text("Throw those edits away and keep the plan as it was saved")
                                .clicked()
                            {
                                app.discard_autosave();
                            }
                        });
                    }

                    let error_color = egui::Color32::from_rgb(220, 60, 60);
                    if let Some(err) = &app.file_error.clone() {
                        ui.add_space(4.0);
                        ui.colored_label(error_color, format!("⚠ {}", err));
                    }
                    if let Some(err) = &app.error.clone() {
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("nav_error_scroll")
                            .max_height(120.0)
                            .show(ui, |ui| {
                                ui.colored_label(error_color, format!("⚠ {}", err));
                            });
                    }
                    if let (None, None, Some(status)) =
                        (&app.file_error, &app.error, &app.status.clone())
                    {
                        // Confirmation for the last file operation.  Mostly for the web
                        // build, where a save is otherwise silent.
                        ui.add_space(4.0);
                        ui.weak(status);
                    }

                    // Engine warnings from the last analysis (misconfigurations that
                    // were worked around rather than aborting the run)
                    if !app.warnings.is_empty() {
                        const MAX_SHOWN: usize = 2;
                        let warning_color = egui::Color32::from_rgb(220, 150, 40);
                        ui.add_space(4.0);
                        for warning in app.warnings.iter().take(MAX_SHOWN) {
                            ui.colored_label(warning_color, format!("⚠ {}", warning));
                        }
                        if app.warnings.len() > MAX_SHOWN {
                            // the rest stay one click away instead of being dropped
                            egui::CollapsingHeader::new(format!(
                                "… and {} more",
                                app.warnings.len() - MAX_SHOWN
                            ))
                            .id_salt("more_warnings")
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("more_warnings_scroll")
                                    .max_height(160.0)
                                    .show(ui, |ui| {
                                        for warning in app.warnings.iter().skip(MAX_SHOWN) {
                                            ui.colored_label(
                                                warning_color,
                                                format!("⚠ {}", warning),
                                            );
                                        }
                                    });
                            });
                        }
                    }
                });

            // Scrollable account tree
            egui::ScrollArea::vertical()
                .id_salt("nav_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 0,
                            right: 10,
                            top: 0,
                            bottom: 0,
                        })
                        .show(ui, |ui| {
                            if app.data.is_null() {
                                ui.weak("Open a file to see accounts");
                                return;
                            }

                            // Group accounts by type in a single pass (collected
                            // up-front to avoid borrow issues while rendering)
                            let mut groups: std::collections::HashMap<
                                String,
                                Vec<(String, String)>,
                            > = std::collections::HashMap::new();
                            // closed accounts are kept for their history and
                            // stay out of the way unless asked for
                            let mut closed = 0;
                            if let Some(accounts) = app.data["accounts"].as_object() {
                                for (uuid, v) in accounts {
                                    let is_closed = crate::upkeep::is_closed(v);
                                    closed += is_closed as usize;
                                    if is_closed && !app.show_closed {
                                        continue;
                                    }
                                    if let Some(type_key) = v["type"].as_str() {
                                        let name = v["name"].as_str().unwrap_or("Unnamed");
                                        groups.entry(type_key.to_string()).or_default().push((
                                            uuid.clone(),
                                            if is_closed {
                                                format!("{} (closed)", name)
                                            } else {
                                                name.to_string()
                                            },
                                        ));
                                    }
                                }
                            }

                            for (type_key, type_label) in ACCOUNT_TYPES {
                                let mut type_accounts =
                                    groups.remove(*type_key).unwrap_or_default();
                                // sort by name (uuid as tiebreak) — map order is
                                // uuid order, which looks random to the user
                                type_accounts.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));

                                let header_text =
                                    format!("{} ({})", type_label, type_accounts.len());

                                egui::CollapsingHeader::new(header_text)
                                    .id_salt(*type_key)
                                    .show(ui, |ui| {
                                        for (uuid, name) in &type_accounts {
                                            let selected =
                                                app.selected == Page::Account(uuid.clone());
                                            if ui.selectable_label(selected, name).clicked() {
                                                app.selected = Page::Account(uuid.clone());
                                            }
                                        }
                                        if ui.small_button("+ Add").clicked() {
                                            add_account(app, type_key);
                                        }
                                    });
                            }
                            if closed > 0 {
                                ui.add_space(6.0);
                                ui.checkbox(
                                    &mut app.show_closed,
                                    format!("Show closed accounts ({})", closed),
                                )
                                .on_hover_text(
                                    "Closed accounts are left out of the plan and kept for their history",
                                );
                            }
                        }); // Frame
                });
        });
}

/// A new plan: default settings, no accounts.
fn default_plan(year_start: u32) -> serde_json::Value {
    json!({
        "settings": {
            "ageRetire": 65,
            "ageDie": 90,
            "yearBorn": year_start - 35,
            "yearStart": year_start,
            "inflationBase": 3.0,
            "taxIncome": 22.0,
            "taxCapitalGains": 15.0,
            "retirementCostOfLiving": 80.0,
            "ssa": {
                "breakpoints": { "low": 25000.0, "high": 34000.0 },
                "taxableIncomePercentage": { "low": 50.0, "high": 85.0 },
                "wageGrowth": 1.0
            },
            // a new plan draws on savings when cash runs short; choosing an
            // account to sweep surplus cash into is left to the user
            "cash": {
                "starting": 0.0,
                "buffer": 0.0,
                "sweepTo": null,
                "coverShortfalls": true,
                "shortfallStrategy": "listed",
                "shortfallOrder": []
            }
        },
        "accounts": {}
    })
}

/// "New", unless that would throw away unsaved edits — then ask first.
pub fn request_new(app: &mut FpApp) {
    if app.modified {
        app.pending = Some(PendingAction::New);
    } else {
        new_file(app);
    }
}

/// "Open...", unless that would throw away unsaved edits — then ask first.
pub fn request_open(app: &mut FpApp) {
    if app.modified {
        app.pending = Some(PendingAction::Open);
    } else {
        open_file(app);
    }
}

/// Start a new plan with sensible default settings and no accounts.
pub fn new_file(app: &mut FpApp) {
    app.mark_loaded();
    app.data = default_plan(platform::current_year());
    app.file_path = None;
    app.file_name = None;
    app.selected = Page::Settings;
    app.error = None;
    app.file_error = None;
    app.status = None;
    app.comparison = None;
    app.dirty = true;
    // "Save" must ask where to put the new plan, not write over the last file
    app.file_io.forget_current_file();
}

/// Ask for a plan file.  The read lands in `FpApp` via the file-event queue —
/// on the web the picker is asynchronous, so it is not open yet when this
/// returns.
pub fn open_file(app: &mut FpApp) {
    app.file_io.open();
}

pub fn save_file(app: &mut FpApp) {
    request_save(app, SaveMode::InPlace);
}

pub fn save_file_as(app: &mut FpApp) {
    request_save(app, SaveMode::Prompt);
}

fn request_save(app: &mut FpApp, mode: SaveMode) {
    // written with every setting the engine knows, so the file shows them all
    match serde_json::to_string_pretty(&crate::analyze::with_defaults(&app.data)) {
        Ok(json) => {
            app.file_io.save(
                mode,
                app.file_path.as_deref(),
                &app.suggested_file_name(),
                json,
            );
        }
        Err(e) => {
            app.file_error = Some(format!("Failed to serialize data: {}", e));
        }
    }
}

fn add_account(app: &mut FpApp, account_type: &str) {
    if !app.data.is_object() {
        // No plan open (the tree is not shown in this state, but guard anyway)
        return;
    }
    // Older or hand-edited files may lack the accounts object entirely —
    // create it rather than silently dropping the new account
    if !app.data["accounts"].is_object() {
        app.data["accounts"] = json!({});
    }
    let uuid = Uuid::new_v4().to_string();
    let mut account = default_account(account_type);
    if account_type == "hsa" {
        // a new HSA starts capped at the federal limit for the plan's first year
        let year_start = app.data["settings"]["yearStart"].as_u64().unwrap_or(0) as u32;
        let (limit, catch_up) =
            accounts::federal_hsa_limit(accounts::HsaCoverage::SelfOnly, year_start);
        account["contributionLimit"] = json!(limit);
        account["catchUp"] = json!(catch_up);
    }
    if account_type == "ssa"
        && let Some(born) = app.data["settings"]["yearBorn"].as_u64()
    {
        // full retirement age depends on the birth year
        let fra = accounts::full_retirement_age(born as u32);
        account["fullRetirementAge"] = json!(fra);
        account["claimAge"] = json!(fra.ceil() as u32);
    }
    if let Some(accounts) = app.data["accounts"].as_object_mut() {
        accounts.insert(uuid.clone(), account);
        app.selected = Page::Account(uuid);
        app.dirty = true;
    }
}

fn default_account(account_type: &str) -> serde_json::Value {
    match account_type {
        "income" => json!({
            "type": "income",
            "name": "New Income",
            "table": {},
            "base": 0.0,
            "startIn": "yearStart",
            // year ranges are inclusive: the last working year is the one
            // before retirement, when withdrawals and benefits begin
            "endIn": {"base": "yearRetire", "delta": -1},
            "raise": 3.0,
            "owner": "self",
            "notes": null
        }),
        "pension" => json!({
            "type": "pension",
            "name": "New Pension",
            "owner": "self",
            "amount": 12000.0,
            "inflatesUntilStart": true,
            "startIn": "yearRetire",
            "cola": 0.0,
            "survivorPercent": 0.0,
            "taxable": true,
            "notes": null
        }),
        "event" => json!({
            "type": "event",
            "name": "New Event",
            "kind": "purchase",
            "year": {"base": "yearStart", "delta": 1},
            "amount": 10000.0,
            "inflates": true,
            "taxable": false,
            "notes": null
        }),
        // no "table": the SSA account has no historical-data field in the
        // engine.  A new one works its benefit out from the plan's income.
        "ssa" => json!({
            "type": "ssa",
            "name": "Social Security",
            "base": 0.0,
            "benefitSource": "estimate",
            "workStartAge": 22,
            "earnings": {},
            "earningsAccounts": null,
            "statementMode": false,
            "claimAge": 67,
            "fullRetirementAge": 67.0,
            "owner": "self",
            "cola": "inflationBase",
            "startIn": "yearRetire",
            "endIn": "yearDie",
            "notes": null
        }),
        "retirement" => json!({
            "type": "retirement",
            "name": "New Retirement",
            "table": {},
            "startIn": "yearStart",
            "endIn": {"base": "yearRetire", "delta": -1},
            "startOut": "yearRetire",
            "endOut": "yearEnd",
            "contributionValue": 10000.0,
            "contributionType": "fixed",
            "yearlyReturn": 6.0,
            "withdrawalType": "end_at_zero",
            "withdrawalValue": 0.0,
            "taxStatus": "contribute_pretax_taxed_when_used",
            "incomeLink": null,
            "matching": null,
            "notes": null
        }),
        "hsa" => json!({
            "type": "hsa",
            "name": "New HSA",
            "table": {},
            "startIn": "yearStart",
            "endIn": {"base": "yearRetire", "delta": -1},
            "startOut": "yearStart",
            "endOut": "yearEnd",
            "contributionValue": 3000.0,
            "contributionType": "fixed",
            "employerContribution": 0.0,
            "yearlyReturn": 5.0,
            "taxStatus": "contribute_pretax_untaxed_when_used",
            "owner": "self",
            "coverage": "self_only",
            // replaced with the federal limit for the plan's first year
            // when the account is added
            "contributionLimit": 4400.0,
            "catchUp": 1000.0,
            "notes": null
        }),
        "college" => json!({
            "type": "college",
            "name": "New College Fund",
            "table": {},
            // contributions until college starts ~16 years out, then draw down over 4 years
            "startIn": "yearStart",
            "endIn": {"base": "yearStart", "delta": 16},
            "startOut": {"base": "yearStart", "delta": 16},
            "endOut": {"base": "yearStart", "delta": 20},
            "contributionValue": 5000.0,
            "contributionType": "fixed",
            "yearlyReturn": 5.0,
            "withdrawalType": "end_at_zero",
            "withdrawalValue": 0.0,
            "taxStatus": "contribute_taxed_earnings_untaxed_when_used",
            "notes": null
        }),
        "expense" => json!({
            "type": "expense",
            "name": "New Expense",
            "table": {},
            "startOut": "yearStart",
            "endOut": "yearEnd",
            "expenseType": "fixed_with_inflation",
            "expenseValue": 1000.0,
            "isHealthcare": false,
            "isEducation": false,
            "scalesWithCol": true,
            "notes": null
        }),
        "loan" => json!({
            "type": "loan",
            "name": "New Loan",
            "table": {},
            "startOut": "yearStart",
            "endOut": {"base": "yearStart", "delta": 10},
            "paymentType": "fixed",
            "paymentValue": 500.0,
            "rate": 5.0,
            "notes": null
        }),
        "mortgage" => json!({
            "type": "mortgage",
            "name": "New Mortgage",
            "table": {},
            "startOut": "yearStart",
            "endOut": {"base": "yearStart", "delta": 30},
            "paymentType": "fixed",
            "paymentValue": 2000.0,
            "rate": 6.5,
            "compoundTime": 12.0,
            "mortgageInsurance": 0.0,
            "ltvLimit": 80.0,
            "escrowValue": 300.0,
            "escrowAfterPayoff": true,
            "homeValue": 400000.0,
            "homeAppreciation": "inflationBase",
            "downPayment": 0.0,
            "closingCosts": 0.0,
            "saleYear": null,
            "sellingCosts": 6.0,
            "purchasePrice": null,
            "notes": null
        }),
        "savings" => json!({
            "type": "savings",
            "name": "New Savings",
            "table": {},
            "startIn": "yearStart",
            "endIn": {"base": "yearRetire", "delta": -1},
            "startOut": "yearRetire",
            "endOut": "yearEnd",
            "contributionValue": 5000.0,
            "contributionType": "fixed",
            "yearlyReturn": 5.0,
            "withdrawalType": "end_at_zero",
            "withdrawalValue": 0.0,
            "taxStatus": "contribute_taxed_earnings_taxed",
            "costBasis": null,
            "returnGlide": null,
            "notes": null
        }),
        _ => json!({"type": account_type, "name": "New Account"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_plan_matches_the_engine_schema() {
        // The "New" plan template must deserialize and simulate cleanly, so a
        // brand-new plan never greets the user with a parse error.
        let plan = default_plan(2026);
        let data: accounts::UserData<accounts::SimAccount> =
            serde_json::from_value(plan).expect("default plan does not deserialize");
        accounts::run(data).expect("default plan does not simulate");
    }

    #[test]
    fn default_templates_do_not_overlap_work_and_retirement() {
        // Year ranges are inclusive, so money must stop flowing in the year
        // before withdrawals and benefits begin at yearRetire.
        let last_working_year = json!({"base": "yearRetire", "delta": -1});
        for type_key in ["income", "retirement", "hsa", "savings"] {
            assert_eq!(
                default_account(type_key)["endIn"],
                last_working_year,
                "{type_key}"
            );
        }
    }

    #[test]
    fn default_account_templates_match_the_accounts_schema() {
        // Every "+ Add" template must deserialize into the engine's
        // SimAccount — this catches schema drift between the UI templates
        // and the accounts crate (removed/renamed fields).
        for (type_key, _) in ACCOUNT_TYPES {
            let template = default_account(type_key);
            let result: Result<accounts::SimAccount, _> = serde_json::from_value(template.clone());
            assert!(
                result.is_ok(),
                "default template for '{}' does not deserialize: {}\n{}",
                type_key,
                result.err().unwrap(),
                serde_json::to_string_pretty(&template).unwrap()
            );
        }
    }
}
