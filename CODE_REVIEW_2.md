# Code review, round 2

Reviewed 2026-12-28 at commit `b2c6c63` (`review-fixes-and-features`). This follows [CODE_REVIEW.md](CODE_REVIEW.md), whose findings were all fixed. It covers the whole codebase again, with extra attention to what was added since: the Social Security estimate, the editable tax table, HSA cover, and the save-file changes.

Findings come from reading the code. Three are marked *suspected* because they depend on runtime behaviour that was not exercised.

Nothing was fixed when this review was written. The findings and features have since been worked through; [Status](#status) below says what was done and what was not. The rest of the document is the review as written, so its line references are to commit `b2c6c63`.

## Status

**Findings.** All 36 have been addressed.

| Finding | State |
|---|---|
| E1-E11, E13, E14 | Fixed. E6 through the home purchase and sale fields (N5). In E13, "contributions earn nothing in the year they are made" and "a survivor receives nothing extra until their own benefit has started" remain as documented simplifications. |
| E12 | Fixed in a follow-up: a limit can be shared across one person's 401(k)-type accounts or IRAs (`limitShared`), and the Checks page points out a person with several accounts each on its own limit. Contributions are still allowed in years with no earned income. |
| S1-S3, S5 | Fixed. S5: fewer than ten years of earnings gives no benefit; every chosen Income account still counts as covered wages. |
| S4 | Fixed in a follow-up: an estimate is worked out again each year its owner has earnings after claiming. |
| S6 | Spot-checked against IRS and CMS publications on 2026-12-28: the tax tables, standard and age-65 deductions, 401(k), IRA and HSA limits, the 2025-2027 taxable maximum and the Medicare premiums all agree, and 2027 limits were added. The market history now uses the NYU Stern (Damodaran) table. **Not re-checked:** the wage index and the taxable maximum before 2025, because ssa.gov refuses automated reads. All are listed on the Built-in Figures page with year and source. |
| U1-U16 | Fixed. U2 and U16 were fixed from reading the code and have still not been exercised in a browser or the running app. |

**Features.** All 21 have an implementation; these parts were left out.

| Feature | Left out |
|---|---|
| N3 | State tax is one flat rate, not brackets. Payroll tax treats every Income account as wages. |
| N5 | Renting is left to an Expense account. |
| N14 | The figures are shown on one page but still live in four source files. |
| N16 | Only the replay-history mode. No separate stock and bond volatility, no variable inflation. |
| N20 | Autosave and `.bak` files are desktop only. |
| N21 | The report is a self-contained web page to print, not a PDF. |

A follow-up round added the temporary deduction for over-65s (N4), tax on a home-sale gain (N5), the couples' claiming grid and break-even ages (N8), a market-drop scenario (N12), restoring an autosave from the sidebar (N20), the larger 401(k) catch-up at 60 to 63, the couple's threshold for the additional Medicare tax, closed accounts, the Yearly Update page, balance estimates and rollovers.

**Checks run.** 224 engine tests and 52 UI tests pass; `cargo fmt --check` and `clippy -D warnings` are clean for desktop and wasm. The new pages and forms are rendered by a test, but nothing was clicked through by hand in the desktop app or a browser.

---

## Summary

The simulation core holds up. Amortisation, inflation handling, inclusive year ranges, the Social Security tax worksheet, the benefit formula, the tax-bracket arithmetic and the Monte Carlo generator were all re-traced and are correct (see [What was checked and is correct](#what-was-checked-and-is-correct)).

The problems worth fixing first are in the UI's handling of plan data, not in the maths:

1. **Deleting an account can leave the plan unable to load** (U1). An older plan with no cash rules gets a `null` written into it, and every analysis then fails.
2. **In the browser, Save after New can overwrite the previously opened file** (U2).
3. **Opening any JSON file replaces the plan, and a non-object file crashes the app** (U3).
4. **There is no way to enter the cash you hold today** (E1). The plan starts at zero cash and fills the buffer from savings in year one, which is taxed if it comes from a pre-tax account.
5. **Withdrawals made to cover a cash shortfall skip the early-withdrawal penalty** (E2), so a plan that leans on them before 59½ understates its tax.

Counts: 3 high, 13 medium, 20 low.

| Area | High | Medium | Low |
|---|---|---|---|
| Engine | 0 | 6 | 8 |
| Social Security estimate | 0 | 2 | 4 |
| User interface | 3 | 5 | 8 |

---

## 1. Engine

### E1 — No starting cash balance (Medium)

[accounts/src/simulation/totals.rs:134](accounts/src/simulation/totals.rs#L134), [accounts/src/runner.rs:98-122](accounts/src/runner.rs#L98-L122)

Cash (`net`) starts at zero in the first year and there is no setting for what you hold today. With a cash buffer and "cover shortfalls" on, the first year's settlement withdraws the whole buffer from savings.

Example: buffer $20,000, the only savings is a Traditional 401(k), flat 22% tax. Year one withdraws about $25,600 from the 401(k) and pays about $5,600 of tax to create a buffer the household already has in its checking account.

Fix: add `cash.balance` (today's cash) to the cash settings and seed `net` with it.

### E2 — Shortfall-cover withdrawals are never penalised (Medium)

[accounts/src/retirement.rs:201-209](accounts/src/retirement.rs#L201-L209), [accounts/src/runner.rs:98-122](accounts/src/runner.rs#L98-L122)

The 10% early-withdrawal penalty is charged inside `simulate` on scheduled withdrawals only. `withdraw_extra`, used at year end to cover a shortfall, takes money from a Traditional account before 59½ with no penalty, and the gross-up does not allow for one.

Example: penalty rule on, age 50, a $30,000 shortfall covered from a Traditional account at 22% tax. The plan withdraws $38,462 and pays $8,462. With the penalty it should withdraw about $44,118 and pay $14,118.

Fix: have `withdraw_extra` report a penalty for the owner's age, and include the penalty rate in the gross-up.

### E3 — Sweeping cash into a pre-tax savings account taxes it twice (Medium)

[accounts/src/runner.rs:401-419](accounts/src/runner.rs#L401-L419), [accounts/src/savings.rs:130-149](accounts/src/savings.rs#L130-L149)

The sweep target only has to be a Savings account. If its tax status is "pre-tax, taxed when used", after-tax cash goes in with no deduction and comes out as taxable income.

Example at 20% flat tax: $10,000 of surplus (already taxed) is swept in 2025. A $10,000 shortfall in 2026 pulls $12,500 back out and pays $2,500 on it.

Fix: reject a pre-tax sweep target in `validate_cash_settings` and leave such accounts out of the picker.

### E4 — Monte Carlo "success" and Plan Health disagree (Medium)

[accounts/src/monte_carlo.rs:76-81](accounts/src/monte_carlo.rs#L76-L81), [accounts/src/simulation/totals.rs:119-121](accounts/src/simulation/totals.rs#L119-L121)

Plan Health calls a plan funded when cash never goes negative. Monte Carlo calls a trial a success when cash plus savings never goes negative. With "cover shortfalls" off and withdrawals too small, cash can reach -$300,000 while $2M sits in a retirement account: Plan Health says the money runs out, Monte Carlo says 100%.

The Monte Carlo measure also counts pre-tax balances at face value.

Fix: use one definition. With "cover shortfalls" on, negative cash already means savings are exhausted, so "cash never negative" works for both.

### E5 — "Fixed + Inflation" mortgage payment counts the escrow rise twice (Medium)

[accounts/src/mortgage.rs:198-213](accounts/src/mortgage.rs#L198-L213)

The scheduled payment is inflated as a whole, but only today's escrow is subtracted before the inflated escrow is added back.

Example: payment $30,000 including $6,000 escrow, 3% inflation, year 10. The user asked for $40,317; the plan pays $42,381. The extra goes to principal, so it is a cash-flow error and an early payoff, not lost money. The plain "Fixed" type is correct.

Fix: subtract the current year's escrow when the payment type is `FixedWithInflation`.

### E6 — A home is never sold, and a future purchase adds equity for free (Medium)

[accounts/src/mortgage.rs:147-152](accounts/src/mortgage.rs#L147-L152)

A home counts toward net worth from the mortgage's start year to the end of the plan. There is no sale. A user who models selling with a windfall Event has both the proceeds and the home in net worth from then on.

The reverse also happens: a mortgage that starts in 2030 with a $400,000 balance on a $500,000 home adds about $180,000 of net worth that year with no cash leaving, unless the user also adds a purchase Event for the down payment.

Fix: see feature N5 (buy and sell a home).

### E7 — Losses on an "earnings taxed as income" account offset wages without limit (Low)

[accounts/src/savings.rs:214-218](accounts/src/savings.rs#L214-L218)

A negative year on a capital-gains account is floored at zero. A negative year on an "earnings taxed as income" account is subtracted from wages. This shows up in Monte Carlo trials: wages $150,000 and a $1M account losing 5% gives taxable income of $100,000.

Fix: floor the earnings at zero for that status.

### E8 — The HSA catch-up allowance is raised with inflation (Low)

[accounts/src/hsa.rs:211](accounts/src/hsa.rs#L211), [accounts/src/rules.rs:21](accounts/src/rules.rs#L21)

The $1,000 catch-up is fixed in law and not indexed, as the comment in `rules.rs` says, but the cap inflates `limit + catch_up` together. Over 20 years at 3% the catch-up becomes $1,806. The manual says both rise, so the manual needs the same correction.

### E9 — Spousal benefit uses "the larger of the two" (Low)

[accounts/src/ssa.rs:264-274](accounts/src/ssa.rs#L264-L274)

The rule is the worker's own reduced benefit plus a reduced top-up of the difference. The code takes the larger of the own benefit and the reduced spousal benefit.

Example, both claimed at 62 with full retirement age 67: own full benefit $800, spouse's $2,000. Correct: $560 + ($1,000 - $800) x 65% = $690. The code gives max($560, $650) = $650.

The manual already describes this as a simplification. The exact rule is a few lines.

### E10 — Inputs that silently do nothing (Low)

- **An Event outside the plan's years never happens**, with no warning ([accounts/src/event.rs:112-114](accounts/src/event.rs#L112-L114)). A purchase dated one year before `yearStart` vanishes.
- **A stale balance is used as it stands** ([accounts/src/simulation/table_groups.rs:33-37](accounts/src/simulation/table_groups.rs#L33-L37)). A loan whose last recorded balance is from 2022 opens 2025 at that figure, with no interest or payments in between.
- **An unreadable percentage becomes 0%** ([accounts/src/inputs/percent.rs:27-30](accounts/src/inputs/percent.rs#L27-L30)). `"5%"` or `"inflationbase"` in a hand-edited file gives a 0% return with only a log line.
- **`NaN` and `inf` pass validation** ([accounts/src/error.rs:75](accounts/src/error.rs#L75)), because the checks are written as `value <= limit`.

Fix: warn for the first two, and make the last two configuration errors.

### E11 — Retirement cost-of-living scaling applies to every expense by default (Low)

[accounts/src/expense.rs:129-133](accounts/src/expense.rs#L129-L133)

A $5,000 Medicare-premium expense that starts at retirement is charged at $4,000 with the default 80%. It is documented and can be switched off per expense, but it is easy to miss. Default it off for healthcare and education expenses.

### E12 — Contribution rules are per account (Low)

[accounts/src/retirement.rs:266-277](accounts/src/retirement.rs#L266-L277)

The 401(k) and IRA limits apply per person across all their accounts; the plan applies them per account. Contributions are also allowed in years with no earned income. Both need a deliberate misconfiguration to matter.

### E13 — Other approximations worth knowing (Low)

- The earnings-test limit is raised with inflation; the law raises it with wages ([accounts/src/ssa.rs:277-283](accounts/src/ssa.rs#L277-L283)).
- A survivor receives nothing extra until their own benefit has started.
- Contributions earn nothing in the year they are made; returns apply to the opening balance only.
- Money taken from an after-tax savings account realises no gain. The model taxes such accounts' earnings every year instead, which overstates tax early and understates it late (feature N2).
- Filing status stays "married filing jointly" after a spouse dies (feature N4).

### E14 — Stale doc comments (Low)

- "Numbers less than 100 are assumed to be a percentage" in [savings.rs:29](accounts/src/savings.rs#L29), [college.rs:28](accounts/src/college.rs#L28) and [hsa.rs:43](accounts/src/hsa.rs#L43) is no longer true.
- [inputs/contribution.rs:22-24](accounts/src/inputs/contribution.rs#L22-L24) says the income passed in is the linked account's; Savings, College and HSA pass household wages.
- [accounts/README.md](accounts/README.md) says HSA contributions "follow the account's tax status", but only one status is accepted.

---

## 2. Social Security estimate

The formula itself is right: capping, indexing to the age-60 wage level, best 35 years over 420 months, bend points, rounding, and restating in today's dollars all match the published method, and the 2023, 2025 and 2026 bend points are reproduced.

### S1 — "Use this as my own figure" can change the payments (Medium)

[egui/src/forms/ssa.rs:115-119](egui/src/forms/ssa.rs#L115-L119)

When the estimate has no claiming age, the engine adjusts it for the owner's age in the start year. The button fills in a claiming age of 67 regardless.

Example: start year `yearRetire` at age 65, so the plan pays 86.7% from 65. After the button it pays 100% from 67. The tooltip says the payments stay the same.

Fix: set the claiming age to `estimate.claim_age`, which the engine already reports.

### S2 — Assumed past years overstate early-career pay (Medium)

[accounts/src/ssa.rs:395-427](accounts/src/ssa.rs#L395-L427)

Years with nothing on record are filled in at the same share of the average wage as the owner earns now. Most people earn a smaller share at 22 than at 45, so for a mid-career user with no earnings record the estimate is high. The effect is limited by the 35-year selection and disappears once the statement's earnings are entered.

Fix: scale assumed years by a typical age-earnings profile, or show a prominent "enter your earnings record for a closer figure" note when assumed years are more than a handful.

### S3 — Full retirement age is not taken from the birth year (Low)

The form defaults to 67. Anyone born from 1955 to 1959 has a full retirement age between 66 and 2 months and 66 and 10 months, and must know to change it. Derive the default from the owner's birth year.

### S4 — Work after claiming does not raise the benefit (Low)

[accounts/src/ssa.rs:393](accounts/src/ssa.rs#L393)

Earnings are counted up to the year before the benefit starts. Real benefits are recomputed each year if later earnings displace a lower year. This only matters for someone who claims and keeps working.

### S5 — Eligibility is assumed, and all income counts (Low)

There is no check for the 40 credits (about ten years of work) needed to qualify, and every Income account chosen is treated as covered wages, including income that pays no Social Security tax.

### S6 — Built-in figures: sources and gaps (Low)

| Figure | Years | Source | Note |
|---|---|---|---|
| Average wage index | 1951-2024 | Wikipedia | ssa.gov blocks automated reads. 2025 should be published by now and can be added. |
| Taxable maximum | 1998-2027 | Wikipedia | Earlier years are back-cast from the wage index, within about 5%. The published figures back to 1951 would remove the error for older workers. |
| Tax brackets and deduction | 2025, 2026 | IRS | |
| Capital-gains thresholds | 2026 | Tax Foundation | |
| All tax figures | 2027 | Tax Foundation | Cites Rev. Proc. 2026-35, which could not be read directly. |
| HSA limits | 2025, 2026 | 2026 from memory | Not confirmed by a fetched source. No 2027 figures. |
| 401(k) and IRA limits | 2025 | Hard-coded in the form | See U6. |

These deserve one spot check against the primary sources, and a single file that holds all yearly figures so a new year is one edit (feature N14).

---

## 3. User interface

### U1 — Deleting an account can make the plan unloadable (High)

[egui/src/app.rs:382](egui/src/app.rs#L382), [egui/src/app.rs:391-397](egui/src/app.rs#L391-L397)

Indexing a `serde_json::Value` mutably inserts `null` for a missing key. For a plan with no `cash` settings, or `cash` without `shortfallOrder`, the delete cleanup leaves `"shortfallOrder": null`. The engine expects a list and refuses the plan.

What the user sees: open an older plan, delete any account before visiting Settings, and every analysis fails with "Parse error: invalid type: null, expected a sequence". Settings does not repair it, and Save writes the broken file.

The same pattern at line 382 adds `"earningsAccounts": null` to every non-Social-Security account. That is harmless to the engine but clutters the file.

Fix: use `get_mut(...)` chains for read-or-maybe-change access; never `[...]` on a `&mut Value`.

### U2 — In the browser, Save after New can overwrite the last opened file (High)

[egui/src/platform/file_io.js:104](egui/src/platform/file_io.js#L104), [egui/src/platform/web.rs:97-106](egui/src/platform/web.rs#L97-L106), [egui/src/nav.rs:226-235](egui/src/nav.rs#L226-L235)

This applies to browsers with file-system access (Chrome, Edge). The JavaScript side remembers the handle of the open file. New clears the app's file name but not that handle, and the Rust side ignores the path it is passed.

What the user sees: open `retirement.json`, click New, build a different plan, click Save. The new plan is written over `retirement.json` with no dialog.

A second case: the handle is stored before the file is parsed, so opening a file that fails to parse leaves Save pointed at it.

This was found by reading; it has not been reproduced in a browser.

Fix: clear the handle on New, and store it only after the file has loaded.

### U3 — Any JSON file replaces the plan, and some crash the app (High)

[egui/src/app.rs:129-140](egui/src/app.rs#L129-L140)

Open accepts anything that parses as JSON.

- A file whose top level is a list or a string: clicking Settings panics ("cannot access key in JSON array").
- An unrelated object such as `package.json`: it becomes the plan, Settings writes default keys into it, and Save overwrites that file.

Fix: require an object with `settings` and `accounts` objects before replacing the open plan; otherwise report "not a plan file".

### U4 — Choosing "None" as a conversion target breaks the plan (Medium)

[egui/src/forms/retirement.rs:125-133](egui/src/forms/retirement.rs#L125-L133), [egui/src/forms/mod.rs:219-221](egui/src/forms/mod.rs#L219-L221)

The shared account picker offers "None", which writes `null`. A conversion's target is required, so the plan fails with "invalid type: null, expected a string". Either hide "None" for this field or have it remove the conversion.

### U5 — Year/amount tables: negative amounts, and edits that can land on the wrong row (Medium)

[egui/src/widgets.rs:329-333](egui/src/widgets.rs#L329-L333), [egui/src/widgets.rs:365-386](egui/src/widgets.rs#L365-L386)

- The amount cell has no lower bound. Dragging a balance below zero replaces the dashboard with "historical table value for year N is negative".
- *Suspected:* rows are re-sorted every frame and cells are identified by position. Typing a new year digit by digit moves the row while focus stays put, so the remaining keystrokes edit a different row. This affects Historical Data on every account and the Social Security earnings record. It needs checking in the running app.

Fix: clamp amounts at zero where the engine requires it, commit a year only when editing ends, and keep row order stable while a cell has focus.

### U6 — 401(k) and IRA limits are fixed at 2025 values (Medium)

[egui/src/forms/retirement.rs:26](egui/src/forms/retirement.rs#L26)

The HSA form now uses a per-year table; the retirement form still fills in $23,500 and $7,500 whatever year the plan starts. Use the same table approach, and distinguish 401(k) from IRA.

### U7 — A custom shortfall order hides accounts added later (Medium)

[egui/src/settings_view.rs:750-768](egui/src/settings_view.rs#L750-L768)

Once an order has been set, only the accounts in it are shown and used. A savings account added afterwards is never drawn on and does not appear in the list. Show the missing accounts, or append them whenever the order is written.

### U8 — Messages overwrite each other (Medium)

[egui/src/app.rs:146-174](egui/src/app.rs#L146-L174), [egui/src/app.rs:222](egui/src/app.rs#L222)

One field holds both analysis errors and file errors.

- A successful Save clears a live analysis error, and the dashboard then says "Open a data file to see the dashboard".
- A failed Save message is erased by the next analysis run, which can be a quarter of a second later.

Keep the two kinds of message separately.

### U9 — "Unsaved changes" comes back right after saving (Low)

[egui/src/app.rs:244-248](egui/src/app.rs#L244-L248)

The flag is set on every frame while a re-analysis is pending. Editing a field and clicking Save directly writes the edit, then marks the plan unsaved again. Set the flag once, when the edit happens.

### U10 — Dashboard details (Low)

- In "Today's dollars", "Savings peak" shows the year of the nominal peak, deflated, not the real peak ([egui/src/dashboard.rs:276-280](egui/src/dashboard.rs#L276-L280)).
- A compared plan is deflated with the open plan's start year and inflation ([egui/src/dashboard.rs:113-117](egui/src/dashboard.rs#L113-L117)).
- CSV export is always in future dollars, without saying so.
- The comparison overlay survives New and Open.

### U11 — Changing or removing a spouse leaves loose ends (Low)

- Switching an account's Owner to Spouse leaves `yearRetire` and `yearDie` in its dates, so a spouse's income or benefit ends on the primary's dates unless edited to `spouseRetire` / `spouseDie`.
- Unticking "Plan for two people" discards the spouse's details without asking and leaves accounts owned by a spouse who no longer exists; the engine uses your age for them and warns only for Social Security.

### U12 — File handling on the desktop (Low)

- Save writes straight over the plan ([egui/src/platform/native.rs:84](egui/src/platform/native.rs#L84)). Write to a temporary file and rename, so a crash cannot truncate the plan.
- A file starting with a byte-order mark fails with an opaque parse error ([egui/src/platform/native.rs:19](egui/src/platform/native.rs#L19)). PowerShell writes these by default.

### U13 — The browser has no unsaved-changes guard (Low)

[egui/src/app.rs:272-273](egui/src/app.rs#L272-L273) says a browser gives no chance to ask. A `beforeunload` handler does.

### U14 — Input limits that do not match the engine (Low)

- Percent fields accept "nan" and "inf", which become `null` and break the plan ([egui/src/widgets.rs:254](egui/src/widgets.rs#L254)).
- A year offset is read as a 64-bit number but the engine's is 32-bit; `yearRetire + 5` with spaces is rejected ([egui/src/widgets.rs:203](egui/src/widgets.rs#L203)).
- Mortgage "Compound Periods" allows 0, which the engine rejects ([egui/src/forms/mortgage.rs:33](egui/src/forms/mortgage.rs#L33)).
- Inflation is limited to 0-20% in the form; the engine allows deflation.

### U15 — Starting balances are hard to find (Low)

A loan, mortgage or savings balance can only be entered as a Historical Data row, and nothing on the form says so. A new mortgage starts with no balance and a $2,000 annual payment. Add a "Balance today" field that writes the row.

### U16 — Sidebar footer can be pushed off screen (Low, suspected)

[egui/src/nav.rs:44-46](egui/src/nav.rs#L44-L46) reserves 48 pixels below the account tree for two rows of buttons, the unsaved marker, the error text and the warnings. With several groups open, the error the dashboard points to is probably below the window edge.

---

## 4. Tests

The suite is 190 engine tests and 30 UI tests, all passing, with clean `clippy` on desktop and wasm.

Gaps that line up with the findings above:

- No test deletes an account from a plan with missing `cash` settings (U1).
- No test opens a non-plan JSON file (U3).
- The tax-table editor, the Social Security form's buttons and the HSA cover box are only compiled and rendered; nothing clicks them.
- No test puts the plan in bracket mode through a full projection, so the sample plan's golden values never exercise the tax table.
- Nothing has been checked in a real browser, including U2.

---

## 5. Recommended order of work

1. **U1, U3, U4, U2** — the ways a plan can be corrupted or overwritten.
2. **E1, E2, E3** — year-one cash and shortfall withdrawals, which change results for most plans.
3. **S1, U5, U8, U9** — things a user will hit in the new Social Security form and the tables.
4. **E4, E5, E7, E8** — smaller engine corrections, each a few lines.
5. **S6** — spot-check the built-in figures and add the missing years.
6. The remaining low items, alongside whichever features below are taken up.

---

## 6. New features

None of these repeat the first round (F1-F12), all of which are now in the app.

### Closer to real cash flow

| # | Feature | Why |
|---|---|---|
| N1 | **Starting cash and "balance today" fields.** Enter what you hold now on the cash settings and on each account form. | Fixes E1 and U15; the first thing a new user looks for. |
| N2 | **Cost basis for after-tax accounts.** Track contributions against growth and tax the gain when money is withdrawn, at capital-gains rates. | The current "tax all earnings every year" overstates tax while saving and understates it while spending. |
| N3 | **Payroll and state tax.** Social Security and Medicare tax on wages (which also stops at the taxable maximum already in the app), and a flat or bracketed state rate. | The two largest taxes still missing; working-year take-home is overstated by about 7.65% of wages. |
| N4 | **Filing status that follows the household.** Joint while both are alive, single after the first death, with the higher standard deduction from 65. | Survivors pay noticeably more tax on the same income; the plan currently never shows it. |
| N5 | **Buy and sell a home.** A purchase year with down payment and closing costs, and a sale year that pays off the mortgage, credits the proceeds and stops escrow. Rent as the alternative. | Fixes E6 and makes downsizing a what-if instead of a workaround. |
| N6 | **Pension and annuity account.** A fixed or inflation-linked income from a start age, with a survivor percentage. | Common for public-sector and older workers; today it has to be faked as an Income account, which then counts toward Social Security. |
| N7 | **Healthcare in retirement.** Medicare Part B and D premiums with the income surcharge, and pre-65 insurance for early retirees. | Usually the largest retirement expense people forget, and it depends on taxable income the plan already computes. |

### Decisions the app could make for you

| # | Feature | Why |
|---|---|---|
| N8 | **Claiming-age comparison.** A table of lifetime benefits and end-of-plan net worth for each claiming age (and each pair, for couples), with the break-even age. | The estimate already computes every age; the comparison currently needs a saved copy per option. |
| N9 | **Roth conversion to fill a bracket.** Instead of a fixed amount, "convert up to the top of the 22% bracket each year". | The usual way conversions are planned, and the bracket table is now available. |
| N10 | **Withdrawal order by tax type.** Choose taxable first, then pre-tax, then Roth (or proportional), as one setting. | Replaces hand-ordering accounts and avoids U7. |
| N11 | **Goal seek.** "How much can I spend each year?", "What is the earliest I can retire?", "How much must I save?" — search for the answer that keeps the plan funded. | Turns the app from checking a plan into finding one. |
| N12 | **Scenarios inside one plan.** Named variations (retire at 62, market drop in year one, benefit cut) shown side by side on the dashboard. | Builds on Compare With, without managing separate files. |

### Better estimates

| # | Feature | Why |
|---|---|---|
| N13 | **Import the Social Security statement.** Paste the earnings table from ssa.gov, or read its XML download, straight into the earnings record. Add a "match my statement" mode (no future wage growth) and derive full retirement age from the birth year. | Removes the main source of error in the estimate (S2, S3) and the typing. |
| N14 | **Yearly figures as data.** One file for the wage index, taxable maximum, tax tables, HSA, 401(k) and IRA limits, with the year and source of each, shown on a "built-in figures" page. | Fixes U6 and S6, and makes the yearly update a single edit. |
| N15 | **Returns that change with age.** A glide path: for example 7% until 55, stepping down to 4% by 70. | One fixed return per account overstates late-life growth for anyone who shifts toward bonds. |
| N16 | **Richer Monte Carlo.** Separate stock and bond volatility, variable inflation, a "replay history" mode using past market sequences, and results in today's dollars. | The current single shock per year scaled by expected return is a rough stand-in. |

### Easier to use

| # | Feature | Why |
|---|---|---|
| N17 | **Yearly cash-flow view.** Pick a year and see where money came from and went: wages, benefits, withdrawals, tax, expenses, savings. A table for all years as well. | The charts show balances; users ask "why is cash short in 2041?". |
| N18 | **Today's-dollars switch on every chart**, including each account's, and on the CSV export. | The question behind "why does the chart say $111,613?". |
| N19 | **Checks panel.** All warnings in one list, each linking to the account or setting that caused it, including the silent cases in E10. | Warnings are currently a few lines in the sidebar. |
| N20 | **Undo, autosave and backups.** Undo for edits, a timed autosave, and a `.bak` of the previous file on save. | Pairs with U12; there is no way back from a mistaken edit today. |
| N21 | **Printable report.** A PDF or print view with the assumptions, the main charts and the yearly table. | For sharing with a spouse or an adviser. |

---

## What was checked and is correct

- **Year-end settlement:** the order of Social Security taxation, income, tax, expenses, healthcare, education, conversions, shortfall cover and sweep; tax is recomputed after each shortfall withdrawal, including the benefits it makes taxable.
- **Social Security:** the Publication 915 worksheet; claiming and spousal reduction factors; cost-of-living growth; survivor step-up; the benefit-cut what-if; the estimate formula end to end.
- **Tax:** bracket and capital-gains stacking, the standard deduction spilling over to gains, indexing from the table's year, the gross-up iteration, and validation of a user's own table.
- **Retirement accounts:** contribution limits and catch-up, employer match, required distributions, conversions taxed in the source account, balances that cannot go negative.
- **Loans and mortgages:** amortisation (a $300,000 loan at 6.5% gives $19,401 of first-year interest), payoff-year payment, mortgage insurance against the appreciated value, escrow with the plain Fixed payment.
- **Savings, College and HSA:** contributions as expenses, withdrawals capped at the balance, several college accounts sharing one bill, employer HSA money applied first.
- **Inflation and dates:** applied exactly once everywhere it is used; year ranges inclusive throughout.
- **Monte Carlo:** the random generator, the normal transform, the -99% floor, the percentile calculation.
- **UI to engine:** every field name and option value the forms write matches what the engine reads; every form default for a missing field matches the engine's default; saving only adds fields and never changes one.
- **Delete cleanup** covers income links, spouse links, earnings accounts, conversion targets, the sweep target and the shortfall order (apart from U1).

## Verification notes

- The review was done by reading the code at `b2c6c63`. Two parts (the secondary account types with Monte Carlo, and the UI crate) were read by separate reviewers; their high and medium findings were then checked against the code before being included.
- U2, U5 (second part) and U16 depend on browser or layout behaviour and are marked accordingly.
- The dollar examples are worked by hand from the code, not produced by running the app.
- No code was changed. The existing suite was last run at this commit: 190 engine tests and 30 UI tests pass.
