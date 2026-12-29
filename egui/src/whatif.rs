//! Questions answered by running the plan again with something changed:
//! the claiming-age comparison, the goal-seek searches and named scenarios.
//!
//! Every function here works on a copy of the plan; the open plan is never
//! touched.

use accounts::YearlyTotals;
use serde_json::{Value, json};

use crate::analyze::run_analysis;
use crate::dashboard::Deflator;

/// The plan's results with a Social Security benefit claimed at one age
#[derive(Debug, Clone, PartialEq)]
pub struct ClaimRow {
    pub age: u32,
    /// The benefit's first full year, in today's dollars
    pub yearly_benefit: f64,
    /// Every benefit the household receives over the plan, in today's dollars
    pub lifetime_benefits: f64,
    /// Net worth at the end of the plan, in today's dollars
    pub end_net_worth: f64,
    /// Whether cash ever runs out
    pub funded: bool,
    /// The owner's age from which claiming at this age has paid more in
    /// total (today's dollars) than claiming at 62.  None for 62 itself and
    /// when the plan ends first.
    pub break_even_age: Option<u32>,
}

/// The birth year of the owner of account `uuid`
fn owner_year_born(data: &Value, uuid: &str) -> u32 {
    let settings = &data["settings"];
    let born = if data["accounts"][uuid]["owner"].as_str() == Some("spouse") {
        settings["spouse"]["yearBorn"]
            .as_u64()
            .or(settings["yearBorn"].as_u64())
    } else {
        settings["yearBorn"].as_u64()
    };
    born.unwrap_or_default() as u32
}

/// The plan with the Social Security account `uuid` claimed at `age`
fn claimed_at(data: &Value, uuid: &str, age: u32) -> Value {
    let mut plan = data.clone();
    let account = &mut plan["accounts"][uuid];
    account["claimAge"] = json!(age);
    if account["fullRetirementAge"].is_null() {
        account["fullRetirementAge"] = json!(67.0);
    }
    plan
}

/// Run the plan once for each claiming age from 62 to 70 on the Social
/// Security account `uuid`, leaving everything else as it is.
pub fn claiming_comparison(data: &Value, uuid: &str) -> Result<Vec<ClaimRow>, String> {
    if data["accounts"][uuid]["type"].as_str() != Some("ssa") {
        return Err(String::from("not a Social Security account"));
    }
    let deflator = Deflator::new(&data["settings"], true);
    let year_born = owner_year_born(data, uuid);
    let mut rows = Vec::new();
    // running totals of the household's benefits, year by year, per age
    let mut running: Vec<Vec<(u32, f64)>> = Vec::new();
    for age in 62..=70_u32 {
        let plan = claimed_at(data, uuid, age);
        let (plots, totals) = run_analysis(&plan)?;
        let mut sum = 0.0;
        running.push(
            totals
                .ssa_benefit
                .iter()
                .map(|(year, value)| {
                    sum += deflator.apply(year, value);
                    (year, sum)
                })
                .collect(),
        );
        let real_sum = |table: &accounts::Table| -> f64 {
            table
                .iter()
                .map(|(year, value)| deflator.apply(year, value))
                .sum()
        };
        // the first year can be a part year of spousal top-up or earnings
        // test; the largest real payment is the steady one
        let yearly_benefit = plots
            .get(uuid)
            .and_then(|sets| sets.first())
            .map(|set| {
                set.data
                    .iter()
                    .map(|point| deflator.apply(point.x, point.y))
                    .fold(0.0, f64::max)
            })
            .unwrap_or_default();
        let summary = totals.summary();
        rows.push(ClaimRow {
            age,
            yearly_benefit,
            lifetime_benefits: real_sum(&totals.ssa_benefit),
            end_net_worth: deflator.apply(summary.end_year, summary.end_net_worth),
            funded: summary.is_funded(),
            break_even_age: None,
        });
    }
    // against claiming at 62: the first year the later claim is ahead
    let (earliest, later) = running.split_at(1);
    for (row, totals) in rows.iter_mut().skip(1).zip(later) {
        row.break_even_age = totals
            .iter()
            .zip(&earliest[0])
            .find(|((_, own), (_, early))| *own > 0.0 && own >= early)
            .map(|((year, _), _)| year.saturating_sub(year_born));
    }
    Ok(rows)
}

/// The plan's end results for one pair of claiming ages
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClaimCell {
    /// Net worth at the end of the plan, in today's dollars
    pub end_net_worth: f64,
    pub funded: bool,
}

/// Every pair of claiming ages for a couple: `cells[a][b]` has the first
/// account claimed at 62 + a and the second at 62 + b
#[derive(Debug, Clone, PartialEq)]
pub struct ClaimGrid {
    pub first_name: String,
    pub second_name: String,
    pub second_uuid: String,
    pub cells: Vec<Vec<ClaimCell>>,
}

impl ClaimGrid {
    /// The pair of ages that leaves the most at the end, preferring pairs
    /// in which the money lasts
    pub fn best(&self) -> Option<(u32, u32)> {
        let mut best: Option<((u32, u32), ClaimCell)> = None;
        for (a, row) in self.cells.iter().enumerate() {
            for (b, cell) in row.iter().enumerate() {
                let better = best.is_none_or(|(_, held)| {
                    (cell.funded, cell.end_net_worth) > (held.funded, held.end_net_worth)
                });
                if better {
                    best = Some(((62 + a as u32, 62 + b as u32), *cell));
                }
            }
        }
        best.map(|(ages, _)| ages)
    }
}

/// Run the plan for every pair of claiming ages on two Social Security
/// accounts (81 runs), leaving everything else as it is
pub fn claiming_grid(data: &Value, first: &str, second: &str) -> Result<ClaimGrid, String> {
    for uuid in [first, second] {
        if data["accounts"][uuid]["type"].as_str() != Some("ssa") {
            return Err(String::from("not a Social Security account"));
        }
    }
    let deflator = Deflator::new(&data["settings"], true);
    let name = |uuid: &str| {
        data["accounts"][uuid]["name"]
            .as_str()
            .unwrap_or("Unnamed")
            .to_string()
    };
    let mut cells = Vec::new();
    for first_age in 62..=70_u32 {
        let with_first = claimed_at(data, first, first_age);
        let mut row = Vec::new();
        for second_age in 62..=70_u32 {
            let plan = claimed_at(&with_first, second, second_age);
            let summary = run_analysis(&plan)?.1.summary();
            row.push(ClaimCell {
                end_net_worth: deflator.apply(summary.end_year, summary.end_net_worth),
                funded: summary.is_funded(),
            });
        }
        cells.push(row);
    }
    Ok(ClaimGrid {
        first_name: name(first),
        second_name: name(second),
        second_uuid: second.to_string(),
        cells,
    })
}

/// The age, among rows, that leaves the most at the end of the plan
pub fn best_claim_age(rows: &[ClaimRow]) -> Option<u32> {
    rows.iter()
        .max_by(|a, b| a.end_net_worth.total_cmp(&b.end_net_worth))
        .map(|row| row.age)
}

fn funded(plan: &Value) -> bool {
    run_analysis(plan).is_ok_and(|(_, totals)| totals.summary().is_funded())
}

/// Multiply a numeric field of every account of the given types
fn scale_accounts(plan: &mut Value, types: &[&str], field: &str, factor: f64) {
    if let Some(accounts) = plan["accounts"].as_object_mut() {
        for account in accounts.values_mut() {
            let matches = account["type"]
                .as_str()
                .is_some_and(|type_key| types.contains(&type_key));
            if matches && let Some(value) = account[field].as_f64() {
                account[field] = json!(value * factor);
            }
        }
    }
}

/// The largest factor in `0..=limit` for which `works(factor)` holds, given
/// that it holds for small factors and fails for large ones
fn largest_working(limit: f64, works: impl Fn(f64) -> bool) -> f64 {
    if works(limit) {
        return limit;
    }
    let (mut low, mut high) = (0.0, limit);
    for _ in 0..30 {
        let middle = (low + high) / 2.0;
        if works(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// Total of every Expense account's yearly amount, as entered
pub fn yearly_spending(data: &Value) -> f64 {
    data["accounts"]
        .as_object()
        .map(|accounts| {
            accounts
                .values()
                .filter(|account| account["type"].as_str() == Some("expense"))
                .filter_map(|account| account["expenseValue"].as_f64())
                .sum()
        })
        .unwrap_or_default()
}

/// Total of every Savings and Retirement account's yearly contribution in
/// dollars (percent-of-income contributions are not dollars and are left out)
pub fn yearly_saving(data: &Value) -> f64 {
    data["accounts"]
        .as_object()
        .map(|accounts| {
            accounts
                .values()
                .filter(|account| {
                    matches!(account["type"].as_str(), Some("savings" | "retirement"))
                        && account["contributionType"].as_str() != Some("percent_of_income")
                })
                .filter_map(|account| account["contributionValue"].as_f64())
                .sum()
        })
        .unwrap_or_default()
}

/// How much every Expense account can be multiplied by with the plan still
/// funded: 1.10 means there is room to spend 10% more, 0.9 that spending
/// has to fall 10%.  None when the plan fails even with no spending at all.
pub fn spending_factor(data: &Value) -> Option<f64> {
    let works = |factor: f64| {
        let mut plan = data.clone();
        scale_accounts(&mut plan, &["expense"], "expenseValue", factor);
        funded(&plan)
    };
    if !works(0.0) {
        return None;
    }
    Some(largest_working(5.0, works))
}

/// The earliest retirement age (yours, from your age now up to 80) at which
/// the plan is funded.  None when no age in that range works.
pub fn earliest_retirement_age(data: &Value) -> Option<u32> {
    let settings = &data["settings"];
    let born = settings["yearBorn"].as_u64()? as u32;
    let start = settings["yearStart"].as_u64()? as u32;
    let die = settings["ageDie"].as_u64().unwrap_or(100) as u32;
    let now = start.saturating_sub(born);
    (now..=80.min(die)).find(|age| {
        let mut plan = data.clone();
        plan["settings"]["ageRetire"] = json!(age);
        funded(&plan)
    })
}

/// How much every Savings and Retirement contribution has to be multiplied
/// by for the plan to be funded: 1.25 means saving 25% more.  None when
/// even ten times the saving is not enough.
pub fn saving_factor(data: &Value) -> Option<f64> {
    let works_with = |factor: f64| {
        let mut plan = data.clone();
        scale_accounts(
            &mut plan,
            &["savings", "retirement"],
            "contributionValue",
            factor,
        );
        funded(&plan)
    };
    if !works_with(10.0) {
        return None;
    }
    // the smallest factor that works: search on what fails below it
    let fails_up_to = largest_working(10.0, |factor| !works_with(factor));
    Some(if works_with(0.0) { 0.0 } else { fails_up_to })
}

/// The answers to the three goal-seek questions, as sentences
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GoalAnswers {
    pub spending: String,
    pub retirement: String,
    pub saving: String,
}

pub fn goal_seek(data: &Value) -> GoalAnswers {
    let dollars = crate::widgets::fmt_dollars;
    let spending_now = yearly_spending(data);
    let spending = match spending_factor(data) {
        None => String::from("The plan runs out of cash even with no spending at all."),
        Some(_) if spending_now <= 0.0 => String::from("There are no Expense accounts to scale."),
        Some(factor) if factor >= 5.0 => format!(
            "Spending could be more than five times what is entered ({} a year in today's dollars) and the plan would still be funded.",
            dollars(spending_now)
        ),
        Some(factor) if factor >= 1.0 => format!(
            "You can spend up to {} a year in today's dollars, {:.0}% more than the {} entered, before cash runs out.",
            dollars(spending_now * factor),
            (factor - 1.0) * 100.0,
            dollars(spending_now)
        ),
        Some(factor) => format!(
            "Spending has to come down to {} a year in today's dollars, {:.0}% less than the {} entered, for the money to last.",
            dollars(spending_now * factor),
            (1.0 - factor) * 100.0,
            dollars(spending_now)
        ),
    };

    let planned = data["settings"]["ageRetire"].as_u64().unwrap_or(0) as u32;
    let retirement = match earliest_retirement_age(data) {
        Some(age) if age < planned => format!(
            "You could retire at {}, {} year{} earlier than the {} planned, and the plan would still be funded.",
            age,
            planned - age,
            if planned - age == 1 { "" } else { "s" },
            planned
        ),
        Some(age) if age == planned => format!(
            "{} is the earliest retirement age at which the plan is funded.",
            planned
        ),
        Some(age) => format!(
            "The plan is not funded retiring at {}. The earliest age that works is {}.",
            planned, age
        ),
        None => String::from("No retirement age up to 80 keeps the plan funded."),
    };

    let saving_now = yearly_saving(data);
    let saving = match saving_factor(data) {
        None => String::from("Even ten times the saving entered would not fund the plan."),
        Some(factor) if factor <= 0.0 => String::from(
            "The plan is funded without any of the contributions to Savings and Retirement accounts.",
        ),
        Some(factor) if factor <= 1.0 => format!(
            "The plan needs {:.0}% of the contributions entered: {} a year of the {} in dollar contributions.",
            factor * 100.0,
            dollars(saving_now * factor),
            dollars(saving_now)
        ),
        Some(factor) => format!(
            "Contributions to Savings and Retirement accounts have to rise {:.0}%, to {} a year from {}, for the plan to be funded.",
            (factor - 1.0) * 100.0,
            dollars(saving_now * factor),
            dollars(saving_now)
        ),
    };
    GoalAnswers {
        spending,
        retirement,
        saving,
    }
}

/// A scenario as it is first added
pub fn new_scenario(index: usize) -> Value {
    json!({
        "name": format!("Scenario {}", index + 1),
        "retireAge": null,
        "spouseRetireAge": null,
        "spendingPercent": 100.0,
        "returnShift": 0.0,
        "inflationShift": 0.0,
        "ssaCutPercent": 0.0,
        "marketDropPercent": 0.0,
        "marketDropYear": null
    })
}

/// The plan with a scenario's changes applied.  A scenario is a handful of
/// what-if knobs; anything it leaves alone stays as the plan has it.
pub fn apply_scenario(data: &Value, scenario: &Value) -> Value {
    let mut plan = data.clone();
    if let Some(age) = scenario["retireAge"].as_u64() {
        plan["settings"]["ageRetire"] = json!(age);
    }
    if let Some(age) = scenario["spouseRetireAge"].as_u64()
        && plan["settings"]["spouse"].is_object()
    {
        plan["settings"]["spouse"]["ageRetire"] = json!(age);
    }
    let spending = scenario["spendingPercent"].as_f64().unwrap_or(100.0);
    if (spending - 100.0).abs() > 1e-9 {
        scale_accounts(&mut plan, &["expense"], "expenseValue", spending / 100.0);
    }
    let inflation = scenario["inflationShift"].as_f64().unwrap_or(0.0);
    if inflation != 0.0
        && let Some(base) = plan["settings"]["inflationBase"].as_f64()
    {
        plan["settings"]["inflationBase"] = json!(base + inflation);
    }
    let shift = scenario["returnShift"].as_f64().unwrap_or(0.0);
    if shift != 0.0
        && let Some(accounts) = plan["accounts"].as_object_mut()
    {
        for account in accounts.values_mut() {
            // returns given as a number; one tied to inflation moves with it
            if let Some(value) = account["yearlyReturn"].as_f64() {
                account["yearlyReturn"] = json!((value + shift).max(-99.0));
            }
        }
    }
    let drop = scenario["marketDropPercent"].as_f64().unwrap_or(0.0);
    if drop > 0.0 {
        // with no year given: the year the first person retires, when a
        // fall does the most harm
        let year = scenario["marketDropYear"].as_u64().unwrap_or_else(|| {
            let settings = &plan["settings"];
            settings["yearBorn"].as_u64().unwrap_or(0) + settings["ageRetire"].as_u64().unwrap_or(0)
        });
        plan["settings"]["marketDrop"] = json!({ "year": year, "percent": drop.min(99.0) });
    }
    let cut = scenario["ssaCutPercent"].as_f64().unwrap_or(0.0);
    if cut > 0.0 {
        let ssa = &mut plan["settings"]["ssa"];
        ssa["benefitCutPercent"] = json!(cut.min(100.0));
        if ssa["benefitCutYear"].is_null() {
            ssa["benefitCutYear"] = json!(2034);
        }
    }
    plan
}

/// One scenario's results
pub struct ScenarioResult {
    pub name: String,
    pub totals: Result<YearlyTotals, String>,
    /// The scenario's own settings: its inflation takes inflation out of it
    pub settings: Value,
}

/// Run every scenario stored in the plan
pub fn run_scenarios(data: &Value) -> Vec<ScenarioResult> {
    data["scenarios"]
        .as_array()
        .map(|scenarios| {
            scenarios
                .iter()
                .enumerate()
                .map(|(index, scenario)| {
                    let plan = apply_scenario(data, scenario);
                    ScenarioResult {
                        name: scenario["name"]
                            .as_str()
                            .map(String::from)
                            .unwrap_or_else(|| format!("Scenario {}", index + 1)),
                        totals: run_analysis(&plan).map(|(_, totals)| totals),
                        settings: plan["settings"].clone(),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        serde_json::from_str(include_str!("../../examples/sample_plan.json")).unwrap()
    }

    /// A plan small enough to reason about: 100,000 in the bank earning
    /// nothing, 10,000 a year spent for 11 years (2025-2035), no income.
    fn spend_down(spending: f64) -> Value {
        json!({
            "settings": {
                "ageRetire": 60, "ageDie": 70, "yearBorn": 1965, "yearStart": 2025,
                "inflationBase": 0.0, "taxIncome": 0.0, "taxCapitalGains": 0.0,
                "retirementCostOfLiving": 100.0,
                "ssa": {
                    "breakpoints": { "low": 25000.0, "high": 34000.0 },
                    "taxableIncomePercentage": { "low": 50.0, "high": 85.0 }
                },
                "cash": { "coverShortfalls": true }
            },
            "accounts": {
                "bank": {
                    "type": "savings", "name": "Bank", "table": { "2024": 110000.0 },
                    "startIn": 2024, "endIn": 2024, "startOut": 2025, "endOut": 2035,
                    "contributionValue": 0.0, "contributionType": "fixed",
                    "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
                    "taxStatus": "contribute_taxed_earnings_untaxed_when_used", "notes": null
                },
                "living": {
                    "type": "expense", "name": "Living", "table": {},
                    "startOut": 2025, "endOut": 2035, "expenseType": "fixed",
                    "expenseValue": spending, "isHealthcare": false,
                    "scalesWithCol": false, "notes": null
                }
            }
        })
    }

    #[test]
    fn spending_factor_finds_what_the_money_supports() {
        // 110,000 over 11 years supports exactly 10,000 a year
        let factor = spending_factor(&spend_down(8000.0)).unwrap();
        assert!((factor - 1.25).abs() < 1e-4, "{factor}");
        let factor = spending_factor(&spend_down(20000.0)).unwrap();
        assert!((factor - 0.5).abs() < 1e-4, "{factor}");
        assert!((yearly_spending(&spend_down(8000.0)) - 8000.0).abs() < 1e-9);
        let answers = goal_seek(&spend_down(20000.0));
        assert!(
            answers.spending.contains("50% less"),
            "{}",
            answers.spending
        );
    }

    #[test]
    fn scenarios_change_a_copy_of_the_plan() {
        let plan = spend_down(10000.0);
        let scenario = json!({
            "name": "Spend more", "retireAge": 62, "spendingPercent": 120.0,
            "returnShift": 1.5, "inflationShift": 1.0, "ssaCutPercent": 0.0
        });
        let changed = apply_scenario(&plan, &scenario);
        assert_eq!(changed["settings"]["ageRetire"], json!(62));
        assert_eq!(changed["settings"]["inflationBase"], json!(1.0));
        assert_eq!(
            changed["accounts"]["living"]["expenseValue"],
            json!(12000.0)
        );
        assert_eq!(changed["accounts"]["bank"]["yearlyReturn"], json!(1.5));
        // the plan itself is as it was
        assert_eq!(plan["accounts"]["living"]["expenseValue"], json!(10000.0));

        let mut with_scenarios = plan.clone();
        with_scenarios["scenarios"] = json!([
            { "name": "Lean", "spendingPercent": 50.0 },
            { "name": "Lavish", "spendingPercent": 200.0 }
        ]);
        let results = run_scenarios(&with_scenarios);
        assert_eq!(results.len(), 2);
        assert!(results[0].totals.as_ref().unwrap().summary().is_funded());
        assert!(!results[1].totals.as_ref().unwrap().summary().is_funded());
        // a plan with scenarios still loads in the engine
        assert!(run_analysis(&with_scenarios).is_ok());
    }

    #[test]
    fn claiming_later_pays_more_each_year() {
        let plan = sample();
        let uuid = "c3c3c3c3-c3c3-c3c3-c3c3-c3c3c3c3c3c3";
        let rows = claiming_comparison(&plan, uuid).unwrap();
        assert_eq!(rows.len(), 9);
        assert_eq!((rows[0].age, rows[8].age), (62, 70));
        assert!(
            rows.windows(2)
                .all(|pair| pair[1].yearly_benefit > pair[0].yearly_benefit)
        );
        assert!(best_claim_age(&rows).is_some());
        assert!(claiming_comparison(&plan, "nope").is_err());
        // waiting takes years to catch up with claiming at 62, and the
        // longer the wait the later that is
        assert_eq!(rows[0].break_even_age, None);
        let ages: Vec<u32> = rows[1..]
            .iter()
            .filter_map(|row| row.break_even_age)
            .collect();
        assert_eq!(ages.len(), 8);
        assert!(ages[0] > 63 && ages.windows(2).all(|pair| pair[1] >= pair[0]));
    }

    #[test]
    fn a_couple_can_compare_every_pair_of_claiming_ages() {
        let plan = sample();
        let (alex, jordan) = (
            "c3c3c3c3-c3c3-c3c3-c3c3-c3c3c3c3c3c3",
            "c5c5c5c5-c5c5-c5c5-c5c5-c5c5c5c5c5c5",
        );
        let grid = claiming_grid(&plan, alex, jordan).unwrap();
        assert_eq!(grid.cells.len(), 9);
        assert!(grid.cells.iter().all(|row| row.len() == 9));
        let (first, second) = grid.best().unwrap();
        let best = grid.cells[(first - 62) as usize][(second - 62) as usize];
        assert!(
            grid.cells
                .iter()
                .flatten()
                .all(|cell| !cell.funded || cell.end_net_worth <= best.end_net_worth)
        );
        // the cell for the ages in a one-person comparison agrees with it
        let rows = claiming_comparison(&plan, alex).unwrap();
        let jordan_age = plan["accounts"][jordan]["claimAge"].as_u64().unwrap() as usize;
        assert!(
            (grid.cells[3][jordan_age - 62].end_net_worth - rows[3].end_net_worth).abs() < 0.01
        );
        assert!(claiming_grid(&plan, alex, "nope").is_err());
    }

    #[test]
    fn a_market_drop_scenario_falls_in_the_retirement_year_unless_told() {
        let plan = sample();
        let dropped = apply_scenario(&plan, &json!({ "marketDropPercent": 40.0 }));
        // Alex, born 1985, retires at 65
        assert_eq!(
            dropped["settings"]["marketDrop"],
            json!({ "year": 2050, "percent": 40.0 })
        );
        let chosen = apply_scenario(
            &plan,
            &json!({ "marketDropPercent": 40.0, "marketDropYear": 2030 }),
        );
        assert_eq!(chosen["settings"]["marketDrop"]["year"], json!(2030));
        let end = |plan: &Value| run_analysis(plan).unwrap().1.summary().end_net_worth;
        assert!(end(&dropped) < end(&plan));
        // no drop: nothing is written
        let none = apply_scenario(&plan, &json!({ "marketDropPercent": 0.0 }));
        assert!(
            none["settings"]
                .get("marketDrop")
                .is_none_or(Value::is_null)
        );
    }

    #[test]
    fn goal_seek_answers_every_question_for_the_sample_plan() {
        let answers = goal_seek(&sample());
        assert!(!answers.spending.is_empty());
        assert!(!answers.retirement.is_empty());
        assert!(!answers.saving.is_empty());
    }
}
