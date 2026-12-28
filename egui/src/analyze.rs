use accounts::{AnalysisOutput, MonteCarloResult, SimAccount, SsaEstimate, UserData};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;

pub fn run_analysis(data: &Value) -> Result<AnalysisOutput, String> {
    // Deserialize by reference — no deep clone of the whole data blob per run
    let user_data =
        UserData::<SimAccount>::deserialize(data).map_err(|e| format!("Parse error: {}", e))?;
    accounts::run(user_data).map_err(|e| e.to_string())
}

/// Seed for the variable-return analysis.  Fixed, so running it twice on the
/// same plan gives the same answer and a change in the result always comes
/// from a change in the plan.
const MONTE_CARLO_SEED: u64 = 20_250_101;

pub fn run_monte_carlo(data: &Value) -> Result<MonteCarloResult, String> {
    let user_data =
        UserData::<SimAccount>::deserialize(data).map_err(|e| format!("Parse error: {}", e))?;
    accounts::run_monte_carlo(&user_data, MONTE_CARLO_SEED).map_err(|e| e.to_string())
}

/// The benefit each Social Security account works out from earnings, by
/// account uuid.  Empty when the plan cannot be read: the analysis reports
/// that error.
pub fn ssa_estimates(data: &Value) -> HashMap<String, SsaEstimate> {
    UserData::<SimAccount>::deserialize(data)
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
    fn the_sample_plan_estimates_both_benefits() {
        let estimates = ssa_estimates(&sample());
        assert_eq!(estimates.len(), 2);
        assert!(estimates.values().all(|e| e.annual_benefit_today > 0.0));
    }
}
