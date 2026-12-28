# Code review — Financial Planner (fpapp)

Reviewed 2026-12-27 at commit `e65a16d` (`main`). Focus: business logic in the `accounts` simulation engine, with a detailed check of the Social Security calculations.

> **Status:** every finding below was fixed on branch `review-fixes-and-features`, and all twelve suggested features (F1–F12) were then added on the same branch. The report is kept as written, as the record of what was found; the figures describe the code at `e65a16d`. See "Resolution" and "Features added" at the end.

## Summary

The engine is small, readable and well tested: 78 unit tests pass, `cargo clippy` is clean, CI covers format, lint, tests, the wasm build and a dependency audit. Input validation is thorough and errors carry useful context.

The problems are in the financial model, not the code quality. Four of them change retirement projections materially:

1. **Social Security benefits get no cost-of-living adjustment**, although the field is documented as "today's dollars". In the sample plan a $24,000 benefit is worth $11,463 of today's money when it starts in 2050.
2. **The Social Security tax calculation uses the wrong income figure.** The two-tier formula itself is correct, but it is fed total cash inflow instead of taxable income, and it is applied per account instead of per household.
3. **The "Fraction of Savings" withdrawal strategy ignores other income**, so it withdraws the full cost of living even when Social Security or a salary already covers part of it.
4. **Cash is never invested and shortfalls are never funded.** Surpluses pile up in a 0% cash balance (reaching $1.5M in the sample plan) and deficits simply go negative with no warning.

Every number in this report was produced by running the engine (a scratch program linked against the `accounts` crate), not estimated. Findings are numbered so they can be referenced; severity reflects the effect on a projection.

| Severity | Count | Findings |
|---|---|---|
| High | 6 | S1, S2, S3, W1, W2, W5 |
| Medium | 8 | S4, W3, W4, W6, W7, D1, D2, U1 |
| Low | 11 | S5, T1, T2, X1–X5, U2–U4 |

---

## 1. Social Security

Code: [accounts/src/ssa.rs](accounts/src/ssa.rs), settings in [accounts/src/inputs/settings.rs](accounts/src/inputs/settings.rs).

### What is correct

- **The taxable-benefit formula matches IRS Publication 915, Worksheet 1.** [ssa.rs:122-129](accounts/src/ssa.rs#L122-L129) computes
  `min(85% × (PI − high) + min(50% × (high − low), 50% × B), 85% × B)` above the upper threshold and `min(50% × (PI − low), 50% × B)` between the thresholds. I checked it line by line against the worksheet and against an independent implementation over a range of incomes; with a single benefit and wage-only income the results are identical.
- **Thresholds are not inflation-indexed**, which is right: $25,000/$34,000 (single) and $32,000/$44,000 (joint) are fixed in statute.
- **SSA accounts run last** in the year ([lib.rs:135-147](accounts/src/lib.rs#L135-L147)), so withdrawals made earlier in the same year are visible.
- **Mis-ordered thresholds and percentages are rejected** up front ([settings.rs:85-96](accounts/src/inputs/settings.rs#L85-L96)).

### S1 — No cost-of-living adjustment (High)

[ssa.rs:90-92](accounts/src/ssa.rs#L90-L92) pays `self.base` unchanged every year. The manual says *"Base Benefit ($): Annual benefit amount in today's dollars"*, and real benefits are indexed to CPI-W every year, so users will enter the figure from their SSA statement and expect it to hold its value.

Measured with 3% inflation and a $30,000 benefit:

| Year | Paid (nominal) | Value in start-year dollars |
|---|---|---|
| 2026 | $30,000 | $30,000 |
| 2036 | $30,000 | $22,323 |
| 2049 | $30,000 | $15,201 |

In `examples/sample_plan.json` the benefit starts 25 years after `yearStart`, so it is already worth less than half the entered amount on the first payment, while the living costs it is meant to offset have grown with inflation to $97,526 in that year.

**Fix:** index the benefit with `fixed_with_inflation(self.base, year, settings)`, the same helper expenses use. Optionally add a per-account COLA rate that defaults to `inflationBase`.

### S2 — Combined income is built from the wrong total (High)

[ssa.rs:116](accounts/src/ssa.rs#L116) uses `totals.get_income(year)`, which is every dollar deposited into cash that year. The IRS figure is adjusted gross income plus tax-exempt interest plus half the benefit. The two differ in four ways:

| Situation (single filer, $30,000 benefit) | Model: taxable benefit | IRS rules |
|---|---|---|
| $60,000 withdrawn from a Roth account | $25,500 | $0 |
| $60,000 withdrawn from after-tax savings (return of principal) | $25,500 | $0 |
| $40,000 wages with a $15,000 pre-tax 401(k) deferral | $22,350 | $9,600 |
| $60,000 of realised gains in a "Taxed Both Ways" account, no withdrawal | $0 | $25,500 |

The manual already lists the Roth case as a known simplification. The other three are not documented, and the savings-principal case affects anyone drawing down an ordinary savings account in retirement. The first two rows each produce $5,100 of tax per year that is not owed.

**Fix:** use `income_taxable + capital_gains` accumulated so far in the year (floored at zero) in place of `income`. Because SSA runs last, that total already contains wages, traditional withdrawals, pre-tax deductions and realised gains, and excludes Roth and principal. Note that the regression test [runner.rs:286-308](accounts/src/runner.rs#L286-L308) uses a Roth-status account and asserts the incorrect result, so it must be changed to a traditional account.

### S3 — Each SSA account is taxed in isolation (High for couples)

The comment at [ssa.rs:97-101](accounts/src/ssa.rs#L97-L101) accepts that a second SSA account sees the first one's full benefit as ordinary income. The effect is larger than "an accepted approximation" suggests, because the first account also ignores the second's benefit, and the 50% tier is granted to each account separately.

Two benefits of $24,000 and $12,000, joint thresholds $32,000/$44,000:

| Other income | Model: taxable benefits | IRS worksheet (combined $36,000) |
|---|---|---|
| $10,000 | $4,000 | $0 |
| $20,000 | $10,200 | $3,000 |
| $30,000 | $15,200 | $9,400 |
| $40,000 | $23,000 | $17,900 |
| $60,000 | $30,600 | $30,600 |

The error disappears at high incomes (both hit the 85% cap) and is largest for middle-income couples, who are the main users of a tool like this. The result also depends on account names, since accounts of one type are simulated alphabetically.

**Fix:** move the taxability calculation out of the account and into the year-end settlement in [runner.rs:130-137](accounts/src/runner.rs#L130-L137). Have each SSA account report only its benefit, sum the benefits in `YearlyTotals`, and apply the worksheet once per year. This also fixes S2 cleanly, because the settlement step sees the final taxable totals.

### S4 — Withdrawals are sized without knowing about the benefit (Medium)

Because SSA runs last, the "Fraction of Savings" strategy cannot see it. See W1.

### S5 — Smaller items (Low)

- The manual says the taxable fraction "is interpolated linearly between two income breakpoints". The code does not do that (correctly); the description should be replaced with the two-tier rule.
- The form label is "Base Benefit ($)" with tooltip "Base income from Social Security" ([egui/src/forms/ssa.rs:20-24](egui/src/forms/ssa.rs#L20-L24)). SSA statements quote monthly amounts; the label should say "annual".
- The default start year is `yearRetire`, which ties claiming to retirement. They are independent decisions, and the benefit amount depends on the claiming age (see feature F1).

### Not modelled

These are absent rather than wrong, and are listed under new features: claiming-age adjustment, the earnings test before full retirement age, spousal and survivor benefits, a trust-fund shortfall scenario, and state taxation of benefits.

---

## 2. Cash flow and withdrawals

### W1 — "Fraction of Savings" ignores other income (High)

[withdrawal.rs:55-93](accounts/src/inputs/withdrawal.rs#L55-L93) withdraws `cost of living × (account share of savings)`, grossed up for tax on traditional accounts. Nothing is subtracted for Social Security, pensions or wages.

Test case: $60,000 living costs, $30,000 Social Security, one $1.5M traditional account, 20% tax, 0% return.

| Year | Withdrawal | Tax | Cash balance | Savings |
|---|---|---|---|---|
| 2027 | $75,000 | $20,100 | −$5,100 | $1,425,000 |
| 2028 | $75,000 | $20,100 | $19,800 | $1,350,000 |
| 2040 | $75,000 | $20,100 | $318,600 | $450,000 |

The plan needs roughly $30,000 a year from savings after Social Security. It takes $75,000, pays tax on all of it, pushes the benefit into the 85% tier, and parks the excess in cash that earns nothing.

**Fix:** size the withdrawal on the *shortfall*: cost of living plus other expenses, minus income already received this year, minus an estimate of the benefit. The clean way is a two-pass year: simulate income, expenses and SSA first, then compute withdrawals against the remaining gap.

### W2 — "Fraction of Savings" pays nothing in the first simulated year (High)

The strategy reads the previous year's savings total ([withdrawal.rs:56-62](accounts/src/inputs/withdrawal.rs#L56-L62)), which does not exist for `yearStart`. In the case above the 2026 withdrawal is $0 and cash goes to −$30,000. Anyone already retired when the plan starts loses a full year of withdrawals.

**Fix:** use opening balances for the current year (which exist for every year, including seeded ones) rather than the previous year's closing totals.

### W3 — The savings pool includes accounts that are not paying (Medium)

The denominator is every Savings and Retirement balance ([runner.rs:116-127](accounts/src/runner.rs#L116-L127)), including accounts set to "Other" or outside their withdrawal window. With a $500k Roth on "Fraction of Savings" and a $500k emergency fund on "Other", only $30,000 of a $60,000 cost of living is withdrawn and cash falls to −$185,677 within five years.

**Fix:** restrict the denominator to accounts that use this strategy and are inside their withdrawal window in that year.

### W4 — Cost of living excludes several real outflows (Medium)

`col` is fed only by Expense accounts. Loan and mortgage payments, tax on Social Security and tax on capital gains are not included, so a retiree with a mortgage is under-funded by the full payment each year. Folding this into the shortfall approach in W1 resolves it.

### W5 — Cash earns nothing and is never reconciled with savings (High, design)

`net` is a running cash balance ([totals.rs:122-154](accounts/src/simulation/totals.rs#L122-L154)). Surplus income is not invested and deficits are not covered from savings. In the sample plan:

- cash reaches **$1,500,200** by 2049, uninvested, while savings hold $2.7M;
- nothing in the app flags a year in which cash goes negative, so a failing plan looks like a line dipping below zero on one chart.

**Fix:** add an optional sweep (surplus above a cash buffer goes to a chosen account) and a shortfall rule (draw from accounts in a user-defined order). Emit a warning naming the first year cash goes negative and the year savings are exhausted.

### W6 — Default templates double up the retirement year (Medium)

Year ranges are inclusive. The "+ Add" templates in [egui/src/nav.rs:243-366](egui/src/nav.rs#L243-L366) set income `endIn` and contribution `endIn` to `yearRetire`, and withdrawal `startOut` and SSA `startIn` to `yearRetire` as well. The manual recommends the same. In the sample plan's retirement year (2050), total income is $335,365: a full $209,378 salary, plus Social Security, plus account withdrawals, while living costs are already scaled down to the retirement level.

**Fix:** default income and contribution end years to `yearRetire-1` and update the manual. The doc comment on [retirement.rs:25](accounts/src/retirement.rs#L25) already says this is the usual choice.

### W7 — Raises compound from the job's start year, not from today (Medium)

[income.rs:113-117](accounts/src/income.rs#L113-L117) computes `base × raise^(year − start_in)`. "Base Pay" is documented as today's dollars, but a user who enters the real start year of their job gets every past raise applied again. With base $100,000, 3% raises and a 2016 start, income in the first simulated year (2026) is $134,392.

**Fix:** use `year − max(start_in, year_start)` as the exponent.

---

## 3. Debt

### D1 — Annual interest timing overstates borrowing cost (Medium)

[mortgage.rs:136-144](accounts/src/mortgage.rs#L136-L144) accrues a full year of compounded interest on the opening balance and only then applies twelve months of payments. [loan.rs:110-115](accounts/src/loan.rs#L110-L115) does the same with simple annual interest. The manual calls the effect "slightly overstated".

Measured on a $300,000 mortgage at 6.5%, paying the true 30-year amount ($1,896.20 a month):

| | Model | Actual amortisation |
|---|---|---|
| Balance after 30 years | $61,762 | $0 |
| Final payment year | year 34 | year 30 |
| Total paid | $753,119 | $682,632 |

That is four extra years of payments and about 10% more cost. A user who enters their real payment and payoff year gets a "balance still outstanding" warning for a loan that is in fact on schedule.

**Fix:** apply payments within the year in closed form. With periodic rate `i = rate / n` and periodic payment `m`, the year-end balance is `B·(1+i)^n − m·((1+i)^n − 1)/i`. It is still one calculation per year and reproduces the lender's schedule exactly.

### D2 — Escrow disappears when the mortgage is paid off (Medium)

[mortgage.rs:150](accounts/src/mortgage.rs#L150) stops charging escrow once the balance reaches zero. Property tax and homeowner's insurance continue for as long as the home is owned, so retirement costs are understated unless the user knows to add a separate expense. Escrow is also held constant in nominal terms, and `home_value` never appreciates.

**Fix:** keep charging an inflation-indexed property cost after payoff (or create a linked expense), and let the home value grow at a configurable rate.

---

## 4. Tax

- **T1 (Low, documented).** One flat rate applies to every dollar. This overstates tax most in retirement, where effective rates are low, and it makes the tax gross-up in "Fraction of Savings" too large. See feature F3.
- **T2 (Low).** "Taxed Both Ways" taxes all earnings at the capital-gains rate each year. Interest on a bank savings account is ordinary income, and the default tax status for a new Savings account is this one ([nav.rs:364](egui/src/nav.rs#L364)).
- Contribution limits, required minimum distributions and early-withdrawal penalties are not modelled (features F5).

---

## 5. Data semantics and documentation

- **X1 (Low). "Fixed" amounts are nominal, but labelled "today's dollars".** Tooltips and doc comments say "[in today's dollars]" for every amount; only "Fixed + Inflation" behaves that way. The sample plan's medical costs stay at $3,000 for 65 years. Other drift: the manual says "Draw Down to Zero" gives *equal* withdrawals, but `balance / years remaining` rises each year when returns are positive; [accounts/README.md](accounts/README.md) says negative year results clamp to 0, the code clamps to `yearStart`.
- **X2 (Low). Historical contribution, earnings and withdrawal tables are added to, not replaced.** For a seeded year inside the simulation, `ensure_year` keeps the recorded amount ([table_groups.rs:42-46](accounts/src/simulation/table_groups.rs#L42-L46)) and the account then calls `update`, which adds the computed amount on top. The chart shows the sum.
- **X3 (Low). HSA inconsistencies.** The employer contribution is always inflation-indexed ([hsa.rs:143-144](accounts/src/hsa.rs#L143-L144)) while a "Fixed" employee contribution is not, and the HSA "Contributions" series includes the employer amount whereas Retirement keeps them separate.
- **X4 (Low). Unlinked "% of Income" depends on simulation order.** It uses income accumulated so far in the year, so a Savings account's percentage is applied to wages plus same-year retirement withdrawals, and between two Retirement accounts the result depends on their names.
- **X5 (Low). `accounts/bindings/*.ts` is dead.** These files were generated by ts-rs for the retired Tauri front end. Nothing references or regenerates them.

---

## 6. User interface

- **U1 (Medium). No unsaved-changes protection.** "New" and "Open" replace the plan immediately ([nav.rs:181-196](egui/src/nav.rs#L181-L196)) and closing the window is not intercepted. The app has no notion of "modified since last save"; `dirty` only means "needs re-simulation".
- **U2 (Low).** Dollar fields accept negative values ([widgets.rs:25-40](egui/src/widgets.rs#L25-L40)). The engine then rejects the whole plan and the dashboard goes blank. Clamp at the widget.
- **U3 (Low).** In the historical table, changing a row's year to one that already exists silently drops a row, and a new first row defaults to the hard-coded year 2024 ([widgets.rs:383-399](egui/src/widgets.rs#L383-L399)).
- **U4 (Low).** Only four warnings are shown in the sidebar, with no way to see the rest.

---

## 7. Tests

The suite is good at regression coverage and weak at whole-plan correctness.

- `sample_plan_runs` only asserts that the run succeeds. A golden-value test on a few years of the sample plan would have caught W6.
- No test has more than one SSA account, and the one runner-level SSA test asserts the behaviour described in S2.
- Add a conservation invariant: for every year, the change in cash plus the change in all balances should equal income plus earnings and employer contributions, minus tax, expenses and interest. This would catch money being created or lost (as with College withdrawals, which currently leave the model by design).
- Add a mortgage test against a published amortisation schedule.

---

## 8. Recommended order of work

1. **S1** — index the benefit. One line, largest effect.
2. **S2 + S3** — move Social Security taxability into the year-end settlement and base it on taxable income.
3. **W2, W3, W7, W6** — small, isolated fixes.
4. **D1** — closed-form intra-year amortisation.
5. **W1 + W4 + W5** — shortfall-driven withdrawals, sweep, and a depletion warning. This is the largest change and makes the tool answer "does my money last?" directly.
6. **U1** — unsaved-changes guard.

---

## 9. New features

| # | Feature | Why |
|---|---|---|
| F1 | **Social Security estimator.** Enter the benefit at full retirement age and a claiming age; apply the reduction or delayed credit (about 70% at 62 and 124% at 70 for a full retirement age of 67). Add a spousal benefit (up to 50% of the other spouse's) and a survivor step-up. | Claiming age is the main Social Security decision and the app cannot currently compare options. |
| F2 | **Benefit-cut scenario.** A setting that scales benefits from a chosen year (trustees' projections imply roughly a 20% cut in the mid-2030s under current law). | Lets users stress-test the plan. |
| F3 | **Filing status, brackets and standard deduction.** Filing status would also select the Social Security thresholds automatically. | Removes the largest documented simplification. |
| F4 | **Real-dollar view.** A toggle that deflates every chart to start-year dollars. | Nominal figures 40 years out are hard to interpret. |
| F5 | **Account rules.** Required minimum distributions, contribution limits with catch-up amounts, the 10% early-withdrawal penalty, Roth conversions. | All have first-order effects on tax in retirement. |
| F6 | **Plan-health summary.** First year cash goes negative, year savings run out, balance at end of plan, lifetime tax. | The dashboard shows lines but no verdict. |
| F7 | **Variable returns.** Monte Carlo or historical-sequence runs with a success probability. | A single fixed return hides sequence-of-returns risk. |
| F8 | **Scenario comparison.** Overlay two plan files or two settings variants. | The manual already suggests separate files per scenario. |
| F9 | **Household model.** Separate birth year, retirement age and end age per person. | Needed for F1 and for couples of different ages. |
| F10 | **Net worth.** Home equity with appreciation, less debts, plus all accounts. | No chart combines assets and liabilities today. |
| F11 | **Linked education expense.** Let a College account pay a flagged expense, the way HSAs pay healthcare. | Removes the "don't double-count tuition" caveat. |
| F12 | **One-off events and CSV export.** Windfalls, purchases, and a year-by-year table export. | Common planning needs with small implementation cost. |

---

## Verification notes

- `cargo test -p accounts`: 78 passed. `cargo clippy -p accounts --all-targets`: clean.
- Figures in sections 1–3 come from running the engine through its public `accounts::run` API with minimal plans, and from `examples/sample_plan.json` unmodified.
- The egui crate was read but not exercised interactively; findings U1–U4 are from the code.
- Tax-law figures quoted (thresholds, claiming-age factors) are long-standing statutory values. Check any year-specific limit against current IRS and SSA publications before hard-coding it.
- No source files were changed by this review.

---

## Resolution

| Finding | What changed |
|---|---|
| S1 | Benefits are indexed from `yearStart` by a per-account cost-of-living adjustment that defaults to `inflationBase`. |
| S2, S3 | Taxability moved out of the account into year-end settlement (`YearlyTotals::settle_ssa_tax`): one IRS worksheet per year over taxable income plus realised gains and the combined benefits. |
| S4, W1, W4 | "Fraction of Savings" is now "Cover Shortfall": it withdraws expenses plus debt payments plus tax, less income and spare cash. SSA accounts run before it. The tax gross-up includes tax on benefits the withdrawal makes taxable. |
| W2, W3 | The shortfall is shared by opening balance among only the accounts using the strategy inside their withdrawal window, so it works in the first year and ignores bystander accounts. |
| W5 | New cash rules in Settings: buffer, sweep surplus into a savings account, cover shortfalls from savings in a chosen order. Warnings name the first year cash goes negative and the year savings run out. |
| W6 | Templates, sample plan and manual end work and contributions at `yearRetire-1`. |
| W7 | Raises compound from the later of the job's start and `yearStart`. |
| D1 | Loans and mortgages are amortised period by period (`amortize_year`); a 30-year mortgage now pays off in 30 years. |
| D2 | Escrow rises with inflation and, by default, continues after payoff. Home value can appreciate. |
| S5, X1 | Labels, tooltips, manual and README corrected. |
| T2 | New tax status "Taxed Yearly (interest as income)". |
| X2 | Simulated flows replace, rather than add to, recorded ones. |
| X3 | HSA employer contribution follows the contribution type and has its own chart series. |
| X4 | Unlinked "% of Income" uses wages only. |
| X5 | `accounts/bindings/` removed. |
| U1 | Unsaved-changes indicator and a confirmation before New, Open or closing the window. |
| U2–U4 | Dollar fields clamp at zero; the history table refuses duplicate years and defaults to the current year; all warnings are reachable. |
| Tests | Golden values for the sample plan, household SSA cases, a cash/balance reconciliation invariant, and amortisation checked against a standard schedule. |

---

## Features added

| # | What was built | Known limits |
|---|---|---|
| F1 | SSA accounts take an optional claiming age and full retirement age; `base` is then the full-retirement-age benefit and the statutory early / delayed factor is applied. Linking two SSA accounts adds the spousal top-up and the survivor step-up. Linking an income account applies the earnings test. | Whole years of age. Spousal and survivor benefits are "the larger of the two". Withheld benefits are not repaid after full retirement age. |
| F2 | Settings: benefit cut percentage from a chosen year. | One cut, applied to every benefit. |
| F3 | Settings: tax by flat rates or by 2025 federal brackets, standard deduction and capital-gains tiers for the filing status, indexed by inflation. A button sets the SSA thresholds for the status. | Federal only: no state tax, FICA, itemising, credits or age-65 deduction. T1 is resolved by this. |
| F4 | Dashboard "Today's dollars" toggle deflates every chart and the summary to `yearStart` dollars. | Dashboard only; account charts and the CSV stay nominal. |
| F5 | Retirement accounts: contribution limit with catch-up from 50, required minimum distributions (Uniform Lifetime Table, start age 73 or 75), 10% early-withdrawal penalty, and a yearly conversion to another retirement account, taxed when it leaves a Traditional account. HSA: combined limit with catch-up from 55. | The penalty covers scheduled withdrawals, not those made by the cover-shortfall rule. Limits are user-entered and rise with plan inflation. |
| F6 | `YearlyTotals::summary()` and a plan-health box at the top of the dashboard. | |
| F7 | `run_monte_carlo`: seeded, reproducible runs with one market shock per year; success rate and 10th / 50th / 90th percentile bands on the dashboard. | Normal, independent yearly returns; all accounts move together; inflation and spending do not vary. |
| F8 | Dashboard "Compare With..." overlays a second plan file as dashed lines without disturbing the open plan. | One comparison at a time. |
| F9 | Settings: optional spouse with their own birth year, retirement age and end age. The plan runs to the later death; accounts have an owner; new year keywords `spouseRetire` and `spouseDie`. | Two people. Expenses do not change automatically at the first death. |
| F10 | Net-worth, debt, home-value and college totals each year, with a dashboard chart. | Homes are those entered on a Mortgage account. |
| F11 | Expenses can be marked as education; College accounts pay them first (new withdrawal type "Pay Education Expenses") and cash pays the rest. | Non-qualified withdrawals are not modelled. |
| F12 | New account type for one-off windfalls and purchases; "Export CSV..." writes the year-by-year totals. | |

The sample plan now uses a spouse, linked Social Security accounts with a claiming age, an education expense paid from the 529, and a one-off purchase. Verification after the features: `cargo test --workspace` (accounts 182, UI 29), `cargo clippy --workspace --all-targets -- -D warnings` and the wasm32 clippy build are clean.

Added afterwards: a Social Security account can estimate its benefit from earnings (`benefitSource: estimate`, [accounts/src/ssa_estimate.rs](accounts/src/ssa_estimate.rs)) using the AIME/PIA formula with the published wage index and taxable maximum, or be switched off; the entered figure remains available as an override. Saved plans now write every setting, including defaults.
