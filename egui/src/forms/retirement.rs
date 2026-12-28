use eframe::egui;
use serde_json::{Value, json};

use super::common::{
    TAX_STATUS_TOOLTIP, WITHDRAWAL_TOOLTIP, contribution_limit_rows, contribution_rows,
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
        c |= contribution_limit_rows(
            ui,
            a,
            (23500.0, 7500.0),
            "Cap your own contributions at the yearly limit (in today's dollars, raised with inflation). The 2025 limits are $23,500 for a 401(k) and $7,000 for an IRA.",
            "Extra contribution allowed from age 50 ($7,500 for a 401(k) and $1,000 for an IRA in 2025)",
        );
        c |= yearly_return_row(ui, a, uuid);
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
                c |= widgets::f64_field(
                    ui,
                    "Amount per Year ($):",
                    conversion,
                    "amount",
                    500.0,
                    "How much to move each year, in today's dollars (raised with inflation). Never more than the account holds.",
                );
                ui.end_row();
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
    }
    c
}
