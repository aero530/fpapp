use eframe::egui;
use serde_json::json;

use crate::app::FpApp;
use crate::widgets;

pub fn show(app: &mut FpApp, ui: &mut egui::Ui) {
    ui.heading("Settings");
    ui.add_space(8.0);

    if app.data.is_null() {
        return;
    }

    // Accounts the cash rules can point at, gathered before the settings
    // object is borrowed for editing: savings first, then retirement, by name
    // (the engine's default order for covering a shortfall)
    let accounts_of = |type_key: &str| -> Vec<(String, String)> {
        let mut list: Vec<(String, String)> = app.data["accounts"]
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
        list.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        list
    };
    let savings_accounts = accounts_of("savings");
    let mut drawable_accounts = savings_accounts.clone();
    drawable_accounts.extend(accounts_of("retirement"));

    // Edit the settings object in place (no per-frame clone); `changed` is
    // tracked by the widgets themselves.
    let settings = &mut app.data["settings"];
    let mut changed = false;

    egui::Grid::new("settings_grid")
        .num_columns(2)
        .spacing([12.0, 5.0])
        .min_col_width(200.0)
        .show(ui, |ui| {
            changed |= widgets::u32_field(ui, "Year Born:", settings, "yearBorn", 1850..=2200,
                "The year you were born — used to calculate retirement and death years");
            ui.end_row();
            changed |= widgets::u32_field(ui, "Year Start:", settings, "yearStart", 1850..=2200,
                "The first year of the simulation (usually the current year)");
            ui.end_row();
            changed |= widgets::u32_field(ui, "Age at Retire:", settings, "ageRetire", 0..=130,
                "The age at which you plan to retire — sets the yearRetire variable");
            ui.end_row();
            changed |= widgets::u32_field(ui, "Age at Death:", settings, "ageDie", 0..=130,
                "The age used as the end of the simulation — sets the yearDie variable");
            ui.end_row();

            ui.separator();
            ui.separator();
            ui.end_row();

            ui.label("Income Tax Rate (%):")
                .on_hover_text("Marginal income tax rate applied to taxable withdrawals and ordinary income");
            let mut v = settings["taxIncome"].as_f64().unwrap_or(22.0);
            if ui.add(egui::DragValue::new(&mut v).speed(0.1).range(0.0..=100.0).clamp_existing_to_range(false)).changed() {
                settings["taxIncome"] = json!(v);
                changed = true;
            }
            ui.end_row();

            ui.label("Capital Gains Tax Rate (%):")
                .on_hover_text("Tax rate applied to capital gains (investment earnings in taxable accounts)");
            let mut v = settings["taxCapitalGains"].as_f64().unwrap_or(15.0);
            if ui.add(egui::DragValue::new(&mut v).speed(0.1).range(0.0..=100.0).clamp_existing_to_range(false)).changed() {
                settings["taxCapitalGains"] = json!(v);
                changed = true;
            }
            ui.end_row();

            ui.label("Inflation Rate (%):")
                .on_hover_text("Expected yearly inflation rate — used when account inputs reference inflationBase");
            let mut v = settings["inflationBase"].as_f64().unwrap_or(3.0);
            if ui.add(egui::DragValue::new(&mut v).speed(0.05).range(0.0..=20.0).clamp_existing_to_range(false)).changed() {
                settings["inflationBase"] = json!(v);
                changed = true;
            }
            ui.end_row();

            ui.label("Retirement Cost of Living (%):")
                .on_hover_text("Your expected spending in retirement as a percent of pre-retirement spending (e.g. 80 means you'll spend 80% of what you spend now)");
            let mut v = settings["retirementCostOfLiving"].as_f64().unwrap_or(80.0);
            if ui.add(egui::DragValue::new(&mut v).speed(0.5).range(0.0..=200.0).clamp_existing_to_range(false)).changed() {
                settings["retirementCostOfLiving"] = json!(v);
                changed = true;
            }
            ui.end_row();

            ui.separator();
            ui.separator();
            ui.end_row();

            // The breakpoint and percentage pairs are each constrained so low
            // cannot be dragged past high (the engine also validates this)
            let bp_low = settings["ssa"]["breakpoints"]["low"].as_f64().unwrap_or(25000.0);
            let bp_high = settings["ssa"]["breakpoints"]["high"].as_f64().unwrap_or(34000.0);

            ui.label("SSA Breakpoint Low ($):")
                .on_hover_text("Combined income threshold below which 0% of Social Security benefits are taxable");
            let mut v = bp_low;
            if ui.add(egui::DragValue::new(&mut v).speed(500.0).range(0.0..=bp_high).clamp_existing_to_range(false)).changed() {
                settings["ssa"]["breakpoints"]["low"] = json!(v);
                changed = true;
            }
            ui.end_row();

            ui.label("SSA Breakpoint High ($):")
                .on_hover_text("Combined income threshold above which the maximum percentage of Social Security benefits are taxable");
            let mut v = bp_high;
            if ui.add(egui::DragValue::new(&mut v).speed(500.0).range(bp_low..=f64::MAX).clamp_existing_to_range(false)).changed() {
                settings["ssa"]["breakpoints"]["high"] = json!(v);
                changed = true;
            }
            ui.end_row();

            let pct_low = settings["ssa"]["taxableIncomePercentage"]["low"].as_f64().unwrap_or(50.0);
            let pct_high = settings["ssa"]["taxableIncomePercentage"]["high"].as_f64().unwrap_or(85.0);

            ui.label("SSA Taxable % (Low):")
                .on_hover_text("Percent of Social Security benefits that are taxable when income is between the low and high breakpoints");
            let mut v = pct_low;
            if ui.add(egui::DragValue::new(&mut v).speed(0.5).range(0.0..=pct_high).clamp_existing_to_range(false)).changed() {
                settings["ssa"]["taxableIncomePercentage"]["low"] = json!(v);
                changed = true;
            }
            ui.end_row();

            ui.label("SSA Taxable % (High):")
                .on_hover_text("Percent of Social Security benefits that are taxable when income is above the high breakpoint");
            let mut v = pct_high;
            if ui.add(egui::DragValue::new(&mut v).speed(0.5).range(pct_low..=100.0).clamp_existing_to_range(false)).changed() {
                settings["ssa"]["taxableIncomePercentage"]["high"] = json!(v);
                changed = true;
            }
            ui.end_row();
        });

    ui.add_space(12.0);
    ui.separator();
    ui.strong("Cash");
    changed |= cash_rules(ui, settings, &savings_accounts, &drawable_accounts);

    if changed {
        app.dirty = true;
    }

    // Derived info (saturating: existing files may hold out-of-range values)
    let year_born = app.data["settings"]["yearBorn"].as_u64().unwrap_or(1970) as u32;
    let age_retire = app.data["settings"]["ageRetire"].as_u64().unwrap_or(65) as u32;
    let age_die = app.data["settings"]["ageDie"].as_u64().unwrap_or(90) as u32;
    ui.add_space(12.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(format!(
            "Retire in: {}",
            year_born.saturating_add(age_retire)
        ));
        ui.separator();
        ui.label(format!("End year: {}", year_born.saturating_add(age_die)));
    });
}

/// The rules that reconcile the cash balance with savings each year.
fn cash_rules(
    ui: &mut egui::Ui,
    settings: &mut serde_json::Value,
    savings_accounts: &[(String, String)],
    drawable_accounts: &[(String, String)],
) -> bool {
    let mut changed = false;
    // plans written before these rules existed have no "cash" object yet
    if !settings["cash"].is_object() {
        settings["cash"] = json!({
            "buffer": 0.0, "sweepTo": null, "coverShortfalls": false, "shortfallOrder": []
        });
    }
    let cash = &mut settings["cash"];

    egui::Grid::new("cash_grid")
        .num_columns(2)
        .spacing([12.0, 5.0])
        .min_col_width(200.0)
        .show(ui, |ui| {
            changed |= widgets::f64_field(
                ui,
                "Cash Buffer ($):",
                cash,
                "buffer",
                500.0,
                "Cash to keep on hand. Only cash above this is swept into savings, and shortfall withdrawals leave it untouched.",
            );
            ui.end_row();

            ui.label("Sweep Surplus Cash Into:").on_hover_text(
                "Each year, cash above the buffer is moved into this savings account so it earns a return instead of sitting idle",
            );
            let current = cash["sweepTo"].as_str().unwrap_or("").to_string();
            let label = savings_accounts
                .iter()
                .find(|(uuid, _)| *uuid == current)
                .map(|(_, name)| name.as_str())
                .unwrap_or(if current.is_empty() { "None (leave in cash)" } else { "Unknown" });
            egui::ComboBox::new("cash_sweep_to", "")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(current.is_empty(), "None (leave in cash)")
                        .clicked()
                    {
                        cash["sweepTo"] = serde_json::Value::Null;
                        changed = true;
                    }
                    for (uuid, name) in savings_accounts {
                        if ui.selectable_label(current == *uuid, name).clicked() {
                            cash["sweepTo"] = json!(uuid);
                            changed = true;
                        }
                    }
                });
            ui.end_row();

            ui.label("");
            let mut cover = cash["coverShortfalls"].as_bool().unwrap_or(false);
            if ui
                .checkbox(&mut cover, "Cover cash shortfalls from savings")
                .on_hover_text(
                    "When a year's spending is more than its income, withdraw the difference from savings instead of letting cash go negative",
                )
                .changed()
            {
                cash["coverShortfalls"] = json!(cover);
                changed = true;
            }
            ui.end_row();
        });

    if cash["coverShortfalls"].as_bool().unwrap_or(false) && !drawable_accounts.is_empty() {
        // The configured order, or the default when none is set.  Accounts
        // missing from a configured order are never drawn on.
        let configured: Vec<String> = cash["shortfallOrder"]
            .as_array()
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| id.as_str())
                    .filter(|id| drawable_accounts.iter().any(|(uuid, _)| uuid == id))
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let is_default = configured.is_empty();
        let mut order: Vec<String> = if is_default {
            drawable_accounts
                .iter()
                .map(|(uuid, _)| uuid.clone())
                .collect()
        } else {
            configured
        };

        ui.add_space(4.0);
        ui.label(if is_default {
            "Shortfalls are covered in this order (default: savings, then retirement):"
        } else {
            "Shortfalls are covered in this order:"
        });
        let mut reordered = false;
        let count = order.len();
        for i in 0..count {
            let name = drawable_accounts
                .iter()
                .find(|(uuid, _)| *uuid == order[i])
                .map(|(_, name)| name.clone())
                .unwrap_or_default();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(i > 0, egui::Button::new("▲").small())
                    .clicked()
                {
                    order.swap(i, i - 1);
                    reordered = true;
                }
                if ui
                    .add_enabled(i + 1 < count, egui::Button::new("▼").small())
                    .clicked()
                {
                    order.swap(i, i + 1);
                    reordered = true;
                }
                ui.label(format!("{}. {}", i + 1, name));
            });
        }
        if reordered {
            cash["shortfallOrder"] = json!(order);
            changed = true;
        }
        if !is_default && ui.small_button("Use default order").clicked() {
            cash["shortfallOrder"] = json!([]);
            changed = true;
        }
    }
    changed
}
