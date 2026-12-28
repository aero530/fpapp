use eframe::egui;
use serde_json::{Value, json};

use super::common::{
    contribution_limit_rows, contribution_rows, in_out_year_rows, name_row, notes_row, owner_row,
    tax_status_row, yearly_return_row,
};
use super::{HSA_TAX_OPTIONS, form_grid};
use crate::app::FpApp;
use crate::widgets;

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str, app: &FpApp) -> bool {
    let mut c = false;
    form_grid(ui).show(ui, |ui| {
        c |= name_row(ui, a);
        c |= owner_row(ui, a, "hsa", uuid, app);
        c |= in_out_year_rows(ui, a, uuid);
        c |= contribution_rows(ui, a, "hsa", uuid, 100.0);
        c |= widgets::f64_field(
            ui,
            "Employer Contribution ($):",
            a,
            "employerContribution",
            100.0,
            "Employer contributions to this account as a yearly dollar amount [in today's dollars]",
        );
        ui.end_row();
        // The federal limit for this cover in the plan's first year
        let year_start = app.data["settings"]["yearStart"].as_u64().unwrap_or(0) as u32;
        let family = a["coverage"].as_str() == Some("family");
        let federal = |family: bool| {
            let coverage = if family {
                accounts::HsaCoverage::Family
            } else {
                accounts::HsaCoverage::SelfOnly
            };
            accounts::federal_hsa_limit(coverage, year_start)
        };
        ui.label("Coverage:").on_hover_text(
            "Whether the health plan covers only you or your family. It sets the federal contribution limit: choosing one fills in that limit below.",
        );
        egui::ComboBox::new(format!("hsa_coverage_{}", uuid), "")
            .selected_text(if family { "Family" } else { "Self-only" })
            .show_ui(ui, |ui| {
                for (label, option) in [("Self-only", false), ("Family", true)] {
                    if ui.selectable_label(family == option, label).clicked() && family != option {
                        a["coverage"] = json!(if option { "family" } else { "self_only" });
                        // the limit follows the cover unless it is switched off
                        if !a["contributionLimit"].is_null() {
                            a["contributionLimit"] = json!(federal(option).0);
                        }
                        c = true;
                    }
                }
            });
        ui.end_row();
        let family = a["coverage"].as_str() == Some("family");
        let (limit, catch_up) = federal(family);
        c |= contribution_limit_rows(
            ui,
            a,
            (limit, catch_up),
            "Cap contributions (yours and your employer's together) at the yearly limit, in today's dollars and raised with inflation. It is filled in with the federal limit for the cover chosen above ($4,400 self-only or $8,750 family in 2026) and can be changed.",
            "Extra contribution allowed from age 55 ($1,000)",
        );
        if let Some(current) = a["contributionLimit"].as_f64()
            && (current - limit).abs() >= 0.5
        {
            ui.label("");
            if ui
                .small_button(format!(
                    "Use the federal limit ({})",
                    widgets::fmt_dollars(limit)
                ))
                .on_hover_text("Set the limit to the federal figure for this cover")
                .clicked()
            {
                a["contributionLimit"] = json!(limit);
                c = true;
            }
            ui.end_row();
        }
        c |= yearly_return_row(ui, a, uuid);
        c |= tax_status_row(
            ui,
            a,
            "hsa",
            uuid,
            HSA_TAX_OPTIONS,
            "How taxes impact this account:\n\
             Pre-tax contributions (a deduction), tax-free withdrawals for healthcare",
        );
        c |= notes_row(ui, a);
    });
    c
}
