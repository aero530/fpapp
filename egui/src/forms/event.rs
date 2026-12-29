use eframe::egui;
use serde_json::{Value, json};

use super::form_grid;
use crate::widgets;

const KIND_OPTIONS: &[(&str, &str)] = &[
    ("purchase", "Purchase (money out)"),
    ("windfall", "Windfall (money in)"),
];

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str) -> bool {
    let mut c = false;
    form_grid(ui).show(ui, |ui| {
        c |= widgets::string_field(
            ui,
            "Name:",
            a,
            "name",
            "Human friendly name for the event",
        );
        ui.end_row();
        c |= widgets::combo_field(
            ui,
            "Kind:",
            a,
            "kind",
            KIND_OPTIONS,
            &format!("evt_kind_{}", uuid),
            "Purchase — a one-off cost such as a car, a roof or a wedding\nWindfall — money received once, such as an inheritance or the sale of an asset",
        );
        ui.end_row();
        c |= widgets::year_input(
            ui,
            "Year:",
            uuid,
            &mut a["year"],
            "The year the event happens in",
        );
        ui.end_row();
        c |= widgets::f64_field(
            ui,
            "Amount ($):",
            a,
            "amount",
            500.0,
            "How much money comes in or goes out",
        );
        ui.end_row();

        ui.label("");
        let mut inflates = a["inflates"].as_bool().unwrap_or(true);
        if ui
            .checkbox(&mut inflates, "Amount is in today's dollars")
            .on_hover_text(
                "Raise the amount with inflation up to the year of the event. Untick when the amount is already fixed in that year's dollars.",
            )
            .changed()
        {
            a["inflates"] = json!(inflates);
            c = true;
        }
        ui.end_row();

        if a["kind"].as_str() == Some("windfall") {
            ui.label("");
            let mut taxable = a["taxable"].as_bool().unwrap_or(false);
            if ui
                .checkbox(&mut taxable, "Taxed as income")
                .on_hover_text(
                    "Tick for a bonus or severance payment. Leave unticked for an inheritance or gift, which is not income to the person receiving it.",
                )
                .changed()
            {
                a["taxable"] = json!(taxable);
                c = true;
            }
            ui.end_row();
        }

        c |= widgets::notes_field(ui, a);
        ui.end_row();
    });
    c
}
