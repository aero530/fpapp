//! Shared form rows for the savings-style account types
//! (retirement, hsa, college, savings), which are ~80% identical.

use eframe::egui;
use serde_json::Value;

use super::CONTRIBUTION_OPTIONS;
use crate::widgets;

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
     Other — no automatic withdrawals";

pub(super) fn notes_row(ui: &mut egui::Ui, a: &mut Value) -> bool {
    let c = widgets::notes_field(ui, a);
    ui.end_row();
    c
}
