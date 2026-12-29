# Accounts Data Structures

The `accounts` crate is UI-agnostic.

## The `Account` trait

Every account type implements `Account`. The two methods that drive the simulation are:

**`init(linked_dates, settings)`** → `Result<()>`

Seeds internal year tables from user-supplied historical data, resolves the account's active date ranges, and validates configuration (e.g. a mortgage rejects `compound_time <= 0`, a college account rejects unsupported tax statuses, rates/returns must be greater than −100%, and negative dollar inputs are rejected). Historical balance seeds must be non-negative for balance-holding accounts (Retirement, Savings, HSA, College, Loan, Mortgage) — the simulation itself cannot represent a negative balance. Income and Expense historicals are flows, not balances, and may be negative (a net-loss year, a refund/credit year) except for Expense accounts marked as healthcare, whose amounts feed HSA coverage and must stay non-negative. Must be called before `simulate`.

**`simulate(year, totals, settings, linked_value)`** → `Result<YearlyImpact>`

Computes the account's effect for one year. Called in chronological order. Returns a `YearlyImpact` that is immediately accumulated into `YearlyTotals`, making it available to accounts that run later in the same year.

Contribution / withdrawal / payment / expense amounts are computed by `value()` methods on the input option enums (`ContributionOptions`, `WithdrawalOptions`, `PaymentOptions`, `ExpenseOptions`) in `inputs/`.

## Account types and simulation order

Accounts are simulated in a fixed type order every year (ties within a type break by account name, then UUID, so results are deterministic). Order matters because later accounts can read totals accumulated by earlier ones.

| # | Type | Notes |
|---|---|---|
| 1 | `Income` | Salary, wages, or other recurring income. Sets `income` and `income_taxable` for the year. Historical table entries override the computed value. |
| 1a | `Pension` | A pension or annuity: income for the owner's life from a start year, with a yearly increase and a survivor share. Income, never wages. |
| 2 | `Event` | A single-year windfall (income, optionally taxable) or purchase (expense). |
| 3 | `Ssa` | Social Security. Pays the benefit, indexed by its cost-of-living adjustment, and reports it as `ssa_benefit`. With `claimAge` set, `base` is the full-retirement-age benefit and the claiming factor (`rules::claiming_factor`) is applied. `benefitSource` chooses where the full benefit comes from: `manual` (`base`), `estimate` (worked out from earnings by `ssa_estimate::primary_insurance` — the runner hands the account its owner's Income accounts' pay by year; the account's own `earnings` table takes precedence and unrecorded past years back to `workStartAge` are back-cast with the wage index) or `off`. An estimate is always claim-adjusted, by `claimAge` or else the owner's age in the start year. A `spouseLink` adds spousal and survivor top-ups; an `incomeLink` applies the earnings test; `settings.ssa.benefitCutYear` scales benefits from that year. Runs early so shortfall-driven withdrawals know what it covers. Its taxable share is settled once per year for the household (see below). |
| 4 | `Expense` | Fixed or inflation-adjusted costs. Contributes to `expense` and `col`. Healthcare and education expenses set `healthcare_expense` / `education_expense` instead. Historical table entries override the computed value. |
| 5 | `Hsa` | Must run after Expense so it can read `totals.healthcare_expense` and apply HSA funds to cover it. Employee contributions count as an expense and are a pre-tax deduction (the only tax status accepted). Optional contribution limit, raised with inflation, with a fixed catch-up from 55. |
| 6 | `Mortgage` | Payment applied period by period (`amortize_year`), with escrow and PMI. Escrow rises with inflation and by default continues after payoff. PMI drops once LTV falls below the configured threshold. The payoff-year payment is capped at balance + escrow + PMI so the principal actually reaches zero. Reports the home's value (`Account::home_value`) for net worth. `downPayment` and `closingCosts` are paid in the start year; `saleYear` pays off the loan, credits the proceeds less `sellingCosts` and ends the costs and the home value; the gain over `purchasePrice` beyond the home-sale exclusion is a capital gain. |
| 7 | `Loan` | Fixed or inflation-adjusted payment applied monthly. Loans and mortgages log a warning when a payment fails to cover interest (negative amortization) or when the payment window ends with a balance outstanding. |
| 8 | `College` | 529-style savings. Only `ContributeTaxedEarningsUntaxedWhenUsed` is supported (validated at init). Balances stay out of the savings pool. Withdrawals pay the year's outstanding `education_expense` first. |
| 9 | `Retirement` | 401k, IRA, Roth. Supports income-linked employer matching, a contribution limit with catch-up from 50 (and `catchUp6063`, a larger one at ages 60 to 63) that `limitShared` (`workplace` or `ira`) makes one limit across the owner's accounts in the same group, required minimum distributions and the early-withdrawal penalty (`settings.rules`), and a yearly `conversion` to another Retirement account (a set amount, or `fillBracket` to convert up to the top of a tax bracket). `returnGlide` changes the return with the owner's age. Balance counts toward the savings pool. |
| 10 | `Savings` | General savings or brokerage account. Balance counts toward the savings pool. With `contribute_taxed_gains_taxed_when_sold` the account tracks a cost basis (`costBasis` seeds it) and each withdrawal realises its share of the gain. |

Within `Retirement` and `Savings`, accounts using the shortfall withdrawal strategy (`col_frac_of_savings`) are simulated after all other accounts. Just before them the runner calls `YearlyTotals::snapshot_shortfall`, which records the after-tax cash the year still needs and the combined opening balance of the accounts that will share it.

### Year-end settlement

After every account has run, the runner:

1. settles Social Security tax once for the household (`settle_ssa_tax`, IRS Publication 915 worksheet over taxable income plus realised gains and the combined benefits);
2. deposits income into cash and pays tax (including penalties), expenses and uncovered healthcare and education costs;
3. delivers transfers between accounts (Roth conversions) with `Account::deposit`;
4. if `settings.cash.coverShortfalls` is set, withdraws from savings (in `shortfallOrder`, or Savings then Retirement by name) until cash is back at the buffer, grossing up taxable withdrawals;
5. if `settings.cash.sweepTo` is set, moves cash above the buffer into that Savings account;
6. recomputes the savings and HSA totals from account balances, and records the balance sheet (`college`, `debt`, `home_value`, `net_worth`).

A warning is logged for the first year cash is negative and for the year savings are exhausted. `YearlyTotals::summary()` returns the same facts, with end-of-plan balances and lifetime tax, as a `PlanSummary`; `YearlyTotals::to_csv()` returns the year-by-year table.

### Household, tax and rules settings

- `settings.spouse` (`yearBorn`, `ageRetire`, `ageDie`) adds a second person. The plan runs to `Settings::year_end()`, the later death. Accounts with an `owner` of `"spouse"` use the spouse's age.
- `settings.taxMode` is `flat` (the two rates) or `brackets` (brackets, standard deduction and capital-gains tiers from a `TaxTable`, indexed by inflation from the table's `year`: `settings.taxTable` if the plan has one, otherwise the published federal table for `settings.filingStatus` and the plan's first year — see `inputs/tax.rs`, where a new year's figures are added to `FEDERAL`). Everything goes through `Settings::income_tax`.
- `settings.rules.rmd` and `settings.rules.earlyWithdrawalPenalty` switch on the age-based rules in `rules.rs`. `settings.rules.seniorBonusDeduction` (on by default) applies the 2025-2028 deduction for people aged 65 or over, in bracket mode with the built-in federal table (`Settings::senior_bonus`).
- `settings.payrollTax` charges Social Security and Medicare tax per person (`figures::payroll_tax`) and the additional Medicare tax on the household's combined wages (`Settings::additional_medicare_tax`). `settings.stateTaxRate` is a flat state tax.
- `settings.marketDrop` (`year`, `percent`) is a what-if: in that year each investment account's return is replaced by the fall on the share of it taken to be in stocks (its expected return over `STOCK_RETURN`, at most all of it).
- A Social Security estimate whose owner has earnings after the benefit starts is worked out again each year (`Ssa::recomputed`), so later work can only raise it.

### Variable returns

`run_monte_carlo(&data, seed)` runs the plan `settings.monteCarlo.trials` times. Each trial fills `Settings::return_shocks` with one standard-normal draw per year; investment accounts read their return through `Settings::investment_return`, which moves the expected return by `shock x volatilityRatio x |expected|`. With `settings.monteCarlo.mode` set to `history` the shocks instead replay market history, one trial per starting year. The result holds the success rate (cash never negative, the test `PlanSummary::is_funded` uses) and the 10th / 50th / 90th percentile of cash plus savings for each year. The generator is seeded, so results are reproducible.

## Input types

### `YearInput`

Flexible year reference used for `start_in`, `end_in`, `start_out`, `end_out` on every account.

| Variant | Example JSON | Meaning |
|---|---|---|
| `ConstantInt(u32)` | `2045` | Literal calendar year. |
| `Suggested(YearSuggestion)` | `"yearRetire"` | Keyword resolved against `Settings` or linked-account dates. Options: `yearStart`, `yearRetire`, `yearDie`, `yearEnd`, `spouseRetire`, `spouseDie`, `incomeLink`. `incomeLink` without a linked account falls back to the simulation bounds (with a logged warning). |
| `Calculate { base, delta }` | `{"base":"yearRetire","delta":-2}` | Keyword ± integer offset. Negative results clamp to `year_start` instead of wrapping. |

### `ContributionOptions`

| Variant | Behaviour |
|---|---|
| `Fixed` | Constant nominal dollar amount (not inflation-adjusted). |
| `PercentOfIncome` | Percent of the linked income account's value for that year (or of the year's earned income — all Income accounts — when unlinked). |
| `FixedWithInflation` | Amount grows each year by `inflation_base` compounded from `year_start`. |

### `WithdrawalOptions`

| Variant | Behaviour |
|---|---|
| `Fixed` | Constant dollar withdrawal each year of the withdrawal window. |
| `FixedWithInflation` | Withdrawal amount grows with inflation from `year_start`. |
| `EndAtZero` | Amortizes the balance evenly to zero over the remaining withdrawal period. Amount re-computed each year from remaining balance and remaining years. |
| `ColFracOfSavings` | Covers the year's cash shortfall: `shortfall × (opening_balance / withdrawal_pool)`, both recorded by `snapshot_shortfall`. Traditional (pre-tax) accounts gross the amount up with `Settings::gross_up` to cover the tax the withdrawal causes, including tax on Social Security it makes taxable. Not meaningful for College accounts; the UI does not offer it there and `init` warns if a data file uses it. |
| `EducationExpenses` | College accounts only: withdraws the year's outstanding education expenses. |
| `Other` | No automatic withdrawal. |

All withdrawals are capped at the account balance.

### `TaxStatus`

| Variant | Treatment |
|---|---|
| `ContributeTaxedEarningsUntaxedWhenUsed` | **Roth.** Contributions from after-tax dollars; earnings and withdrawals are non-taxable. |
| `ContributeTaxedEarningsTaxed` | **Taxed both ways.** Contributions do not reduce taxable income; earnings are taxed each year at the capital-gains rate. |
| `ContributeTaxedEarningsTaxedAsIncome` | **Taxed yearly as income.** Like the above, but each year's earnings are ordinary income (bank interest, bond coupons). |
| `ContributePretaxTaxedWhenUsed` | **Traditional 401k / IRA.** Contributions reduce taxable income; withdrawals counted as taxable income. |
| `ContributePretaxUntaxedWhenUsed` | **HSA.** Contributions are pre-tax (a deduction); withdrawals are non-taxable. |

## Simulation flow

Runs once per analysis request over the full year range `[year_start, year_end]`.
Errors are reported through the crate's `Error` enum (`Data` for malformed files,
`Config` for invalid plans, `Simulation` for per-account/year failures).

### Phase 0 — Validation

`Settings::validate()` rejects configurations that would silently corrupt the run:
an empty year range, year arithmetic that overflows, and misordered SSA breakpoints
or taxable percentages.

### Phase 1 — Initialisation (before the year loop)

1. **Determine simulation order** — build a UUID list by iterating the fixed `AccountType::order()` sequence, sorted by account name within each type.
2. **Call `account.init()` for each account** — resolves linked-account dates, seeds internal tables from historical user data, and validates configuration.
3. **Earnings records** — each Social Security account that estimates its benefit (`wants_earnings_record`) is given the sum by year of the Income accounts listed in its `earningsAccounts`, or of its owner's Income accounts when that is null, (`earnings_in`) and computes its `SsaEstimate`. `accounts::ssa_estimates(&data)` runs the plan this far and returns the estimates by uuid.
4. **Link spouses** — each Social Security account with a `spouseLink` is handed the other account's `SsaSummary`.
5. **Validate cross-account settings** — the cash sweep target and every conversion target must exist and be the right type.

### Phase 2 — Year loop

For each year `y` in `[year_start, year_end]`:

1. **Open the year** — `YearlyTotals::add_year(y, pull_forward=true)` initialises all accumulators for `y` and carries `net` forward from the most recent prior year (zero and negative balances included). All other fields start at zero.
2. **Simulate each account** — for each UUID in order: resolve `linked_value` (the linked income account's balance for year `y`, if any), call `account.simulate(y, &totals, &settings, linked_value)`, and immediately apply the returned `YearlyImpact` to `totals`. Later accounts in the same year see the updated totals.
3. **Recompute pool totals** — `totals.saving` is set to the sum of Savings + Retirement account balances for `y`; `totals.hsa` to the sum of HSA balances. Summing balances (rather than accumulating deltas) keeps the pools exact when historical table entries override computed balances mid-simulation. College balances are excluded from both pools.
4. **End-of-year settlement** — after all accounts have run:
   - Add `income` to `net`
   - Deduct `Settings::income_tax(income_taxable, capital_gains)` plus `penalty` from `net`; record as `tax_burden`. In flat mode the tax is `max(0, income_taxable) × tax_income + max(0, capital_gains) × tax_capital_gains`. Deductions can offset other income but a negative total is not a refund.
   - Deduct `expense` from `net`
   - Deduct any remaining `healthcare_expense` and `education_expense` from `net` (zeroing the fields — the HSA and College accounts already paid what they could in step 2)

## `YearlyImpact` — per account, per year

Returned by `simulate()`. All fields default to zero; each account fills only the fields it affects.

| Field | Meaning |
|---|---|
| `expense` | Cash outflow paid from `net` at end of year (loan/mortgage payments, expense amounts, and contributions into savings-type accounts). |
| `healthcare_expense` | Medical costs. HSA covers as much as possible (negative impact); remainder is charged to `net`. |
| `education_expense` | Education costs. College accounts cover as much as possible (negative impact); remainder is charged to `net`. |
| `penalty` | Tax penalties (the 10% on early retirement withdrawals). Added to the year's tax. |
| `limited_contribution` | A contribution that counts against a limit its owner's accounts share: later accounts in the group see it through `YearlyTotals::get_limit_used`. |
| `col` | Cost-of-living contribution. Tracks total lifestyle spend, for reporting. |
| `income_taxable` | Portion of income subject to the flat income-tax rate. Traditional withdrawals and taxable SSA benefits land here; pre-tax contributions subtract from it. |
| `capital_gains` | Earnings taxed at the capital-gains rate (`ContributeTaxedEarningsTaxed` accounts). |
| `earned_income` | Wages from Income accounts: the base for unlinked percent-of-income contributions. |
| `ssa_benefit` | Social Security received. Its taxable share is added to `income_taxable` at settlement. |
| `income` | Total income including non-taxable amounts. Deposited into `net` at end of year. |

## `YearlyTotals` — accumulated across all accounts

A collection of year-keyed `Table<u32>` time series.

| Field | Source | Notes |
|---|---|---|
| `net` | carried forward | Liquid cash balance. Income flows in, taxes and expenses flow out at end of year. Debt (negative net) rolls forward like any other balance. |
| `saving` | recomputed each year | Sum of Retirement + Savings account balances. |
| `hsa` | recomputed each year | Sum of HSA account balances. Kept separate from `saving` because HSA funds have different tax treatment. |
| `income` / `income_taxable` / `capital_gains` | reset each year | Accumulated from account impacts. |
| `expense` / `healthcare_expense` / `col` | reset each year | Accumulated from account impacts. |
| `tax_burden` | reset each year | Written during end-of-year settlement. Includes `penalty`. |
| `education_expense_total` | reset each year | Gross education costs, whoever paid them. |
| `college` / `debt` / `home_value` | recomputed each year | Sums of College balances, Loan + Mortgage balances, and home values. |
| `net_worth` | recomputed each year | `net + saving + hsa + college + home_value - debt`. |
