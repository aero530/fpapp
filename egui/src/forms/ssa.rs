use eframe::egui;
use serde_json::{Value, json};

use super::common::owner_row;
use super::{account_link_combo, accounts_of_type, form_grid};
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
                            widgets::fmt_dollars(estimate.annual_benefit_real),
                            widgets::fmt_dollars(estimate.annual_benefit_real / 12.0),
                        ));
                        ui.label(format!(
                            "From {} years of earnings: {} recorded below, {} from income accounts, {} assumed.",
                            estimate.recorded_years + estimate.plan_years + estimate.assumed_years,
                            estimate.recorded_years,
                            estimate.plan_years,
                            estimate.assumed_years,
                        ));
                        // An entered benefit grows by the cost-of-living
                        // adjustment, so when that is not inflation the
                        // figure that reproduces this estimate is different
                        let differs = (estimate.annual_benefit_today
                            - estimate.annual_benefit_real)
                            .abs()
                            >= 1.0;
                        if differs {
                            ui.label(format!(
                                "The cost-of-living adjustment is not the inflation rate, so as an entered benefit this is {}: the amount that grows by the adjustment into the same payments.",
                                widgets::fmt_dollars(estimate.annual_benefit_today),
                            ));
                        }
                        if ui
                            .button("Use this as my own figure")
                            .on_hover_text(
                                "Copy the estimate into the benefit field and switch to entering it yourself, so you can adjust it. The payments in the plan stay the same.",
                            )
                            .clicked()
                        {
                            a["base"] = json!(estimate.annual_benefit_today.round());
                            a["benefitSource"] = json!("manual");
                            // the figure is the benefit at full retirement
                            // age, so the claiming age must keep applying
                            if a["claimAge"].is_null() {
                                // the age the estimate was being adjusted for
                                a["claimAge"] = json!(estimate.claim_age);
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
            // the statutory age for the owner's birth year until one is entered
            let statutory = {
                let settings = &app.data["settings"];
                let born = if a["owner"].as_str() == Some("spouse") {
                    settings["spouse"]["yearBorn"].as_u64()
                } else {
                    settings["yearBorn"].as_u64()
                };
                born.map(|year| accounts::full_retirement_age(year as u32))
                    .unwrap_or(67.0)
            };
            if a["fullRetirementAge"].is_null() {
                a["fullRetirementAge"] = json!(statutory);
            }
            ui.label("Full Retirement Age:").on_hover_text(format!(
                "67 for anyone born in 1960 or later; between 66 and 67 for those born 1955-1959. For the owner's birth year it is {:.2}.",
                statutory
            ));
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
        let mut statement = a["statementMode"].as_bool().unwrap_or(false);
        if ui
            .checkbox(&mut statement, "Work it out the way my Social Security statement does")
            .on_hover_text(
                "The statement assumes you keep earning what you earned last year until you claim, and that average wages do not grow, which gives its figures in today's dollars. Tick this to compare the estimate with your statement. Unticked, the estimate uses the raises in your income accounts and the wage growth in Settings, which usually gives a larger figure.",
            )
            .changed()
        {
            a["statementMode"] = json!(statement);
            c = true;
        }
        ui.add_space(8.0);
        ui.separator();
        c |= earnings_accounts(ui, a, app);

        ui.add_space(8.0);
        ui.separator();
        ui.label("Earnings Record (optional):").on_hover_text(
            "Past earnings by year: the \"taxed Social Security earnings\" column of your Social Security statement (ssa.gov/myaccount). A year entered here is used in place of the plan's income accounts and of the assumed past.",
        );
        if !a["earnings"].is_object() {
            a["earnings"] = json!({});
        }
        c |= widgets::table_editor(ui, a, "earnings");

        if let Some(estimate) = app.ssa_estimates.get(uuid) {
            ui.add_space(8.0);
            ui.separator();
            egui::CollapsingHeader::new("How the estimate was worked out")
                .id_salt(format!("ssa_working_{}", uuid))
                .show(ui, |ui| working(ui, estimate, uuid));
        }
    }
    c
}

/// Tick boxes for the income accounts whose pay counts toward the estimate.
/// Until one is changed the choice is automatic: the owner's income accounts.
fn earnings_accounts(ui: &mut egui::Ui, a: &mut Value, app: &FpApp) -> bool {
    let mut changed = false;
    ui.label("Income Counted Toward This Benefit:").on_hover_text(
        "The income accounts whose pay goes into the estimate. Tick only this person's own jobs. Left alone, every income account with the same owner counts.",
    );
    let incomes = accounts_of_type(app, "income");
    if incomes.is_empty() {
        ui.label("There are no income accounts in the plan yet.");
        return false;
    }
    let owner = a["owner"].as_str().unwrap_or("self").to_string();
    let chosen: Option<Vec<String>> = a["earningsAccounts"].as_array().map(|list| {
        list.iter()
            .filter_map(|uuid| uuid.as_str().map(str::to_string))
            .collect()
    });
    let mut ticked: Vec<(String, bool)> = incomes
        .iter()
        .map(|(uuid, _)| {
            let on = match &chosen {
                Some(chosen) => chosen.contains(uuid),
                None => {
                    app.data["accounts"][uuid]["owner"]
                        .as_str()
                        .unwrap_or("self")
                        == owner
                }
            };
            (uuid.clone(), on)
        })
        .collect();
    for ((_, name), (_, on)) in incomes.iter().zip(ticked.iter_mut()) {
        if ui.checkbox(on, name).changed() {
            changed = true;
        }
    }
    if changed {
        let list: Vec<&String> = ticked
            .iter()
            .filter(|(_, on)| *on)
            .map(|(uuid, _)| uuid)
            .collect();
        a["earningsAccounts"] = json!(list);
    }
    if chosen.is_some() {
        if ui
            .small_button("Choose automatically")
            .on_hover_text("Go back to counting every income account with the same owner")
            .clicked()
        {
            a["earningsAccounts"] = Value::Null;
            changed = true;
        }
    } else {
        ui.weak("Chosen automatically from the owner of each income account.");
    }
    changed
}

/// The steps of the benefit formula with this account's numbers in them
fn working(ui: &mut egui::Ui, e: &accounts::SsaEstimate, uuid: &str) {
    let dollars = widgets::fmt_dollars;
    let monthly_today = e.annual_benefit_real / 12.0;
    let (first, second) = e.bend_points;
    let counted = e.years.iter().filter(|y| y.indexed.counted).count();
    let total: f64 = e
        .years
        .iter()
        .filter(|y| y.indexed.counted)
        .map(|y| y.indexed.indexed)
        .sum();

    ui.strong("Monthly benefit by claiming age (today's dollars)");
    egui::Grid::new(format!("ssa_ages_{}", uuid))
        .striped(true)
        .show(ui, |ui| {
            ui.label("Age");
            for (age, _) in &e.monthly_by_claim_age {
                let text = egui::RichText::new(age.to_string());
                ui.label(if *age == e.claim_age {
                    text.strong()
                } else {
                    text
                });
            }
            ui.end_row();
            ui.label("Per month");
            for (age, monthly) in &e.monthly_by_claim_age {
                let text = egui::RichText::new(dollars(*monthly));
                ui.label(if *age == e.claim_age {
                    text.strong()
                } else {
                    text
                });
            }
            ui.end_row();
            ui.label("Share");
            for (_, monthly) in &e.monthly_by_claim_age {
                let share = if monthly_today > 0.0 {
                    monthly / monthly_today * 100.0
                } else {
                    0.0
                };
                ui.label(format!("{:.1}%", share));
            }
            ui.end_row();
        });
    ui.label(format!(
        "The plan claims at {}: {} a month, {:.1}% of the full benefit. Every column uses the same earnings, up to the year before this benefit starts.",
        e.claim_age,
        dollars(monthly_today * e.claim_factor),
        e.claim_factor * 100.0,
    ));

    ui.add_space(8.0);
    ui.strong("The formula");
    egui::Grid::new(format!("ssa_steps_{}", uuid))
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Years averaged:");
            ui.label(format!(
                "{} with earnings, of the 35 the formula uses{}",
                counted,
                if counted < 35 {
                    " (the rest count as zero)"
                } else {
                    ""
                }
            ));
            ui.end_row();
            ui.label("Indexed earnings, total:");
            ui.label(format!(
                "{} (earnings before {} are scaled to that year's average wage)",
                dollars(total),
                e.index_year
            ));
            ui.end_row();
            ui.label("Average indexed monthly earnings:");
            ui.label(format!("{} (the total / 420 months)", dollars(e.aime)));
            ui.end_row();
            ui.label(format!("Bend points for {}:", e.eligibility_year));
            ui.label(format!("{} and {}", dollars(first), dollars(second)));
            ui.end_row();
            ui.label("90% up to the first:");
            ui.label(dollars(0.90 * e.aime.min(first)));
            ui.end_row();
            ui.label("32% between them:");
            ui.label(dollars(0.32 * (e.aime.min(second) - first).max(0.0)));
            ui.end_row();
            ui.label("15% above the second:");
            ui.label(dollars(0.15 * (e.aime - second).max(0.0)));
            ui.end_row();
            ui.label(format!(
                "Monthly benefit in {} dollars:",
                e.eligibility_year
            ));
            ui.label(format!(
                "{} (at full retirement age {})",
                dollars(e.monthly_at_62),
                e.full_retirement_age
            ));
            ui.end_row();
            ui.label("In today's dollars:");
            ui.label(format!(
                "{} a month, {} a year",
                dollars(monthly_today),
                dollars(e.annual_benefit_real)
            ));
            ui.end_row();
        });

    ui.add_space(8.0);
    ui.strong("Earnings by year");
    ui.label("Years marked with a tick are the highest 35 and are the ones averaged.");
    egui::ScrollArea::vertical()
        .id_salt(format!("ssa_years_scroll_{}", uuid))
        .max_height(280.0)
        .show(ui, |ui| {
            egui::Grid::new(format!("ssa_years_{}", uuid))
                .striped(true)
                .num_columns(6)
                .show(ui, |ui| {
                    for heading in [
                        "Year",
                        "From",
                        "Earnings",
                        "Taxable maximum",
                        "Indexed",
                        "Counted",
                    ] {
                        ui.strong(heading);
                    }
                    ui.end_row();
                    for y in &e.years {
                        ui.label(y.indexed.year.to_string());
                        ui.label(match y.source {
                            accounts::EarningsSource::Recorded => "Earnings record",
                            accounts::EarningsSource::Plan => "Income accounts",
                            accounts::EarningsSource::Assumed => "Assumed",
                        });
                        ui.label(dollars(y.indexed.earnings));
                        ui.label(dollars(y.indexed.taxable_maximum));
                        ui.label(dollars(y.indexed.indexed));
                        ui.label(if y.indexed.counted { "\u{2714}" } else { "" });
                        ui.end_row();
                    }
                });
        });

    ui.add_space(8.0);
    ui.strong("Comparing with your Social Security statement");
    ui.label(
        "The statement at ssa.gov is in today's dollars with no future growth in wages, and each of its claiming ages assumes you keep earning what you earned last year until that age. This estimate uses your plan's raises and the Real Wage Growth setting, so it is usually higher for someone years from retirement. To line the two up: enter your statement's earnings record above, set Real Wage Growth to 0 in Settings, and compare the full-retirement-age column. If you would rather plan on the statement's number, switch Benefit to \"Enter it myself\" and type it in (monthly figure x 12).",
    );
}

/// Parts of the Social Security page that change the app as well as the
/// account: importing a statement and comparing claiming ages.
pub(super) fn extras(app: &mut FpApp, ui: &mut egui::Ui, uuid: &str, a: &mut Value) -> bool {
    let mut c = false;
    let source = a["benefitSource"].as_str().unwrap_or("manual").to_string();

    if source == "estimate" {
        ui.add_space(8.0);
        egui::CollapsingHeader::new("Import earnings from a Social Security statement")
            .id_salt(format!("ssa_import_{}", uuid))
            .show(ui, |ui| {
                ui.label(
                    "Sign in at ssa.gov/myaccount and open your earnings record. Copy the table of years and paste it here, or open the XML file offered under \"Download your statement data\" in a text editor and paste all of it.",
                );
                ui.add(
                    egui::TextEdit::multiline(&mut app.statement_text)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .hint_text("2023\t$68,400\t$68,400\n2022\t$64,100\t$64,100\n..."),
                );
                let found = crate::statement::parse_earnings(&app.statement_text);
                ui.horizontal(|ui| {
                    if let (Some(first), Some(last)) = (found.first(), found.last()) {
                        ui.label(format!(
                            "Found {} years, {} to {}.",
                            found.len(),
                            first.0,
                            last.0
                        ));
                    } else if !app.statement_text.trim().is_empty() {
                        ui.colored_label(
                            egui::Color32::from_rgb(220, 150, 40),
                            "No years with earnings found in this text.",
                        );
                    }
                    if ui
                        .add_enabled(!found.is_empty(), egui::Button::new("Add to the earnings record"))
                        .on_hover_text(
                            "Put these years into the earnings record above. A year already there is replaced.",
                        )
                        .clicked()
                    {
                        if !a["earnings"].is_object() {
                            a["earnings"] = json!({});
                        }
                        for (year, amount) in &found {
                            a["earnings"][year.to_string()] = json!(amount);
                        }
                        app.statement_text.clear();
                        c = true;
                    }
                });
            });
    }

    if source != "off" {
        ui.add_space(8.0);
        egui::CollapsingHeader::new("Compare claiming ages")
            .id_salt(format!("ssa_claim_{}", uuid))
            .show(ui, |ui| {
                ui.label(
                    "Runs the whole plan once for each claiming age from 62 to 70 on this benefit, leaving everything else as it is.",
                );
                if ui.button("Compare").clicked() {
                    app.run_claiming_comparison(uuid);
                }
                let Some((_, rows)) = app
                    .claim_rows
                    .as_ref()
                    .filter(|(for_uuid, _)| for_uuid == uuid)
                else {
                    return;
                };
                let best = crate::whatif::best_claim_age(rows);
                let current = a["claimAge"].as_u64().map(|age| age as u32);
                let good = egui::Color32::from_rgb(60, 160, 90);
                let bad = egui::Color32::from_rgb(220, 60, 60);
                let mut choose = None;
                egui::Grid::new(format!("ssa_claim_grid_{}", uuid))
                    .striped(true)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Claim at");
                        ui.strong("Benefit per year");
                        ui.strong("All benefits over the plan");
                        ui.strong("Net worth at the end");
                        ui.strong("Money lasts?");
                        ui.strong("Ahead of 62 from age")
                            .on_hover_text("The age from which claiming then has paid more in total than claiming at 62");
                        ui.strong("");
                        ui.end_row();
                        for row in rows {
                            let mark = if Some(row.age) == best { "  ★" } else { "" };
                            ui.label(format!("{}{}", row.age, mark));
                            ui.label(widgets::fmt_dollars(row.yearly_benefit));
                            ui.label(widgets::fmt_dollars(row.lifetime_benefits));
                            ui.label(widgets::fmt_dollars(row.end_net_worth));
                            if row.funded {
                                ui.colored_label(good, "Yes");
                            } else {
                                ui.colored_label(bad, "No");
                            }
                            match row.break_even_age {
                                Some(age) => ui.label(age.to_string()),
                                None if row.age == 62 => ui.weak("-"),
                                None => ui.weak("not in this plan"),
                            };
                            if Some(row.age) == current {
                                ui.weak("in the plan");
                            } else if ui
                                .push_id(row.age, |ui| ui.small_button("Use"))
                                .inner
                                .clicked()
                            {
                                choose = Some(row.age);
                            }
                            ui.end_row();
                        }
                    });
                ui.weak(
                    "All amounts are in today's dollars. Benefits over the plan are the household's, so a spouse's or survivor's benefit that depends on this one is counted. ★ marks the age that leaves the most at the end.",
                );
                if let Some(age) = choose {
                    a["claimAge"] = json!(age);
                    if a["fullRetirementAge"].is_null() {
                        a["fullRetirementAge"] = json!(67.0);
                    }
                    c = true;
                }
            });
    }

    // A couple: every pair of claiming ages
    let spouse_uuid = a["spouseLink"]
        .as_str()
        .filter(|other| app.data["accounts"][*other]["type"].as_str() == Some("ssa"))
        .map(String::from);
    if source != "off"
        && let Some(spouse_uuid) = spouse_uuid
    {
        ui.add_space(8.0);
        let mut pair = None;
        egui::CollapsingHeader::new("Compare both claiming ages")
            .id_salt(format!("ssa_claim_pair_{}", uuid))
            .show(ui, |ui| {
                ui.label(
                    "Runs the whole plan for every pair of claiming ages on this benefit and the spouse's (81 runs), leaving everything else as it is.",
                );
                if ui.button("Compare both").clicked() {
                    app.run_claiming_grid(uuid, &spouse_uuid);
                }
                let Some((_, grid)) = app
                    .claim_grid
                    .as_ref()
                    .filter(|(for_uuid, grid)| for_uuid == uuid && grid.second_uuid == spouse_uuid)
                else {
                    return;
                };
                let best = grid.best();
                let bad = egui::Color32::from_rgb(220, 60, 60);
                let good = egui::Color32::from_rgb(60, 160, 90);
                ui.add_space(4.0);
                ui.weak(format!(
                    "Net worth at the end of the plan, in thousands of today's dollars. Rows: {} claims at. Columns: {} claims at.",
                    grid.first_name, grid.second_name
                ));
                egui::Grid::new(format!("ssa_claim_pair_grid_{}", uuid))
                    .striped(true)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("");
                        for age in 62..=70 {
                            ui.strong(age.to_string());
                        }
                        ui.end_row();
                        for (row, cells) in grid.cells.iter().enumerate() {
                            let first_age = 62 + row as u32;
                            ui.strong(first_age.to_string());
                            for (column, cell) in cells.iter().enumerate() {
                                let text = format!("{:.0}", cell.end_net_worth / 1000.0);
                                if Some((first_age, 62 + column as u32)) == best {
                                    ui.colored_label(good, format!("{} ★", text));
                                } else if cell.funded {
                                    ui.label(text);
                                } else {
                                    ui.colored_label(bad, text)
                                        .on_hover_text("The money runs out with these ages");
                                }
                            }
                            ui.end_row();
                        }
                    });
                if let Some((first_age, second_age)) = best {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "★ leaves the most: {} at {} and {} at {}.",
                            grid.first_name, first_age, grid.second_name, second_age
                        ));
                        if ui
                            .small_button("Use both")
                            .on_hover_text("Set these claiming ages on the two accounts")
                            .clicked()
                        {
                            pair = Some((first_age, second_age));
                        }
                    });
                }
            });
        if let Some((first_age, second_age)) = pair {
            a["claimAge"] = json!(first_age);
            if a["fullRetirementAge"].is_null() {
                a["fullRetirementAge"] = json!(67.0);
            }
            let spouse = &mut app.data["accounts"][spouse_uuid.as_str()];
            spouse["claimAge"] = json!(second_age);
            if spouse["fullRetirementAge"].is_null() {
                spouse["fullRetirementAge"] = json!(67.0);
            }
            c = true;
        }
    }
    c
}
