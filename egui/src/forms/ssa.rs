use eframe::egui;
use serde_json::{Value, json};

use super::common::owner_row;
use super::{account_link_combo, form_grid};
use crate::app::FpApp;
use crate::widgets;

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str, app: &FpApp) -> bool {
    let mut c = false;
    let estimating = !a["claimAge"].is_null();
    form_grid(ui).show(ui, |ui| {
        c |= widgets::string_field(
            ui,
            "Name:",
            a,
            "name",
            "Human friendly name for the account",
        );
        ui.end_row();
        c |= owner_row(ui, a, "ssa", uuid, app);

        if estimating {
            c |= widgets::f64_field(
                ui,
                "Benefit at Full Retirement Age ($/yr):",
                a,
                "base",
                100.0,
                "Yearly benefit at full retirement age in today's dollars (twelve times the monthly figure on the Social Security statement). The claiming age below adjusts it.",
            );
        } else {
            c |= widgets::f64_field(
                ui,
                "Annual Benefit ($/yr):",
                a,
                "base",
                100.0,
                "Yearly benefit in today's dollars (twelve times the monthly figure on your Social Security statement). It is raised by the cost-of-living adjustment each year.",
            );
        }
        ui.end_row();
        // files written before the adjustment existed have no value yet
        if a["cola"].is_null() {
            a["cola"] = json!("inflationBase");
        }
        c |= widgets::percent_input(
            ui,
            "Cost-of-Living Adj. (%):",
            uuid,
            &mut a["cola"],
            "Yearly increase in the benefit. Benefits are indexed to inflation by law, so this is normally inflationBase.",
        );
        ui.end_row();

        ui.label("");
        let mut estimate = estimating;
        if ui
            .checkbox(&mut estimate, "Work out the benefit from a claiming age")
            .on_hover_text(
                "Enter the benefit at full retirement age and the age you will claim. Claiming early reduces the benefit (70% at 62 when full retirement age is 67); waiting raises it (124% at 70).",
            )
            .changed()
        {
            a["claimAge"] = if estimate { json!(67) } else { Value::Null };
            c = true;
        }
        ui.end_row();

        if estimate {
            c |= widgets::u32_field(
                ui,
                "Claiming Age:",
                a,
                "claimAge",
                62..=70,
                "Age the benefit is claimed at (62 to 70). Benefits start in the year the owner reaches this age.",
            );
            ui.end_row();
            if a["fullRetirementAge"].is_null() {
                a["fullRetirementAge"] = json!(67.0);
            }
            ui.label("Full Retirement Age:").on_hover_text(
                "67 for anyone born in 1960 or later; between 66 and 67 for those born 1955-1959",
            );
            let mut fra = a["fullRetirementAge"].as_f64().unwrap_or(67.0);
            if ui
                .add(
                    egui::DragValue::new(&mut fra)
                        .speed(0.05)
                        .range(62.0..=70.0)
                        .clamp_existing_to_range(false),
                )
                .changed()
            {
                a["fullRetirementAge"] = json!(fra);
                c = true;
            }
            ui.end_row();
        } else {
            c |= widgets::year_input(
                ui,
                "Start Year:",
                uuid,
                &mut a["startIn"],
                "When Social Security payments will start",
            );
            ui.end_row();
        }
        c |= widgets::year_input(
            ui,
            "End Year:",
            uuid,
            &mut a["endIn"],
            "When Social Security payments will stop: the owner's final year (yearDie, or spouseDie for a spouse's benefit)",
        );
        ui.end_row();

        ui.label("Spouse's Benefit:").on_hover_text(
            "Link the spouse's Social Security account to model spousal and survivor benefits: this benefit is topped up to half the spouse's full benefit once they have claimed, and steps up to the spouse's benefit after their End Year.",
        );
        c |= account_link_combo(
            ui,
            a,
            "spouseLink",
            app,
            "ssa",
            Some(uuid),
            &format!("ssa_sl_{}", uuid),
        );
        ui.end_row();

        ui.label("Wages While Claiming:").on_hover_text(
            "Link the income account of the person claiming to apply the earnings test: before full retirement age, $1 of benefit is withheld for every $2 of wages above the limit ($23,400 in 2025, indexed).",
        );
        c |= account_link_combo(
            ui,
            a,
            "incomeLink",
            app,
            "income",
            None,
            &format!("ssa_il_{}", uuid),
        );
        ui.end_row();

        c |= widgets::notes_field(ui, a);
        ui.end_row();
    });
    c
}
