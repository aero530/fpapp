use eframe::egui;
use serde_json::Value;

use super::common::{
    TAX_STATUS_TOOLTIP, WITHDRAWAL_TOOLTIP, contribution_rows, glide_rows, in_out_year_rows,
    name_row, notes_row, tax_status_row, withdrawal_rows, yearly_return_row,
};
use super::{SAVINGS_TAX_STATUS_OPTIONS, WITHDRAWAL_OPTIONS, form_grid};
use crate::widgets;

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str) -> bool {
    let mut c = false;
    form_grid(ui).show(ui, |ui| {
        c |= name_row(ui, a);
        c |= in_out_year_rows(ui, a, uuid);
        c |= contribution_rows(ui, a, "sav", uuid, 500.0);
        c |= yearly_return_row(ui, a, uuid);
        c |= glide_rows(ui, a, "you");
        c |= withdrawal_rows(ui, a, "sav", uuid, WITHDRAWAL_OPTIONS, WITHDRAWAL_TOOLTIP);
        c |= tax_status_row(
            ui,
            a,
            "sav",
            uuid,
            SAVINGS_TAX_STATUS_OPTIONS,
            TAX_STATUS_TOOLTIP,
        );
        if a["taxStatus"].as_str() == Some("contribute_taxed_gains_taxed_when_sold") {
            ui.label("");
            let mut known = !a["costBasis"].is_null();
            if ui
                .checkbox(&mut known, "The starting balance already holds a gain")
                .on_hover_text(
                    "Untick when the starting balance is all money you paid in. Tick to say how much of it you paid in: the rest is growth that will be taxed when it is taken out.",
                )
                .changed()
            {
                a["costBasis"] = if known {
                    serde_json::json!(0.0)
                } else {
                    Value::Null
                };
                c = true;
            }
            ui.end_row();
            if known {
                c |= widgets::f64_field(
                    ui,
                    "  Paid In So Far ($):",
                    a,
                    "costBasis",
                    500.0,
                    "The cost basis: what was paid for the holdings behind the starting balance",
                );
                ui.end_row();
            }
        }
        c |= notes_row(ui, a);
    });
    c
}
