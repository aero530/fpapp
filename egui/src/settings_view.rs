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
    // surplus cash has already been taxed, so it cannot be swept into an
    // account whose withdrawals are taxed again
    let sweep_accounts: Vec<(String, String)> = savings_accounts
        .iter()
        .filter(|(uuid, _)| {
            app.data["accounts"][uuid]["taxStatus"].as_str()
                != Some("contribute_pretax_taxed_when_used")
        })
        .cloned()
        .collect();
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
            if ui.add(egui::DragValue::new(&mut v).speed(0.05).range(-10.0..=20.0).clamp_existing_to_range(false)).changed() {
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

            ui.label("Real Wage Growth (%):")
                .on_hover_text("How much faster than inflation average wages grow each year. Used when a Social Security benefit is estimated from earnings, to project the national wage index and the taxable maximum. About 1% historically.");
            let mut v = settings["ssa"]["wageGrowth"].as_f64().unwrap_or(1.0);
            if ui.add(egui::DragValue::new(&mut v).speed(0.1).range(-5.0..=10.0).clamp_existing_to_range(false)).changed() {
                settings["ssa"]["wageGrowth"] = json!(v);
                changed = true;
            }
            ui.end_row();
        });

    ui.add_space(12.0);
    ui.separator();
    ui.strong("Cash");
    changed |= cash_rules(ui, settings, &sweep_accounts, &drawable_accounts);

    ui.add_space(12.0);
    ui.separator();
    ui.strong("Income Tax");
    changed |= tax_rules(ui, settings);

    ui.add_space(12.0);
    ui.separator();
    ui.strong("Health Insurance");
    changed |= healthcare_rules(ui, settings);

    ui.add_space(12.0);
    ui.separator();
    ui.strong("Spouse / Partner");
    let had_spouse = settings["spouse"].is_object();
    changed |= spouse(ui, settings);
    let spouse_removed = had_spouse && !settings["spouse"].is_object();

    ui.add_space(12.0);
    ui.separator();
    ui.strong("Rules and What-Ifs");
    changed |= rules(ui, settings);

    if changed {
        app.dirty = true;
    }
    if spouse_removed {
        // nobody is left for the spouse's accounts and year keywords to refer to
        if let Some(accounts) = app.data["accounts"].as_object_mut() {
            for account in accounts.values_mut() {
                if account["owner"].as_str() == Some("spouse") {
                    account["owner"] = json!("self");
                }
                crate::forms::retarget_owner_years(account, false);
            }
        }
    }

    // Derived info (saturating: existing files may hold out-of-range values)
    let year_born = app.data["settings"]["yearBorn"].as_u64().unwrap_or(1970) as u32;
    let age_retire = app.data["settings"]["ageRetire"].as_u64().unwrap_or(65) as u32;
    let age_die = app.data["settings"]["ageDie"].as_u64().unwrap_or(90) as u32;
    ui.add_space(12.0);
    ui.separator();
    let spouse = &app.data["settings"]["spouse"];
    let spouse_end = spouse["yearBorn"]
        .as_u64()
        .map(|born| (born as u32).saturating_add(spouse["ageDie"].as_u64().unwrap_or(0) as u32));
    let end_year = year_born
        .saturating_add(age_die)
        .max(spouse_end.unwrap_or(0));
    ui.horizontal(|ui| {
        ui.label(format!(
            "Retire in: {}",
            year_born.saturating_add(age_retire)
        ));
        ui.separator();
        ui.label(format!("End year: {}", end_year));
    });
}

const TAX_MODE_OPTIONS: &[(&str, &str)] = &[
    ("flat", "Flat rates (above)"),
    ("brackets", "Federal brackets"),
];

const SHORTFALL_STRATEGY_OPTIONS: &[(&str, &str)] = &[
    ("listed", "My own order (below)"),
    ("taxable_first", "After-tax first, then pre-tax, then Roth"),
    ("pretax_first", "Pre-tax first, then after-tax, then Roth"),
    ("proportional", "In proportion to balances"),
];

const MONTE_CARLO_MODE_OPTIONS: &[(&str, &str)] = &[
    ("random", "Random years"),
    ("history", "Replay market history"),
];

const FILING_STATUS_OPTIONS: &[(&str, &str)] = &[
    ("single", "Single"),
    ("married_joint", "Married filing jointly"),
];

/// Flat rates or federal brackets, and the filing status the brackets use.
fn tax_rules(ui: &mut egui::Ui, settings: &mut serde_json::Value) -> bool {
    let mut changed = false;
    // plans written before these settings existed have no values yet
    if settings["taxMode"].is_null() {
        settings["taxMode"] = json!("flat");
    }
    if settings["filingStatus"].is_null() {
        settings["filingStatus"] = json!("single");
    }
    egui::Grid::new("tax_grid")
        .num_columns(2)
        .spacing([12.0, 5.0])
        .min_col_width(200.0)
        .show(ui, |ui| {
            changed |= widgets::combo_field(
                ui,
                "Work Out Tax Using:",
                settings,
                "taxMode",
                TAX_MODE_OPTIONS,
                "settings_tax_mode",
                "Flat rates — the two rates at the top of this page, applied to every dollar\n\
                 Federal brackets — brackets, a standard deduction and capital-gains tiers, raised with inflation each year. The published federal figures for your filing status are filled in below and can be changed. The flat rates are then not used. State tax is not included.",
            );
            ui.end_row();
            changed |= widgets::combo_field(
                ui,
                "Filing Status:",
                settings,
                "filingStatus",
                FILING_STATUS_OPTIONS,
                "settings_filing_status",
                "Sets the brackets and standard deduction, and the Social Security thresholds offered below",
            );
            ui.end_row();

            ui.label("");
            let status = if settings["filingStatus"].as_str() == Some("married_joint") {
                accounts::FilingStatus::MarriedJoint
            } else {
                accounts::FilingStatus::Single
            };
            let (low, high) = status.ssa_breakpoints();
            let ssa = &mut settings["ssa"];
            let matches = ssa["breakpoints"]["low"].as_f64() == Some(low)
                && ssa["breakpoints"]["high"].as_f64() == Some(high);
            if ui
                .add_enabled(
                    !matches,
                    egui::Button::new("Use Social Security thresholds for this status"),
                )
                .on_hover_text(format!(
                    "Set the SSA breakpoints above to the federal thresholds for this filing status: ${:.0} and ${:.0}",
                    low, high
                ))
                .clicked()
            {
                ssa["breakpoints"]["low"] = json!(low);
                ssa["breakpoints"]["high"] = json!(high);
                changed = true;
            }
            ui.end_row();

            ui.label("State Income Tax (%):").on_hover_text(
                "A flat rate on taxable income and gains, on top of the federal tax in either mode. Use your effective state rate (what you pay divided by your taxable income); 0 for a state without income tax. Social Security benefits are left out, as most states do.",
            );
            let mut rate = settings["stateTaxRate"].as_f64().unwrap_or(0.0);
            if ui
                .add(
                    egui::DragValue::new(&mut rate)
                        .speed(0.05)
                        .range(0.0..=100.0)
                        .clamp_existing_to_range(false),
                )
                .changed()
            {
                settings["stateTaxRate"] = json!(rate);
                changed = true;
            }
            ui.end_row();

            ui.label("");
            let mut payroll = settings["payrollTax"].as_bool().unwrap_or(false);
            if ui
                .checkbox(&mut payroll, "Payroll tax on wages")
                .on_hover_text(
                    "Take Social Security (6.2% up to the taxable maximum) and Medicare (1.45%, plus 0.9% above $200,000) tax off each person's pay from Income accounts. Leave off if the pay entered is already after these.",
                )
                .changed()
            {
                settings["payrollTax"] = json!(payroll);
                changed = true;
            }
            ui.end_row();
        });
    if settings["taxMode"].as_str() == Some("brackets") {
        if settings["filingStatus"].as_str() == Some("married_joint")
            && settings["spouse"].is_object()
            && !settings["taxTable"].is_object()
        {
            ui.weak(
                "From the year after the first death the survivor is taxed with the single figures.",
            );
        }
        changed |= tax_table(ui, settings);
    }
    changed
}

/// Health insurance premiums the plan adds itself.
fn healthcare_rules(ui: &mut egui::Ui, settings: &mut serde_json::Value) -> bool {
    let mut changed = false;
    if !settings["healthcare"].is_object() {
        settings["healthcare"] = json!({ "medicarePremiums": false, "pre65Premium": 0.0 });
    }
    let healthcare = &mut settings["healthcare"];
    let mut medicare = healthcare["medicarePremiums"].as_bool().unwrap_or(false);
    if ui
        .checkbox(&mut medicare, "Medicare premiums from 65")
        .on_hover_text(
            "Add Medicare Part B and Part D premiums for each person from 65 as a healthcare expense (so an HSA pays them first). Higher incomes pay the income-related surcharge, based on taxable income two years earlier. Figures are for 2025 and move with inflation; see Built-in Figures.",
        )
        .changed()
    {
        healthcare["medicarePremiums"] = json!(medicare);
        changed = true;
    }
    egui::Grid::new("healthcare_grid")
        .num_columns(2)
        .spacing([12.0, 5.0])
        .min_col_width(200.0)
        .show(ui, |ui| {
            changed |= widgets::f64_field(
                ui,
                "Insurance Before 65 ($/yr each):",
                healthcare,
                "pre65Premium",
                100.0,
                "Yearly cost of private health insurance for each person who has retired but is not yet 65, in today's dollars. Charged from their retirement year until Medicare starts. 0 for none.",
            );
            ui.end_row();
        });
    ui.weak("Do not also enter these as Expense accounts, or they are counted twice.");
    changed
}

/// The brackets, standard deduction and capital-gains tiers bracket mode
/// uses.  The published federal figures are shown until one is changed;
/// from then on the plan carries its own table.
fn tax_table(ui: &mut egui::Ui, settings: &mut serde_json::Value) -> bool {
    let joint = settings["filingStatus"].as_str() == Some("married_joint");
    let status = if joint {
        accounts::FilingStatus::MarriedJoint
    } else {
        accounts::FilingStatus::Single
    };
    let year_start = settings["yearStart"].as_u64().unwrap_or(0) as u32;
    let federal = accounts::TaxTable::federal(status, year_start);
    let own = settings["taxTable"].is_object();
    let mut table = if own {
        settings["taxTable"].clone()
    } else {
        serde_json::to_value(federal).unwrap_or_default()
    };

    ui.add_space(8.0);
    ui.strong("Tax Figures");
    if own {
        ui.label(format!(
            "Your own figures, stated for {}. They no longer follow the filing status.",
            table["year"].as_u64().unwrap_or(0)
        ));
        if ui
            .button(format!("Reset to the federal {} figures", federal.year))
            .on_hover_text(
                "Discard your own figures and go back to the published federal ones for the filing status",
            )
            .clicked()
        {
            settings["taxTable"] = serde_json::Value::Null;
            return true;
        }
    } else {
        ui.label(format!(
            "Federal figures for {}, {}. Change any of them to use your own.",
            federal.year,
            if joint {
                "married filing jointly"
            } else {
                "single"
            }
        ));
    }

    let mut changed = false;
    egui::Grid::new("tax_table_grid")
        .num_columns(2)
        .spacing([12.0, 5.0])
        .min_col_width(200.0)
        .show(ui, |ui| {
            changed |= widgets::u32_field(
                ui,
                "Figures Are For Year:",
                &mut table,
                "year",
                1950..=2200,
                "The tax year these figures are stated for. Every dollar amount below is raised with inflation from this year (and lowered for earlier years).",
            );
            ui.end_row();
            changed |= widgets::f64_field(
                ui,
                "Standard Deduction ($):",
                &mut table,
                "standardDeduction",
                100.0,
                "Income up to this amount is not taxed",
            );
            ui.end_row();
            changed |= widgets::f64_field(
                ui,
                "Extra Deduction From 65 ($):",
                &mut table,
                "seniorDeduction",
                50.0,
                "Added to the standard deduction for each person in the household aged 65 or over",
            );
            ui.end_row();
        });
    changed |= tax_tiers(
        ui,
        &mut table,
        "brackets",
        "Income Tax Brackets",
        "Taxable income (after the standard deduction) is taxed at each rate up to the amount shown.",
    );
    changed |= tax_tiers(
        ui,
        &mut table,
        "capitalGains",
        "Long-Term Capital Gains",
        "Gains sit on top of other taxable income, which uses up the lower tiers first.",
    );
    if changed {
        settings["taxTable"] = table;
    }
    changed
}

/// Editable rows of (up to, rate) for one schedule of the tax table.  The
/// last row has no upper limit.
fn tax_tiers(
    ui: &mut egui::Ui,
    table: &mut serde_json::Value,
    field: &str,
    title: &str,
    help: &str,
) -> bool {
    let mut rows: Vec<(Option<f64>, f64)> = table[field]
        .as_array()
        .map(|tiers| {
            tiers
                .iter()
                .map(|tier| (tier["upTo"].as_f64(), tier["rate"].as_f64().unwrap_or(0.0)))
                .collect()
        })
        .unwrap_or_default();
    if rows.is_empty() {
        rows.push((None, 0.0));
    }
    let mut changed = false;
    let mut remove: Option<usize> = None;
    let mut add = false;

    ui.add_space(6.0);
    ui.label(title).on_hover_text(help);
    let count = rows.len();
    // each threshold is kept between its neighbours, so the tiers stay in order
    let bounds: Vec<f64> = rows
        .iter()
        .map(|(up_to, _)| up_to.unwrap_or(f64::MAX))
        .collect();
    egui::Grid::new(format!("tax_tiers_{}", field))
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            ui.label("Up To ($)");
            ui.label("Rate (%)");
            ui.label("");
            ui.end_row();
            for (i, (up_to, rate)) in rows.iter_mut().enumerate() {
                match up_to {
                    Some(value) if i + 1 < count => {
                        let low = if i == 0 { 0.0 } else { bounds[i - 1] } + 1.0;
                        let high = if i + 2 < count {
                            bounds[i + 1] - 1.0
                        } else {
                            f64::MAX
                        };
                        if ui
                            .add(
                                egui::DragValue::new(value)
                                    .speed(100.0)
                                    .range(low..=high.max(low))
                                    .clamp_existing_to_range(false),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                    _ => {
                        ui.label("and above");
                    }
                }
                if ui
                    .add(
                        egui::DragValue::new(rate)
                            .speed(0.1)
                            .range(0.0..=100.0)
                            .clamp_existing_to_range(false),
                    )
                    .changed()
                {
                    changed = true;
                }
                // the open-ended last tier always stays
                if i + 1 < count && ui.small_button("−").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if ui.small_button("+ Add tier").clicked() {
        add = true;
    }

    if let Some(i) = remove {
        rows.remove(i);
        changed = true;
    }
    if add {
        // a new tier just below the open-ended one, at its rate
        let last = rows.len() - 1;
        let below = if last == 0 {
            0.0
        } else {
            rows[last - 1].0.unwrap_or(0.0)
        };
        let step = if below > 0.0 { below * 0.25 } else { 10_000.0 };
        rows.insert(last, (Some((below + step).round()), rows[last].1));
        changed = true;
    }
    if changed {
        let last = rows.len() - 1;
        table[field] = json!(
            rows.iter()
                .enumerate()
                .map(|(i, (up_to, rate))| {
                    // only the last tier is open-ended
                    let up_to = if i == last { None } else { *up_to };
                    json!({ "upTo": up_to, "rate": rate })
                })
                .collect::<Vec<_>>()
        );
    }
    changed
}

/// The second member of the household.
fn spouse(ui: &mut egui::Ui, settings: &mut serde_json::Value) -> bool {
    let mut changed = false;
    let mut has_spouse = settings["spouse"].is_object();
    if ui
        .checkbox(&mut has_spouse, "Plan for two people")
        .on_hover_text(
            "Adds a spouse or partner with their own birth year, retirement age and life expectancy. The plan then runs until the later of the two deaths, accounts can be marked as theirs, and the spouseRetire / spouseDie year keywords become available.",
        )
        .changed()
    {
        settings["spouse"] = if has_spouse {
            json!({
                "yearBorn": settings["yearBorn"].as_u64().unwrap_or(1980),
                "ageRetire": settings["ageRetire"].as_u64().unwrap_or(65),
                "ageDie": settings["ageDie"].as_u64().unwrap_or(90),
            })
        } else {
            serde_json::Value::Null
        };
        changed = true;
    }
    if has_spouse && settings["spouse"].is_object() {
        let spouse = &mut settings["spouse"];
        egui::Grid::new("spouse_grid")
            .num_columns(2)
            .spacing([12.0, 5.0])
            .min_col_width(200.0)
            .show(ui, |ui| {
                changed |= widgets::u32_field(
                    ui,
                    "Spouse Year Born:",
                    spouse,
                    "yearBorn",
                    1850..=2200,
                    "The year your spouse was born",
                );
                ui.end_row();
                changed |= widgets::u32_field(
                    ui,
                    "Spouse Age at Retire:",
                    spouse,
                    "ageRetire",
                    0..=130,
                    "The age at which your spouse plans to retire — sets the spouseRetire variable",
                );
                ui.end_row();
                changed |= widgets::u32_field(
                    ui,
                    "Spouse Age at Death:",
                    spouse,
                    "ageDie",
                    0..=130,
                    "The age used as the end of your spouse's plan — sets the spouseDie variable",
                );
                ui.end_row();
            });
    }
    changed
}

/// Age-based account rules, the Social Security what-if and the
/// variable-return analysis settings.
fn rules(ui: &mut egui::Ui, settings: &mut serde_json::Value) -> bool {
    let mut changed = false;
    if !settings["rules"].is_object() {
        settings["rules"] = json!({ "rmd": false, "earlyWithdrawalPenalty": false });
    }
    if !settings["monteCarlo"].is_object() {
        settings["monteCarlo"] = json!({ "trials": 500, "volatilityRatio": 2.0 });
    }

    let rules = &mut settings["rules"];
    let mut rmd = rules["rmd"].as_bool().unwrap_or(false);
    if ui
        .checkbox(&mut rmd, "Required minimum distributions")
        .on_hover_text(
            "From age 73 (75 if born in 1960 or later), force each Traditional retirement account to withdraw at least its balance divided by the IRS life-expectancy factor, whatever its withdrawal settings say",
        )
        .changed()
    {
        rules["rmd"] = json!(rmd);
        changed = true;
    }
    let mut penalty = rules["earlyWithdrawalPenalty"].as_bool().unwrap_or(false);
    if ui
        .checkbox(&mut penalty, "Early-withdrawal penalty")
        .on_hover_text(
            "Charge 10% on withdrawals from Traditional retirement accounts before the owner is 59½ (60 in whole years)",
        )
        .changed()
    {
        rules["earlyWithdrawalPenalty"] = json!(penalty);
        changed = true;
    }
    let mut bonus = rules["seniorBonusDeduction"].as_bool().unwrap_or(true);
    if ui
        .checkbox(&mut bonus, "Temporary deduction for over-65s (2025-2028)")
        .on_hover_text(
            "In tax years 2025 to 2028, each person aged 65 or over deducts a further $6,000, reduced by 6% of income above $75,000 (single) or $150,000 (joint). Used with Federal brackets and the built-in tax figures; not with flat rates or your own figures.",
        )
        .changed()
    {
        rules["seniorBonusDeduction"] = json!(bonus);
        changed = true;
    }

    let ssa = &mut settings["ssa"];
    let mut cut = !ssa["benefitCutYear"].is_null();
    if ui
        .checkbox(&mut cut, "Social Security benefit cut")
        .on_hover_text(
            "A what-if for the trust-fund shortfall: reduce every Social Security benefit by a percentage from a chosen year on",
        )
        .changed()
    {
        if cut {
            ssa["benefitCutYear"] = json!(2034);
            ssa["benefitCutPercent"] = json!(20.0);
        } else {
            ssa["benefitCutYear"] = serde_json::Value::Null;
            ssa["benefitCutPercent"] = json!(0.0);
        }
        changed = true;
    }

    egui::Grid::new("rules_grid")
        .num_columns(2)
        .spacing([12.0, 5.0])
        .min_col_width(200.0)
        .show(ui, |ui| {
            if cut {
                let ssa = &mut settings["ssa"];
                changed |= widgets::u32_field(
                    ui,
                    "Benefit Cut From Year:",
                    ssa,
                    "benefitCutYear",
                    1850..=2200,
                    "The first year benefits are reduced",
                );
                ui.end_row();
                ui.label("Benefit Cut (%):")
                    .on_hover_text("How much of each benefit is lost");
                let mut v = ssa["benefitCutPercent"].as_f64().unwrap_or(0.0);
                if ui
                    .add(
                        egui::DragValue::new(&mut v)
                            .speed(0.5)
                            .range(0.0..=100.0)
                            .clamp_existing_to_range(false),
                    )
                    .changed()
                {
                    ssa["benefitCutPercent"] = json!(v);
                    changed = true;
                }
                ui.end_row();
            }

            let monte_carlo = &mut settings["monteCarlo"];
            if monte_carlo["mode"].is_null() {
                monte_carlo["mode"] = json!("random");
            }
            changed |= widgets::combo_field(
                ui,
                "Monte Carlo Years:",
                monte_carlo,
                "mode",
                MONTE_CARLO_MODE_OPTIONS,
                "settings_mc_mode",
                "Random years — every year's market result is drawn independently\n\
                 Replay market history — one run starting in each year of stock-market history from 1970, following the years after it in order, so crashes, recoveries and long booms arrive as they really did. The number of runs is then the number of years on file.",
            );
            ui.end_row();
            changed |= widgets::u32_field(
                ui,
                "Monte Carlo Runs:",
                monte_carlo,
                "trials",
                10..=5000,
                "How many randomised runs the Monte Carlo analysis on the dashboard makes",
            );
            ui.end_row();
            changed |= widgets::f64_field(
                ui,
                "Monte Carlo Volatility (x return):",
                monte_carlo,
                "volatilityRatio",
                0.05,
                "How much each account's return varies from year to year, as a multiple of its expected return: at 2, an account expecting 7% swings with a standard deviation of 14% and one expecting 2% with 4%",
            );
            ui.end_row();
        });
    changed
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
                "Cash Today ($):",
                cash,
                "starting",
                500.0,
                "What you hold in cash (checking, wallet) as the plan starts. Money in a savings account belongs on that account instead.",
            );
            ui.end_row();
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

            if cover {
                if cash["shortfallStrategy"].is_null() {
                    cash["shortfallStrategy"] = json!("listed");
                }
                changed |= widgets::combo_field(
                    ui,
                    "Take The Money From:",
                    cash,
                    "shortfallStrategy",
                    SHORTFALL_STRATEGY_OPTIONS,
                    "cash_shortfall_strategy",
                    "Which accounts a shortfall is covered from first:\n\
                     My own order — the list below\n\
                     After-tax first — after-tax savings, then pre-tax (Traditional) accounts, then Roth accounts: the usual rule of thumb\n\
                     Pre-tax first — pre-tax accounts, then after-tax savings, then Roth: uses up low tax brackets early\n\
                     In proportion — every account gives its share by balance",
                );
                ui.end_row();
            }
        });

    let listed = cash["shortfallStrategy"].as_str().unwrap_or("listed") == "listed";
    if cash["coverShortfalls"].as_bool().unwrap_or(false) && !drawable_accounts.is_empty() && listed
    {
        // The configured order, or the default when none is set.  Accounts
        // added since the order was set follow it, in the default order (the
        // engine does the same).
        let mut configured: Vec<String> = cash["shortfallOrder"]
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
        if !is_default {
            for (uuid, _) in drawable_accounts {
                if !configured.contains(uuid) {
                    configured.push(uuid.clone());
                }
            }
        }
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
