use eframe::egui;
use serde_json::{Value, json};

use super::common::owner_row;
use super::form_grid;
use crate::app::FpApp;
use crate::widgets;

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str, app: &FpApp) -> bool {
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
        c |= owner_row(ui, a, "pension", uuid, app);
        c |= widgets::f64_field(
            ui,
            "Yearly Amount ($):",
            a,
            "amount",
            500.0,
            "What the pension or annuity pays in its first year",
        );
        ui.end_row();

        ui.label("");
        let mut inflates = a["inflatesUntilStart"].as_bool().unwrap_or(true);
        if ui
            .checkbox(&mut inflates, "Amount is in today's dollars")
            .on_hover_text(
                "Ticked: the amount is what it would buy today and rises with inflation until payments start, as a pension based on final salary does. Unticked: it is the dollar figure that will actually be paid, as quoted for an annuity.",
            )
            .changed()
        {
            a["inflatesUntilStart"] = json!(inflates);
            c = true;
        }
        ui.end_row();

        c |= widgets::year_input(
            ui,
            "Start Year:",
            uuid,
            &mut a["startIn"],
            "When payments start. They carry on for the rest of the owner's life.",
        );
        ui.end_row();
        if a["cola"].is_null() {
            a["cola"] = json!(0.0);
        }
        c |= widgets::percent_input(
            ui,
            "Yearly Increase:",
            uuid,
            &mut a["cola"],
            "How much the payment rises each year once it has started: 0 for a level pension, inflationBase for one that keeps up with inflation",
        );
        ui.end_row();
        c |= widgets::f64_field(
            ui,
            "Survivor Share (%):",
            a,
            "survivorPercent",
            1.0,
            "Percent of the payment that carries on to the other person after the owner's death (0 for a single-life pension). Needs a spouse in Settings.",
        );
        if a["survivorPercent"].as_f64().is_some_and(|p| p > 100.0) {
            a["survivorPercent"] = json!(100.0);
        }
        ui.end_row();

        ui.label("");
        let mut taxable = a["taxable"].as_bool().unwrap_or(true);
        if ui
            .checkbox(&mut taxable, "Taxed as income")
            .on_hover_text(
                "Most pensions and annuities bought with pre-tax money are taxed in full. Untick for payments that are not taxed.",
            )
            .changed()
        {
            a["taxable"] = json!(taxable);
            c = true;
        }
        ui.end_row();

        c |= widgets::notes_field(ui, a);
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.weak(
        "A pension is not wages: nothing is saved from it, no payroll tax is due on it, and it does not count toward a Social Security estimate.",
    );
    c
}
