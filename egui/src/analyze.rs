use accounts::{AnalysisOutput, MonteCarloResult, SimAccount, UserData};
use serde::Deserialize;
use serde_json::Value;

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
