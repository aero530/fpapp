use eframe::egui;
use serde_json::{Value, json};

use crate::app::FpApp;
use crate::widgets;

mod college;
mod common;
mod event;
mod expense;
mod hsa;
mod income;
mod loan;
mod mortgage;
mod pension;
mod retirement;
mod savings;
mod ssa;

pub(super) const CONTRIBUTION_OPTIONS: &[(&str, &str)] = &[
    ("fixed", "Fixed Amount"),
    ("percent_of_income", "% of Income"),
    ("fixed_with_inflation", "Fixed + Inflation"),
];

pub(super) const WITHDRAWAL_OPTIONS: &[(&str, &str)] = &[
    ("fixed", "Fixed Amount"),
    ("fixed_with_inflation", "Fixed + Inflation"),
    ("end_at_zero", "Draw Down to Zero"),
    ("col_frac_of_savings", "Cover Shortfall"),
    ("other", "Other"),
];

/// College balances are excluded from the savings pool, so the
/// cover-shortfall strategy is not meaningful for them and is not offered.
pub(super) const COLLEGE_WITHDRAWAL_OPTIONS: &[(&str, &str)] = &[
    ("fixed", "Fixed Amount"),
    ("fixed_with_inflation", "Fixed + Inflation"),
    ("end_at_zero", "Draw Down to Zero"),
    ("education_expenses", "Pay Education Expenses"),
    ("other", "Other"),
];

pub(super) const TAX_STATUS_OPTIONS: &[(&str, &str)] = &[
    (
        "contribute_taxed_earnings_untaxed_when_used",
        "Roth (post-tax, tax-free withdrawal)",
    ),
    (
        "contribute_taxed_earnings_taxed",
        "Taxed Yearly (earnings as capital gains)",
    ),
    (
        "contribute_taxed_earnings_taxed_as_income",
        "Taxed Yearly (interest as income)",
    ),
    (
        "contribute_pretax_taxed_when_used",
        "Traditional (pre-tax, taxed on withdrawal)",
    ),
    (
        "contribute_pretax_untaxed_when_used",
        "Tax-Free (HSA / 529)",
    ),
];

/// Savings accounts can also defer tax on growth until the money is taken out
pub(super) const SAVINGS_TAX_STATUS_OPTIONS: &[(&str, &str)] = &[
    (
        "contribute_taxed_earnings_untaxed_when_used",
        "Roth (post-tax, tax-free withdrawal)",
    ),
    (
        "contribute_taxed_earnings_taxed",
        "Taxed Yearly (earnings as capital gains)",
    ),
    (
        "contribute_taxed_earnings_taxed_as_income",
        "Taxed Yearly (interest as income)",
    ),
    (
        "contribute_taxed_gains_taxed_when_sold",
        "Taxed When Sold (gains on withdrawal)",
    ),
    (
        "contribute_pretax_taxed_when_used",
        "Traditional (pre-tax, taxed on withdrawal)",
    ),
    (
        "contribute_pretax_untaxed_when_used",
        "Tax-Free (HSA / 529)",
    ),
];

pub(super) const COLLEGE_TAX_OPTIONS: &[(&str, &str)] = &[(
    "contribute_taxed_earnings_untaxed_when_used",
    "Post-tax, tax-free withdrawal (529-style)",
)];

pub(super) const HSA_TAX_OPTIONS: &[(&str, &str)] = &[(
    "contribute_pretax_untaxed_when_used",
    "Pre-tax, tax-free withdrawal (HSA)",
)];

pub(super) const EXPENSE_OPTIONS: &[(&str, &str)] = &[
    ("fixed", "Fixed Amount"),
    ("fixed_with_inflation", "Fixed + Inflation"),
];

pub(super) const PAYMENT_OPTIONS: &[(&str, &str)] = &[
    ("fixed", "Fixed Amount"),
    ("fixed_with_inflation", "Fixed + Inflation"),
];

pub(super) fn form_grid(ui: &mut egui::Ui) -> egui::Grid {
    egui::Grid::new(ui.next_auto_id())
        .num_columns(2)
        .spacing([12.0, 5.0])
        .min_col_width(140.0)
}

pub fn show_account(app: &mut FpApp, ui: &mut egui::Ui, uuid: &str) {
    let account = app.data["accounts"][uuid].clone();
    if account.is_null() {
        ui.label("Account not found.");
        return;
    }

    let account_type = account["type"].as_str().unwrap_or("").to_string();
    let account_name = account["name"].as_str().unwrap_or("Unnamed").to_string();

    let mut account = account;
    let mut changed = false;
    let holds_balance = crate::upkeep::BALANCE_TYPES.contains(&account_type.as_str());
    let mut closed = crate::upkeep::is_closed(&account);

    ui.horizontal(|ui| {
        ui.heading(&account_name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(egui::RichText::new("Delete").color(egui::Color32::from_rgb(200, 60, 60)))
                .clicked()
            {
                app.confirm_delete = Some(uuid.to_string());
            }
            if holds_balance
                && ui
                    .checkbox(&mut closed, "Closed")
                    .on_hover_text(
                        "Paid off, emptied or moved elsewhere. A closed account is left out of the plan, its charts and its checks, and hidden in the list on the left; everything entered here is kept.",
                    )
                    .changed()
            {
                account["closed"] = json!(closed);
                changed = true;
            }
        });
    });
    if closed {
        ui.colored_label(
            egui::Color32::from_rgb(220, 150, 40),
            "This account is closed: it is left out of the plan and kept for its history.",
        );
    }

    ui.add_space(6.0);

    // What the account holds (or owes) as the plan starts.  It is the entry
    // for the year before the plan in the historical data, shown here so it
    // does not have to be found there.
    if matches!(
        account_type.as_str(),
        "savings" | "retirement" | "hsa" | "college" | "loan" | "mortgage"
    ) {
        changed |= balance_today(ui, &mut account, &app.data["settings"], &account_type);
        ui.add_space(4.0);
    }

    match account_type.as_str() {
        "income" => changed = income::show(ui, &mut account, uuid, app),
        "pension" => changed |= pension::show(ui, &mut account, uuid, app),
        "ssa" => {
            changed = ssa::show(ui, &mut account, uuid, app);
            changed |= ssa::extras(app, ui, uuid, &mut account);
        }
        "event" => changed = event::show(ui, &mut account, uuid),
        "retirement" => changed |= retirement::show(ui, &mut account, uuid, app),
        "hsa" => changed |= hsa::show(ui, &mut account, uuid, app),
        "college" => changed |= college::show(ui, &mut account, uuid),
        "expense" => changed = expense::show(ui, &mut account, uuid),
        "loan" => changed |= loan::show(ui, &mut account, uuid),
        "mortgage" => changed |= mortgage::show(ui, &mut account, uuid),
        "savings" => changed |= savings::show(ui, &mut account, uuid),
        _ => {
            ui.label(format!("Unknown account type: {}", account_type));
        }
    }

    // Per-account projection chart
    if let Some(plot_data) = app.plot_data.get(uuid)
        && !plot_data.is_empty()
    {
        ui.add_space(12.0);
        ui.separator();
        ui.checkbox(&mut app.real_dollars, "Today's dollars")
            .on_hover_text(
                "Show the amounts with inflation taken out, so a figure decades away can be compared with what money buys today",
            );
        let deflator = crate::dashboard::Deflator::new(&app.data["settings"], app.real_dollars);
        widgets::plot_datasets(ui, uuid, plot_data, "Projection", 480.0, |year, value| {
            deflator.apply(year, value)
        });
    }

    // Historical data table (SSA, pension and event accounts have no table
    // field in the engine, so don't offer an editor whose entries would be
    // silently ignored)
    if !matches!(account_type.as_str(), "ssa" | "event" | "pension") {
        ui.add_space(8.0);
        ui.separator();
        ui.label("Historical Data:");
        if widgets::table_editor(ui, &mut account, "table") {
            changed = true;
        }
    }

    // Moving the balance into another account of the same type
    let mut roll_into = None;
    if !closed && crate::upkeep::ROLLOVER_TYPES.contains(&account_type.as_str()) {
        let targets: Vec<(String, String)> = accounts_of_type(app, &account_type)
            .into_iter()
            .filter(|(other, _)| {
                other != uuid && !crate::upkeep::is_closed(&app.data["accounts"][other.as_str()])
            })
            .collect();
        if !targets.is_empty() {
            ui.add_space(8.0);
            egui::CollapsingHeader::new("Roll this account into another")
                .id_salt(format!("rollover_{}", uuid))
                .show(ui, |ui| {
                    ui.label(
                        "Adds this account's newest balance to the account you choose, sets this one to zero and marks it closed. Nothing is deleted: this account stays in the list as closed, with its history, until you delete it yourself. Undo takes it back.",
                    );
                    let chosen = app
                        .rollover_target
                        .clone()
                        .filter(|target| targets.iter().any(|(other, _)| other == target));
                    ui.horizontal(|ui| {
                        ui.label("Into:");
                        egui::ComboBox::new(format!("rollover_target_{}", uuid), "")
                            .selected_text(
                                chosen
                                    .as_ref()
                                    .and_then(|target| {
                                        targets.iter().find(|(other, _)| other == target)
                                    })
                                    .map(|(_, name)| name.as_str())
                                    .unwrap_or("Choose an account"),
                            )
                            .show_ui(ui, |ui| {
                                for (other, name) in &targets {
                                    if ui
                                        .selectable_label(chosen.as_ref() == Some(other), name)
                                        .clicked()
                                    {
                                        app.rollover_target = Some(other.clone());
                                    }
                                }
                            });
                        if ui
                            .add_enabled(
                                chosen.is_some(),
                                egui::Button::new("Move the balance and close this account"),
                            )
                            .clicked()
                        {
                            roll_into = chosen.clone();
                        }
                    });
                });
        }
    }

    if changed {
        app.data["accounts"][uuid] = account;
        app.dirty = true;
    }
    if let Some(target) = roll_into {
        match crate::upkeep::roll_into(&mut app.data, uuid, &target) {
            Ok(amount) => {
                app.status = Some(format!(
                    "Moved {} from {} into {}. {} is now closed and still in the list.",
                    widgets::fmt_dollars(amount),
                    account_name,
                    app.data["accounts"][target.as_str()]["name"]
                        .as_str()
                        .unwrap_or("the other account"),
                    account_name
                ));
                app.rollover_target = None;
                // keep the closed account in sight
                app.show_closed = true;
                app.selected = crate::app::Page::Account(target);
                app.dirty = true;
            }
            Err(e) => app.file_error = Some(format!("Could not roll the account over: {}", e)),
        }
    }
}

/// The balance as the plan starts: the historical entry for the year before
fn balance_today(ui: &mut egui::Ui, a: &mut Value, settings: &Value, account_type: &str) -> bool {
    let year_start = settings["yearStart"].as_u64().unwrap_or(0) as u32;
    let key = year_start.saturating_sub(1).to_string();
    let owed = matches!(account_type, "loan" | "mortgage");
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(if owed {
            format!("Owed at the start of {}:", year_start)
        } else {
            format!("Balance at the start of {}:", year_start)
        })
        .on_hover_text(format!(
            "What the account {} as the plan begins. This is the {} entry of the historical data at the bottom of the page; a later entry there takes over from that year.",
            if owed { "owes" } else { "holds" },
            key
        ));
        let mut amount = a["table"][key.as_str()].as_f64().unwrap_or(0.0);
        if ui
            .add(
                egui::DragValue::new(&mut amount)
                    .speed(500.0)
                    .range(0.0..=f64::MAX)
                    .update_while_editing(false),
            )
            .changed()
        {
            if !a["table"].is_object() {
                a["table"] = json!({});
            }
            a["table"][key.as_str()] = json!(amount);
            changed = true;
        }
        // nothing entered for last year, and an older balance to go on:
        // offer to work it forward
        if a["table"][key.as_str()].is_null()
            && let Some((from, estimate)) =
                crate::upkeep::estimate_balance(a, settings, year_start.saturating_sub(1))
                    .filter(|(_, estimate)| *estimate > 0.0)
        {
            ui.weak(format!("the newest balance on record is from {}", from));
            if ui
                .small_button("Estimate")
                .on_hover_text(format!(
                    "Fill in about {}: the {} balance worked forward at this account's {}. A stand-in until you have the figure from a statement.",
                    widgets::fmt_dollars(estimate),
                    from,
                    if owed {
                        "interest rate and payments"
                    } else {
                        "return and fixed contributions"
                    }
                ))
                .clicked()
            {
                a["table"][key.as_str()] = json!(estimate.round());
                changed = true;
            }
        }
    });
    changed
}

/// Accounts of one type as (uuid, name), sorted by name (uuid as tiebreak)
/// so dropdown order is predictable
pub(super) fn accounts_of_type(app: &FpApp, type_key: &str) -> Vec<(String, String)> {
    let mut accounts: Vec<(String, String)> = app.data["accounts"]
        .as_object()
        .map(|map| {
            map.iter()
                .filter(|(_, v)| v["type"].as_str() == Some(type_key))
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v["name"].as_str().unwrap_or("Unnamed").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    accounts.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    accounts
}

pub(super) fn income_link_combo(ui: &mut egui::Ui, a: &mut Value, app: &FpApp, id: &str) -> bool {
    account_link_combo(ui, a, "incomeLink", app, "income", None, id)
}

/// Dropdown that stores the uuid of another account of `type_key` in
/// `a[field]`, or null for "None".  `exclude` leaves one account (the one
/// being edited) out of the list.
pub(super) fn account_link_combo(
    ui: &mut egui::Ui,
    a: &mut Value,
    field: &str,
    app: &FpApp,
    type_key: &str,
    exclude: Option<&str>,
    id: &str,
) -> bool {
    let current = a[field].as_str().unwrap_or("").to_string();
    let accounts: Vec<(String, String)> = accounts_of_type(app, type_key)
        .into_iter()
        .filter(|(uuid, _)| Some(uuid.as_str()) != exclude)
        .collect();

    let label = if current.is_empty() {
        "None".to_string()
    } else {
        accounts
            .iter()
            .find(|(k, _)| k == &current)
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| "Unknown".to_string())
    };

    let mut changed = false;
    egui::ComboBox::new(id, "")
        .selected_text(&label)
        .show_ui(ui, |ui| {
            if ui.selectable_label(current.is_empty(), "None").clicked() {
                a[field] = Value::Null;
                changed = true;
            }
            for (uuid, name) in &accounts {
                if ui.selectable_label(current == *uuid, name).clicked() {
                    a[field] = json!(uuid);
                    changed = true;
                }
            }
        });
    changed
}

pub(crate) use common::retarget_owner_years;
