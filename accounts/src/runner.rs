use crate::inputs::{Owner, ShortfallStrategy, TaxStatus};
use crate::simulation::YearlyImpact;
use crate::{
    Account, AccountType, Dates, Error, PlotDataSet, SimAccount, SsaEstimate, UserData,
    YearlyTotals, figures, ssa_estimate,
};
use std::collections::{BTreeMap, HashMap};

/// Per-account plot series keyed by account uuid, plus the aggregate totals
pub type AnalysisOutput = (HashMap<String, Vec<PlotDataSet>>, YearlyTotals);

pub fn run(data: UserData<SimAccount>) -> Result<AnalysisOutput, Error> {
    run_with(data, false)
}

/// Run the projection.  `quiet` drops the warnings (used by the Monte Carlo
/// analysis, which would otherwise repeat them for every trial).
pub(crate) fn run_with(
    mut data: UserData<SimAccount>,
    quiet: bool,
) -> Result<AnalysisOutput, Error> {
    let account_order = prepare(&mut data, quiet)?;

    // Inclusive range: year_end() is the user's final year of life, not a past-the-end sentinel
    let years: Vec<u32> = (data.settings.year_start()..=data.settings.year_end()).collect();
    let mut yearly_totals = YearlyTotals::new();

    // Resolve link ids once instead of cloning them for every account-year
    let link_ids: HashMap<String, Option<String>> = account_order
        .iter()
        .map(|uuid| (uuid.clone(), data.accounts[uuid].link_id()))
        .collect();

    // Accounts whose withdrawals cover the year's cash shortfall run after
    // everything else, so the shortfall they share is known by then
    let (shortfall_order, main_order): (Vec<String>, Vec<String>) = account_order
        .iter()
        .cloned()
        .partition(|uuid| data.accounts[uuid].uses_shortfall_withdrawal());

    let cash = data.settings.cash.clone();
    validate_cash_settings(&data)?;
    validate_transfers(&data)?;
    let cover_order = shortfall_cover_order(&data, &account_order);
    // Money accounts set aside for other accounts during the year
    let mut transfers: Vec<(String, f64)> = Vec::new();

    for year in years {
        yearly_totals.add_year(year, true)?;
        if year == data.settings.year_start() {
            yearly_totals.add_starting_cash(year, cash.starting);
        }

        // Health insurance premiums the plan charges itself.  They go in
        // before the accounts run so an HSA can pay them.
        let surcharge_income = year.checked_sub(2).and_then(|earlier| {
            Some(
                yearly_totals.income_taxable.get(earlier)?.max(0_f64)
                    + yearly_totals.capital_gains.get(earlier)?.max(0_f64),
            )
        });
        let premiums = data.settings.healthcare_premiums(year, surcharge_income);
        if premiums > 0_f64 {
            yearly_totals.update(
                year,
                YearlyImpact {
                    healthcare_expense: premiums,
                    ..Default::default()
                },
            );
        }

        for uuid in main_order.iter() {
            simulate_account(
                &mut data,
                &link_ids,
                uuid,
                year,
                &mut yearly_totals,
                &mut transfers,
            )?;
        }

        // Social Security and Medicare tax on each person's wages
        if data.settings.payroll_tax {
            let growth = data.settings.wage_growth();
            let maximum = ssa_estimate::taxable_maximum(year, growth);
            let mut tax = 0_f64;
            let mut household_wages = 0_f64;
            for owner in [Owner::Primary, Owner::Spouse] {
                let wages: f64 = account_order
                    .iter()
                    .map(|uuid| &data.accounts[uuid])
                    .filter(|account| {
                        account.type_id() == AccountType::Income && account.owner() == owner
                    })
                    .filter_map(|account| account.earnings_in(year, &data.settings))
                    .sum();
                tax += figures::payroll_tax(wages, maximum);
                household_wages += wages.max(0_f64);
            }
            tax += data.settings.additional_medicare_tax(year, household_wages);
            yearly_totals.set_payroll_tax(year, tax);
        }

        if !shortfall_order.is_empty() {
            let pool: f64 = shortfall_order
                .iter()
                .filter_map(|uuid| data.accounts[uuid].shortfall_pool_balance(year))
                .sum();
            yearly_totals.snapshot_shortfall(year, &data.settings, pool);
            for uuid in shortfall_order.iter() {
                simulate_account(
                    &mut data,
                    &link_ids,
                    uuid,
                    year,
                    &mut yearly_totals,
                    &mut transfers,
                )?;
            }
        }

        // Year-end settlement.  Social Security is taxed once for the whole
        // household, now that all other taxable income is known.
        yearly_totals.settle_ssa_tax(year, &data.settings);
        yearly_totals.deposit_income_in_net(year);
        yearly_totals.pay_income_tax_from_net(year, &data.settings);
        yearly_totals.pay_expenses_from_net(year);
        yearly_totals.pay_healthcare_expenses_from_net(year);
        yearly_totals.pay_education_expenses_from_net(year);

        // Deliver transfers between accounts (Roth conversions)
        for (target, amount) in transfers.drain(..) {
            data.accounts
                .get_mut(&target)
                .ok_or_else(|| Error::internal("transfer target missing"))?
                .deposit(year, amount)
                .map_err(|e| e.with_context("account transfer"))?;
        }

        // Cover a cash shortfall from savings, in the configured order,
        // bringing cash back up to the buffer
        if cash.cover_shortfalls {
            if cash.shortfall_strategy == ShortfallStrategy::Proportional {
                // every account gives its share of the gap by balance; what
                // that leaves (tax on the withdrawals, an account that ran
                // dry) is picked up in order below
                let gap = cash.buffer - yearly_totals.net.get(year).unwrap_or_default();
                let balances: Vec<f64> = cover_order
                    .iter()
                    .map(|uuid| data.accounts[uuid].get_value(year).unwrap_or_default())
                    .collect();
                let total: f64 = balances.iter().sum();
                if gap > 0.005 && total > 0_f64 {
                    for (uuid, balance) in cover_order.iter().zip(balances) {
                        draw_for_shortfall(
                            &mut data,
                            &mut yearly_totals,
                            uuid,
                            year,
                            gap * balance / total,
                        );
                    }
                }
            }
            for uuid in cover_order.iter() {
                // an account whose gains are taxed leaves a little tax
                // behind each time, so it is asked again until the gap closes
                for _ in 0..12 {
                    let need = cash.buffer - yearly_totals.net.get(year).unwrap_or_default();
                    if need <= 0.005
                        || draw_for_shortfall(&mut data, &mut yearly_totals, uuid, year, need)
                            <= 0_f64
                    {
                        break;
                    }
                }
                if cash.buffer - yearly_totals.net.get(year).unwrap_or_default() <= 0.005 {
                    break;
                }
            }
        }

        // Sweep cash above the buffer into the chosen savings account
        if let Some(target) = &cash.sweep_to {
            let surplus = yearly_totals.net.get(year).unwrap_or_default() - cash.buffer;
            if surplus > 0.005 {
                let account = data.accounts.get_mut(target).unwrap();
                account
                    .deposit(year, surplus)
                    .map_err(|e| e.with_context("cash sweep"))?;
                yearly_totals.sweep_from_net(year, surplus);
            }
        }

        // The savings and hsa totals are the sum of the relevant account
        // balances.  Recomputing them from balances (rather than accumulating
        // per-account deltas) keeps them exact when historical table entries
        // override computed balances mid-simulation.  College accounts are
        // deliberately excluded from the savings pool: their balances are
        // earmarked for education, not retirement cost of living.
        let mut saving_total = 0_f64;
        let mut hsa_total = 0_f64;
        let mut college_total = 0_f64;
        let mut debt_total = 0_f64;
        let mut home_total = 0_f64;
        // summed in the fixed account order so the totals are reproducible
        // to the last bit (HashMap order must not reach floating-point sums)
        for uuid in account_order.iter() {
            let account = &data.accounts[uuid];
            let value = account.get_value(year).unwrap_or_default();
            match account.type_id() {
                AccountType::Savings | AccountType::Retirement => saving_total += value,
                AccountType::Hsa => hsa_total += value,
                AccountType::College => college_total += value,
                AccountType::Loan | AccountType::Mortgage => debt_total += value,
                _ => {}
            }
            home_total += account.home_value(year, &data.settings).unwrap_or_default();
        }
        yearly_totals.set_saving(year, saving_total);
        yearly_totals.set_hsa(year, hsa_total);
        yearly_totals.set_balance_sheet(year, college_total, debt_total, home_total);
    }

    if !quiet {
        warn_about_plan_health(&yearly_totals);
    }

    let mut plot_data: HashMap<String, Vec<PlotDataSet>> = HashMap::new();
    for (uuid, account) in data.accounts.iter() {
        plot_data.insert(uuid.clone(), account.get_plot_data());
    }

    Ok((plot_data, yearly_totals))
}

/// Earnings before this year are not looked for (the wage index starts here)
const EARLIEST_EARNINGS_YEAR: u32 = 1951;

/// Validate the plan, fix the simulation order, initialise every account and
/// connect the ones that depend on each other.  Returns the account uuids in
/// simulation order.
fn prepare(data: &mut UserData<SimAccount>, quiet: bool) -> Result<Vec<String>, Error> {
    // Reject configurations that would silently produce an empty or corrupt run
    data.settings.validate()?;

    // Build a deterministic simulation order: the fixed type sequence, then by
    // account name and uuid within a type (HashMap iteration order must never
    // influence the results)
    let mut account_order: Vec<String> = Vec::new();
    for type_id in AccountType::order().iter() {
        let mut group: Vec<(String, String)> = data
            .accounts
            .iter()
            .filter(|(_, account)| account.type_id() == *type_id)
            .map(|(uuid, account)| (account.name(), uuid.clone()))
            .collect();
        group.sort();
        account_order.extend(group.into_iter().map(|(_, uuid)| uuid));
    }

    // Init pass: resolve linked dates and seed analysis tables from historical data
    for uuid in &account_order {
        let linked_dates: Option<Dates> = match data
            .accounts
            .get(uuid)
            .ok_or_else(|| Error::internal(format!("account {} missing from map", uuid)))?
            .link_id()
        {
            Some(link_id) => match data.accounts.get(&link_id) {
                Some(linked) if linked.type_id() == AccountType::Income => Some(Dates {
                    year_in: linked.get_range_in(&data.settings, None),
                    year_out: linked.get_range_out(&data.settings, None),
                }),
                Some(linked) => {
                    // Same rule the year loop applies to linked values: only
                    // Income accounts can be linked, so don't resolve dates
                    // from a wrong-typed account either
                    if !quiet {
                        log::warn!(
                            "income_link on '{}' points to {:?}, not Income — treating as unlinked",
                            data.accounts[uuid].name(),
                            linked.type_id()
                        );
                    }
                    None
                }
                None => {
                    if !quiet {
                        log::warn!(
                            "linked account {} not found — treating as unlinked",
                            link_id
                        );
                    }
                    None
                }
            },
            None => None,
        };

        let account = data.accounts.get_mut(uuid).unwrap();
        account
            .init(linked_dates, &data.settings)
            .map_err(|e| e.with_context(format!("account '{}'", account.name())))?;
    }

    // Give each Social Security account that estimates its benefit its
    // earnings by year: the sum of the income accounts chosen on it, or of
    // every income account with the same owner when none are chosen.
    // This comes before the spouse links, which pass the result on.
    for uuid in &account_order {
        if !data.accounts[uuid].wants_earnings_record() {
            continue;
        }
        let owner = data.accounts[uuid].owner();
        let chosen: Option<Vec<String>> = data.accounts[uuid]
            .earnings_accounts()
            .map(|chosen| chosen.to_vec());
        if let Some(chosen) = &chosen {
            for income_uuid in chosen {
                let is_income = data
                    .accounts
                    .get(income_uuid)
                    .is_some_and(|account| account.type_id() == AccountType::Income);
                if !is_income {
                    return Err(Error::config(format!(
                        "Social Security account '{}' counts earnings from '{}', which is not an income account in this plan",
                        data.accounts[uuid].name(),
                        income_uuid
                    )));
                }
            }
        }
        let mut earnings: BTreeMap<u32, f64> = BTreeMap::new();
        for income_uuid in &account_order {
            let income = &data.accounts[income_uuid];
            if income.type_id() != AccountType::Income {
                continue;
            }
            let counts = match &chosen {
                Some(chosen) => chosen.contains(income_uuid),
                None => income.owner() == owner,
            };
            if !counts {
                continue;
            }
            for year in EARLIEST_EARNINGS_YEAR..=data.settings.year_end() {
                if let Some(pay) = income.earnings_in(year, &data.settings) {
                    *earnings.entry(year).or_default() += pay;
                }
            }
        }
        let account = data.accounts.get_mut(uuid).unwrap();
        account.set_earnings_record(earnings, &data.settings);
    }

    // Hand each Social Security account its linked spouse's benefit, for
    // spousal and survivor benefits
    for uuid in &account_order {
        let Some(link) = data.accounts[uuid].spouse_ssa_link() else {
            continue;
        };
        let summary = match data.accounts.get(&link) {
            Some(spouse) if link != *uuid => spouse.ssa_summary(&data.settings),
            _ => None,
        };
        match summary {
            Some(summary) => data.accounts.get_mut(uuid).unwrap().set_spouse_ssa(summary),
            None if !quiet => log::warn!(
                "the spouse account linked from '{}' is not another Social Security account — ignoring the link",
                data.accounts[uuid].name()
            ),
            None => {}
        }
    }

    Ok(account_order)
}

/// The benefit each Social Security account works out from earnings, by
/// account uuid.  Accounts whose benefit is entered or switched off are not
/// included.
pub fn ssa_estimates(data: &UserData<SimAccount>) -> Result<HashMap<String, SsaEstimate>, Error> {
    let mut data = data.clone();
    prepare(&mut data, true)?;
    Ok(data
        .accounts
        .iter()
        .filter_map(|(uuid, account)| Some((uuid.clone(), account.ssa_estimate()?)))
        .collect())
}

/// Simulate one account for one year and fold its impact into the totals
fn simulate_account(
    data: &mut UserData<SimAccount>,
    link_ids: &HashMap<String, Option<String>>,
    uuid: &str,
    year: u32,
    yearly_totals: &mut YearlyTotals,
    transfers: &mut Vec<(String, f64)>,
) -> Result<(), Error> {
    let link_value = match &link_ids[uuid] {
        Some(id) => match data.accounts.get(id) {
            Some(la) if la.type_id() == AccountType::Income => la.get_value(year),
            Some(la) => {
                log::warn!(
                    "income_link on '{}' points to {:?}, not Income",
                    data.accounts[uuid].name(),
                    la.type_id()
                );
                None
            }
            None => None,
        },
        None => None,
    };

    let account = data.accounts.get_mut(uuid).unwrap();
    let impact = account
        .simulate(year, yearly_totals, &data.settings, link_value)
        .map_err(|e| Error::Simulation {
            account: account.name(),
            year,
            message: e.message().to_string(),
        })?;
    if let Some(transfer) = account.take_transfer() {
        transfers.push(transfer);
    }
    yearly_totals.update(year, impact);
    Ok(())
}

/// A conversion must name another Retirement account
fn validate_transfers(data: &UserData<SimAccount>) -> Result<(), Error> {
    for (uuid, account) in data.accounts.iter() {
        let Some(target) = account.transfer_target() else {
            continue;
        };
        match data.accounts.get(&target) {
            Some(to) if to.type_id() == AccountType::Retirement && target != *uuid => {}
            Some(_) => {
                return Err(Error::config(format!(
                    "the conversion from '{}' must go to a different Retirement account",
                    account.name()
                )));
            }
            None => {
                return Err(Error::config(format!(
                    "the conversion target of '{}' no longer exists — choose another account",
                    account.name()
                )));
            }
        }
    }
    Ok(())
}

/// The cash sweep target and shortfall order must name accounts that can do the job
fn validate_cash_settings(data: &UserData<SimAccount>) -> Result<(), Error> {
    if let Some(target) = &data.settings.cash.sweep_to {
        match data.accounts.get(target) {
            // Swept cash has already been taxed.  An account whose
            // withdrawals are taxed as income would tax it a second time.
            Some(account)
                if account.type_id() == AccountType::Savings && account.withdrawals_taxable() =>
            {
                return Err(Error::config(format!(
                    "cash sweep target '{}' is a pre-tax account: surplus cash has already been taxed and would be taxed again when withdrawn — choose an after-tax savings account in Settings",
                    account.name()
                )));
            }
            Some(account) if account.type_id() == AccountType::Savings => {}
            Some(account) => {
                return Err(Error::config(format!(
                    "cash sweep target '{}' must be a Savings account",
                    account.name()
                )));
            }
            None => {
                return Err(Error::config(
                    "cash sweep target account no longer exists — choose another in Settings",
                ));
            }
        }
    }
    Ok(())
}

/// Take enough out of one account at settlement to put `need` into cash,
/// after the tax and penalty the withdrawal causes.  Returns what was taken.
fn draw_for_shortfall(
    data: &mut UserData<SimAccount>,
    yearly_totals: &mut YearlyTotals,
    uuid: &str,
    year: u32,
    need: f64,
) -> f64 {
    let Some(account) = data.accounts.get_mut(uuid) else {
        return 0_f64;
    };
    let taxable = account.withdrawals_taxable();
    // an early withdrawal from a pre-tax account is penalised like any other
    let penalty = account.extra_withdrawal_penalty(year, &data.settings);
    // a taxable withdrawal has to cover the tax (and penalty) it causes too
    let wanted = if taxable {
        data.settings.gross_up_with(
            year,
            yearly_totals.ordinary_before_ssa(year),
            yearly_totals.capital_gains.get(year).unwrap_or_default(),
            yearly_totals.ssa_benefit.get(year).unwrap_or_default(),
            need,
            penalty,
        )
    } else {
        need / (1_f64 - penalty)
    };
    let taken = account.withdraw_extra(year, wanted);
    let gain = account.take_realized_gain();
    if taken > 0_f64 {
        if penalty > 0_f64 {
            yearly_totals.add_penalty(year, taken * penalty);
        }
        yearly_totals.record_shortfall_withdrawal_with_gain(
            year,
            taken,
            taxable,
            gain,
            &data.settings,
        );
    }
    taken
}

/// Accounts to draw from, in order, when cash would go negative.
///
/// Listed: the configured order first, then every other Savings account
/// and then Retirement account (each by name), so an account added after
/// the order was set is still drawn on, last.  The tax-type strategies
/// ignore the list and group the accounts by how a withdrawal is taxed.
fn shortfall_cover_order(data: &UserData<SimAccount>, account_order: &[String]) -> Vec<String> {
    /// 0 after-tax savings, 1 pre-tax, 2 Roth
    fn tax_group(account: &SimAccount) -> u8 {
        match account.tax_status() {
            Some(TaxStatus::ContributePretaxTaxedWhenUsed) => 1,
            Some(TaxStatus::ContributeTaxedEarningsUntaxedWhenUsed)
                if account.type_id() == AccountType::Retirement =>
            {
                2
            }
            _ => 0,
        }
    }
    let groups: Option<[u8; 3]> = match data.settings.cash.shortfall_strategy {
        ShortfallStrategy::Listed => None,
        ShortfallStrategy::TaxableFirst | ShortfallStrategy::Proportional => Some([0, 1, 2]),
        ShortfallStrategy::PretaxFirst => Some([1, 0, 2]),
    };
    if let Some(groups) = groups {
        return groups
            .into_iter()
            .flat_map(|group| {
                account_order.iter().filter(move |uuid| {
                    let account = &data.accounts[*uuid];
                    matches!(
                        account.type_id(),
                        AccountType::Savings | AccountType::Retirement
                    ) && tax_group(account) == group
                })
            })
            .cloned()
            .collect();
    }
    let can_cover = |uuid: &String| {
        data.accounts.get(uuid).is_some_and(|account| {
            matches!(
                account.type_id(),
                AccountType::Savings | AccountType::Retirement
            )
        })
    };
    let configured: Vec<String> = data
        .settings
        .cash
        .shortfall_order
        .iter()
        .filter(|uuid| can_cover(uuid))
        .cloned()
        .collect();
    let of_type = |type_id: AccountType| {
        account_order
            .iter()
            .filter(move |uuid| data.accounts[*uuid].type_id() == type_id)
            .cloned()
    };
    let rest: Vec<String> = of_type(AccountType::Savings)
        .chain(of_type(AccountType::Retirement))
        .filter(|uuid| !configured.contains(uuid))
        .collect();
    configured.into_iter().chain(rest).collect()
}

/// Say so when the plan runs out of money, instead of leaving it to be
/// spotted as a line dipping below zero on a chart
fn warn_about_plan_health(totals: &YearlyTotals) {
    let summary = totals.summary();
    if let Some(year) = summary.first_negative_cash_year {
        log::warn!(
            "cash goes negative in {} — spending is not covered by income and withdrawals from that year",
            year
        );
    }
    if let Some(year) = summary.savings_depleted_year {
        log::warn!("savings and retirement accounts are exhausted in {}", year);
    }
}

#[cfg(test)]
mod tests {
    use crate::{SimAccount, UserData, YearlyTotals};
    use float_cmp::assert_approx_eq;

    /// Build UserData from a JSON accounts fragment using compact settings:
    /// simulation 2020..=2030, no inflation, 20% income tax, 10% capital gains tax
    fn user_data(accounts_json: &str) -> UserData<SimAccount> {
        let json = format!(
            r#"{{
                "settings": {{
                    "ageRetire": 45,
                    "ageDie": 50,
                    "yearBorn": 1980,
                    "yearStart": 2020,
                    "inflationBase": 0.0,
                    "taxIncome": 20.0,
                    "taxCapitalGains": 10.0,
                    "retirementCostOfLiving": 100.0,
                    "ssa": {{
                        "breakpoints": {{ "low": 30000, "high": 40000 }},
                        "taxableIncomePercentage": {{ "low": 50, "high": 85 }}
                    }}
                }},
                "accounts": {{ {} }}
            }}"#,
            accounts_json
        );
        serde_json::from_str(&json)
            .unwrap_or_else(|e| panic!("test json failed to deserialize: {e}"))
    }

    fn income_json(name: &str, base: f64) -> String {
        format!(
            r#""{name}": {{
                "type": "income", "name": "{name}", "base": {base},
                "startIn": 2020, "endIn": 2030, "raise": 0.0, "notes": null, "table": {{}}
            }}"#
        )
    }

    fn expense_json(name: &str, value: f64) -> String {
        format!(
            r#""{name}": {{
                "type": "expense", "name": "{name}", "table": {{}},
                "startOut": 2020, "endOut": 2030,
                "expenseType": "fixed", "expenseValue": {value},
                "isHealthcare": false, "notes": null
            }}"#
        )
    }

    fn run_totals(accounts_json: &str) -> YearlyTotals {
        crate::run(user_data(accounts_json)).unwrap().1
    }

    #[test]
    fn net_carries_debt_forward() {
        // Regression test for A1: expenses exceed income, so net must go
        // negative and keep sinking — not snap back to an earlier positive value.
        let accounts = format!(
            "{},{}",
            income_json("job", 10000.0),
            expense_json("rent", 15000.0)
        );
        let totals = run_totals(&accounts);
        // per year: net += 10000 - 2000 tax - 15000 = -7000
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), -7000.0);
        assert_approx_eq!(f64, totals.net.get(2021).unwrap(), -14000.0);
        assert_approx_eq!(f64, totals.net.get(2025).unwrap(), -42000.0);
    }

    #[test]
    fn historical_entry_mid_simulation_preserves_net_continuity() {
        // Regression test for A2: a historical balance entry mid-simulation must
        // not reset accumulated net for that year.
        let accounts = format!(
            "{},{}",
            income_json("job", 10000.0),
            r#""sav": {
                "type": "savings", "name": "sav",
                "table": { "2020": 1000, "2025": 1000 },
                "contributions": null, "earnings": null, "withdrawals": null,
                "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
                "contributionValue": 0.0, "contributionType": "fixed",
                "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
                "taxStatus": "contribute_taxed_earnings_untaxed_when_used", "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        // net accumulates 8000/year (10000 income - 20% tax) with no gaps
        for (i, year) in (2020..=2030).enumerate() {
            assert_approx_eq!(f64, totals.net.get(year).unwrap(), 8000.0 * (i + 1) as f64);
        }
    }

    #[test]
    fn account_rollforward_ignores_future_table_entries() {
        // Regression test for A3: the 2025 historical entry must not leak into 2021-2024.
        let accounts = r#""sav": {
            "type": "savings", "name": "sav",
            "table": { "2020": 100, "2025": 500 },
            "contributions": null, "earnings": null, "withdrawals": null,
            "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
            "contributionValue": 0.0, "contributionType": "fixed",
            "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
            "taxStatus": "contribute_taxed_earnings_untaxed_when_used", "notes": null
        }"#;
        let totals = run_totals(accounts);
        // savings total is the account balance: 100 until the 2025 override
        assert_approx_eq!(f64, totals.saving.get(2021).unwrap(), 100.0);
        assert_approx_eq!(f64, totals.saving.get(2024).unwrap(), 100.0);
        assert_approx_eq!(f64, totals.saving.get(2025).unwrap(), 500.0);
        assert_approx_eq!(f64, totals.saving.get(2026).unwrap(), 500.0);
    }

    #[test]
    fn hsa_contribution_debits_net_and_reduces_tax() {
        // Regression test for A5 at the runner level.
        let accounts = format!(
            "{},{}",
            income_json("job", 50000.0),
            r#""hsa": {
                "type": "hsa", "name": "hsa", "table": { "2020": 0 },
                "startIn": 2020, "endIn": 2030, "startOut": 2020, "endOut": 2030,
                "contributionValue": 1000.0, "contributionType": "fixed",
                "employerContribution": 0.0, "yearlyReturn": 0.0,
                "taxStatus": "contribute_pretax_untaxed_when_used", "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        // taxable = 50000 - 1000 = 49000; tax = 9800; net = 50000 - 9800 - 1000 = 39200
        assert_approx_eq!(f64, totals.tax_burden.get(2020).unwrap(), 9800.0);
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 39200.0);
        assert_approx_eq!(f64, totals.hsa.get(2020).unwrap(), 1000.0);
    }

    fn ssa_json(name: &str, base: f64) -> String {
        format!(
            r#""{name}": {{
                "type": "ssa", "name": "{name}", "base": {base},
                "startIn": 2020, "endIn": 2030, "notes": null
            }}"#
        )
    }

    /// A retirement or savings account holding `balance` that only withdraws
    fn drawdown_json(
        kind: &str,
        name: &str,
        balance: f64,
        withdrawal: &str,
        value: f64,
        tax_status: &str,
    ) -> String {
        let retirement_fields = if kind == "retirement" {
            r#""employerContributions": null, "incomeLink": null, "matching": null,"#
        } else {
            ""
        };
        format!(
            r#""{name}": {{
                "type": "{kind}", "name": "{name}", "table": {{ "2019": {balance} }},
                "contributions": null, "earnings": null, "withdrawals": null,
                {retirement_fields}
                "startIn": 2019, "endIn": 2019, "startOut": 2020, "endOut": 2030,
                "contributionValue": 0.0, "contributionType": "fixed",
                "yearlyReturn": 0.0, "withdrawalType": "{withdrawal}",
                "withdrawalValue": {value}, "taxStatus": "{tax_status}", "notes": null
            }}"#
        )
    }

    const ROTH: &str = "contribute_taxed_earnings_untaxed_when_used";
    const TRADITIONAL: &str = "contribute_pretax_taxed_when_used";

    #[test]
    fn ssa_taxability_sees_traditional_withdrawals() {
        // Regression test for A6 (ordering): SSA benefits must be taxed against
        // income that includes taxable retirement withdrawals from the same year.
        let accounts = format!(
            "{},{}",
            drawdown_json("retirement", "ret", 500000.0, "fixed", 50000.0, TRADITIONAL),
            ssa_json("ssa", 10000.0)
        );
        let totals = run_totals(&accounts);
        // provisional = 50000 withdrawal + 5000 (half benefit) = 55000 > 40000
        // taxable benefit = min(0.85*(55000-40000) + min(0.5*10000, 0.5*10000), 0.85*10000) = 8500
        assert_approx_eq!(f64, totals.ssa_taxable.get(2020).unwrap(), 8500.0);
        assert_approx_eq!(f64, totals.income_taxable.get(2020).unwrap(), 58500.0);
    }

    #[test]
    fn ssa_is_not_taxed_on_roth_or_principal_withdrawals() {
        // Untaxed withdrawals are not part of adjusted gross income, so they
        // must not push Social Security into the taxable tiers.
        for kind in ["retirement", "savings"] {
            let accounts = format!(
                "{},{}",
                drawdown_json(kind, "acct", 500000.0, "fixed", 50000.0, ROTH),
                ssa_json("ssa", 10000.0)
            );
            let totals = run_totals(&accounts);
            assert_approx_eq!(f64, totals.income.get(2020).unwrap(), 60000.0);
            assert_approx_eq!(f64, totals.ssa_taxable.get(2020).unwrap(), 0.0);
            assert_approx_eq!(f64, totals.tax_burden.get(2020).unwrap(), 0.0);
        }
    }

    #[test]
    fn ssa_pretax_contributions_reduce_combined_income() {
        // 40000 of wages with a 15000 pre-tax deferral is 25000 of AGI:
        // provisional = 25000 + 5000 = 30000, not above the 30000 breakpoint.
        let accounts = format!(
            "{},{},{}",
            income_json("job", 40000.0),
            ssa_json("ssa", 10000.0),
            r#""ret": {
                "type": "retirement", "name": "ret", "table": { "2020": 0 },
                "contributions": null, "earnings": null, "withdrawals": null,
                "employerContributions": null,
                "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
                "contributionValue": 15000.0, "contributionType": "fixed",
                "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
                "taxStatus": "contribute_pretax_taxed_when_used",
                "incomeLink": null, "matching": null, "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        assert_approx_eq!(f64, totals.ssa_taxable.get(2020).unwrap(), 0.0);
    }

    #[test]
    fn two_ssa_accounts_are_taxed_as_one_household() {
        // 30000 of wages with benefits of 24000 and 12000 (breakpoints
        // 30000/40000, tiers 50%/85%).  One worksheet over the combined 36000:
        // provisional = 30000 + 18000 = 48000
        // taxable = min(0.85*8000 + min(5000, 18000), 0.85*36000) = 11800
        let accounts = format!(
            "{},{},{}",
            income_json("job", 30000.0),
            ssa_json("ssa a", 24000.0),
            ssa_json("ssa b", 12000.0)
        );
        let totals = run_totals(&accounts);
        assert_approx_eq!(f64, totals.ssa_benefit.get(2020).unwrap(), 36000.0);
        assert_approx_eq!(f64, totals.ssa_taxable.get(2020).unwrap(), 11800.0);
        assert_approx_eq!(f64, totals.income_taxable.get(2020).unwrap(), 41800.0);
    }

    #[test]
    fn shortfall_withdrawals_cover_only_what_income_does_not() {
        // 60000 of living costs, 30000 of Social Security and one traditional
        // account.  The account must supply the 30000 gap plus the tax its own
        // withdrawal causes (20% on the withdrawal and on the benefits it
        // makes taxable) — not the whole 60000 — and cash must end level.
        let accounts = format!(
            "{},{},{}",
            drawdown_json(
                "retirement",
                "ira",
                1500000.0,
                "col_frac_of_savings",
                0.0,
                TRADITIONAL
            ),
            ssa_json("ssa", 30000.0),
            expense_json("living", 60000.0)
        );
        let (plots, totals) = crate::run(user_data(&accounts)).unwrap();
        // gross x solves x - 0.2*(x + 0.85*(x - 25000) + 5000) = 30000
        assert_approx_eq!(f64, withdrawal(&plots, "ira", 2020), 42460.3, epsilon = 0.5);
        // ... including in the very first simulated year (W2), and every year after
        assert_approx_eq!(f64, withdrawal(&plots, "ira", 2025), 42460.3, epsilon = 0.5);
        for year in 2020..=2030 {
            assert_approx_eq!(f64, totals.net.get(year).unwrap(), 0.0, epsilon = 1.0);
        }
    }

    fn withdrawal(
        plots: &std::collections::HashMap<String, Vec<crate::PlotDataSet>>,
        uuid: &str,
        year: u32,
    ) -> f64 {
        plots[uuid]
            .iter()
            .find(|set| set.label == "Withdrawals")
            .and_then(|set| set.data.iter().find(|point| point.x == year))
            .map(|point| point.y)
            .unwrap_or_default()
    }

    #[test]
    fn shortfall_is_shared_only_by_accounts_using_the_strategy() {
        // A Roth account covers the shortfall while an emergency fund of the
        // same size sits untouched ("other").  The Roth must cover all 60000,
        // not the half its share of total savings would suggest.
        let accounts = format!(
            "{},{},{}",
            drawdown_json(
                "retirement",
                "roth",
                500000.0,
                "col_frac_of_savings",
                0.0,
                ROTH
            ),
            drawdown_json("savings", "emergency", 500000.0, "other", 0.0, ROTH),
            expense_json("living", 60000.0)
        );
        let (plots, totals) = crate::run(user_data(&accounts)).unwrap();
        assert_approx_eq!(f64, withdrawal(&plots, "roth", 2020), 60000.0);
        assert_approx_eq!(f64, withdrawal(&plots, "emergency", 2020), 0.0);
        assert_approx_eq!(f64, totals.net.get(2022).unwrap(), 0.0);
    }

    #[test]
    fn shortfall_is_split_by_opening_balance_and_covers_debt_payments() {
        // Two Roth accounts (300k and 100k) share a shortfall made of 30000
        // of living costs and a 10000 loan payment: 30000 and 10000.
        let accounts = format!(
            "{},{},{},{}",
            drawdown_json(
                "retirement",
                "big",
                300000.0,
                "col_frac_of_savings",
                0.0,
                ROTH
            ),
            drawdown_json(
                "savings",
                "small",
                100000.0,
                "col_frac_of_savings",
                0.0,
                ROTH
            ),
            expense_json("living", 30000.0),
            r#""loan": {
                "type": "loan", "name": "loan", "table": { "2020": 500000 },
                "startOut": 2020, "endOut": 2030,
                "paymentType": "fixed", "paymentValue": 10000.0, "rate": 0.0, "notes": null
            }"#
        );
        let (plots, totals) = crate::run(user_data(&accounts)).unwrap();
        assert_approx_eq!(
            f64,
            withdrawal(&plots, "big", 2020),
            30000.0,
            epsilon = 1e-6
        );
        assert_approx_eq!(
            f64,
            withdrawal(&plots, "small", 2020),
            10000.0,
            epsilon = 1e-6
        );
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 0.0, epsilon = 1e-6);
    }

    fn with_cash_settings(accounts_json: &str, cash_json: &str) -> UserData<SimAccount> {
        let mut data = user_data(accounts_json);
        data.settings.cash = serde_json::from_str(cash_json).unwrap();
        data
    }

    #[test]
    fn cash_above_the_buffer_is_swept_into_savings() {
        // 10000 of wages, 2000 of tax: 8000 a year of surplus.  With a 5000
        // buffer the first year sweeps 3000 and every later year 8000.
        let accounts = format!(
            "{},{}",
            income_json("job", 10000.0),
            drawdown_json("savings", "brokerage", 0.0, "other", 0.0, ROTH)
        );
        let data = with_cash_settings(&accounts, r#"{ "buffer": 5000, "sweepTo": "brokerage" }"#);
        let totals = crate::run(data).unwrap().1;
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 5000.0);
        assert_approx_eq!(f64, totals.saving.get(2020).unwrap(), 3000.0);
        assert_approx_eq!(f64, totals.net.get(2025).unwrap(), 5000.0);
        assert_approx_eq!(f64, totals.saving.get(2025).unwrap(), 43000.0);
    }

    #[test]
    fn sweep_target_must_be_a_savings_account() {
        let accounts = income_json("job", 10000.0);
        let data = with_cash_settings(&accounts, r#"{ "sweepTo": "job" }"#);
        assert!(
            crate::run(data)
                .unwrap_err()
                .to_string()
                .contains("Savings")
        );
        let data = with_cash_settings(&accounts, r#"{ "sweepTo": "gone" }"#);
        assert!(crate::run(data).is_err());
    }

    #[test]
    fn shortfalls_are_covered_from_savings_before_retirement_accounts() {
        // 15000 of costs and no income.  Savings (20000, untaxed) pays the
        // first year in full and 5000 of the second; the traditional account
        // then pays the rest grossed up for 20% tax (10000 -> 12500).
        let accounts = format!(
            "{},{},{}",
            drawdown_json("retirement", "ira", 100000.0, "other", 0.0, TRADITIONAL),
            drawdown_json("savings", "cash", 20000.0, "other", 0.0, ROTH),
            expense_json("living", 15000.0)
        );
        let data = with_cash_settings(&accounts, r#"{ "coverShortfalls": true }"#);
        let (plots, totals) = crate::run(data).unwrap();
        assert_approx_eq!(f64, withdrawal(&plots, "cash", 2020), 15000.0);
        assert_approx_eq!(f64, withdrawal(&plots, "ira", 2020), 0.0);
        assert_approx_eq!(f64, withdrawal(&plots, "cash", 2021), 5000.0);
        assert_approx_eq!(
            f64,
            withdrawal(&plots, "ira", 2021),
            12500.0,
            epsilon = 0.01
        );
        assert_approx_eq!(
            f64,
            totals.tax_burden.get(2021).unwrap(),
            2500.0,
            epsilon = 0.01
        );
        assert_approx_eq!(
            f64,
            withdrawal(&plots, "ira", 2022),
            18750.0,
            epsilon = 0.01
        );
        for year in 2020..=2022 {
            assert_approx_eq!(f64, totals.net.get(year).unwrap(), 0.0, epsilon = 0.01);
        }
    }

    #[test]
    fn sweep_target_cannot_be_a_pretax_account() {
        let accounts = format!(
            "{},{}",
            income_json("job", 10000.0),
            drawdown_json("savings", "deferred", 0.0, "other", 0.0, TRADITIONAL)
        );
        let data = with_cash_settings(&accounts, r#"{ "sweepTo": "deferred" }"#);
        assert!(
            crate::run(data)
                .unwrap_err()
                .to_string()
                .contains("pre-tax")
        );
    }

    #[test]
    fn shortfall_cover_from_a_young_owners_ira_includes_the_penalty() {
        // 7000 of costs at 40 with the early-withdrawal rule on: each dollar
        // taken loses 20% tax and the 10% penalty, so 10000 comes out.
        let accounts = format!(
            "{},{}",
            drawdown_json("retirement", "ira", 100000.0, "other", 0.0, TRADITIONAL),
            expense_json("living", 7000.0)
        );
        let mut data = with_cash_settings(&accounts, r#"{ "coverShortfalls": true }"#);
        data.settings.rules.early_withdrawal_penalty = true;
        let (plots, totals) = crate::run(data).unwrap();
        assert_approx_eq!(
            f64,
            withdrawal(&plots, "ira", 2020),
            10000.0,
            epsilon = 0.01
        );
        assert_approx_eq!(
            f64,
            totals.penalty.get(2020).unwrap(),
            1000.0,
            epsilon = 0.01
        );
        assert_approx_eq!(
            f64,
            totals.tax_burden.get(2020).unwrap(),
            3000.0,
            epsilon = 0.01
        );
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 0.0, epsilon = 0.01);
    }

    #[test]
    fn accounts_left_out_of_the_shortfall_order_are_still_drawn_on() {
        // only the small account is listed; once it is empty the other pays
        let accounts = format!(
            "{},{},{}",
            drawdown_json("savings", "small", 5000.0, "other", 0.0, ROTH),
            drawdown_json("savings", "large", 50000.0, "other", 0.0, ROTH),
            expense_json("living", 15000.0)
        );
        let data = with_cash_settings(
            &accounts,
            r#"{ "coverShortfalls": true, "shortfallOrder": ["small"] }"#,
        );
        let (plots, totals) = crate::run(data).unwrap();
        assert_approx_eq!(f64, withdrawal(&plots, "small", 2020), 5000.0);
        assert_approx_eq!(f64, withdrawal(&plots, "large", 2020), 10000.0);
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 0.0, epsilon = 0.01);
    }

    #[test]
    fn starting_cash_is_there_from_the_first_year() {
        let data = with_cash_settings(&expense_json("living", 1000.0), r#"{ "starting": 5000 }"#);
        let totals = crate::run(data).unwrap().1;
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 4000.0);
        assert_approx_eq!(f64, totals.net.get(2021).unwrap(), 3000.0);
    }

    #[test]
    fn payroll_and_state_tax_are_paid_with_the_income_tax() {
        let mut data = user_data(&income_json("job", 10000.0));
        data.settings.payroll_tax = true;
        data.settings.state_tax_rate = 5.0;
        let totals = crate::run(data).unwrap().1;
        // 20% federal, 5% state, 7.65% payroll
        assert_approx_eq!(f64, totals.payroll_tax.get(2020).unwrap(), 765.0);
        assert_approx_eq!(f64, totals.state_tax.get(2020).unwrap(), 500.0);
        assert_approx_eq!(f64, totals.tax_burden.get(2020).unwrap(), 3265.0);
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 6735.0);
    }

    #[test]
    fn medicare_premiums_are_a_healthcare_cost_from_65() {
        let mut data = user_data(&income_json("job", 10000.0));
        data.settings.year_born = 1957;
        data.settings.age_retire = 60;
        data.settings.age_die = 73;
        data.settings.healthcare.medicare_premiums = true;
        data.settings.healthcare.pre65_premium = 6000.0;
        let totals = crate::run(data).unwrap().1;
        // 63 and 64: private cover; from 65 Part B and D with no surcharge
        assert_approx_eq!(
            f64,
            totals.healthcare_expense_total.get(2020).unwrap(),
            6000.0
        );
        assert_approx_eq!(
            f64,
            totals.healthcare_expense_total.get(2022).unwrap(),
            12.0 * (209.4 + 41.33)
        );
    }

    #[test]
    fn shortfall_strategy_orders_accounts_by_tax_type() {
        let accounts = format!(
            "{},{},{},{}",
            drawdown_json("retirement", "roth", 100000.0, "other", 0.0, ROTH),
            drawdown_json("retirement", "ira", 100000.0, "other", 0.0, TRADITIONAL),
            drawdown_json("savings", "bank", 10000.0, "other", 0.0, ROTH),
            expense_json("living", 15000.0)
        );
        // the list says Roth first; the strategy overrides it
        let data = with_cash_settings(
            &accounts,
            r#"{ "coverShortfalls": true, "shortfallOrder": ["roth"],
                 "shortfallStrategy": "taxable_first" }"#,
        );
        let (plots, _) = crate::run(data).unwrap();
        assert_approx_eq!(f64, withdrawal(&plots, "bank", 2020), 10000.0);
        assert_approx_eq!(f64, withdrawal(&plots, "ira", 2020), 6250.0, epsilon = 0.01);
        assert_approx_eq!(f64, withdrawal(&plots, "roth", 2020), 0.0);

        let data = with_cash_settings(
            &accounts,
            r#"{ "coverShortfalls": true, "shortfallStrategy": "pretax_first" }"#,
        );
        let (plots, _) = crate::run(data).unwrap();
        assert_approx_eq!(f64, withdrawal(&plots, "bank", 2020), 0.0);
        assert_approx_eq!(
            f64,
            withdrawal(&plots, "ira", 2020),
            18750.0,
            epsilon = 0.01
        );
    }

    #[test]
    fn proportional_strategy_splits_the_shortfall_by_balance() {
        let accounts = format!(
            "{},{},{}",
            drawdown_json("savings", "small", 10000.0, "other", 0.0, ROTH),
            drawdown_json("savings", "large", 30000.0, "other", 0.0, ROTH),
            expense_json("living", 4000.0)
        );
        let data = with_cash_settings(
            &accounts,
            r#"{ "coverShortfalls": true, "shortfallStrategy": "proportional" }"#,
        );
        let (plots, totals) = crate::run(data).unwrap();
        assert_approx_eq!(f64, withdrawal(&plots, "small", 2020), 1000.0);
        assert_approx_eq!(f64, withdrawal(&plots, "large", 2020), 3000.0);
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 0.0, epsilon = 0.01);
    }

    #[test]
    fn gains_are_taxed_when_a_cost_basis_account_is_sold() {
        // 20000 that cost 10000: half of every dollar taken out is gain,
        // taxed at 10%.  Covering 10000 takes 10000 / 0.95.
        let accounts = format!(
            "{},{}",
            drawdown_json(
                "savings",
                "brokerage",
                20000.0,
                "other",
                0.0,
                "contribute_taxed_gains_taxed_when_sold"
            )
            .replace(r#""notes": null"#, r#""costBasis": 10000, "notes": null"#),
            expense_json("living", 10000.0)
        );
        let data = with_cash_settings(&accounts, r#"{ "coverShortfalls": true }"#);
        let (plots, totals) = crate::run(data).unwrap();
        assert_approx_eq!(
            f64,
            withdrawal(&plots, "brokerage", 2020),
            10526.32,
            epsilon = 0.02
        );
        assert_approx_eq!(
            f64,
            totals.capital_gains.get(2020).unwrap(),
            5263.16,
            epsilon = 0.02
        );
        assert_approx_eq!(
            f64,
            totals.tax_burden.get(2020).unwrap(),
            526.32,
            epsilon = 0.02
        );
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 0.0, epsilon = 0.02);
    }

    #[test]
    fn shortfall_cover_restores_the_cash_buffer() {
        let accounts = format!(
            "{},{}",
            drawdown_json("savings", "cash", 50000.0, "other", 0.0, ROTH),
            expense_json("living", 15000.0)
        );
        let data = with_cash_settings(&accounts, r#"{ "buffer": 4000, "coverShortfalls": true }"#);
        let (plots, totals) = crate::run(data).unwrap();
        // first year: 15000 of costs plus 4000 to build the buffer
        assert_approx_eq!(f64, withdrawal(&plots, "cash", 2020), 19000.0);
        assert_approx_eq!(f64, withdrawal(&plots, "cash", 2021), 15000.0);
        assert_approx_eq!(f64, totals.net.get(2021).unwrap(), 4000.0);
    }

    #[test]
    fn shortfall_order_can_be_configured() {
        let accounts = format!(
            "{},{},{}",
            drawdown_json("retirement", "roth", 100000.0, "other", 0.0, ROTH),
            drawdown_json("savings", "cash", 20000.0, "other", 0.0, ROTH),
            expense_json("living", 15000.0)
        );
        let data = with_cash_settings(
            &accounts,
            r#"{ "coverShortfalls": true, "shortfallOrder": ["roth", "cash"] }"#,
        );
        let (plots, _) = crate::run(data).unwrap();
        assert_approx_eq!(f64, withdrawal(&plots, "roth", 2020), 15000.0);
        assert_approx_eq!(f64, withdrawal(&plots, "cash", 2020), 0.0);
    }

    #[test]
    fn percent_of_income_contributions_use_wages_only() {
        // An unlinked 10% contribution is 10% of wages (10000), whatever
        // other accounts withdrew or Social Security paid in the same year.
        let accounts = format!(
            "{},{},{},{}",
            income_json("job", 10000.0),
            ssa_json("ssa", 5000.0),
            drawdown_json("retirement", "a-roth", 100000.0, "fixed", 20000.0, ROTH),
            r#""sav": {
                "type": "savings", "name": "sav", "table": {},
                "contributions": null, "earnings": null, "withdrawals": null,
                "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
                "contributionValue": 10.0, "contributionType": "percent_of_income",
                "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
                "taxStatus": "contribute_taxed_earnings_untaxed_when_used", "notes": null
            }"#
        );
        let (plots, _) = crate::run(user_data(&accounts)).unwrap();
        let contribution = plots["sav"]
            .iter()
            .find(|set| set.label == "Contributions")
            .and_then(|set| set.data.iter().find(|point| point.x == 2020))
            .map(|point| point.y)
            .unwrap();
        assert_approx_eq!(f64, contribution, 1000.0);
    }

    #[test]
    fn cash_and_balances_reconcile_every_year() {
        // Conservation check: nothing is created or lost between the cash
        // balance and the accounts.  Each year,
        //   change in cash = income - tax - expenses - healthcare
        // and for the savings account,
        //   change in balance = earnings + contributions - withdrawals.
        let accounts = format!(
            "{},{},{},{}",
            income_json("job", 50000.0),
            expense_json("rent", 20000.0),
            r#""hc": {
                "type": "expense", "name": "hc", "table": {},
                "startOut": 2020, "endOut": 2030,
                "expenseType": "fixed", "expenseValue": 2000.0,
                "isHealthcare": true, "notes": null
            }"#,
            r#""sav": {
                "type": "savings", "name": "sav", "table": { "2019": 10000 },
                "contributions": null, "earnings": null, "withdrawals": null,
                "startIn": 2020, "endIn": 2025, "startOut": 2026, "endOut": 2030,
                "contributionValue": 5000.0, "contributionType": "fixed",
                "yearlyReturn": 4.0, "withdrawalType": "end_at_zero", "withdrawalValue": 0.0,
                "taxStatus": "contribute_taxed_earnings_taxed", "notes": null
            }"#
        );
        let (plots, totals) = crate::run(user_data(&accounts)).unwrap();
        let series = |label: &str, year: u32| {
            plots["sav"]
                .iter()
                .find(|set| set.label == label)
                .and_then(|set| set.data.iter().find(|point| point.x == year))
                .map(|point| point.y)
                .unwrap()
        };
        let mut previous_cash = 0.0;
        for year in 2020..=2030 {
            let cash = totals.net.get(year).unwrap();
            let flows = totals.income.get(year).unwrap()
                - totals.tax_burden.get(year).unwrap()
                - totals.expense.get(year).unwrap()
                - totals.healthcare_expense_total.get(year).unwrap();
            assert_approx_eq!(f64, cash - previous_cash, flows, epsilon = 1e-6);
            previous_cash = cash;

            let change = series("Value", year) - series("Value", year - 1);
            let account_flows = series("Earnings", year) + series("Contributions", year)
                - series("Withdrawals", year);
            assert_approx_eq!(f64, change, account_flows, epsilon = 1e-6);
        }
        // the drawdown empties the account by its end year
        assert_approx_eq!(f64, series("Value", 2030), 0.0, epsilon = 1e-6);
    }

    #[test]
    fn college_balance_stays_out_of_savings_pool() {
        // Regression test for A7.
        let accounts = r#""529": {
            "type": "college", "name": "529", "table": { "2020": 20000 },
            "contributions": null, "earnings": null, "withdrawals": null,
            "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
            "contributionValue": 0.0, "contributionType": "fixed",
            "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
            "taxStatus": "contribute_taxed_earnings_untaxed_when_used", "notes": null
        }"#;
        let totals = run_totals(accounts);
        for year in 2020..=2030 {
            assert_approx_eq!(f64, totals.saving.get(year).unwrap(), 0.0);
        }
    }

    #[test]
    fn mortgage_pays_off_and_payments_stop() {
        // Regression test for A4 at the runner level.
        let accounts = r#""mort": {
            "type": "mortgage", "name": "mort", "table": { "2020": 1000 },
            "startOut": 2020, "endOut": 2030,
            "paymentType": "fixed", "paymentValue": 600.0,
            "rate": 0.0, "compoundTime": 12.0,
            "mortgageInsurance": 50.0, "ltvLimit": 0.0,
            "escrowValue": 50.0, "homeValue": 100000.0, "notes": null
        }"#;
        let totals = run_totals(accounts);
        assert_approx_eq!(
            f64,
            totals.expense.get(2020).unwrap(),
            600.0,
            epsilon = 1e-6
        );
        assert_approx_eq!(
            f64,
            totals.expense.get(2021).unwrap(),
            600.0,
            epsilon = 1e-6
        );
        // paid off after two years — no phantom loan payments, but property
        // tax and insurance (the escrow amount) are still owed on the home
        for year in 2022..=2030 {
            assert_approx_eq!(f64, totals.expense.get(year).unwrap(), 50.0);
        }
    }

    #[test]
    fn malformed_table_year_is_an_error_not_a_panic() {
        // Regression test for the C-class crash vector: a bad year key in a
        // hand-edited file is a parse error, never a panic.
        let json = r#"{
            "settings": {
                "ageRetire": 45, "ageDie": 50, "yearBorn": 1980, "yearStart": 2020,
                "inflationBase": 0.0, "taxIncome": 20.0, "taxCapitalGains": 10.0,
                "retirementCostOfLiving": 100.0,
                "ssa": {
                    "breakpoints": { "low": 30000, "high": 40000 },
                    "taxableIncomePercentage": { "low": 50, "high": 85 }
                }
            },
            "accounts": {
                "bad": {
                    "type": "income", "name": "bad", "base": 100.0,
                    "startIn": 2020, "endIn": 2030, "raise": 0.0, "notes": null,
                    "table": { "20x0": 5.0 }
                }
            }
        }"#;
        let parsed: Result<UserData<SimAccount>, _> = serde_json::from_str(json);
        assert!(parsed.is_err());
    }

    #[test]
    fn misordered_ssa_breakpoints_are_rejected() {
        // Regression test: low > high used to feed a negative term into the
        // SSA taxable-benefit formula; now the run fails fast with a clear error.
        let json = r#"{
            "settings": {
                "ageRetire": 45, "ageDie": 50, "yearBorn": 1980, "yearStart": 2020,
                "inflationBase": 0.0, "taxIncome": 20.0, "taxCapitalGains": 10.0,
                "retirementCostOfLiving": 100.0,
                "ssa": {
                    "breakpoints": { "low": 50000, "high": 40000 },
                    "taxableIncomePercentage": { "low": 50, "high": 85 }
                }
            },
            "accounts": {}
        }"#;
        let data: UserData<SimAccount> = serde_json::from_str(json).unwrap();
        let err = crate::run(data).unwrap_err();
        assert!(err.to_string().contains("breakpoints"));
    }

    #[test]
    fn init_errors_carry_single_layer_of_context() {
        // Regression test: the banner used to read "invalid configuration:
        // account 'X': invalid configuration: HSA account 'X': ..." — the
        // account name and the variant prefix must each appear exactly once.
        let accounts = r#""h": {
            "type": "hsa", "name": "My HSA", "table": {},
            "startIn": 2020, "endIn": 2030, "startOut": 2020, "endOut": 2030,
            "contributionValue": 0.0, "contributionType": "fixed",
            "employerContribution": 0.0, "yearlyReturn": 0.0,
            "taxStatus": "contribute_pretax_taxed_when_used", "notes": null
        }"#;
        let err = crate::run(user_data(accounts)).unwrap_err();
        let text = err.to_string();
        assert_eq!(text.matches("invalid configuration").count(), 1, "{text}");
        assert_eq!(text.matches("My HSA").count(), 1, "{text}");
    }

    #[test]
    fn negative_dollar_inputs_are_rejected_at_init() {
        // A negative contribution used to drive the balance negative and
        // abort mid-simulation with an internal error; now it is a clear
        // config error before the run starts.
        let accounts = r#""sav": {
            "type": "savings", "name": "sav", "table": {},
            "contributions": null, "earnings": null, "withdrawals": null,
            "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
            "contributionValue": -100.0, "contributionType": "fixed",
            "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
            "taxStatus": "contribute_taxed_earnings_untaxed_when_used", "notes": null
        }"#;
        let err = crate::run(user_data(accounts)).unwrap_err();
        assert!(err.to_string().contains("negative"), "{err}");
    }

    #[test]
    fn negative_historical_table_seed_is_rejected_at_init() {
        let accounts = r#""sav": {
            "type": "savings", "name": "sav", "table": { "2020": -500 },
            "contributions": null, "earnings": null, "withdrawals": null,
            "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
            "contributionValue": 0.0, "contributionType": "fixed",
            "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
            "taxStatus": "contribute_taxed_earnings_untaxed_when_used", "notes": null
        }"#;
        let err = crate::run(user_data(accounts)).unwrap_err();
        assert!(err.to_string().contains("2020"), "{err}");
    }

    #[test]
    fn income_link_to_non_income_account_is_ignored_at_init() {
        // A retirement account whose incomeLink points at an expense must
        // still initialize and run (dates fall back, values unlinked) instead
        // of resolving dates from the wrong-typed account.
        let accounts = format!(
            "{},{}",
            expense_json("rent", 1000.0),
            r#""ret": {
                "type": "retirement", "name": "ret", "table": {},
                "contributions": null, "earnings": null, "withdrawals": null,
                "employerContributions": null,
                "startIn": "incomeLink", "endIn": "incomeLink",
                "startOut": 2031, "endOut": 2031,
                "contributionValue": 100.0, "contributionType": "fixed",
                "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
                "taxStatus": "contribute_taxed_earnings_untaxed_when_used",
                "incomeLink": "rent", "matching": null, "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        // incomeLink falls back to the simulation bounds, so the fixed
        // contribution happens every year
        assert_approx_eq!(f64, totals.saving.get(2020).unwrap(), 100.0);
        assert_approx_eq!(f64, totals.saving.get(2030).unwrap(), 1100.0);
    }

    #[test]
    fn income_historical_actual_outside_window_still_counts() {
        // Same rule as expenses: a recorded actual is charged even when the
        // year falls outside the account's active window.
        let accounts = r#""inc": {
            "type": "income", "name": "inc", "base": 100.0,
            "startIn": 2025, "endIn": 2030, "raise": 0.0, "notes": null,
            "table": { "2020": 999.0 }
        }"#;
        let totals = run_totals(accounts);
        assert_approx_eq!(f64, totals.income.get(2020).unwrap(), 999.0);
        assert_approx_eq!(f64, totals.income.get(2021).unwrap(), 0.0);
        assert_approx_eq!(f64, totals.income.get(2025).unwrap(), 100.0);
    }

    #[test]
    fn single_year_settlement_contract() {
        // Locks the end-of-year settlement order for a year with all four
        // components: wages, a pretax retirement contribution, an ordinary
        // expense, and healthcare partially covered by an HSA.
        let accounts = format!(
            "{},{},{},{}",
            income_json("job", 50000.0),
            r#""ret": {
                "type": "retirement", "name": "ret", "table": { "2020": 0 },
                "contributions": null, "earnings": null, "withdrawals": null,
                "employerContributions": null,
                "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
                "contributionValue": 5000.0, "contributionType": "fixed",
                "yearlyReturn": 0.0, "withdrawalType": "other", "withdrawalValue": 0.0,
                "taxStatus": "contribute_pretax_taxed_when_used",
                "incomeLink": null, "matching": null, "notes": null
            }"#,
            expense_json("rent", 10000.0),
            r#""hc": {
                "type": "expense", "name": "hc", "table": {},
                "startOut": 2020, "endOut": 2030,
                "expenseType": "fixed", "expenseValue": 2000.0,
                "isHealthcare": true, "notes": null
            },
            "hsa": {
                "type": "hsa", "name": "hsa", "table": { "2020": 1500 },
                "startIn": 2021, "endIn": 2021, "startOut": 2020, "endOut": 2030,
                "contributionValue": 0.0, "contributionType": "fixed",
                "employerContribution": 0.0, "yearlyReturn": 0.0,
                "taxStatus": "contribute_pretax_untaxed_when_used", "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        // taxable = 50000 wages - 5000 pretax contribution = 45000 -> 9000 tax
        assert_approx_eq!(f64, totals.tax_burden.get(2020).unwrap(), 9000.0);
        // expense = 10000 rent + 5000 contribution outflow
        assert_approx_eq!(f64, totals.expense.get(2020).unwrap(), 15000.0);
        // healthcare: 2000 gross, 1500 covered by HSA, 500 charged to net
        assert_approx_eq!(
            f64,
            totals.healthcare_expense_total.get(2020).unwrap(),
            2000.0
        );
        assert_approx_eq!(f64, totals.hsa.get(2020).unwrap(), 0.0);
        // net = 50000 - 9000 tax - 15000 expenses - 500 residual healthcare
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 25500.0);
        // savings pool holds the retirement balance
        assert_approx_eq!(f64, totals.saving.get(2020).unwrap(), 5000.0);
    }

    /// A retirement account holding `balance`, with extra JSON fields
    fn retirement_json(name: &str, balance: f64, tax_status: &str, extra: &str) -> String {
        format!(
            r#""{name}": {{
                "type": "retirement", "name": "{name}", "table": {{ "2019": {balance} }},
                "contributions": null, "earnings": null, "withdrawals": null,
                "employerContributions": null, "incomeLink": null, "matching": null,
                "startIn": 2019, "endIn": 2019, "startOut": 2031, "endOut": 2031,
                "contributionValue": 0.0, "contributionType": "fixed",
                "yearlyReturn": 0.0, "withdrawalType": "other",
                "withdrawalValue": 0.0, "taxStatus": "{tax_status}", {extra} "notes": null
            }}"#
        )
    }

    #[test]
    fn roth_conversion_moves_money_and_taxes_it() {
        let accounts = format!(
            "{},{},{}",
            income_json("job", 50000.0),
            retirement_json(
                "trad",
                100000.0,
                TRADITIONAL,
                r#""conversion": { "to": "roth", "amount": 10000, "start": 2020, "end": 2022 },"#
            ),
            retirement_json("roth", 0.0, ROTH, "")
        );
        let (plots, totals) = crate::run(user_data(&accounts)).unwrap();
        let value = |uuid: &str, year: u32| {
            plots[uuid][0]
                .data
                .iter()
                .find(|point| point.x == year)
                .map(|point| point.y)
                .unwrap()
        };
        assert_approx_eq!(f64, value("trad", 2020), 90000.0);
        assert_approx_eq!(f64, value("roth", 2020), 10000.0);
        assert_approx_eq!(f64, value("trad", 2025), 70000.0);
        assert_approx_eq!(f64, value("roth", 2025), 30000.0);
        // the conversion is taxable income but not cash: 20% of 60000
        assert_approx_eq!(f64, totals.income.get(2020).unwrap(), 50000.0);
        assert_approx_eq!(f64, totals.tax_burden.get(2020).unwrap(), 12000.0);
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 38000.0);
        assert_approx_eq!(f64, totals.tax_burden.get(2023).unwrap(), 10000.0);
        // nothing is created or lost
        for year in 2020..=2030 {
            assert_approx_eq!(f64, totals.saving.get(year).unwrap(), 100000.0);
        }
    }

    #[test]
    fn conversion_target_must_be_another_retirement_account() {
        let conversion = |to: &str| {
            format!(
                r#""conversion": {{ "to": "{to}", "amount": 1000, "start": 2020, "end": 2022 }},"#
            )
        };
        let missing = retirement_json("trad", 1000.0, TRADITIONAL, &conversion("gone"));
        let err = crate::run(user_data(&missing)).unwrap_err();
        assert!(err.to_string().contains("no longer exists"), "{err}");

        let itself = retirement_json("trad", 1000.0, TRADITIONAL, &conversion("trad"));
        assert!(crate::run(user_data(&itself)).is_err());

        let to_savings = format!(
            "{},{}",
            retirement_json("trad", 1000.0, TRADITIONAL, &conversion("sav")),
            drawdown_json("savings", "sav", 0.0, "other", 0.0, ROTH)
        );
        let err = crate::run(user_data(&to_savings)).unwrap_err();
        assert!(err.to_string().contains("Retirement account"), "{err}");
    }

    #[test]
    fn college_account_pays_education_expenses_then_cash_does() {
        let accounts = format!(
            "{},{}",
            drawdown_json("college", "529", 50000.0, "education_expenses", 0.0, ROTH),
            r#""tuition": {
                "type": "expense", "name": "tuition", "table": {},
                "startOut": 2020, "endOut": 2023,
                "expenseType": "fixed", "expenseValue": 20000,
                "isHealthcare": false, "isEducation": true, "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        // 2020 and 2021 are paid in full from the 529
        assert_approx_eq!(f64, totals.college.get(2020).unwrap(), 30000.0);
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 0.0);
        assert_approx_eq!(f64, totals.net.get(2021).unwrap(), 0.0);
        // 2022: the last 10000 of the 529, and 10000 from cash
        assert_approx_eq!(f64, totals.college.get(2022).unwrap(), 0.0);
        assert_approx_eq!(f64, totals.net.get(2022).unwrap(), -10000.0);
        // 2023: all from cash; nothing after tuition ends
        assert_approx_eq!(f64, totals.net.get(2023).unwrap(), -30000.0);
        assert_approx_eq!(f64, totals.net.get(2030).unwrap(), -30000.0);
        // the gross cost is reported whoever paid it
        assert_approx_eq!(
            f64,
            totals.education_expense_total.get(2020).unwrap(),
            20000.0
        );
        assert_approx_eq!(f64, totals.education_expense_total.get(2024).unwrap(), 0.0);
        assert_approx_eq!(f64, totals.col.get(2020).unwrap(), 20000.0);
    }

    #[test]
    fn education_withdrawals_are_only_for_college_accounts() {
        for kind in ["savings", "retirement"] {
            let accounts = drawdown_json(kind, "acct", 1000.0, "education_expenses", 0.0, ROTH);
            let err = crate::run(user_data(&accounts)).unwrap_err();
            assert!(err.to_string().contains("college"), "{err}");
        }
    }

    #[test]
    fn education_expenses_count_toward_the_shortfall() {
        // tuition with no college account must be drawn from the
        // shortfall-covering account like any other cost
        let accounts = format!(
            "{},{}",
            drawdown_json("savings", "sav", 500000.0, "col_frac_of_savings", 0.0, ROTH),
            r#""tuition": {
                "type": "expense", "name": "tuition", "table": {},
                "startOut": 2020, "endOut": 2030,
                "expenseType": "fixed", "expenseValue": 20000,
                "isHealthcare": false, "isEducation": true, "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        for year in 2020..=2030 {
            assert_approx_eq!(f64, totals.net.get(year).unwrap(), 0.0, epsilon = 1e-6);
        }
        assert_approx_eq!(f64, totals.saving.get(2030).unwrap(), 280000.0);
    }

    #[test]
    fn events_hit_cash_in_their_year_only() {
        let accounts = r#""gift": {
                "type": "event", "name": "gift", "kind": "windfall",
                "year": 2022, "amount": 50000, "inflates": false, "notes": null
            },
            "bonus": {
                "type": "event", "name": "bonus", "kind": "windfall",
                "year": 2024, "amount": 10000, "inflates": false, "taxable": true, "notes": null
            },
            "car": {
                "type": "event", "name": "car", "kind": "purchase",
                "year": 2026, "amount": 30000, "inflates": false, "notes": null
            }"#;
        let totals = run_totals(accounts);
        assert_approx_eq!(f64, totals.net.get(2021).unwrap(), 0.0);
        assert_approx_eq!(f64, totals.net.get(2022).unwrap(), 50000.0);
        assert_approx_eq!(f64, totals.tax_burden.get(2022).unwrap(), 0.0);
        // the taxable bonus loses 20%
        assert_approx_eq!(f64, totals.net.get(2024).unwrap(), 58000.0);
        assert_approx_eq!(f64, totals.net.get(2026).unwrap(), 28000.0);
        assert_approx_eq!(f64, totals.net.get(2030).unwrap(), 28000.0);
        // a windfall is not wages
        assert_approx_eq!(f64, totals.earned_income.get(2022).unwrap(), 0.0);
    }

    #[test]
    fn net_worth_adds_up_the_balance_sheet() {
        let accounts = format!(
            "{},{},{},{}",
            income_json("job", 10000.0),
            drawdown_json("savings", "sav", 5000.0, "other", 0.0, ROTH),
            drawdown_json("college", "529", 2000.0, "other", 0.0, ROTH),
            r#""mort": {
                "type": "mortgage", "name": "mort", "table": { "2020": 80000 },
                "startOut": 2020, "endOut": 2030,
                "paymentType": "fixed", "paymentValue": 0.0,
                "rate": 0.0, "compoundTime": 12.0,
                "mortgageInsurance": 0.0, "ltvLimit": 100.0,
                "escrowValue": 0.0, "homeValue": 100000.0, "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        assert_approx_eq!(f64, totals.debt.get(2020).unwrap(), 80000.0);
        assert_approx_eq!(f64, totals.home_value.get(2020).unwrap(), 100000.0);
        assert_approx_eq!(f64, totals.college.get(2020).unwrap(), 2000.0);
        // 8000 cash + 5000 savings + 2000 college + 100000 home - 80000 debt
        assert_approx_eq!(f64, totals.net_worth.get(2020).unwrap(), 35000.0);
        assert_approx_eq!(f64, totals.net_worth.get(2021).unwrap(), 43000.0);
        let summary = totals.summary();
        assert!(summary.is_funded());
        assert_approx_eq!(
            f64,
            summary.end_net_worth,
            totals.net_worth.get(2030).unwrap()
        );
        assert_approx_eq!(f64, summary.lifetime_income, 110000.0);
        assert_approx_eq!(f64, summary.lifetime_tax, 22000.0);
    }

    #[test]
    fn linked_spouse_accounts_pay_spousal_then_survivor_benefits() {
        // "high" is paid 30000 until 2025.  "low" earns 5000 on its own
        // record: it is topped up to half of 30000 while "high" is alive and
        // steps up to the full 30000 afterwards.
        let accounts = r#""high": {
                "type": "ssa", "name": "high", "base": 30000, "cola": 0.0,
                "startIn": 2020, "endIn": 2025, "notes": null
            },
            "low": {
                "type": "ssa", "name": "low", "base": 5000, "cola": 0.0,
                "startIn": 2020, "endIn": 2030, "fullRetirementAge": 62,
                "spouseLink": "high", "notes": null
            }"#;
        let totals = run_totals(accounts);
        assert_approx_eq!(f64, totals.ssa_benefit.get(2020).unwrap(), 45000.0);
        assert_approx_eq!(f64, totals.ssa_benefit.get(2025).unwrap(), 45000.0);
        assert_approx_eq!(f64, totals.ssa_benefit.get(2026).unwrap(), 30000.0);
        assert_approx_eq!(f64, totals.ssa_benefit.get(2030).unwrap(), 30000.0);
    }

    #[test]
    fn earnings_test_uses_the_linked_income_account() {
        // born 1980, so 40 in 2020: well short of full retirement age.  The
        // limit follows wages (no inflation here, 1% real growth), so in 2020
        // it is the 2025 figure of 23400 less five years' growth; half of the
        // wages above it is withheld from the 12000 benefit.
        let accounts = format!(
            "{},{}",
            income_json("job", 33400.0),
            r#""ssa": {
                "type": "ssa", "name": "ssa", "base": 12000, "cola": 0.0,
                "startIn": 2020, "endIn": 2030, "incomeLink": "job", "notes": null
            }"#
        );
        let totals = run_totals(&accounts);
        let limit = 23400.0 / f64::powi(1.01, 5);
        assert_approx_eq!(
            f64,
            totals.ssa_benefit.get(2020).unwrap(),
            12000.0 - (33400.0 - limit) / 2.0,
            epsilon = 1e-6
        );
    }

    #[test]
    fn spouse_extends_the_plan_to_the_longer_life() {
        let mut data = user_data(&income_json("job", 1000.0));
        data.settings.spouse = Some(crate::inputs::Person {
            year_born: 1985,
            age_retire: 45,
            age_die: 50,
        });
        let totals = crate::run(data).unwrap().1;
        assert_eq!(totals.years().last().copied(), Some(2035));
    }

    #[test]
    fn early_withdrawal_penalty_is_charged_with_the_tax() {
        let mut data = user_data(&drawdown_json(
            "retirement",
            "ira",
            100000.0,
            "fixed",
            10000.0,
            TRADITIONAL,
        ));
        data.settings.rules.early_withdrawal_penalty = true;
        let totals = crate::run(data).unwrap().1;
        // 40 in 2020: 20% tax plus the 10% penalty
        assert_approx_eq!(f64, totals.penalty.get(2020).unwrap(), 1000.0);
        assert_approx_eq!(f64, totals.tax_burden.get(2020).unwrap(), 3000.0);
        assert_approx_eq!(f64, totals.net.get(2020).unwrap(), 7000.0);
    }

    /// A retirement account paying in `contribution` a year, with extra fields
    fn contributing_json(name: &str, contribution: f64, extra: &str) -> String {
        format!(
            r#""{name}": {{
                "type": "retirement", "name": "{name}", "table": {{}},
                "contributions": null, "earnings": null, "withdrawals": null,
                "employerContributions": null, "incomeLink": null, "matching": null,
                "startIn": 2020, "endIn": 2030, "startOut": 2031, "endOut": 2031,
                "contributionValue": {contribution}, "contributionType": "fixed",
                "yearlyReturn": 0.0, "withdrawalType": "other",
                "withdrawalValue": 0.0, "taxStatus": "{ROTH}", {extra} "notes": null
            }}"#
        )
    }

    #[test]
    fn a_shared_limit_caps_one_persons_accounts_together() {
        let limit = r#""contributionLimit": 20000, "catchUp": 0, "limitShared": "workplace","#;
        let accounts = format!(
            "{},{},{},{}",
            income_json("job", 100000.0),
            contributing_json("a first", 15000.0, limit),
            contributing_json("b second", 15000.0, limit),
            // an IRA has its own limit, and a spouse their own
            contributing_json(
                "c ira",
                6000.0,
                r#""contributionLimit": 7000, "catchUp": 0, "limitShared": "ira","#
            ),
        );
        let totals = run_totals(&accounts);
        // 15,000 + the 5,000 left under the shared limit + 6,000
        assert_approx_eq!(f64, totals.expense.get(2020).unwrap(), 26000.0);
        assert_approx_eq!(f64, totals.expense.get(2025).unwrap(), 26000.0);

        // each on its own limit: both pay in full
        let own = r#""contributionLimit": 20000, "catchUp": 0,"#;
        let accounts = format!(
            "{},{},{}",
            income_json("job", 100000.0),
            contributing_json("a first", 15000.0, own),
            contributing_json("b second", 15000.0, own),
        );
        assert_approx_eq!(
            f64,
            run_totals(&accounts).expense.get(2020).unwrap(),
            30000.0
        );
    }

    #[test]
    fn the_larger_catch_up_applies_at_60_to_63() {
        let accounts = format!(
            "{},{}",
            income_json("job", 100000.0),
            contributing_json(
                "plan",
                40000.0,
                r#""contributionLimit": 20000, "catchUp": 5000, "catchUp6063": 9000,"#
            ),
        );
        let mut data = user_data(&accounts);
        data.settings.year_born = 1959; // 61 in 2020
        data.settings.age_retire = 68;
        data.settings.age_die = 70;
        let totals = crate::run(data).unwrap().1;
        assert_approx_eq!(f64, totals.expense.get(2020).unwrap(), 29000.0);
        assert_approx_eq!(f64, totals.expense.get(2022).unwrap(), 29000.0);
        // 64 and over: back to the ordinary catch-up
        assert_approx_eq!(f64, totals.expense.get(2023).unwrap(), 25000.0);
    }

    #[test]
    fn a_couple_pays_additional_medicare_tax_on_combined_wages() {
        let accounts = format!(
            "{},{}",
            income_json("mine", 180000.0),
            income_json("theirs", 180000.0).replace(
                r#""type": "income","#,
                r#""type": "income", "owner": "spouse","#
            ),
        );
        let mut data = user_data(&accounts);
        data.settings.payroll_tax = true;
        data.settings.filing_status = crate::FilingStatus::MarriedJoint;
        data.settings.spouse = Some(crate::inputs::Person {
            year_born: 1980,
            age_retire: 45,
            age_die: 50,
        });
        let totals = crate::run(data).unwrap().1;
        let maximum = crate::ssa_estimate::taxable_maximum(2020, 0.01);
        // neither is over 200,000 alone; together they are 110,000 over 250,000
        let each = crate::figures::payroll_tax(180000.0, maximum);
        assert_approx_eq!(
            f64,
            totals.payroll_tax.get(2020).unwrap(),
            2.0 * each + 0.009 * 110000.0,
            epsilon = 0.01
        );
    }
}
