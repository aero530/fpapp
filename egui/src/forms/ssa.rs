use eframe::egui;
use serde_json::{Value, json};

use super::common::owner_row;
use super::{account_link_combo, form_grid};
use crate::app::FpApp;
use crate::widgets;

/// Where the benefit comes from: (stored value, label, explanation)
const SOURCES: [(&str, &str, &str); 3] = [
    (
        "manual",
        "Enter it myself",
        "Type in the benefit, for example from your Social Security statement.",
    ),
    (
        "estimate",
        "Estimate from earnings",
        "Work the benefit out with the Social Security formula from the owner's income accounts in this plan and any earnings record entered below.",
    ),
    (
        "off",
        "Off (no benefit)",
        "Plan without this benefit. Everything entered here is kept.",
    ),
];

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str, app: &FpApp) -> bool {
    let mut c = false;
    let source = a["benefitSource"].as_str().unwrap_or("manual").to_string();
    let estimated = source == "estimate";
    let off = source == "off";
    // An estimate is always the benefit at full retirement age, so it is
    // always adjusted for the claiming age.  An entered benefit is only when
    // a claiming age is given.
    let has_claim_age = !a["claimAge"].is_null();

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

        ui.label("Benefit:").on_hover_text(
            "Enter the benefit yourself, have it estimated from earnings, or switch it off to see the plan without it",
        );
        let current = SOURCES
            .iter()
            .find(|(key, _, _)| *key == source)
            .map(|(_, label, _)| *label)
            .unwrap_or("Enter it myself");
        egui::ComboBox::new(format!("ssa_source_{}", uuid), "")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (key, label, help) in SOURCES {
                    if ui
                        .selectable_label(source == key, label)
                        .on_hover_text(help)
                        .clicked()
                        && source != key
                    {
                        a["benefitSource"] = json!(key);
                        c = true;
                    }
                }
            });
        ui.end_row();

        if estimated {
            ui.label("Estimated Benefit:").on_hover_text(
                "The benefit at full retirement age, in today's dollars, from the Social Security formula: the highest 35 years of earnings (each capped at that year's taxable maximum and indexed to average wages), averaged and run through the benefit formula for the year the owner turns 62.",
            );
            match app.ssa_estimates.get(uuid) {
                Some(estimate) => {
                    ui.vertical(|ui| {
                        ui.strong(format!(
                            "{} a year ({} a month) at full retirement age",
                            widgets::fmt_dollars(estimate.annual_benefit_today),
                            widgets::fmt_dollars(estimate.annual_benefit_today / 12.0),
                        ));
                        ui.label(format!(
                            "From {} years of earnings: {} recorded below, {} from income accounts, {} assumed.",
                            estimate.recorded_years + estimate.plan_years + estimate.assumed_years,
                            estimate.recorded_years,
                            estimate.plan_years,
                            estimate.assumed_years,
                        ));
                        if ui
                            .button("Use this as my own figure")
                            .on_hover_text(
                                "Copy the estimate into the benefit field and switch to entering it yourself, so you can adjust it",
                            )
                            .clicked()
                        {
                            a["base"] = json!(estimate.annual_benefit_today.round());
                            a["benefitSource"] = json!("manual");
                            // the figure is the benefit at full retirement
                            // age, so the claiming age must keep applying
                            if a["claimAge"].is_null() {
                                a["claimAge"] = json!(67);
                            }
                            c = true;
                        }
                    });
                }
                None => {
                    ui.label("Shown once the plan runs without errors.");
                }
            }
            ui.end_row();

            if a["workStartAge"].is_null() {
                a["workStartAge"] = json!(22);
            }
            c |= widgets::u32_field(
                ui,
                "Started Working At Age:",
                a,
                "workStartAge",
                14..=70,
                "Years between this age and the start of the plan that have no earnings recorded are assumed to have paid the same share of the national average wage as the owner earns now.",
            );
            ui.end_row();
        } else if !off {
            let (label, help) = if has_claim_age {
                (
                    "Benefit at Full Retirement Age ($/yr):",
                    "Yearly benefit at full retirement age in today's dollars (twelve times the monthly figure on the Social Security statement). The claiming age below adjusts it.",
                )
            } else {
                (
                    "Annual Benefit ($/yr):",
                    "Yearly benefit in today's dollars (twelve times the monthly figure on your Social Security statement). It is raised by the cost-of-living adjustment each year.",
                )
            };
            c |= widgets::f64_field(ui, label, a, "base", 100.0, help);
            ui.end_row();
        }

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
        let mut by_age = has_claim_age;
        if ui
            .checkbox(&mut by_age, "Claim at a chosen age")
            .on_hover_text(
                "Give the age the benefit is claimed at. Claiming early reduces the benefit (70% at 62 when full retirement age is 67); waiting raises it (124% at 70). Without one, an estimated benefit is adjusted for the owner's age in the start year, and an entered benefit is paid as entered.",
            )
            .changed()
        {
            a["claimAge"] = if by_age { json!(67) } else { Value::Null };
            c = true;
        }
        ui.end_row();

        if by_age {
            c |= widgets::u32_field(
                ui,
                "Claiming Age:",
                a,
                "claimAge",
                62..=70,
                "Age the benefit is claimed at (62 to 70). Benefits start in the year the owner reaches this age.",
            );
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
        if by_age || estimated {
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

    if estimated {
        ui.add_space(8.0);
        ui.separator();
        ui.label("Earnings Record (optional):").on_hover_text(
            "Past earnings by year: the \"taxed Social Security earnings\" column of your Social Security statement (ssa.gov/myaccount). A year entered here is used in place of the plan's income accounts and of the assumed past.",
        );
        if !a["earnings"].is_object() {
            a["earnings"] = json!({});
        }
        c |= widgets::table_editor(ui, a, "earnings");
    }
    c
}
