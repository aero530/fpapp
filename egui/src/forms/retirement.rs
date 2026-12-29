use eframe::egui;
use serde_json::{Value, json};

use super::common::{
    TAX_STATUS_TOOLTIP, WITHDRAWAL_TOOLTIP, contribution_limit_rows, contribution_rows, glide_rows,
    in_out_year_rows, name_row, notes_row, owner_row, tax_status_row, withdrawal_rows,
    yearly_return_row,
};
use super::{
    TAX_STATUS_OPTIONS, WITHDRAWAL_OPTIONS, account_link_combo, accounts_of_type, form_grid,
    income_link_combo,
};
use crate::app::FpApp;
use crate::widgets;

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str, app: &FpApp) -> bool {
    let mut c = false;
    form_grid(ui).show(ui, |ui| {
        c |= name_row(ui, a);
        c |= owner_row(ui, a, "ret", uuid, app);
        c |= in_out_year_rows(ui, a, uuid);
        c |= contribution_rows(ui, a, "ret", uuid, 500.0);
        // the federal limits for the plan's first year
        let year_start = app.data["settings"]["yearStart"].as_u64().unwrap_or(0) as u32;
        let limits = accounts::retirement_limits(year_start);
        c |= contribution_limit_rows(
            ui,
            a,
            (limits.workplace, limits.workplace_catch_up),
            &format!(
                "Cap your own contributions at the yearly limit (in today's dollars, raised with inflation). The {} limits are {} for a 401(k) and {} for an IRA.",
                limits.year,
                widgets::fmt_dollars(limits.workplace),
                widgets::fmt_dollars(limits.ira)
            ),
            &format!(
                "Extra contribution allowed from age 50 ({} for a 401(k) and {} for an IRA in {})",
                widgets::fmt_dollars(limits.workplace_catch_up),
                widgets::fmt_dollars(limits.ira_catch_up),
                limits.year
            ),
        );
        if !a["contributionLimit"].is_null() {
            ui.label("");
            ui.horizontal(|ui| {
                for (label, limit, catch_up, later, group) in [
                    (
                        "Use 401(k) limit",
                        limits.workplace,
                        limits.workplace_catch_up,
                        limits.workplace_catch_up_60_63,
                        "workplace",
                    ),
                    ("Use IRA limit", limits.ira, limits.ira_catch_up, 0.0, "ira"),
                ] {
                    if ui
                        .small_button(label)
                        .on_hover_text(format!(
                            "{} with {} catch-up, the federal figures for {}",
                            widgets::fmt_dollars(limit),
                            widgets::fmt_dollars(catch_up),
                            limits.year
                        ))
                        .clicked()
                    {
                        a["contributionLimit"] = json!(limit);
                        a["catchUp"] = json!(catch_up);
                        a["catchUp6063"] = json!(later);
                        a["limitShared"] = json!(group);
                        c = true;
                    }
                }
            });
            ui.end_row();
            c |= widgets::f64_field(
                ui,
                "Catch-Up At 60 To 63 ($):",
                a,
                "catchUp6063",
                100.0,
                &format!(
                    "A larger catch-up that replaces the one above at ages 60 to 63: {} for a 401(k) in {}. Leave at 0 for an IRA, which has none.",
                    widgets::fmt_dollars(limits.workplace_catch_up_60_63),
                    limits.year
                ),
            );
            ui.end_row();
            ui.label("Limit Applies To:").on_hover_text(
                "The federal limits are for each person, not each account. Shared: what the owner's other accounts with the same choice have already put in this year counts against this account's limit. Accounts are filled in name order.",
            );
            let shared = a["limitShared"].as_str().unwrap_or("").to_string();
            const CHOICES: [(&str, &str); 3] = [
                ("", "This account alone"),
                ("workplace", "All the owner's 401(k)-type accounts"),
                ("ira", "All the owner's IRAs"),
            ];
            egui::ComboBox::new(format!("ret_limit_shared_{}", uuid), "")
                .selected_text(
                    CHOICES
                        .iter()
                        .find(|(key, _)| *key == shared)
                        .map(|(_, label)| *label)
                        .unwrap_or("This account alone"),
                )
                .show_ui(ui, |ui| {
                    for (key, label) in CHOICES {
                        if ui.selectable_label(shared == key, label).clicked() {
                            a["limitShared"] = if key.is_empty() {
                                Value::Null
                            } else {
                                json!(key)
                            };
                            c = true;
                        }
                    }
                });
            ui.end_row();
        }
        c |= yearly_return_row(ui, a, uuid);
        c |= glide_rows(ui, a, "the owner");
        c |= withdrawal_rows(ui, a, "ret", uuid, WITHDRAWAL_OPTIONS, WITHDRAWAL_TOOLTIP);
        c |= tax_status_row(ui, a, "ret", uuid, TAX_STATUS_OPTIONS, TAX_STATUS_TOOLTIP);

        ui.label("Income Link:").on_hover_text(
            "Link to an income account to base percentage contributions on that account's value",
        );
        c |= income_link_combo(ui, a, app, &format!("ret_il_{}", uuid));
        ui.end_row();

        c |= notes_row(ui, a);
    });

    ui.add_space(4.0);
    let has_matching = !a["matching"].is_null();
    let mut enable_matching = has_matching;
    if ui
        .checkbox(&mut enable_matching, "Employer Matching")
        .on_hover_text("Does your employer match your contributions into this account?")
        .changed()
    {
        a["matching"] = if enable_matching {
            json!({ "limit": 6.0, "amount": 50.0 })
        } else {
            Value::Null
        };
        c = true;
    }
    if enable_matching && !a["matching"].is_null() {
        ui.indent("matching", |ui| {
            form_grid(ui).show(ui, |ui| {
                if widgets::percent_input(
                    ui,
                    "Limit (% of income):",
                    uuid,
                    &mut a["matching"]["limit"],
                    "Percent of income at which the employer stops matching",
                ) {
                    c = true;
                }
                ui.end_row();
                if widgets::percent_input(
                    ui,
                    "Amount (% of contribution):",
                    uuid,
                    &mut a["matching"]["amount"],
                    "Percent of your contribution that the employer matches",
                ) {
                    c = true;
                }
                ui.end_row();
            });
        });
    }

    c |= conversion(ui, a, uuid, app);
    c
}

/// Yearly transfer to another retirement account (a Roth conversion)
fn conversion(ui: &mut egui::Ui, a: &mut Value, uuid: &str, app: &FpApp) -> bool {
    let mut c = false;
    let targets: Vec<(String, String)> = accounts_of_type(app, "retirement")
        .into_iter()
        .filter(|(id, _)| id != uuid)
        .collect();
    let mut enabled = !a["conversion"].is_null();
    let response = ui
        .add_enabled(
            enabled || !targets.is_empty(),
            egui::Checkbox::new(&mut enabled, "Yearly Conversion to Another Account"),
        )
        .on_hover_text(
            "Move a set amount each year into another retirement account. Moving money from a Traditional account into a Roth account is a Roth conversion: the amount is taxed as income in the year it moves, and grows tax-free afterwards.",
        )
        .on_disabled_hover_text("Add a second retirement account to convert into");
    if response.changed() {
        a["conversion"] = if enabled {
            json!({
                "to": targets.first().map(|(id, _)| id.clone()).unwrap_or_default(),
                "amount": 10000.0,
                "start": "yearRetire",
                "end": {"base": "yearRetire", "delta": 4}
            })
        } else {
            Value::Null
        };
        c = true;
    }
    if enabled && !a["conversion"].is_null() {
        ui.indent("conversion", |ui| {
            form_grid(ui).show(ui, |ui| {
                let conversion = &mut a["conversion"];
                ui.label("Convert Into:")
                    .on_hover_text("The retirement account that receives the money");
                c |= account_link_combo(
                    ui,
                    conversion,
                    "to",
                    app,
                    "retirement",
                    Some(uuid),
                    &format!("ret_conv_{}", uuid),
                );
                ui.end_row();
                ui.label("How Much:").on_hover_text(
                    "A set amount each year, or whatever fills a tax bracket: the usual way to plan Roth conversions in low-income years",
                );
                let fills = !conversion["fillBracket"].is_null();
                let brackets = app.data["settings"]["taxMode"].as_str() == Some("brackets");
                egui::ComboBox::new(format!("ret_conv_how_{}", uuid), "")
                    .selected_text(if fills {
                        "Fill a tax bracket"
                    } else {
                        "A set amount"
                    })
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(!fills, "A set amount").clicked() && fills {
                            conversion["fillBracket"] = Value::Null;
                            c = true;
                        }
                        if ui.selectable_label(fills, "Fill a tax bracket").clicked() && !fills {
                            conversion["fillBracket"] = json!(22.0);
                            c = true;
                        }
                    });
                ui.end_row();
                if fills {
                    ui.label("Up To The Top Of (%):").on_hover_text(
                        "The bracket to fill, by its rate: 12 converts until taxable income reaches the top of the 12% bracket, 22 the top of the 22% bracket. Each year's amount is what still fits after the income already counted that year.",
                    );
                    let mut rate = conversion["fillBracket"].as_f64().unwrap_or(22.0);
                    if ui
                        .add(egui::DragValue::new(&mut rate).speed(1.0).range(0.0..=100.0))
                        .changed()
                    {
                        conversion["fillBracket"] = json!(rate);
                        c = true;
                    }
                    ui.end_row();
                    if !brackets {
                        ui.label("");
                        ui.colored_label(
                            egui::Color32::from_rgb(220, 150, 40),
                            "Needs Tax Mode set to Federal brackets in Settings",
                        );
                        ui.end_row();
                    }
                } else {
                    c |= widgets::f64_field(
                        ui,
                        "Amount per Year ($):",
                        conversion,
                        "amount",
                        500.0,
                        "How much to move each year, in today's dollars (raised with inflation). Never more than the account holds.",
                    );
                    ui.end_row();
                }
                c |= widgets::year_input(
                    ui,
                    "First Year:",
                    uuid,
                    &mut conversion["start"],
                    "The first year money is moved",
                );
                ui.end_row();
                c |= widgets::year_input(
                    ui,
                    "Last Year:",
                    uuid,
                    &mut conversion["end"],
                    "The last year money is moved",
                );
                ui.end_row();
            });
        });
        // "None" as the target means no conversion at all (a conversion
        // must name the account it goes to)
        if a["conversion"].is_object() && a["conversion"]["to"].is_null() {
            a["conversion"] = Value::Null;
        }
    }
    c
}
