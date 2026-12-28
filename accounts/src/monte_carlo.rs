//! Variable-return (Monte Carlo) analysis: run the plan many times with
//! randomised yearly investment returns and report how often the money lasts.

use serde::Serialize;

use crate::inputs::MonteCarloMode;
use crate::{Error, SimAccount, UserData, figures, runner};

/// The spread of outcomes across the randomised runs
#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct MonteCarloResult {
    /// Number of runs
    pub trials: u32,
    /// Share of runs (0..=1) in which cash plus savings never fell below zero
    pub success_rate: f64,
    /// The simulated years
    pub years: Vec<u32>,
    /// Cash plus savings each year: the level 10% of runs fell below
    pub p10: Vec<f64>,
    /// Cash plus savings each year: the median run
    pub p50: Vec<f64>,
    /// Cash plus savings each year: the level 10% of runs rose above
    pub p90: Vec<f64>,
}

/// Small deterministic generator (xorshift64*), so a given seed always
/// produces the same analysis on every platform
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // the state must never be zero
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Uniform in (0, 1]
    fn uniform(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 1.0) / (1u64 << 53) as f64
    }
    /// Standard normal (Box–Muller)
    fn normal(&mut self) -> f64 {
        let radius = (-2.0 * self.uniform().ln()).sqrt();
        radius * (std::f64::consts::TAU * self.uniform()).cos()
    }
}

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    sorted[index]
}

/// Run the plan `settings.monte_carlo.trials` times.  Each run draws one
/// market shock per year, shared by every investment account (they rise and
/// fall together), scaled by each account's expected return — see
/// `Settings::investment_return`.
///
/// In history mode there is one run for each year of market history on
/// file: the run starts at that year and follows the years after it (going
/// round to the start when it reaches the end).  Each year's return is
/// turned into a shock by how far it was from the average of the history,
/// so an account still earns its own expected return on average.
pub fn run_monte_carlo(data: &UserData<SimAccount>, seed: u64) -> Result<MonteCarloResult, Error> {
    let history = (data.settings.monte_carlo.mode == MonteCarloMode::History).then(history_shocks);
    let trials = match &history {
        Some(history) => history.len() as u32,
        None => data.settings.monte_carlo.trials.clamp(1, 10_000),
    };
    let years: Vec<u32> = (data.settings.year_start()..=data.settings.year_end()).collect();
    let mut rng = Rng::new(seed);
    let mut by_year: Vec<Vec<f64>> = vec![Vec::with_capacity(trials as usize); years.len()];
    let mut successes = 0_u32;

    for trial_index in 0..trials as usize {
        let mut trial = data.clone();
        trial.settings.return_shocks = match &history {
            Some(history) => years
                .iter()
                .enumerate()
                .map(|(offset, year)| (*year, history[(trial_index + offset) % history.len()]))
                .collect(),
            None => years.iter().map(|year| (*year, rng.normal())).collect(),
        };
        // quiet: the plan-level warnings were already reported by the
        // ordinary projection and must not repeat for every trial
        let (_, totals) = runner::run_with(trial, true)?;
        let mut funded = true;
        for (index, year) in years.iter().enumerate() {
            let liquid = totals.net.get(*year).unwrap_or_default()
                + totals.saving.get(*year).unwrap_or_default();
            // the same test Plan Health applies: cash never goes negative
            funded &= totals.net.get(*year).unwrap_or_default() >= -0.5;
            by_year[index].push(liquid);
        }
        successes += funded as u32;
    }

    let mut result = MonteCarloResult {
        trials,
        success_rate: successes as f64 / trials as f64,
        years,
        ..Default::default()
    };
    for values in by_year.iter_mut() {
        values.sort_by(f64::total_cmp);
        result.p10.push(percentile(values, 0.10));
        result.p50.push(percentile(values, 0.50));
        result.p90.push(percentile(values, 0.90));
    }
    Ok(result)
}

/// Market history as shocks: each year's return as a number of standard
/// deviations from the average of all of them
fn history_shocks() -> Vec<f64> {
    let returns = figures::MARKET_HISTORY;
    let count = returns.len() as f64;
    let mean = returns.iter().sum::<f64>() / count;
    let deviation = (returns.iter().map(|r| (r - mean) * (r - mean)).sum::<f64>() / count).sqrt();
    returns.iter().map(|r| (r - mean) / deviation).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_replay_runs_once_from_each_year_on_file() {
        let shocks = history_shocks();
        let mean = shocks.iter().sum::<f64>() / shocks.len() as f64;
        assert!(mean.abs() < 1e-9);
        // 2008 was far below average, 1995 far above
        assert!(shocks[2008 - 1970] < -2.0);
        assert!(shocks[1995 - 1970] > 1.0);

        let mut data = plan(6.0, 30000.0);
        data.settings.monte_carlo.mode = MonteCarloMode::History;
        let result = run_monte_carlo(&data, 1).unwrap();
        assert_eq!(result.trials as usize, figures::MARKET_HISTORY.len());
        // no randomness: the seed does not matter
        assert_eq!(result, run_monte_carlo(&data, 2).unwrap());
        assert!(result.p10.last() < result.p90.last());
    }

    #[test]
    fn normal_draws_are_standard() {
        let mut rng = Rng::new(42);
        let draws: Vec<f64> = (0..20_000).map(|_| rng.normal()).collect();
        let mean = draws.iter().sum::<f64>() / draws.len() as f64;
        let variance = draws.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / draws.len() as f64;
        assert!(mean.abs() < 0.03, "mean {mean}");
        assert!((variance - 1.0).abs() < 0.05, "variance {variance}");
    }

    fn plan(yearly_return: f64, spending: f64) -> UserData<SimAccount> {
        let json = format!(
            r#"{{
            "settings": {{
                "ageRetire": 40, "ageDie": 60, "yearBorn": 1980, "yearStart": 2020,
                "inflationBase": 0.0, "taxIncome": 0.0, "taxCapitalGains": 0.0,
                "retirementCostOfLiving": 100.0,
                "ssa": {{
                    "breakpoints": {{ "low": 30000, "high": 40000 }},
                    "taxableIncomePercentage": {{ "low": 50, "high": 85 }}
                }},
                "cash": {{ "coverShortfalls": true }},
                "monteCarlo": {{ "trials": 200, "volatilityRatio": 2.0 }}
            }},
            "accounts": {{
                "sav": {{
                    "type": "savings", "name": "sav", "table": {{ "2019": 1000000 }},
                    "contributions": null, "earnings": null, "withdrawals": null,
                    "startIn": 2019, "endIn": 2019, "startOut": 2041, "endOut": 2041,
                    "contributionValue": 0.0, "contributionType": "fixed",
                    "yearlyReturn": {yearly_return}, "withdrawalType": "other",
                    "withdrawalValue": 0.0,
                    "taxStatus": "contribute_taxed_earnings_untaxed_when_used", "notes": null
                }},
                "spend": {{
                    "type": "expense", "name": "spend", "table": {{}},
                    "startOut": 2020, "endOut": 2040,
                    "expenseType": "fixed", "expenseValue": {spending},
                    "isHealthcare": false, "notes": null
                }}
            }}
        }}"#
        );
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn same_seed_gives_the_same_answer() {
        let data = plan(6.0, 60_000.0);
        let first = run_monte_carlo(&data, 7).unwrap();
        let second = run_monte_carlo(&data, 7).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.trials, 200);
        assert_eq!(first.years.len(), 21);
        assert_eq!(first.p50.len(), 21);
    }

    #[test]
    fn bands_are_ordered_and_spread_out() {
        let result = run_monte_carlo(&plan(6.0, 60_000.0), 1).unwrap();
        for index in 0..result.years.len() {
            assert!(result.p10[index] <= result.p50[index]);
            assert!(result.p50[index] <= result.p90[index]);
        }
        let last = result.years.len() - 1;
        assert!(result.p90[last] - result.p10[last] > 100_000.0);
    }

    #[test]
    fn success_rate_follows_how_demanding_the_plan_is() {
        // 21 years of 20k from a million is safe in any market; 21 years of
        // 90k needs more than the money available in most.
        let easy = run_monte_carlo(&plan(6.0, 20_000.0), 3).unwrap();
        let hard = run_monte_carlo(&plan(6.0, 90_000.0), 3).unwrap();
        assert!(easy.success_rate > 0.99, "easy {}", easy.success_rate);
        assert!(hard.success_rate < easy.success_rate);
        assert!(hard.success_rate < 0.6, "hard {}", hard.success_rate);
    }

    #[test]
    fn without_volatility_every_trial_matches_the_projection() {
        let mut data = plan(6.0, 60_000.0);
        data.settings.monte_carlo.volatility_ratio = 0.0;
        let result = run_monte_carlo(&data, 9).unwrap();
        let (_, totals) = crate::run(data).unwrap();
        let last = *result.years.last().unwrap();
        let expected = totals.net.get(last).unwrap() + totals.saving.get(last).unwrap();
        assert!((result.p10.last().unwrap() - expected).abs() < 1e-6);
        assert!((result.p90.last().unwrap() - expected).abs() < 1e-6);
    }
}
