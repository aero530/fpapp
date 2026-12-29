use accounts::{AnalysisOutput, MonteCarloResult, SimAccount, SsaEstimate, UserData};
use serde::Deserialize;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;

/// Clear every reference the other accounts and the cash rules hold to the
/// account `uuid`: it is being deleted, or left out of a run
pub fn detach_account(data: &mut Value, uuid: &str) {
    if let Some(accounts) = data.get_mut("accounts").and_then(Value::as_object_mut) {
        for (_, account) in accounts.iter_mut() {
            if account["incomeLink"].as_str() == Some(uuid) {
                account["incomeLink"] = Value::Null;
            }
            if account["spouseLink"].as_str() == Some(uuid) {
                account["spouseLink"] = Value::Null;
            }
            // a Social Security estimate no longer counts it.
            // (`get_mut`, not indexing: indexing a missing key on a mutable
            // value would insert a null.)
            if let Some(counted) = account
                .get_mut("earningsAccounts")
                .and_then(Value::as_array_mut)
            {
                counted.retain(|counted| counted.as_str() != Some(uuid));
            }
            // a conversion into it has nowhere to go
            if account["conversion"]["to"].as_str() == Some(uuid) {
                account["conversion"] = Value::Null;
            }
        }
    }
    // the cash rules may name it too
    if let Some(cash) = data
        .get_mut("settings")
        .and_then(|settings| settings.get_mut("cash"))
        .filter(|cash| cash.is_object())
    {
        if cash["sweepTo"].as_str() == Some(uuid) {
            cash["sweepTo"] = Value::Null;
        }
        if let Some(order) = cash.get_mut("shortfallOrder").and_then(Value::as_array_mut) {
            order.retain(|id| id.as_str() != Some(uuid));
        }
    }
}

/// The plan as the engine should run it: accounts marked closed are taken
/// out, along with anything that points at them.  They stay in the file for
/// their history.  Borrowed as it is when nothing is closed.
pub fn active_plan(data: &Value) -> Cow<'_, Value> {
    let closed: Vec<String> = data["accounts"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, account)| crate::upkeep::is_closed(account))
        .map(|(uuid, _)| uuid.clone())
        .collect();
    if closed.is_empty() {
        return Cow::Borrowed(data);
    }
    let mut plan = data.clone();
    for uuid in &closed {
        if let Some(accounts) = plan.get_mut("accounts").and_then(Value::as_object_mut) {
            accounts.remove(uuid);
        }
        detach_account(&mut plan, uuid);
    }
    Cow::Owned(plan)
}

/// Read the plan the engine should run
fn user_data(data: &Value) -> Result<UserData<SimAccount>, String> {
    // Deserialize by reference — no deep clone of the whole data blob per
    // run, unless closed accounts have to be taken out first
    UserData::<SimAccount>::deserialize(active_plan(data).as_ref())
        .map_err(|e| format!("Parse error: {}", e))
}

pub fn run_analysis(data: &Value) -> Result<AnalysisOutput, String> {
    accounts::run(user_data(data)?).map_err(|e| e.to_string())
}

/// Seed for the variable-return analysis.  Fixed, so running it twice on the
/// same plan gives the same answer and a change in the result always comes
/// from a change in the plan.
const MONTE_CARLO_SEED: u64 = 20_250_101;

pub fn run_monte_carlo(data: &Value) -> Result<MonteCarloResult, String> {
    accounts::run_monte_carlo(&user_data(data)?, MONTE_CARLO_SEED).map_err(|e| e.to_string())
}

/// The benefit each Social Security account works out from earnings, by
/// account uuid.  Empty when the plan cannot be read: the analysis reports
/// that error.
pub fn ssa_estimates(data: &Value) -> HashMap<String, SsaEstimate> {
    user_data(data)
        .ok()
        .and_then(|user_data| accounts::ssa_estimates(&user_data).ok())
        .unwrap_or_default()
}

/// The plan as it should be written to a file: everything the user entered,
/// plus every setting the engine knows that the plan leaves at its default.
/// A saved file then shows all the options there are, including ones added
/// since the plan was first written.  A plan the engine cannot read is
/// returned unchanged.
pub fn with_defaults(data: &Value) -> Value {
    let complete = UserData::<SimAccount>::deserialize(data)
        .ok()
        .and_then(|user_data| serde_json::to_value(&user_data).ok());
    let mut data = data.clone();
    if let Some(complete) = complete {
        fill_missing(&mut data, &complete);
    }
    data
}

/// Copy into `target` the object fields `complete` has that it lacks.
/// Nothing already present is changed.
fn fill_missing(target: &mut Value, complete: &Value) {
    let (Some(target), Some(complete)) = (target.as_object_mut(), complete.as_object()) else {
        return;
    };
    for (key, value) in complete {
        match target.get_mut(key) {
            Some(existing) => fill_missing(existing, value),
            None => {
                target.insert(key.clone(), value.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        serde_json::from_str(include_str!("../../examples/sample_plan.json")).unwrap()
    }

    #[test]
    fn saving_adds_missing_fields_and_changes_nothing_else() {
        let mut plan = sample();
        // an older file: no wage growth, and an income with no owner
        plan["settings"]["ssa"]
            .as_object_mut()
            .unwrap()
            .remove("wageGrowth");
        let income = plan["accounts"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, account)| account["type"] == "income")
            .map(|(uuid, _)| uuid.clone())
            .unwrap();
        plan["accounts"][&income]
            .as_object_mut()
            .unwrap()
            .remove("owner");
        plan["accounts"][&income]["base"] = json!(123456.0);

        let saved = with_defaults(&plan);
        assert_eq!(saved["settings"]["ssa"]["wageGrowth"], json!(1.0));
        assert_eq!(saved["accounts"][&income]["owner"], json!("self"));
        assert_eq!(saved["accounts"][&income]["base"], json!(123456.0));
        assert_eq!(saved["accounts"][&income]["type"], json!("income"));

        // everything that was there is still there, unchanged
        fn contains(saved: &Value, original: &Value) -> bool {
            match (saved, original) {
                (Value::Object(saved), Value::Object(original)) => original
                    .iter()
                    .all(|(key, value)| saved.get(key).is_some_and(|s| contains(s, value))),
                _ => saved == original,
            }
        }
        assert!(contains(&saved, &plan));
    }

    #[test]
    fn the_sample_plan_already_has_every_field() {
        let plan = sample();
        assert_eq!(with_defaults(&plan), plan);
    }

    #[test]
    fn a_plan_that_does_not_parse_is_saved_as_it_is() {
        let plan = json!({"settings": {"yearStart": "soon"}, "accounts": {}});
        assert_eq!(with_defaults(&plan), plan);
    }

    #[test]
    fn an_estimate_counts_only_the_income_accounts_chosen() {
        const ALEX_SSA: &str = "c3c3c3c3-c3c3-c3c3-c3c3-c3c3c3c3c3c3";
        const JORDAN_SSA: &str = "c5c5c5c5-c5c5-c5c5-c5c5-c5c5c5c5c5c5";
        const ALEX_PAY: &str = "a1a1a1a1-a1a1-a1a1-a1a1-a1a1a1a1a1a1";
        const JORDAN_PAY: &str = "b2b2b2b2-b2b2-b2b2-b2b2-b2b2b2b2b2b2";
        let automatic = ssa_estimates(&sample());

        // naming the owner's own account changes nothing
        let mut plan = sample();
        plan["accounts"][ALEX_SSA]["earningsAccounts"] = json!([ALEX_PAY]);
        assert_eq!(ssa_estimates(&plan)[ALEX_SSA], automatic[ALEX_SSA]);

        // both salaries: more counted, so a larger benefit; Jordan's own
        // estimate is untouched
        plan["accounts"][ALEX_SSA]["earningsAccounts"] = json!([ALEX_PAY, JORDAN_PAY]);
        let both = ssa_estimates(&plan);
        assert!(both[ALEX_SSA].annual_benefit_today > automatic[ALEX_SSA].annual_benefit_today);
        assert_eq!(both[JORDAN_SSA], automatic[JORDAN_SSA]);

        // none: only the two years on the earnings record are left
        plan["accounts"][ALEX_SSA]["earningsAccounts"] = json!([]);
        let none = ssa_estimates(&plan);
        assert_eq!(none[ALEX_SSA].plan_years, 0);
        assert_eq!(none[ALEX_SSA].recorded_years, 2);

        // an account that is not an income account is an error, not a guess
        plan["accounts"][ALEX_SSA]["earningsAccounts"] = json!([JORDAN_SSA]);
        assert!(
            run_analysis(&plan)
                .unwrap_err()
                .contains("not an income account")
        );
    }

    #[test]
    fn the_sample_plan_estimates_both_benefits() {
        let estimates = ssa_estimates(&sample());
        assert_eq!(estimates.len(), 2);
        assert!(estimates.values().all(|e| e.annual_benefit_today > 0.0));
    }

    #[test]
    fn a_closed_account_is_left_out_of_the_run_but_kept_in_the_file() {
        let mut plan = sample();
        let before = run_analysis(&plan).unwrap().1.summary().end_savings;
        let (uuid, _) = plan["accounts"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, account)| account["type"] == "retirement")
            .map(|(uuid, account)| (uuid.clone(), account.clone()))
            .unwrap();
        plan["accounts"][&uuid]["closed"] = json!(true);
        // anything pointing at it is dropped for the run, not in the plan
        plan["settings"]["cash"]["shortfallOrder"] = json!([uuid]);

        let (plots, totals) = run_analysis(&plan).unwrap();
        assert!(!plots.contains_key(&uuid));
        assert!(totals.summary().end_savings < before);
        assert_eq!(plan["settings"]["cash"]["shortfallOrder"], json!([uuid]));
        // saving keeps the account and the flag
        assert_eq!(
            with_defaults(&plan)["accounts"][&uuid]["closed"],
            json!(true)
        );
        // with nothing closed the plan is not copied
        assert!(matches!(active_plan(&sample()), Cow::Borrowed(_)));
    }
}
