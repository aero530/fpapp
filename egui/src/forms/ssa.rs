use eframe::egui;
use serde_json::{Value, json};

use super::form_grid;
use crate::widgets;

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str) -> bool {
    let mut c = false;
    form_grid(ui).show(ui, |ui| {
        c |= widgets::string_field(
            ui,
            "Name:",
            a,
            "name",
            "Human friendly name for the account",
        );
        ui.end_row();
        c |= widgets::f64_field(
            ui,
            "Annual Benefit ($/yr):",
            a,
            "base",
            100.0,
            "Yearly benefit in today's dollars (twelve times the monthly figure on your Social Security statement). It is raised by the cost-of-living adjustment each year.",
        );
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
        c |= widgets::year_input(
            ui,
            "Start Year:",
            uuid,
            &mut a["startIn"],
            "When Social Security payments will start",
        );
        ui.end_row();
        c |= widgets::year_input(
            ui,
            "End Year:",
            uuid,
            &mut a["endIn"],
            "When Social Security payments will stop",
        );
        ui.end_row();
        c |= widgets::notes_field(ui, a);
        ui.end_row();
    });
    c
}
