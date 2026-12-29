//! Keeping a plan up to date from year to year: closed accounts, bringing
//! old balances forward, moving one account into another, and the Yearly
//! Update page that puts every balance on one screen.

use eframe::egui;
use serde_json::{Value, json};

use crate::app::{FpApp, Page};
use crate::widgets;

/// Account types that hold a balance (or a debt) and so can be closed,
/// brought up to date and listed on the Yearly Update page
pub const BALANCE_TYPES: &[&str] = &[
    "savings",
    "retirement",
    "hsa",
    "college",
    "loan",
    "mortgage",
];

/// Account types whose balance can be moved into another of the same type
pub const ROLLOVER_TYPES: &[&str] = &["savings", "retirement", "hsa", "college"];

/// True for an account marked closed: kept in the file for its history,
/// left out of the plan
pub fn is_closed(account: &Value) -> bool {
    account["closed"].as_bool().unwrap_or(false)
}

/// The newest recorded balance from before `year`, with its year
pub fn latest_before(account: &Value, year: u32) -> Option<(u32, f64)> {
    account["table"]
        .as_object()?
        .iter()
        .filter_map(|(key, value)| Some((key.parse::<u32>().ok()?, value.as_f64()?)))
        .filter(|(recorded, _)| *recorded < year)
        .max_by_key(|(recorded, _)| *recorded)
}

/// The calendar year a year field stands for: a number, a keyword, or a
/// keyword with an offset.  None for `incomeLink` and anything unreadable.
fn resolve_year(value: &Value, settings: &Value) -> Option<u32> {
    if let Some(year) = value.as_u64() {
        return Some(year as u32);
    }
    let (keyword, delta) = match value.as_str() {
        Some(keyword) => (keyword, 0),
        None => (value["base"].as_str()?, value["delta"].as_i64()?),
    };
    let number = |v: &Value| v.as_u64();
    let own = |age: &str| Some(number(&settings["yearBorn"])? + number(&settings[age])?);
    let spouse = |age: &str| {
        let spouse = &settings["spouse"];
        match number(&spouse["yearBorn"]) {
            Some(born) => Some(born + number(&spouse[age])?),
            None => own(age),
        }
    };
    let year = match keyword {
        "yearStart" => number(&settings["yearStart"])?,
        "yearRetire" => own("ageRetire")?,
        "yearDie" => own("ageDie")?,
        "spouseRetire" => spouse("ageRetire")?,
        "spouseDie" => spouse("ageDie")?,
        "yearEnd" => own("ageDie")?.max(spouse("ageDie")?),
        _ => return None,
    };
    u32::try_from(year as i64 + delta).ok()
}

/// A percent field: a number, or `inflationBase`
fn percent(value: &Value, settings: &Value) -> f64 {
    match value.as_str() {
        Some("inflationBase") => settings["inflationBase"].as_f64().unwrap_or(0.0),
        _ => value.as_f64().unwrap_or(0.0),
    }
}

/// Whether `year` falls in the window two year fields give.  A field that
/// cannot be worked out here does not limit the window.
fn in_window(year: u32, start: &Value, end: &Value, settings: &Value) -> bool {
    resolve_year(start, settings).is_none_or(|start| year >= start)
        && resolve_year(end, settings).is_none_or(|end| year <= end)
}

/// A rough balance at the end of `target`, worked forward from the newest
/// balance on record: savings grow at the account's return and take its
/// fixed contributions; debts take interest and payments as the engine
/// applies them.  Returns the year it started from.  None when the record
/// already reaches `target` or the account has no balance to start from.
///
/// This is a stand-in for a statement, not a projection: withdrawals,
/// percent-of-income contributions and employer money are left out.
pub fn estimate_balance(account: &Value, settings: &Value, target: u32) -> Option<(u32, f64)> {
    let (from, mut balance) = latest_before(account, target + 1)?;
    if from >= target {
        return None;
    }
    let account_type = account["type"].as_str().unwrap_or_default();
    if matches!(account_type, "loan" | "mortgage") {
        let rate = percent(&account["rate"], settings) / 100.0;
        let mortgage = account_type == "mortgage";
        let periods = if mortgage {
            account["compoundTime"]
                .as_f64()
                .unwrap_or(12.0)
                .round()
                .clamp(1.0, 366.0)
        } else {
            12.0
        };
        let mut payment = account["paymentValue"].as_f64().unwrap_or(0.0);
        if mortgage {
            payment -= account["escrowValue"].as_f64().unwrap_or(0.0)
                + account["mortgageInsurance"].as_f64().unwrap_or(0.0);
        }
        let payment = payment.max(0.0) / periods;
        for year in from + 1..=target {
            let paying = in_window(year, &account["startOut"], &account["endOut"], settings);
            for _ in 0..periods as u32 {
                balance += balance * rate / periods;
                if paying {
                    balance -= payment;
                }
                balance = balance.max(0.0);
            }
        }
    } else {
        let growth = 1.0 + percent(&account["yearlyReturn"], settings) / 100.0;
        let contribution = match account["contributionType"].as_str() {
            Some("fixed" | "fixed_with_inflation") => {
                account["contributionValue"].as_f64().unwrap_or(0.0)
            }
            _ => 0.0,
        };
        for year in from + 1..=target {
            balance *= growth;
            if in_window(year, &account["startIn"], &account["endIn"], settings) {
                balance += contribution;
            }
        }
        balance = balance.max(0.0);
    }
    Some((from, balance))
}

/// Move what `source` holds as the plan starts into `target`, and close
/// `source`.  Both keep their history.  Returns the amount moved.
pub fn roll_into(data: &mut Value, source: &str, target: &str) -> Result<f64, String> {
    let year_start = data["settings"]["yearStart"]
        .as_u64()
        .ok_or("the plan has no start year")? as u32;
    let accounts = data
        .get_mut("accounts")
        .and_then(Value::as_object_mut)
        .ok_or("the plan has no accounts")?;
    let (Some(from), Some(to)) = (accounts.get(source), accounts.get(target)) else {
        return Err(String::from("account not found"));
    };
    if source == target || from["type"] != to["type"] {
        return Err(String::from(
            "an account can only be rolled into another of the same type",
        ));
    }
    // The newest balance on record, whatever its year: an entry for the
    // plan's first year or later overrides the projection, so reading or
    // writing an older one would be ignored by the plan.
    let newest = |account: &Value| latest_before(account, u32::MAX);
    let eve = year_start.saturating_sub(1);
    let (from_year, amount) = newest(from).unwrap_or((eve, 0.0));
    let (to_year, held) = newest(to).unwrap_or((eve, 0.0));
    // the target gets the money in its newest entry, and no earlier than the
    // year before the plan starts
    let to_key = to_year.max(eve).to_string();
    // the source's own figures stay as they were: the zero goes in the year
    // after its last balance
    let from_key = if from_year >= eve {
        from_year.saturating_add(1)
    } else {
        eve
    }
    .to_string();
    // what was paid in travels with the money, where either account tracks it
    let basis = (from["costBasis"].is_number() || to["costBasis"].is_number()).then(|| {
        from["costBasis"].as_f64().unwrap_or(amount) + to["costBasis"].as_f64().unwrap_or(held)
    });
    for (uuid, key, balance) in [(target, to_key, held + amount), (source, from_key, 0.0)] {
        let account = accounts.get_mut(uuid).ok_or("account not found")?;
        if !account["table"].is_object() {
            account["table"] = json!({});
        }
        account["table"][key.as_str()] = json!(balance);
    }
    if let Some(basis) = basis {
        accounts[target]["costBasis"] = json!(basis);
    }
    accounts[source]["closed"] = json!(true);
    Ok(amount)
}

/// Every open balance account as (uuid, type label, name), in the sidebar's
/// order
fn open_balance_accounts(data: &Value) -> Vec<(String, &'static str, String)> {
    const LABELS: &[(&str, &str)] = &[
        ("savings", "Savings"),
        ("retirement", "Retirement"),
        ("hsa", "HSA"),
        ("college", "College"),
        ("loan", "Loan"),
        ("mortgage", "Mortgage"),
    ];
    let mut rows = Vec::new();
    for (type_key, label) in LABELS {
        let mut of_type: Vec<(String, String)> = data["accounts"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, account)| {
                account["type"].as_str() == Some(type_key) && !is_closed(account)
            })
            .map(|(uuid, account)| {
                (
                    uuid.clone(),
                    account["name"].as_str().unwrap_or("Unnamed").to_string(),
                )
            })
            .collect();
        of_type.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        rows.extend(of_type.into_iter().map(|(uuid, name)| (uuid, *label, name)));
    }
    rows
}

/// The Yearly Update page: every balance the plan starts from, on one screen
pub fn show(app: &mut FpApp, ui: &mut egui::Ui) {
    ui.heading("Yearly Update");
    ui.add_space(4.0);
    let year_start = app.data["settings"]["yearStart"].as_u64().unwrap_or(0) as u32;
    let last_year = year_start.saturating_sub(1);
    let key = last_year.to_string();
    ui.label(format!(
        "The plan starts in {} from what each account held, or owed, at the end of {}. Enter those balances here from your statements.",
        year_start, last_year
    ));
    ui.weak(
        "An account with nothing entered for that year starts from its newest older balance, unchanged. Estimate works that balance forward at the account's return, contributions and payments, as a stand-in until you have the real figure. An account that has been paid off, emptied or moved can be marked Closed on its own page.",
    );
    ui.add_space(8.0);

    let rows = open_balance_accounts(&app.data);
    if rows.is_empty() {
        ui.weak("The plan has no open accounts that hold a balance.");
        return;
    }
    let settings = app.data["settings"].clone();
    let mut changed = false;
    let mut go_to = None;
    let stale_color = egui::Color32::from_rgb(220, 150, 40);
    egui::Grid::new("yearly_update")
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            ui.strong("Account");
            ui.strong("Type");
            ui.strong("Newest on record");
            ui.strong(format!("End of {}", last_year));
            ui.strong("");
            ui.end_row();
            for (uuid, label, name) in &rows {
                let account = &mut app.data["accounts"][uuid.as_str()];
                let latest = latest_before(account, year_start);
                let entered = account["table"][key.as_str()].as_f64();
                if ui.link(name).on_hover_text("Open this account").clicked() {
                    go_to = Some(Page::Account(uuid.clone()));
                }
                ui.label(*label);
                match latest {
                    Some((year, balance)) if year == last_year => {
                        ui.label(widgets::fmt_dollars(balance));
                    }
                    Some((year, balance)) if balance != 0.0 => {
                        ui.colored_label(
                            stale_color,
                            format!("{} in {}", widgets::fmt_dollars(balance), year),
                        );
                    }
                    Some((year, _)) => {
                        ui.weak(format!("0 in {}", year));
                    }
                    None => {
                        ui.weak("nothing");
                    }
                }
                // the box shows what the plan will start from; typing in it
                // records the figure for last year
                let mut amount = entered
                    .or(latest.map(|(_, balance)| balance))
                    .unwrap_or(0.0);
                let response = ui
                    .push_id(("yearly_update", uuid), |ui| {
                        ui.add(
                            egui::DragValue::new(&mut amount)
                                .speed(500.0)
                                .range(0.0..=f64::MAX)
                                .update_while_editing(false),
                        )
                    })
                    .inner;
                let mut write = response.changed().then_some(amount);
                ui.horizontal(|ui| {
                    if entered.is_some() {
                        ui.weak("✔ entered");
                    } else if let Some((from, estimate)) =
                        estimate_balance(account, &settings, last_year)
                            .filter(|(_, estimate)| *estimate > 0.0)
                    {
                        if ui
                            .push_id(("estimate", uuid), |ui| ui.small_button("Estimate"))
                            .inner
                            .on_hover_text(format!(
                                "About {}, worked forward from the {} balance",
                                widgets::fmt_dollars(estimate),
                                from
                            ))
                            .clicked()
                        {
                            write = Some(estimate.round());
                        }
                        if ui
                            .push_id(("same", uuid), |ui| ui.small_button("Unchanged"))
                            .inner
                            .on_hover_text(format!(
                                "Record the {} balance for {} as it is",
                                from, last_year
                            ))
                            .clicked()
                        {
                            write = Some(amount);
                        }
                    }
                });
                if let Some(amount) = write {
                    if !account["table"].is_object() {
                        account["table"] = json!({});
                    }
                    account["table"][key.as_str()] = json!(amount);
                    changed = true;
                }
                ui.end_row();
            }
        });
    if changed {
        app.dirty = true;
    }
    if let Some(page) = go_to {
        app.selected = page;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Value {
        json!({
            "yearStart": 2026, "yearBorn": 1980, "ageRetire": 65, "ageDie": 90,
            "inflationBase": 3.0
        })
    }

    #[test]
    fn year_fields_resolve_from_the_settings() {
        let settings = settings();
        assert_eq!(resolve_year(&json!(2031), &settings), Some(2031));
        assert_eq!(resolve_year(&json!("yearRetire"), &settings), Some(2045));
        assert_eq!(
            resolve_year(&json!({"base": "yearRetire", "delta": -1}), &settings),
            Some(2044)
        );
        // no spouse: their keywords are your own
        assert_eq!(resolve_year(&json!("spouseDie"), &settings), Some(2070));
        assert_eq!(resolve_year(&json!("incomeLink"), &settings), None);
    }

    #[test]
    fn savings_are_estimated_forward_with_growth_and_contributions() {
        let account = json!({
            "type": "savings", "table": { "2022": 500.0, "2023": 1000.0 },
            "yearlyReturn": 10.0, "contributionType": "fixed", "contributionValue": 100.0,
            "startIn": 2020, "endIn": 2024
        });
        // 2024: 1000 x 1.1 + 100 = 1200; 2025: 1200 x 1.1 = 1320, no contribution
        let (from, balance) = estimate_balance(&account, &settings(), 2025).unwrap();
        assert_eq!(from, 2023);
        assert!((balance - 1320.0).abs() < 1e-6);
        // already on record
        assert_eq!(estimate_balance(&account, &settings(), 2023), None);
    }

    #[test]
    fn a_loan_is_estimated_forward_with_interest_and_payments() {
        let account = json!({
            "type": "loan", "table": { "2023": 12000.0 },
            "rate": 0.0, "paymentValue": 2400.0, "startOut": 2020, "endOut": 2030
        });
        let (_, balance) = estimate_balance(&account, &settings(), 2025).unwrap();
        assert!((balance - 7200.0).abs() < 1e-6);
    }

    #[test]
    fn rolling_one_account_into_another_moves_the_balance_and_closes_it() {
        let mut data = json!({
            "settings": settings(),
            "accounts": {
                "old": { "type": "retirement", "name": "Old 401K", "table": { "2017": 5000.0 } },
                "new": { "type": "retirement", "name": "IRA", "table": { "2025": 20000.0 } },
                "bank": { "type": "savings", "name": "Bank", "table": {} }
            }
        });
        assert_eq!(roll_into(&mut data, "old", "new"), Ok(5000.0));
        assert_eq!(data["accounts"]["new"]["table"]["2025"], json!(25000.0));
        assert_eq!(data["accounts"]["old"]["table"]["2025"], json!(0.0));
        // the history is kept
        assert_eq!(data["accounts"]["old"]["table"]["2017"], json!(5000.0));
        assert!(is_closed(&data["accounts"]["old"]));
        assert!(!is_closed(&data["accounts"]["new"]));
        // only into the same type
        assert!(roll_into(&mut data, "new", "bank").is_err());
    }

    #[test]
    fn a_rollover_uses_the_newest_balances_and_keeps_every_recorded_one() {
        // both accounts have a balance for the plan's first year, which is
        // what the plan runs from
        let mut data = json!({
            "settings": settings(),
            "accounts": {
                "old": { "type": "retirement", "name": "Old 401K",
                         "table": { "2025": 5000.0, "2026": 6000.0 } },
                "new": { "type": "retirement", "name": "IRA",
                         "table": { "2025": 20000.0, "2026": 21000.0 } }
            }
        });
        assert_eq!(data["settings"]["yearStart"], json!(2026));
        assert_eq!(roll_into(&mut data, "old", "new"), Ok(6000.0));
        let new = &data["accounts"]["new"]["table"];
        assert_eq!(new["2026"], json!(27000.0));
        assert_eq!(new["2025"], json!(20000.0));
        let old = &data["accounts"]["old"];
        assert_eq!(old["table"]["2025"], json!(5000.0));
        assert_eq!(old["table"]["2026"], json!(6000.0));
        assert_eq!(old["table"]["2027"], json!(0.0));
        assert!(is_closed(old));
        // still in the file
        assert_eq!(data["accounts"].as_object().unwrap().len(), 2);
    }
}
