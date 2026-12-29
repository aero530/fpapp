use eframe::egui;
use serde_json::{Value, json};

use super::{PAYMENT_OPTIONS, form_grid};
use crate::widgets;

pub(super) fn show(ui: &mut egui::Ui, a: &mut Value, uuid: &str) -> bool {
    let mut c = false;
    form_grid(ui).show(ui, |ui| {
        c |= widgets::string_field(ui, "Name:", a, "name",
            "Human friendly name for the account");
        ui.end_row();
        c |= widgets::year_input(ui, "Start Year:", uuid, &mut a["startOut"],
            "When mortgage payments will start");
        ui.end_row();
        c |= widgets::year_input(ui, "End Year:", uuid, &mut a["endOut"],
            "When mortgage payments will end (loan payoff year)");
        ui.end_row();
        c |= widgets::combo_field(
            ui, "Payment Type:", a, "paymentType",
            PAYMENT_OPTIONS, &format!("mort_pt_{}", uuid),
            "How the payment value is interpreted:\n\
             Fixed Amount — fixed dollar amount each year\n\
             Fixed + Inflation — fixed amount adjusted for inflation",
        );
        ui.end_row();
        c |= widgets::f64_field(ui, "Annual Payment ($):", a, "paymentValue", 500.0,
            "Total amount paid per year including principal, interest, escrow, and mortgage insurance [in today's dollars]");
        ui.end_row();
        c |= widgets::percent_input(ui, "Interest Rate (%):", uuid, &mut a["rate"],
            "Interest rate on borrowed money (APR, compounded based on compound periods setting)");
        ui.end_row();
        c |= widgets::f64_field(ui, "Compound Periods/Year:", a, "compoundTime", 1.0,
            "Number of payments (and interest periods) per year: 12 for a standard monthly mortgage");
        // there is always at least one period a year
        if a["compoundTime"].as_f64().is_some_and(|periods| periods < 1.0) {
            a["compoundTime"] = serde_json::json!(1.0);
        }
        ui.end_row();
        c |= widgets::f64_field(ui, "Mortgage Insurance ($):", a, "mortgageInsurance", 10.0,
            "Yearly mortgage insurance payment [in today's dollars]");
        ui.end_row();
        c |= widgets::f64_field(ui, "LTV Limit (%):", a, "ltvLimit", 1.0,
            "Loan-to-value ratio at which mortgage insurance is no longer required");
        ui.end_row();
        c |= widgets::f64_field(ui, "Escrow ($/yr):", a, "escrowValue", 100.0,
            "Yearly property tax and homeowner's insurance, in today's dollars. The annual payment is assumed to include this amount; the cost itself rises with inflation.");
        ui.end_row();

        ui.label("");
        let mut after = a["escrowAfterPayoff"].as_bool().unwrap_or(true);
        if ui.checkbox(&mut after, "Keep paying escrow costs after payoff")
            .on_hover_text("Property tax and insurance are owed for as long as you own the home. Leave checked unless you plan to sell when the mortgage ends.")
            .changed()
        {
            a["escrowAfterPayoff"] = json!(after);
            c = true;
        }
        ui.end_row();
        c |= widgets::f64_field(ui, "Home Value ($):", a, "homeValue", 5000.0,
            "Current value of the home, used to compute loan-to-value ratio [in today's dollars]");
        ui.end_row();
        if a["homeAppreciation"].is_null() {
            a["homeAppreciation"] = json!(0.0);
        }
        c |= widgets::percent_input(ui, "Home Appreciation (%):", uuid, &mut a["homeAppreciation"],
            "Yearly change in the home's value. A rising value ends mortgage insurance sooner.");
        ui.end_row();
        c |= widgets::f64_field(ui, "Down Payment ($):", a, "downPayment", 1000.0,
            "For a home bought during the plan: cash paid toward it in the Start Year, in today's dollars. Leave at 0 for a home you already own.");
        ui.end_row();
        c |= widgets::f64_field(ui, "Closing Costs ($):", a, "closingCosts", 500.0,
            "For a home bought during the plan: fees paid in the Start Year, in today's dollars");
        ui.end_row();

        ui.label("");
        let mut selling = !a["saleYear"].is_null();
        if ui.checkbox(&mut selling, "Sell the home")
            .on_hover_text("In the sale year the home is sold at its value then: the selling costs and what is still owed come out, the rest arrives as cash, and the mortgage, escrow and insurance stop. Add an Expense for rent or put the cash toward another Mortgage account to model what comes next. Gain above the amount the law leaves out for a main home ($250,000, or $500,000 for a couple) is taxed as a capital gain.")
            .changed()
        {
            a["saleYear"] = if selling { json!("yearRetire") } else { Value::Null };
            c = true;
        }
        ui.end_row();
        if selling {
            c |= widgets::year_input(ui, "  Sale Year:", uuid, &mut a["saleYear"],
                "The year the home is sold");
            ui.end_row();
            if a["sellingCosts"].is_null() {
                a["sellingCosts"] = json!(6.0);
            }
            c |= widgets::f64_field(ui, "  Selling Costs (%):", a, "sellingCosts", 0.5,
                "Agent fees and other costs of selling, as a percent of the sale price");
            if a["sellingCosts"].as_f64().is_some_and(|p| p > 100.0) {
                a["sellingCosts"] = json!(100.0);
            }
            ui.end_row();
            c |= widgets::f64_field(ui, "  What The Home Cost ($):", a, "purchasePrice", 5000.0,
                "The price paid plus improvements, in the dollars paid: the gain on the sale is measured from it. Leave at 0 to count only the rise in value from the plan's first year (or from the Start Year, for a home bought during the plan).");
            ui.end_row();
        }
        c |= widgets::notes_field(ui, a);
        ui.end_row();
    });
    c
}
