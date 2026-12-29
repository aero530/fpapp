//! Everything the plan should be checked for, in one list, and the figures
//! built into the app.

use eframe::egui;
use serde_json::Value;

use crate::app::{FpApp, Page};

/// How serious a check is
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    /// The plan cannot be run
    Error,
    /// The plan ran, but something was worked around or looks wrong
    Warning,
    /// Worth knowing
    Note,
}

/// One thing to look at, with where to go to deal with it
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub level: Level,
    pub message: String,
    pub target: Option<Page>,
}

/// The account a message is about: engine messages put the account's name
/// in single quotes.  The longest matching name wins, so "Roth" does not
/// claim a message about "Roth IRA".
fn account_in(message: &str, data: &Value) -> Option<Page> {
    data["accounts"]
        .as_object()?
        .iter()
        .filter_map(|(uuid, account)| {
            let name = account["name"].as_str()?;
            message
                .contains(&format!("'{}'", name))
                .then_some((name.len(), uuid))
        })
        .max_by_key(|(length, _)| *length)
        .map(|(_, uuid)| Page::Account(uuid.clone()))
}

/// Checks the app makes itself on the plan as entered: things the engine
/// accepts without comment but that are probably not what was meant
fn plan_checks(data: &Value) -> Vec<Check> {
    let mut checks = Vec::new();
    let settings = &data["settings"];
    let Some(accounts) = data["accounts"].as_object() else {
        return checks;
    };
    let of_type = |type_key: &'static str| {
        // closed accounts are not part of the plan
        accounts.iter().filter(move |(_, account)| {
            account["type"].as_str() == Some(type_key) && !crate::upkeep::is_closed(account)
        })
    };
    let note = |message: String, target: Option<Page>| Check {
        level: Level::Note,
        message,
        target,
    };

    if accounts.is_empty() {
        checks.push(note(
            String::from("The plan has no accounts yet. Add income, expenses and savings from the list on the left."),
            None,
        ));
        return checks;
    }
    if of_type("expense").next().is_none() {
        checks.push(note(
            String::from("There are no Expense accounts, so the plan assumes nothing is spent."),
            None,
        ));
    }
    let cash = &settings["cash"];
    if !cash["coverShortfalls"].as_bool().unwrap_or(false) {
        checks.push(note(
            String::from("Cash shortfalls are not covered from savings: in a year when spending is more than income, cash simply goes negative. Switch this on under Cash in Settings unless every withdrawal is planned by hand."),
            Some(Page::Settings),
        ));
    }
    if cash["sweepTo"].is_null() && of_type("savings").next().is_some() {
        checks.push(note(
            String::from("Surplus cash is not swept into savings, so it earns nothing. Choose an account under Cash in Settings."),
            Some(Page::Settings),
        ));
    }
    // the federal contribution limits are per person: two accounts each
    // on their own limit can together put in more than one person may
    for owner in ["self", "spouse"] {
        let mut on_own_limit: Vec<&str> = of_type("retirement")
            .filter(|(_, account)| {
                account["owner"].as_str().unwrap_or("self") == owner
                    && !account["contributionLimit"].is_null()
                    && account["limitShared"].is_null()
                    && account["contributionValue"].as_f64().unwrap_or(0.0) > 0.0
            })
            .map(|(_, account)| account["name"].as_str().unwrap_or("Unnamed"))
            .collect();
        on_own_limit.sort_unstable();
        if on_own_limit.len() > 1 {
            checks.push(note(
                format!(
                    "{} each apply their own contribution limit. The federal limits are for one person across all their 401(k)-type accounts, and across all their IRAs: set Limit Applies To on each account's page if these share one.",
                    on_own_limit
                        .iter()
                        .map(|name| format!("'{}'", name))
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
                None,
            ));
        }
    }
    // balance-holding accounts that start empty and are never paid into.
    // One with a recorded balance, even zero, is left alone: a zero on
    // record is an account paid off, closed or moved elsewhere and kept
    // for reference
    for type_key in ["savings", "retirement", "hsa", "college"] {
        for (uuid, account) in of_type(type_key) {
            let empty = account["table"]
                .as_object()
                .is_none_or(|table| table.is_empty());
            if empty && account["contributionValue"].as_f64().unwrap_or(0.0) == 0.0 {
                checks.push(note(
                    format!(
                        "'{}' has no starting balance and no contributions. Enter its balance at the top of its page.",
                        account["name"].as_str().unwrap_or("Unnamed")
                    ),
                    Some(Page::Account(uuid.clone())),
                ));
            }
        }
    }
    for type_key in ["loan", "mortgage"] {
        for (uuid, account) in of_type(type_key) {
            let empty = account["table"]
                .as_object()
                .is_none_or(|table| table.is_empty());
            if empty {
                checks.push(note(
                    format!(
                        "'{}' has no amount owed, so nothing is paid on it. Enter what is owed at the top of its page.",
                        account["name"].as_str().unwrap_or("Unnamed")
                    ),
                    Some(Page::Account(uuid.clone())),
                ));
            }
        }
    }
    // a spouse's account in a plan without a spouse
    if !settings["spouse"].is_object() {
        for (uuid, account) in accounts {
            if account["owner"].as_str() == Some("spouse") {
                checks.push(Check {
                    level: Level::Warning,
                    message: format!(
                        "'{}' belongs to a spouse, but the plan is for one person: it is treated as yours.",
                        account["name"].as_str().unwrap_or("Unnamed")
                    ),
                    target: Some(Page::Account(uuid.clone())),
                });
            }
        }
    }
    if settings["healthcare"]["medicarePremiums"].as_bool() != Some(true)
        && of_type("expense").all(|(_, account)| account["isHealthcare"].as_bool() != Some(true))
    {
        checks.push(note(
            String::from("Nothing in the plan pays for healthcare. Add a healthcare Expense, or switch on Medicare premiums under Health Insurance in Settings."),
            Some(Page::Settings),
        ));
    }
    if !settings["payrollTax"].as_bool().unwrap_or(false) && of_type("income").next().is_some() {
        checks.push(note(
            String::from("Payroll tax is not taken off wages. That is right if the pay entered is already after Social Security and Medicare tax; otherwise switch it on under Income Tax in Settings."),
            Some(Page::Settings),
        ));
    }
    checks
}

/// Every check, most serious first
pub fn all_checks(app: &FpApp) -> Vec<Check> {
    let mut checks = Vec::new();
    if let Some(error) = &app.error {
        checks.push(Check {
            level: Level::Error,
            target: account_in(error, &app.data),
            message: error.clone(),
        });
    }
    if let Some(error) = &app.file_error {
        checks.push(Check {
            level: Level::Error,
            message: error.clone(),
            target: None,
        });
    }
    for warning in &app.warnings {
        checks.push(Check {
            level: Level::Warning,
            target: account_in(warning, &app.data).or_else(|| {
                // warnings that name no account are about the settings
                warning.contains("Settings").then_some(Page::Settings)
            }),
            message: warning.clone(),
        });
    }
    checks.extend(plan_checks(&app.data));
    checks
}

pub fn show(app: &mut FpApp, ui: &mut egui::Ui) {
    ui.heading("Checks");
    ui.add_space(4.0);
    ui.weak("Problems the app found, things it worked around, and things worth a second look.");
    ui.add_space(8.0);
    let checks = all_checks(app);
    if checks.is_empty() {
        ui.colored_label(egui::Color32::from_rgb(60, 160, 90), "✔ Nothing to check.");
        return;
    }
    let mut go_to = None;
    for (index, check) in checks.iter().enumerate() {
        let (mark, color) = match check.level {
            Level::Error => ("✖", egui::Color32::from_rgb(220, 60, 60)),
            Level::Warning => ("⚠", egui::Color32::from_rgb(220, 150, 40)),
            Level::Note => ("•", ui.visuals().weak_text_color()),
        };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(color, mark);
            ui.label(&check.message);
            if let Some(target) = &check.target {
                let label = match target {
                    Page::Settings => String::from("Open Settings"),
                    Page::Account(uuid) => format!(
                        "Open {}",
                        app.data["accounts"][uuid.as_str()]["name"]
                            .as_str()
                            .unwrap_or("account")
                    ),
                    _ => String::from("Open"),
                };
                if ui
                    .push_id(index, |ui| ui.small_button(label))
                    .inner
                    .clicked()
                {
                    go_to = Some(target.clone());
                }
            }
        });
        ui.add_space(4.0);
    }
    if let Some(page) = go_to {
        app.selected = page;
    }
}

/// The figures built into the app, with the year and source of each
pub fn show_figures(ui: &mut egui::Ui) {
    ui.heading("Built-in Figures");
    ui.add_space(4.0);
    ui.weak(
        "Figures set by law or published each year that the app carries with it. Check them against the sources if a plan depends on one; several can be overridden in Settings or on an account.",
    );
    ui.add_space(8.0);
    for set in accounts::built_in_figures() {
        egui::CollapsingHeader::new(format!("{} ({})", set.name, set.years))
            .id_salt(&set.name)
            .show(ui, |ui| {
                ui.weak(format!("Source: {}", set.source));
                ui.weak(&set.beyond);
                egui::Grid::new(("figures", &set.name))
                    .num_columns(2)
                    .striped(true)
                    .spacing([24.0, 3.0])
                    .show(ui, |ui| {
                        for (label, value) in &set.rows {
                            ui.label(label);
                            ui.label(value);
                            ui.end_row();
                        }
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_message_is_tied_to_the_account_it_names() {
        let data = json!({ "accounts": {
            "a": { "name": "Roth" },
            "b": { "name": "Roth IRA" }
        }});
        assert_eq!(
            account_in("account 'Roth IRA': bad value", &data),
            Some(Page::Account(String::from("b")))
        );
        assert_eq!(
            account_in("account 'Roth': bad value", &data),
            Some(Page::Account(String::from("a")))
        );
        assert_eq!(account_in("cash goes negative in 2040", &data), None);
    }

    #[test]
    fn empty_accounts_and_missing_cover_are_pointed_out() {
        let data = json!({
            "settings": { "cash": { "coverShortfalls": false } },
            "accounts": {
                "s": { "type": "savings", "name": "Bank", "table": {}, "contributionValue": 0.0 },
                "l": { "type": "loan", "name": "Car", "table": { "2024": 9000.0 } },
                "p": { "type": "loan", "name": "Paid Off", "table": { "2020": 0.0 } },
                "r": { "type": "retirement", "name": "Rolled Over",
                       "table": { "2016": 500.0, "2017": 0.0 }, "contributionValue": 0.0 },
                "h": { "type": "hsa", "name": "HSA", "owner": "spouse",
                       "table": { "2024": 10.0 }, "contributionValue": 0.0 }
            }
        });
        let checks = plan_checks(&data);
        let about = |text: &str| checks.iter().any(|check| check.message.contains(text));
        assert!(about("'Bank' has no starting balance"));
        assert!(!about("'Car' has no amount owed"));
        // each on its own limit: not pointed out for one account alone
        assert!(!about("each apply their own contribution limit"));
        // a zero on record is a closed account, not a missing balance
        assert!(!about("'Paid Off'"));
        assert!(!about("'Rolled Over'"));
        assert!(about("'HSA' belongs to a spouse"));
        assert!(about("not covered from savings"));
        assert!(about("no Expense accounts"));
    }

    #[test]
    fn closed_accounts_are_not_checked_and_separate_limits_are_pointed_out() {
        let data = json!({
            "settings": {
                "cash": { "coverShortfalls": true },
                "spouse": { "yearBorn": 1980, "ageRetire": 65, "ageDie": 90 }
            },
            "accounts": {
                "old": { "type": "loan", "name": "Old Loan", "table": {}, "closed": true },
                "a": { "type": "retirement", "name": "Work 401K", "table": { "2024": 1.0 },
                       "contributionValue": 20000.0, "contributionLimit": 23500.0 },
                "b": { "type": "retirement", "name": "Second 401K", "table": { "2024": 1.0 },
                       "contributionValue": 10000.0, "contributionLimit": 23500.0 },
                "c": { "type": "retirement", "name": "Spouse 401K", "owner": "spouse",
                       "table": { "2024": 1.0 },
                       "contributionValue": 10000.0, "contributionLimit": 23500.0 }
            }
        });
        let checks = plan_checks(&data);
        let about = |text: &str| checks.iter().any(|check| check.message.contains(text));
        assert!(!about("'Old Loan'"));
        assert!(about(
            "'Second 401K' and 'Work 401K' each apply their own contribution limit"
        ));
        // one account for the spouse: nothing to share
        assert!(!about("'Spouse 401K'"));

        // sharing the limit settles it
        let mut shared = data.clone();
        for uuid in ["a", "b"] {
            shared["accounts"][uuid]["limitShared"] = json!("workplace");
        }
        assert!(
            !plan_checks(&shared)
                .iter()
                .any(|check| check.message.contains("each apply their own"))
        );
    }
}
