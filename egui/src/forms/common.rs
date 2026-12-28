//! Shared form rows for the savings-style account types
//! (retirement, hsa, college, savings), which are ~80% identical.

use eframe::egui;
use serde_json::{Value, json};

use super::CONTRIBUTION_OPTIONS;
use crate::app::FpApp;
use crate::widgets;

/// Whose account this is.  Only shown when the plan has a spouse (or the
/// account is already marked as theirs), since it changes nothing otherwise.
pub(super) fn owner_row(
    ui: &mut egui::Ui,
    a: &mut Value,
    id_prefix: &str,
    uuid: &str,
    app: &FpApp,
) -> bool {
    let is_spouse = a["owner"].as_str() == Some("spouse");
    if app.data["settings"]["spouse"].is_null() && !is_spouse {
        return false;
    }
    let mut changed = false;
    ui.label("Owner:").on_hover_text(
        "Whose account this is. Age-based rules (claiming age, catch-up contributions, required distributions, early-withdrawal penalty) use the owner's age.",
    );
    egui::ComboBox::new(format!("{}_owner_{}", id_prefix, uuid), "")
        .selected_text(if is_spouse { "Spouse" } else { "You" })
        .show_ui(ui, |ui| {
            if ui.selectable_label(!is_spouse, "You").clicked() && is_spouse {
                a["owner"] = json!("self");
                retarget_owner_years(a, false);
                changed = true;
            }
            if ui.selectable_label(is_spouse, "Spouse").clicked() && !is_spouse {
                a["owner"] = json!("spouse");
                retarget_owner_years(a, true);
                changed = true;
            }
        });
    ui.end_row();
    changed
}

/// The year fields of an account that may name a person's retirement or
/// final year
const OWNER_YEAR_FIELDS: &[&str] = &["startIn", "endIn", "startOut", "endOut"];

/// Point an account's year keywords at its new owner: "yearRetire" and
/// "yearDie" become "spouseRetire" and "spouseDie" when it becomes the
/// spouse's, and back again.  An account handed to the spouse that still
/// ended at "yearDie" would otherwise stop (or carry on) with the wrong
/// person.
pub(crate) fn retarget_owner_years(a: &mut Value, to_spouse: bool) {
    const PAIRS: [(&str, &str); 2] = [("yearRetire", "spouseRetire"), ("yearDie", "spouseDie")];
    let swap = |keyword: &str| -> Option<&'static str> {
        PAIRS.iter().find_map(|&(own, spouse)| {
            let (from, to) = if to_spouse {
                (own, spouse)
            } else {
                (spouse, own)
            };
            (keyword == from).then_some(to)
        })
    };
    for field in OWNER_YEAR_FIELDS {
        let Some(value) = a.get_mut(*field) else {
            continue;
        };
        // either the bare keyword or {"base": keyword, "delta": n}
        let slot = if value.is_object() {
            value.get_mut("base")
        } else {
            Some(value)
        };
        if let Some(slot) = slot
            && let Some(replacement) = slot.as_str().and_then(swap)
        {
            *slot = json!(replacement);
        }
    }
}

/// Optional statutory contribution limit and catch-up allowance.
/// `defaults` are the (limit, catch-up) filled in when the limit is switched on.
pub(super) fn contribution_limit_rows(
    ui: &mut egui::Ui,
    a: &mut Value,
    defaults: (f64, f64),
    limit_tooltip: &str,
    catch_up_tooltip: &str,
) -> bool {
    let mut c = false;
    ui.label("");
    let mut limited = !a["contributionLimit"].is_null();
    if ui
        .checkbox(&mut limited, "Apply a yearly contribution limit")
        .on_hover_text(limit_tooltip)
        .changed()
    {
        if limited {
            a["contributionLimit"] = json!(defaults.0);
            a["catchUp"] = json!(defaults.1);
        } else {
            a["contributionLimit"] = Value::Null;
            a["catchUp"] = Value::Null;
        }
        c = true;
    }
    ui.end_row();
    if limited {
        c |= widgets::f64_field(
            ui,
            "Contribution Limit ($):",
            a,
            "contributionLimit",
            100.0,
            limit_tooltip,
        );
        ui.end_row();
        c |= widgets::f64_field(
            ui,
            "Catch-Up Allowance ($):",
            a,
            "catchUp",
            100.0,
            catch_up_tooltip,
        );
        ui.end_row();
    }
    c
}

pub(super) fn name_row(ui: &mut egui::Ui, a: &mut Value) -> bool {
    let c = widgets::string_field(
        ui,
        "Name:",
        a,
        "name",
        "Human friendly name for the account",
    );
    ui.end_row();
    c
}

/// Contribution start/end + withdrawal start/end year rows
pub(super) fn in_out_year_rows(ui: &mut egui::Ui, a: &mut Value, uuid: &str) -> bool {
    let mut c = false;
    c |= widgets::year_input(
        ui,
        "Contribution Start:",
        uuid,
        &mut a["startIn"],
        "When money will start going into this account",
    );
    ui.end_row();
    c |= widgets::year_input(
        ui,
        "Contribution End:",
        uuid,
        &mut a["endIn"],
        "When money will stop going into this account",
    );
    ui.end_row();
    c |= widgets::year_input(
        ui,
        "Withdrawal Start:",
        uuid,
        &mut a["startOut"],
        "When money will start coming out of this account",
    );
    ui.end_row();
    c |= widgets::year_input(
        ui,
        "Withdrawal End:",
        uuid,
        &mut a["endOut"],
        "When money will stop coming out of this account",
    );
    ui.end_row();
    c
}

/// Contribution type combo + contribution value rows
pub(super) fn contribution_rows(
    ui: &mut egui::Ui,
    a: &mut Value,
    id_prefix: &str,
    uuid: &str,
    value_speed: f64,
) -> bool {
    let mut c = false;
    c |= widgets::combo_field(
        ui,
        "Contribution Type:",
        a,
        "contributionType",
        CONTRIBUTION_OPTIONS,
        &format!("{}_ct_{}", id_prefix, uuid),
        "How money is put into the account:\n\
         Fixed Amount — the same dollar amount every year (not raised for inflation)\n\
         % of Income — percent of the linked income, or of all wages when unlinked\n\
         Fixed + Inflation — an amount in today's dollars, raised with inflation each year",
    );
    ui.end_row();
    c |= widgets::f64_field(
        ui,
        "Contribution Value:",
        a,
        "contributionValue",
        value_speed,
        "Amount put into this account every year (a percent for % of Income)",
    );
    ui.end_row();
    c
}

pub(super) fn yearly_return_row(ui: &mut egui::Ui, a: &mut Value, uuid: &str) -> bool {
    let c = widgets::percent_input(
        ui,
        "Yearly Return (%):",
        uuid,
        &mut a["yearlyReturn"],
        "Percent interest earned each year",
    );
    ui.end_row();
    c
}

/// A return that changes with age (a glide path), switched on by a tick box
pub(super) fn glide_rows(ui: &mut egui::Ui, a: &mut Value, whose: &str) -> bool {
    let mut c = false;
    ui.label("");
    let mut on = a["returnGlide"].is_object();
    if ui
        .checkbox(&mut on, "Return changes with age")
        .on_hover_text(format!(
            "Lower the yearly return as {whose} get older, as happens when savings move from stocks toward bonds. The return above applies until the first age, then moves in a straight line to the later return."
        ))
        .changed()
    {
        a["returnGlide"] = if on {
            json!({ "fromAge": 55, "toAge": 70, "endReturn": 4.0 })
        } else {
            Value::Null
        };
        c = true;
    }
    ui.end_row();
    if on && a["returnGlide"].is_object() {
        let glide = &mut a["returnGlide"];
        c |= widgets::u32_field(
            ui,
            "  Starts Falling After Age:",
            glide,
            "fromAge",
            0..=120,
            "The last age at the return above",
        );
        ui.end_row();
        c |= widgets::u32_field(
            ui,
            "  Settles At Age:",
            glide,
            "toAge",
            0..=120,
            "From this age on the return is the later return below",
        );
        ui.end_row();
        // the path cannot end before it starts
        let from = glide["fromAge"].as_u64().unwrap_or(0);
        if glide["toAge"].as_u64().unwrap_or(0) < from {
            glide["toAge"] = json!(from);
        }
        ui.label("  Later Return (%):")
            .on_hover_text("The yearly return once the path has settled");
        let mut end = glide["endReturn"].as_f64().unwrap_or(0.0);
        if ui
            .add(
                egui::DragValue::new(&mut end)
                    .speed(0.1)
                    .range(-99.0..=100.0),
            )
            .changed()
        {
            glide["endReturn"] = json!(end);
            c = true;
        }
        ui.end_row();
    }
    c
}

/// Withdrawal type combo + withdrawal value rows.
/// `options` selects the offered strategies (college accounts get a reduced
/// list without Fraction of Savings) and `tooltip` describes them.
pub(super) fn withdrawal_rows(
    ui: &mut egui::Ui,
    a: &mut Value,
    id_prefix: &str,
    uuid: &str,
    options: &[(&str, &str)],
    tooltip: &str,
) -> bool {
    let mut c = false;
    c |= widgets::combo_field(
        ui,
        "Withdrawal Type:",
        a,
        "withdrawalType",
        options,
        &format!("{}_wt_{}", id_prefix, uuid),
        tooltip,
    );
    ui.end_row();
    c |= widgets::f64_field(
        ui,
        "Withdrawal Value:",
        a,
        "withdrawalValue",
        500.0,
        "How much money to take out per year (used by Fixed Amount and Fixed + Inflation)",
    );
    ui.end_row();
    c
}

/// Tax status combo row with the given option set
pub(super) fn tax_status_row(
    ui: &mut egui::Ui,
    a: &mut Value,
    id_prefix: &str,
    uuid: &str,
    options: &[(&str, &str)],
    tooltip: &str,
) -> bool {
    let c = widgets::combo_field(
        ui,
        "Tax Status:",
        a,
        "taxStatus",
        options,
        &format!("{}_ts_{}", id_prefix, uuid),
        tooltip,
    );
    ui.end_row();
    c
}

pub(super) const TAX_STATUS_TOOLTIP: &str = "How taxes impact this account:\n\
     Roth — paid with after-tax income, tax-free withdrawals\n\
     Taxed Yearly (capital gains) — after-tax contributions, each year's earnings taxed at the capital-gains rate\n\
     Taxed Yearly (interest as income) — after-tax contributions, each year's interest taxed as ordinary income\n\
     Taxed When Sold (savings accounts) — after-tax contributions, nothing taxed while it grows, the growth in each withdrawal taxed as a capital gain\n\
     Traditional — pre-tax contributions, taxed on withdrawal\n\
     Tax-Free (HSA/529) — pre-tax contributions, tax-free withdrawals";

pub(super) const WITHDRAWAL_TOOLTIP: &str = "How money is taken out of the account:\n\
     Fixed Amount — the same dollar amount every year\n\
     Fixed + Inflation — an amount in today's dollars, raised with inflation\n\
     Draw Down to Zero — the balance divided by the years left, so it is empty at the end year\n\
     Cover Shortfall — whatever the year's income does not cover, shared between the accounts using this option by balance\n\
     Other — no automatic withdrawals";

pub(super) const COLLEGE_WITHDRAWAL_TOOLTIP: &str = "How money is taken out of the account:\n\
     Fixed Amount — the same dollar amount every year\n\
     Fixed + Inflation — an amount in today's dollars, raised with inflation\n\
     Draw Down to Zero — the balance divided by the years left, so it is empty at the end year\n\
     Pay Education Expenses — whatever the year's education expenses come to, while the money lasts\n\
     Other — no automatic withdrawals\n\n\
     Whatever the option, a withdrawal first pays the year's expenses marked as education; any cost the account cannot cover comes out of cash.";

pub(super) fn notes_row(ui: &mut egui::Ui, a: &mut Value) -> bool {
    let c = widgets::notes_field(ui, a);
    ui.end_row();
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_owner_moves_the_year_keywords_with_it() {
        let mut account = json!({
            "startIn": "yearRetire",
            "endIn": {"base": "yearDie", "delta": -1},
            "startOut": 2040,
            "endOut": "yearEnd",
        });
        retarget_owner_years(&mut account, true);
        assert_eq!(account["startIn"], json!("spouseRetire"));
        assert_eq!(account["endIn"], json!({"base": "spouseDie", "delta": -1}));
        assert_eq!(account["startOut"], json!(2040));
        assert_eq!(account["endOut"], json!("yearEnd"));
        retarget_owner_years(&mut account, false);
        assert_eq!(account["startIn"], json!("yearRetire"));
        assert_eq!(account["endIn"], json!({"base": "yearDie", "delta": -1}));
    }
}
