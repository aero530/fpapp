# Financial Planner — User Manual

The Financial Planner models your income, savings, expenses, and debt over your lifetime and projects the result year by year. You describe your financial picture by adding accounts, configure a few global settings, and the app re-simulates everything automatically whenever anything changes.

---

## Interface layout

```
┌─────────────────┬──────────────────────────────────────────────┐
│   Sidebar       │   Main panel                                  │
│                 │                                               │
│  📊 Dashboard   │   (Dashboard / Cash Flow / Checks /           │
│  Cash Flow      │    Settings / Account form)                   │
│  Checks         │                                               │
│  Yearly Update  │                                               │
│  Import Actuals │                                               │
│  ⚙  Settings    │                                               │
│  ─────────────  │                                               │
│  ▸ Income (1)   │                                               │
│  ▸ Savings (2)  │                                               │
│  ▸ Expense (3)  │                                               │
│    …            │                                               │
│  ─────────────  │                                               │
│  messages       │                                               │
└─────────────────┴──────────────────────────────────────────────┘
```

The **sidebar** on the left is always visible. It contains:
- Navigation links to the Dashboard, Cash Flow, Checks, Yearly Update, Import Actuals, Settings and Built-in Figures pages
- A scrollable account tree, grouped by account type
- Messages at the bottom: errors, warnings and the result of the last file action. Drag the line above the section to make it taller or shorter; it scrolls when there is more than fits.

The **top bar** holds **New**, **Open…**, **Save**, **Save As…**, **Undo** and **Redo**.

**Undo** takes back the last edit and **Redo** puts it back (also Ctrl+Z and Ctrl+Y, when the cursor is not in a text box). The last 100 edits are kept until the plan is closed.

The **main panel** shows whichever page is selected. All edits take effect immediately — the simulation re-runs in the background every time you change a value.

---

## Files

All data is stored in a single JSON file, which changes only when you click **Save**.

| Button | Action |
|---|---|
| **New** | Start a new plan with default settings and no accounts |
| **Open…** | Open an existing data file |
| **Save** | Save to the currently open file (disabled until a plan is open) |
| **Save As…** | Save to a new file |

The top bar shows **● Unsaved changes** whenever the plan has edits that are not in the file. **New**, **Open…** and closing the window ask before discarding them.

**Opening a file.** Only a plan file is accepted: anything else is refused with a message and the open plan is left as it is. Problems with files are shown in the sidebar and stay there until the next file action.

**Backups (desktop app).** Each save keeps the previous version beside the plan as `name.json.bak`, and writes the new one in a way that cannot leave a half-written file. While a saved plan has unsaved edits, a copy is also written every two minutes to `name.json.autosave`; it is removed when you save. If the app closes unexpectedly, the top bar says so the next time you open the plan: **Restore edits** loads those edits (as unsaved changes, so the file itself only changes when you Save) and **Discard edits** deletes them for good and keeps the plan as it was last saved.

Start fresh by clicking **New** (also offered on the welcome screen). The Settings page opens with sensible defaults — adjust them, add your accounts, then click **Save As…** to choose where the file lives. You can maintain separate files for different scenarios.

### In the browser

If you are running the app from a web page rather than as a desktop program, it
behaves the same way with two differences. Your plan is still read from and
written to your own computer — nothing is uploaded — but the browser controls
the file dialogs:

- The first save of a session always asks where to put the file.
- In Chrome or Edge on an `https://` (or `localhost`) address, **Save**
  afterwards overwrites that same file, just like the desktop app.
- In other browsers, or on a plain `http://` address, every save is a download
  into your downloads folder instead.

Edits live in the browser tab until you save. **New** and **Open…** ask before
discarding them, and the browser shows its own "leave this page?" prompt if you
reload or close the tab with unsaved changes. There is no autosave or `.bak`
file in the browser.

---

## Settings

Click **⚙ Settings** in the sidebar to configure the global parameters that apply to all accounts.

### Life timeline

| Field | Description |
|---|---|
| **Year Born** | Your birth year. Used to calculate `yearRetire` and `yearDie`. |
| **Year Start** | First year of the simulation, typically the current year. |
| **Age at Retire** | The age at which you plan to retire. Sets the `yearRetire` reference used in account date fields. |
| **Age at Death** | The age used as the end of the simulation. Sets `yearDie`. |

The derived values **Retire in** and **End year** are shown at the bottom of the page for quick reference. When you plan for two people, the End year is the later of the two deaths.

### Tax and inflation

| Field | Description |
|---|---|
| **Income Tax Rate (%)** | Flat marginal rate applied to ordinary income and traditional retirement withdrawals. |
| **Capital Gains Tax Rate (%)** | Rate applied to investment earnings in taxable accounts. |
| **Inflation Rate (%)** | Expected annual inflation, used when any account input is set to *Fixed + Inflation*. |
| **Retirement Cost of Living (%)** | Your expected spending in retirement as a percentage of pre-retirement spending. `80` means you expect to spend 80 cents for every dollar you spend today. Applies to expenses that have *Scales with retirement cost-of-living* checked. |

| **State Income Tax (%)** | A flat rate on taxable income and gains, on top of federal tax. Use your effective state rate (what you pay divided by your taxable income); `0` for none. Social Security benefits are left out, as most states do. |
| **Payroll tax on wages** | Charges the employee's Social Security tax (6.2% up to each person's taxable maximum) and Medicare tax (1.45%) on the pay from Income accounts, plus the additional 0.9% Medicare tax on wages above $200,000 — or above $250,000 of a couple's combined wages when filing jointly. Off by default, because many people enter pay after these are taken out. |

The two tax rates are used when **Work Out Tax Using** (under *Income Tax*, below) is set to *Flat rates*.

### Social Security (SSA)

How much of your Social Security is taxable is worked out once a year for the whole household, following the IRS worksheet (Publication 915). *Combined income* is your other taxable income (wages, traditional withdrawals and realised gains, less pre-tax contributions) plus half of all benefits. Roth withdrawals and money taken out of after-tax savings do not count.

| Field | Description |
|---|---|
| **SSA Breakpoint Low ($)** | Combined income up to this amount → no benefits are taxable. |
| **SSA Breakpoint High ($)** | Combined income above this amount → the higher tier applies. |
| **SSA Taxable % (Low)** | Share of the combined income between the two breakpoints that becomes taxable (capped at this share of the benefits). |
| **SSA Taxable % (High)** | Share of the combined income above the high breakpoint that becomes taxable. Also the most of your benefits that can ever be taxed. |
| **Real Wage Growth (%)** | How much faster than inflation average wages grow each year (about 1% historically). Only used when a benefit is estimated from earnings, to project the national wage index and the taxable maximum past the last published year. |

The federal thresholds are $25,000 / $34,000 for single filers and $32,000 / $44,000 for married filing jointly, with tiers of 50% and 85%. They are fixed in law and are not raised with inflation, so leave them as they are for future years.

### Cash

Everything you earn lands in a cash balance, and everything you spend comes out of it. These rules decide what happens to the difference.

| Field | Description |
|---|---|
| **Cash Today ($)** | What you hold in checking and similar accounts at the start of the plan. The plan opens with it, so the first year does not have to build the buffer out of savings. |
| **Cash Buffer ($)** | Cash to keep on hand. |
| **Sweep Surplus Cash Into** | A Savings account that receives any cash above the buffer at the end of each year, so it earns a return. *None* leaves surplus cash where it is, earning nothing. Pre-tax savings accounts are not offered: the cash has already been taxed. |
| **Cover cash shortfalls from savings** | When a year's spending is more than its income, withdraw the difference (plus any tax the withdrawal causes) from savings, bringing cash back up to the buffer. Without it, cash simply goes negative. |
| **Take The Money From** | Shown when covering shortfalls. *My own order* uses the list below. *After-tax first, then pre-tax, then Roth* and *Pre-tax first, then after-tax, then Roth* order the accounts by how they are taxed. *In proportion to balances* takes a share from every account. |
| **Shortfall order** | Shown with *My own order*. Accounts are drawn on from the top down; the default is Savings accounts, then Retirement accounts, each by name. Use ▲ ▼ to change it. An account added later joins the end of the list. |

A shortfall withdrawal from a Traditional retirement account before 59½ is charged the early-withdrawal penalty when that rule is on, and the withdrawal is made large enough to pay it.

If cash goes negative in any year, or savings run out, a warning naming the year appears in the sidebar and at the top of the Dashboard.

### Income Tax

| Field | Description |
|---|---|
| **Work Out Tax Using** | *Flat rates* applies the two rates at the top of the page to every dollar. *Federal brackets* uses brackets, a standard deduction and long-term capital-gains tiers, raised with inflation each year; the flat rates are then ignored. |
| **Filing Status** | *Single* or *Married filing jointly*. Sets the federal figures filled in under **Tax Figures**. With a spouse and the built-in joint figures, the plan switches to the single figures from the year after the first death. |
| **Tax Figures** | Shown with *Federal brackets*. The standard deduction, the **Extra Deduction From 65** (added for each person aged 65 or over), each income tax bracket (the income it runs up to, and its rate) and the capital-gains tiers, all editable. They start as the published federal figures for your filing status and the plan's first year — 2025, 2026 and 2027 are built in, and the page says which year is shown. Change any figure and the plan keeps your own table from then on (it no longer follows the filing status); **Reset to the federal figures** goes back. **Figures Are For Year** is the year the amounts are stated for: they are raised with inflation from that year. Tiers can be added and removed; the last one has no upper limit. |
| **Use Social Security thresholds for this status** | Sets the two SSA breakpoints above to the federal figures for the filing status ($25,000 / $34,000 single, $32,000 / $44,000 joint). |

### Health Insurance

| Field | Description |
|---|---|
| **Medicare premiums from 65** | Charges each person aged 65 or over the standard Part B and Part D premiums as a healthcare cost, raised with inflation. Higher incomes pay the income-related surcharge, based on the household's taxable income two years earlier. |
| **Insurance Before 65 ($/yr each)** | A yearly premium, in today's dollars, for each person who has retired but is not yet 65. |

Both are healthcare expenses, so an HSA pays them first. Leave them off if you already have Expense accounts for these costs.

### Spouse / Partner

Tick **Plan for two people** to add a second person with their own **Year Born**, **Age at Retire** and **Age at Death**. Then:

- the plan runs until the later of the two deaths;
- Social Security, Retirement and HSA accounts gain an **Owner** field, so age-based rules use the right person's age;
- the year keywords `spouseRetire` and `spouseDie` become meaningful (without a spouse they are the same as `yearRetire` and `yearDie`).

Changing an account's **Owner** swaps `yearRetire` / `yearDie` in its dates for `spouseRetire` / `spouseDie` (and back). Unticking **Plan for two people** hands the spouse's accounts back to you.

Household expenses and withdrawals should normally end at `yearEnd` (the last year of the plan) rather than `yearDie` (your own last year).

### Rules and What-Ifs

| Field | Description |
|---|---|
| **Required minimum distributions** | From age 73 (75 if born in 1960 or later), each Traditional retirement account must withdraw at least its previous year-end balance divided by the IRS Uniform Lifetime factor, whatever its withdrawal settings say. The withdrawal is taxed as usual. |
| **Early-withdrawal penalty** | Charges 10% on withdrawals from Traditional retirement accounts while the owner is under 59½ (60 in whole years), scheduled or made to cover a shortfall. Shown with the tax burden. |
| **Temporary deduction for over-65s (2025-2028)** | On by default. In those tax years each person aged 65 or over deducts a further $6,000, reduced by 6% of income above $75,000 (single) or $150,000 (joint). Applies with *Federal brackets* and the built-in figures. |
| **Social Security benefit cut** | A what-if for the trust-fund shortfall: reduces every Social Security benefit by **Benefit Cut (%)** from **Benefit Cut From Year** on. |
| **Monte Carlo Runs** | How many randomised runs the Monte Carlo analysis on the Dashboard makes. |
| **Monte Carlo Years** | *Random years* draws each year's market at random. *Replay market history* runs the plan once for each starting year from 1970, using the run of good and bad years that followed (wrapping round at the end), scaled to each account's own return and volatility. |
| **Monte Carlo Volatility (x return)** | How much each account's return varies from year to year, as a multiple of its expected return. At 2, an account expecting 7% has a standard deviation of 14% and one expecting 2% has 4%. |

---

## Accounts

### Adding and deleting accounts

Accounts are listed in the sidebar under their type. Click the **▸** arrow next to a type to expand it and see the accounts in that group. Click **+ Add** inside any group to create a new account of that type with default values.

To delete an account, open it in the main panel and click the red **Delete** button in the top right. A confirmation dialog appears before anything is removed. Any other accounts that reference the deleted account (an Income Link, a linked spouse's Social Security account, a conversion target, or the cash rules) have that reference cleared automatically.

### Balance today

Savings, Retirement, HSA, College, Loan and Mortgage forms have a **Balance at the start of {year}** field (**Owed at the start of...** for debts) near the top. It is the same number as the Historical Data row for the year before the plan starts, so either can be edited.

When nothing is entered for that year and the newest balance on record is older, the plan starts from the old figure unchanged and a warning says so. **Estimate** fills the box with that balance worked forward — at the account's return with its fixed contributions, or at a loan's interest rate with its payments — as a stand-in until you have the figure from a statement.

### Closed accounts

Tick **Closed** at the top of one of those forms for an account that has been paid off, emptied or moved elsewhere. A closed account is left out of the plan, its charts and its checks, and hidden in the sidebar (tick **Show closed accounts** at the bottom of the list to see them). Everything entered stays in the file. An account whose newest balance is zero is also left alone by the "bring it up to date" warning without being closed.

### Rolling one account into another

**Roll this account into another**, on Savings, Retirement, HSA and College forms, adds the account's newest balance to another account of the same type, sets this one to zero and marks it closed. Nothing is deleted: the old account stays in the list as closed, with its history, until you delete it yourself, and **Undo** takes it back. Use it for an old 401(k) moved into an IRA.

### Yearly Update

The **Yearly Update** page lists every open account that holds a balance, with the newest figure on record and a box for the balance at the end of last year. Work down the list with your statements once a year. Old figures are shown in orange; **Estimate** and **Unchanged** fill in a stand-in for an account you have no statement for.

### Import Actuals

The **Import Actuals** page fills in past years from the Ledger app, which keeps your bank and card transactions. On its **Retirement plan** page, match your spending categories to the expenses in this plan and save an actuals file; then click **Open Actuals File…** here.

Each line shows what the plan has for that year now and what the file has. New and different figures are ticked. Untick any you do not want, then click **Put … Figures into the Plan**. Nothing changes before that, and one **Undo** takes all of it back.

| Shown | Meaning |
|---|---|
| *will be replaced* | The plan has a different figure for that year |
| *already in the plan* | The same figure is there: nothing to do |
| *Left out* | The account is closed or not in this plan, it is not an income or an expense, or the figure is below zero where the plan needs zero or more |

The file can also carry **Cash Today**: what your everyday bank accounts held, less what the cards owed, on the last day before the plan starts. It goes into the Cash Today setting. When the figure is from another year than the plan starts from, it is left unticked and says so.

Balances of savings, retirement, HSA and college accounts, loans and mortgages are not in the file: enter those from statements on the **Yearly Update** page. The Ledger app shows what you paid into each, beside what this plan assumes, so you can correct a contribution or payment here.

Spending and income are totals for the year. A recorded year replaces the plan's own calculation for that year, so bring in only years that are complete. Income should be gross pay: paychecks in a bank account have already had tax taken out, and the plan would tax them again.

### Date fields — year input format

All start and end year fields accept three formats:

| Input | Example | Meaning |
|---|---|---|
| A literal year | `2035` | That exact calendar year |
| A keyword | `yearRetire` | Resolved from your settings at simulation time |
| A keyword with an offset | `yearRetire-1`, `yearStart+5` | Keyword ± a whole number of years |

Available keywords: `yearStart`, `yearRetire`, `yearDie`, `yearEnd` (the last year of the plan — the same as `yearDie` unless a spouse lives longer), `spouseRetire` and `spouseDie`. Accounts with an Income Link also accept `incomeLink`, which copies the corresponding start or end year from the linked income account.

Using keywords means you only need to update the Settings page when your plans change — all accounts that reference `yearRetire` update automatically.

If a start year resolves to a year *after* its matching end year (for example a contribution window ending at `yearRetire-1` when you are already retired), the window is simply empty and no money flows during it. This is not an error.

---

### Income

Salary, wages, or any other regular earned income.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Owner** | Shown when the plan has a spouse. Whose pay this is: it counts toward that person's Social Security estimate. |
| **Base Pay ($)** | Annual income in today's dollars. |
| **Start Year** | First year income is received. |
| **End Year** | Last year income is received (inclusive). Typically `yearRetire-1`: your last working year is the one before retirement. |
| **Yearly Raise (%)** | Annual percentage increase in pay. Can be a number (`3.5`) or `inflationBase` to track the inflation rate. Raises start counting from Year Start (or from the Start Year, if the job begins later), so enter Base Pay as it is today. |
| **Notes** | Free text for your own reference. |

---

### Pension / Annuity

A lifetime income that is not wages: a workplace pension, or an annuity you have bought.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Owner** | Shown when the plan has a spouse. Payments last for the owner's life. |
| **Yearly Amount ($)** | What it pays in its first year. |
| **Amount is in today's dollars** | Ticked: the amount is raised with inflation up to the start year. Untick for a figure fixed in the start year's dollars, as most pension statements give. |
| **Start Year** | When payments start. |
| **Yearly Increase** | The cost-of-living increase once payments have started: a number, or `inflationBase`. `0` for a level pension. |
| **Survivor Share (%)** | The share that carries on to the other person after the owner dies. `0` when payments stop. |
| **Taxed as income** | Ticked for most pensions. |

A pension is income but not wages: it does not count toward a Social Security estimate, payroll tax or *% of Income* contributions.

---

### One-off Events

Money that arrives or leaves once: an inheritance, the sale of an asset, a new car, a roof, a wedding.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Kind** | *Purchase* (money out) or *Windfall* (money in). |
| **Year** | The year it happens. Accepts the same formats as other year fields. |
| **Amount ($)** | How much. |
| **Amount is in today's dollars** | Ticked by default: the amount is raised with inflation up to the event year. Untick when the figure is already fixed in that year's dollars. |
| **Taxed as income** | Windfalls only. Tick for a bonus or severance payment; leave unticked for an inheritance or gift. |
| **Notes** | Free text for your own reference. |

A windfall is not wages: it does not feed *% of Income* contributions. An event dated outside the plan's years never happens; the Checks page says so.

---

### Social Security (SSA)

Social Security retirement benefits. Add one account per person; the taxable portion is calculated once a year across all of them, using the breakpoints in Settings.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Owner** | Shown when the plan has a spouse. Sets whose age the claiming age and earnings test use. |
| **Benefit** | Where the benefit comes from. *Enter it myself*: type in the figure. *Estimate from earnings*: the app works it out (see below). *Off*: plan without this benefit, keeping everything entered. New accounts start as an estimate. |
| **Estimated Benefit** | Estimate only. The benefit at full retirement age in today's dollars (inflation taken out, so it does not move when the cost-of-living adjustment is changed), and how many years of earnings it rests on. **Use this as my own figure** copies it into the benefit field and switches to *Enter it myself*, keeping the same claiming age so the payments do not change. |
| **Work it out the way my Social Security statement does** | Estimate only. Assumes level pay and no wage growth from now on, and gives the result in today's dollars — the method behind the figures at ssa.gov. |
| **Income Counted Toward This Benefit** | Estimate only. Tick the income accounts whose pay goes into this person's estimate. Until you change a box the choice is automatic — every income account with the same Owner — and **Choose automatically** returns to that. |
| **Started Working At Age** | Estimate only. Years from this age up to Year Start with no earnings on record are filled in from today's pay, scaled by a typical career pattern (people usually earn a smaller share of the average wage in their twenties than in their forties). |
| **Annual Benefit ($/yr)** | Enter-it-myself only. Yearly benefit in today's dollars — twelve times the monthly figure on your Social Security statement. |
| **Cost-of-Living Adj. (%)** | Yearly increase applied to the benefit from Year Start. Benefits are indexed to inflation, so this is normally `inflationBase`. |
| **Claim at a chosen age** | Tick to give a claiming age and let the app apply the adjustment for claiming early or late (see below). An entered benefit is then the benefit at full retirement age. |
| **Claiming Age** / **Full Retirement Age** | Benefits start in the year the owner reaches the claiming age (62 to 70). Full retirement age is filled in from the owner's birth year: 67 for anyone born in 1960 or later, 66 for 1943 to 1954, and two months more for each year from 1955 to 1959. |
| **Start Year** | Shown when no claiming age is given: the year benefits begin. Typically `yearRetire`. An estimated benefit is adjusted for the owner's age in that year. |
| **End Year** | Year benefits end — the owner's last year. `yearDie`, or `spouseDie` for a spouse's benefit. |
| **Spouse's Benefit** | Optional: the spouse's Social Security account, for spousal and survivor benefits (see below). |
| **Wages While Claiming** | Optional: the owner's Income account, to apply the earnings test (see below). |
| **Notes** | Free text for your own reference. |

**Estimating the benefit.** The estimate follows the Social Security formula:

1. Earnings are gathered for each year from the age work started to the year before the benefit begins. A year in the account's **Earnings Record** table is used first; then the Income accounts counted toward the benefit (their Historical Data for past years, their projection for future ones); then, for past years with nothing recorded, the assumption above.
2. Each year is capped at that year's taxable maximum ($176,100 in 2025) and, for years before age 60, indexed to the national average wage in the year the owner turns 60.
3. The highest 35 years are averaged into a monthly figure (AIME). Fewer than 35 years of work count as zeros.
4. The benefit formula for the year the owner turns 62 is applied: 90% up to the first bend point, 32% up to the second, 15% above ($1,226 and $7,391 for someone turning 62 in 2025).
5. The result is restated in today's dollars and then adjusted for the claiming age like any other benefit.

Wage index and taxable-maximum figures are built in up to the last published year; later years are projected at inflation plus the **Real Wage Growth** setting. Because benefits are tied to wages, which usually outpace prices, the estimate for someone decades from retirement is higher in today's dollars than the same career would earn today.

**Seeing the working.** With an estimate, **How the estimate was worked out** at the bottom of the form opens the full calculation: the monthly benefit at every claiming age from 62 to 70, each step of the formula with your numbers in it (indexed earnings, AIME, bend points, the three tiers), and a year-by-year table of the earnings used — where each year came from, the taxable maximum, the indexed amount, and whether it is one of the 35 averaged.

**Comparing with your statement.** The figures at ssa.gov are in today's dollars with no future wage growth, and each claiming age shown there assumes you keep earning last year's pay until that age (so its age-70 figure includes three more years of work than its age-67 figure). This estimate uses the plan's raises and Real Wage Growth, and one earnings record for every claiming age. To line them up, enter your earnings record, set Real Wage Growth to 0, and compare the full-retirement-age figure. To plan on the statement's number instead, switch **Benefit** to *Enter it myself*, enter the monthly full-retirement-age figure times twelve, and tick **Claim at a chosen age**.

For the closest match to your statement, copy its "taxed Social Security earnings" column (ssa.gov/myaccount) into the **Earnings Record** table. The estimate does not cover disability, government pensions, or the 40-credit eligibility rule, and it uses your plan's inflation rate in place of future cost-of-living adjustments. To override it, use **Use this as my own figure** or switch to *Enter it myself*. With fewer than ten years of earnings the estimate is zero, and the form says why.

**Importing your statement.** Under **Import earnings from a Social Security statement**, paste the earnings table copied from ssa.gov (year and taxed Social Security earnings on each line), or the contents of the XML file from *Download your statement data*, and click **Add to the earnings record**. A year already in the record is replaced.

**Comparing claiming ages.** **Compare claiming ages** runs the whole plan once for each claiming age from 62 to 70 and lists the lifetime benefits, the savings and net worth at the end, and whether the money lasts. **Ahead of 62 from age** is the break-even: the age from which claiming then has paid more in total than claiming at 62. **Use** sets that age on the account.

When the account is linked to a spouse's benefit, **Compare both claiming ages** runs every pair of ages for the two of you (81 runs) and shows the net worth each leaves at the end, with the best pair marked; **Use both** sets the two ages.

**Estimate and chart.** The estimate on the form is in today's dollars; the account's chart shows the dollars of each year, so the first bar is the estimate, adjusted for the claiming age, grown to the year the benefit starts. If the cost-of-living adjustment is set to something other than inflation, the form also shows the figure **Use this as my own figure** will copy: the entered benefit that grows by that adjustment into the same payments.

**Where the money goes.** A Social Security account is a stream of income, not a balance: nothing is withdrawn from it. Each year's benefit is paid into cash along with wages, the taxable share is added to the household's taxable income at year end, and whatever is left after expenses and tax is swept to savings like any other surplus. Its chart shows the benefit paid each year.

**Claiming age.** Claiming before full retirement age reduces the benefit by 5/9 of 1% for each of the first 36 months and 5/12 of 1% for each month beyond; waiting adds 2/3 of 1% a month up to age 70. With a full retirement age of 67 that is 70% at 62, 86.7% at 65, 100% at 67 and 124% at 70.

**Spousal and survivor benefits.** Link each person's account to the other's. While both are alive and the spouse has claimed, a person whose own full benefit is less than half the spouse's receives their own benefit plus a top-up of the difference; the top-up is reduced if claimed early, and delaying past full retirement age adds nothing to it. After the spouse's End Year, the survivor's benefit steps up to what the spouse was receiving, if that is larger.

**Working after claiming.** If the income counted toward an estimate carries on after the benefit starts, the benefit is worked out again each year with the earnings to date, and rises from the following year when a new year of pay replaces a lower one among the 35 averaged.

**Earnings test.** With an Income account linked, wages above the limit ($23,400 in 2025, raised with wages) withhold $1 of benefit for every $2 until the owner reaches full retirement age. The app does not model the later increase that repays withheld benefits.

---

### Retirement

Tax-advantaged savings accounts: 401(k), IRA, Roth IRA, etc.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Owner** | Shown when the plan has a spouse. Sets whose age the catch-up allowance, required distributions and early-withdrawal penalty use. |
| **Contribution Start / End** | Years when money flows into the account. |
| **Withdrawal Start / End** | Years when money flows out of the account. |
| **Contribution Type** | How the contribution amount is interpreted (see below). |
| **Contribution Value** | Dollar amount or percentage, depending on Contribution Type. |
| **Apply a yearly contribution limit** | Caps your own contributions at **Contribution Limit ($)**, plus **Catch-Up Allowance ($)** from age 50. Both are in today's dollars and rise with inflation. **Use 401(k) limit** and **Use IRA limit** fill in the federal figures for the plan's first year ($23,500 + $7,500 and $7,000 + $1,000 in 2025; $24,500 + $8,000 and $7,500 + $1,100 in 2026; $25,500 + $8,500 and $7,500 + $1,100 in 2027). Employer matching is on top. |
| **Catch-Up At 60 To 63 ($)** | A larger catch-up that replaces the ordinary one at ages 60 to 63 ($11,250 for a 401(k) in 2025 and 2026, $11,750 in 2027). Leave at 0 for an IRA. |
| **Limit Applies To** | The federal limits are for each person, not each account. *This account alone* applies the limit here only. *All the owner's 401(k)-type accounts* and *All the owner's IRAs* make it one limit: what the owner's other accounts with the same choice have put in this year counts against it, in name order. The **Use ... limit** buttons choose this for you. |
| **Yearly Return (%)** | Expected annual investment return. |
| **Return changes with age** | A glide path: the return above applies up to one age, then moves in equal steps to a later return by a second age (for example 7% until 55, 4% from 70). |
| **Withdrawal Type** | How withdrawals are calculated (see below). |
| **Withdrawal Value** | Dollar amount used when Withdrawal Type is Fixed or Fixed + Inflation. |
| **Tax Status** | How contributions and withdrawals are taxed (see below). |
| **Income Link** | Optional: link to an Income account to base percentage contributions on that account's income. |
| **Employer Matching** | Check to enable employer matching. Enter the income percentage cap and the matching percentage. |
| **Yearly Conversion to Another Account** | Moves **Amount per Year** (today's dollars) into another retirement account from **First Year** to **Last Year**. **Fill a tax bracket** instead converts whatever brings the household's taxable income up to the top of the chosen bracket each year (needs *Federal brackets* in Settings). From a Traditional account into a Roth account this is a Roth conversion: the amount is taxed as income in the year it moves, is never cash, is not penalised, and grows tax-free afterwards. |
| **Notes** | Free text for your own reference. |

When **Required minimum distributions** or **Early-withdrawal penalty** is switched on in Settings, it applies to every Traditional retirement account.

**Contribution types:**

| Option | Behaviour |
|---|---|
| Fixed Amount | The same dollar amount every year. It is **not** raised for inflation, so its buying power shrinks over time. |
| % of Income | A percentage of the linked income account's value for that year. Without an Income Link, the percentage applies to all wages for the year (Income accounts only — not withdrawals or Social Security). |
| Fixed + Inflation | An amount in today's dollars, raised with the inflation rate each year from Year Start. |

**Withdrawal types:**

| Option | Behaviour |
|---|---|
| Fixed Amount | The same dollar amount every year. |
| Fixed + Inflation | The amount grows with inflation from Year Start. |
| Draw Down to Zero | Each year withdraws the balance divided by the years left, so the account is empty at the Withdrawal End year. With a positive return the withdrawals rise from year to year. |
| Cover Shortfall | Withdraws what the year needs: expenses, debt payments and tax, less income already received (wages, Social Security, other withdrawals) and any cash above the buffer. Accounts using this option share the amount in proportion to their balances, and a Traditional account withdraws extra to pay the tax its own withdrawal causes. In files this option is still called `col_frac_of_savings`. |
| Other | No automatic withdrawals. Use for accounts you only contribute to. |

**Tax status:**

| Option | Description |
|---|---|
| Roth | Contributions from after-tax income; withdrawals are tax-free. |
| Taxed Yearly (earnings as capital gains) | After-tax contributions; each year's earnings are taxed at the capital-gains rate. Use for a brokerage account. |
| Taxed Yearly (interest as income) | After-tax contributions; each year's interest is taxed as ordinary income. Use for bank savings, CDs and bonds. |
| Traditional | Contributions reduce taxable income; withdrawals are taxed as ordinary income. |
| Tax-Free (HSA/529) | Pre-tax contributions; withdrawals are tax-free. |

---

### HSA (Health Savings Account)

Funds contributed pre-tax and used to pay healthcare expenses tax-free. HSA accounts are automatically applied against the year's healthcare expenses (any Expense account with *Healthcare expense* checked); whatever the HSAs cannot cover is paid from your cash balance.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Contribution Start / End** | Years when money flows into the account. |
| **Withdrawal Start / End** | Years when HSA funds can be used to cover healthcare costs. |
| **Contribution Type** | Fixed Amount, % of Income, or Fixed + Inflation. |
| **Contribution Value** | Your annual contribution in today's dollars. |
| **Employer Contribution ($)** | Employer's annual contribution. It is raised with inflation when the Contribution Type is *Fixed + Inflation*, and stays level otherwise. |
| **Coverage** | *Self-only* or *Family*: who the health plan covers. Choosing one fills **Contribution Limit ($)** with the federal limit for that cover. |
| **Apply a yearly contribution limit** | Caps your contribution and your employer's together at **Contribution Limit ($)**, plus **Catch-Up Allowance ($)** from age 55. On by default for a new account, at the federal limit for the plan's first year: $4,300 self-only or $8,550 family in 2025, $4,400 or $8,750 in 2026, $4,500 or $9,000 in 2027, plus $1,000 catch-up. The limit is in today's dollars and rises with inflation; the catch-up is fixed in law and stays at the amount entered. The limit can be changed; **Use the federal limit** puts it back. |
| **Yearly Return (%)** | Investment return on the HSA balance. |
| **Tax Status** | Fixed to *Tax-Free (HSA)* — pre-tax contributions (a deduction), tax-free withdrawals for healthcare. |
| **Notes** | Free text for your own reference. |

To have an HSA pay for a cost, open the Expense account and check **Healthcare expense** — all HSA accounts are drawn from automatically.

---

### College (529 / Education Savings)

Savings earmarked for education expenses. Contributions are made with after-tax dollars; qualified withdrawals are tax-free.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Contribution Start / End** | Years when money is deposited. |
| **Withdrawal Start / End** | Years when funds are withdrawn for education costs. |
| **Contribution Type** | Fixed Amount, % of Income, or Fixed + Inflation. |
| **Contribution Value** | Annual contribution in today's dollars. |
| **Yearly Return (%)** | Expected investment return. |
| **Withdrawal Type** | Fixed Amount, Fixed + Inflation, Draw Down to Zero, Pay Education Expenses, or Other. |
| **Withdrawal Value** | Annual withdrawal amount for Fixed Amount and Fixed + Inflation. |
| **Tax Status** | Fixed at *Post-tax contributions, tax-free withdrawals (529-style)*. |
| **Notes** | Free text for your own reference. |

College account balances are tracked separately and do not contribute to the general savings pool shown in the Dashboard.

**Paying for college.** Create an Expense for the cost (tuition, room and board) and tick **Education expense** on it. College accounts then pay it, the way HSAs pay healthcare: every withdrawal first goes toward the year's outstanding education expenses, and whatever the accounts cannot cover comes out of cash. *Pay Education Expenses* withdraws exactly what the year's education expenses come to, while the money lasts — the simplest choice.

With the other withdrawal types, any part of a withdrawal beyond the year's education expenses is assumed to pay education costs you have not entered. So if you do not create an education Expense at all, the withdrawals simply leave the plan, as in earlier versions.

---

### Expense

Any recurring cost: utilities, insurance, subscriptions, groceries, etc.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Start Year** | First year the expense occurs. |
| **End Year** | Last year the expense occurs (inclusive). |
| **Expense Type** | Fixed Amount or Fixed + Inflation. |
| **Expense Value ($)** | Annual cost in today's dollars. |
| **Healthcare expense** | Check if this is a medical cost that should be covered by HSA accounts first; any remainder is paid from your cash balance. |
| **Education expense** | Check if this is an education cost that should be covered by College accounts first; any remainder is paid from your cash balance. An expense cannot be both. |
| **Scales with retirement cost-of-living factor** | If checked, the expense is reduced in retirement by the cost-of-living percentage set in Settings. Ticking *Healthcare expense* or *Education expense* unticks it, since those costs do not usually fall at retirement. |
| **Notes** | Free text for your own reference. |

---

### Loan

Any non-mortgage debt: auto loans, student loans, personal loans.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Start Year** | First year payments are made. |
| **End Year** | Last year payments are made. |
| **Payment Type** | Fixed Amount or Fixed + Inflation. |
| **Annual Payment ($)** | Total yearly payment amount in today's dollars. |
| **Interest Rate (%)** | Annual percentage rate (APR), charged monthly on what is still owed. Accepts a number or the `inflationBase` keyword. |
| **Notes** | Free text for your own reference. |

The simulation calculates how much of each payment covers interest versus principal. The outstanding balance is tracked internally.

If the payment does not cover the interest (the balance grows), or the End Year arrives with a balance still outstanding, a warning appears in the sidebar — the simulation continues either way. The same warnings apply to mortgages.

---

### Mortgage

Home loan with support for escrow, mortgage insurance (PMI), and LTV-based PMI removal.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Start Year** | First year payments are made. |
| **End Year** | Loan payoff year. |
| **Payment Type** | Fixed Amount or Fixed + Inflation. |
| **Annual Payment ($)** | Total yearly payment including principal, interest, escrow, and mortgage insurance — twelve times your monthly payment. |
| **Interest Rate (%)** | APR. Accepts a number or the `inflationBase` keyword. |
| **Compound Periods/Year** | Payments per year: `12` for a standard monthly mortgage. Interest is charged each period on what is still owed, so the balance follows your lender's schedule. |
| **Mortgage Insurance ($)** | Annual PMI premium in today's dollars. Applied each year until the LTV drops below the limit. |
| **LTV Limit (%)** | Loan-to-value ratio at which PMI is no longer required (typically 80%). |
| **Escrow ($/yr)** | Annual property tax and homeowner's insurance, in today's dollars. The Annual Payment is assumed to include this amount; the cost rises with inflation and the increase is added to what you pay. |
| **Keep paying escrow costs after payoff** | Checked by default: property tax and insurance continue for as long as you own the home, including after the End Year. Uncheck if you plan to sell when the mortgage ends. |
| **Home Value ($)** | Current home value, used to calculate the loan-to-value ratio for PMI and counted as an asset in Net Worth from the mortgage's Start Year on. |
| **Home Appreciation (%)** | Yearly change in the home's value. A number or `inflationBase`. |
| **Down Payment ($)** / **Closing Costs ($)** | For a home bought during the plan: paid from cash in the Start Year, in today's dollars. Leave at `0` for a home you already own. |
| **Sell the home** | Tick to give a **Sale Year** and **Selling Costs (%)**. In that year the mortgage is paid off, the sale price less costs and the loan is added to cash, and escrow, insurance and the home's value stop. **What The Home Cost ($)** is the price paid plus improvements: the gain over it, beyond the $250,000 ($500,000 filing jointly) the law leaves out for a main home, is taxed as a capital gain. Left at 0, only the rise in value from the plan's first year counts. Add an Expense account for rent afterwards if you need one. |
| **Notes** | Free text for your own reference. |

---

### Savings

General-purpose savings or brokerage accounts: taxable investment accounts, money market, etc.

| Field | Description |
|---|---|
| **Name** | Label shown in the sidebar and charts. |
| **Contribution Start / End** | Years when money flows into the account. |
| **Withdrawal Start / End** | Years when money flows out. |
| **Contribution Type** | Fixed Amount, % of Income, or Fixed + Inflation. |
| **Contribution Value** | Annual contribution in today's dollars. |
| **Yearly Return (%)** | Expected annual return. |
| **Return changes with age** | A glide path, as on Retirement accounts. |
| **Withdrawal Type** | Fixed Amount, Fixed + Inflation, Draw Down to Zero, Cover Shortfall, or Other. |
| **Withdrawal Value** | Annual withdrawal for Fixed Amount and Fixed + Inflation. |
| **Tax Status** | Roth, Taxed Yearly (either kind), Taxed When Sold, Traditional, or Tax-Free. |
| **The starting balance already holds a gain** | Taxed When Sold only. Tick to enter **Paid In So Far ($)**, the cost basis: what was paid for the holdings behind the starting balance. Without it the whole starting balance counts as money paid in. |

**Taxed When Sold** is the closest match to a brokerage account that is mostly held, not traded. Nothing is taxed while it grows. The app tracks what has been paid in (the cost basis), and each withdrawal realises its share of the growth as a capital gain. *Taxed Yearly* instead taxes every year's growth as it is earned, which suits accounts that pay most of their return as interest or dividends.
| **Notes** | Free text for your own reference. |

---

## Historical data

Every account except Social Security and One-off Events has a **Historical Data** table at the bottom of its form. Use it to enter known past or current values:

- Add a row with the **+ Add row** button
- Set the **Year** and the **Amount** for that year

What the amount means, and whether it can be negative, depends on the account type:

- **Balance accounts** (Retirement, Savings, HSA, College, Loan, Mortgage): the account balance, which must be zero or greater. For a year *before* the simulation starts, enter the end-of-year balance — it becomes the opening balance when the simulation begins. For a year *inside* the simulation window, the value is used as that year's **opening** balance, and the year's earnings, contributions, withdrawals, and payments are applied on top of it.
- **Recorded contributions, earnings and withdrawals** stored in a file for a year inside the simulation window are replaced by the simulated amounts for that year.
- **Flow accounts** (Income, Expense): the actual amount earned or spent that year. A recorded actual replaces the computed value for that year — even if the year falls outside the account's start/end window. These can be negative: a net-loss year for an Income account, or a refund/credit year for an Expense account, are both legitimate. The exceptions are Expenses marked **Healthcare expense** or **Education expense** — their historical amounts must be zero or greater, since a negative cost cannot be reconciled against what HSA or College accounts pay.

Historical data is particularly useful for existing retirement accounts, HSA balances, or outstanding loan principals. Years before the first simulated year appear in the account's Projection chart but are otherwise only used to seed opening balances.

---

## Dashboard

Click **📊 Dashboard** to see the summary. It appears once a data file is open and at least one account is configured.

### Plan health

The box at the top gives the verdict: whether the plan is funded through its last year or the first year cash runs out, the year savings and retirement accounts are emptied (if they are), net worth and savings at the end, the savings peak, and lifetime tax.

### Tools

| Control | What it does |
|---|---|
| **Today's dollars** | Shows every amount with inflation taken out, so a figure decades away can be compared with what money buys today. Each account's chart and the Cash Flow page have their own box, and the CSV export and printable report follow the Dashboard's. |
| **Run Monte Carlo** | Runs the plan many times with investment returns that vary from year to year, then reports the share of runs in which cash never fell below zero — the same test Plan Health uses — and charts the 10th-percentile, median and 90th-percentile outcomes against the expected-return projection. Each run draws one market shock per year, shared by every investment account; the size of each account's swing is set by **Monte Carlo Volatility** in Settings. The result is reproducible (the same plan gives the same answer) and is cleared when the plan changes. |
| **Compare With...** | Opens a second plan file and draws its results as dashed lines on the charts. The open plan, and the file Save writes to, are untouched. **Clear Comparison** removes the lines. |
| **Export CSV...** | Saves the year-by-year totals (income, Social Security, tax, expenses, cash, savings, net worth and more) as a spreadsheet file. With *Today's dollars* ticked the figures are deflated and the file name says so. |
| **Printable Report...** | Saves a single web page with the plan's assumptions, the verdict, the main charts and the yearly table. Open it in a browser and print it, or print to PDF, to share. |
| **Find Answers** | Searches for three answers, each changing one thing and leaving the rest of the plan alone: how much could be spent each year (every expense scaled together), the earliest age you could retire, and how much must be saved (every contribution scaled together) for the money to last. |

### Scenarios

Below the charts, **Scenarios** holds named variations of the plan: a different retirement age for either person, spending as a percent of what is entered, returns and inflation shifted by a number of points, a Social Security cut, and a market drop in one year (the year you retire unless you choose another). In a drop, an account expecting 7% or more takes the whole fall; one expecting less is taken to hold fewer stocks and falls in proportion. Each one is run alongside the plan, drawn on the Cash, Savings and Net Worth charts as a dotted line, and listed in a table with whether the money lasts and what is left at the end. Scenarios are saved in the plan file and do not change the plan itself.

### Charts

| Chart | What it shows |
|---|---|
| **Cash / Income / Expense** | Your liquid cash balance, total income, and total expenses year by year. |
| **Savings & HSA** | The combined balance of all Retirement and Savings accounts (College balances are excluded), plus a separate line for the combined HSA balance. |
| **Monte Carlo** | Shown after **Run Monte Carlo**: the spread of cash plus savings across the runs. |
| **Net Worth** | Cash, savings, HSA and College balances plus home values, less loan and mortgage balances — with the home value, debt and College lines shown separately. |
| **Cost of Living** | Total annual lifestyle spending tracked from your Expense accounts. Drops in retirement if Retirement Cost of Living is set below 100%. |
| **Healthcare, Education & Tax** | Annual healthcare and education costs (whoever paid them) and tax paid (federal, state and payroll tax, and penalties). |

Each account's own chart is shown at the bottom of its form page under **Projection**.

---

## Cash Flow

The **Cash Flow** page answers "where did the money go in 2041?". Pick a year to see money in (wages, Social Security, withdrawals and other income) beside money out (each tax, expenses and contributions, healthcare and education paid from cash, and cash moved into savings), the cash balance at the start and end of the year, and what each account did. A table of every year is underneath.

## Checks

The **Checks** page lists everything the app noticed about the plan: analysis errors, warnings from the projection (cash running out, a loan that never pays off, an event outside the plan's years, a balance recorded years ago) and plain gaps such as no expenses or no way to cover a shortfall. Each line that names an account has a button that opens it. The sidebar shows the count and the first two warnings.

## Built-in Figures

Lists every yearly figure built into the app — tax tables, contribution limits, the Social Security wage index and taxable maximum, Medicare premiums, market history — with the years it covers and where it came from, so you can see what needs entering by hand for a later year.

---

## Model assumptions and simplifications

The simulator favors clarity over tax-code fidelity. Keep these simplifications in mind when comparing its output against other tools:

- **Tax.** Either two flat rates, or brackets, a standard deduction and capital-gains tiers (the published federal figures unless you enter your own) indexed by your inflation rate. State tax is a single flat rate; payroll tax is optional and treats every Income account as wages. Itemised deductions and credits are not included. Deductions can offset other income in the same year, but a negative taxable total never produces a refund.
- **Social Security.** The full-retirement-age benefit is either what you enter or an estimate from earnings; the estimate fills unrecorded past years from today's pay and a typical career pattern, projects the wage index at inflation plus real wage growth, and treats ten years of earnings as eligible. Claiming adjustments use whole years of age. A survivor's benefit is "the larger of the two"; benefits withheld by the earnings test are not repaid later. State taxes on benefits are not modelled.
- **Required distributions and penalties.** Required minimum distributions use the Uniform Lifetime Table for every owner. The early-withdrawal penalty uses age 60 for 59½.
- **Contribution limits** are the figures you enter, raised by your inflation rate rather than by the IRS's own rounding rules. They apply to each account separately unless you set **Limit Applies To**; the Checks page points out a person with several accounts each on its own limit.
- **Healthcare premiums.** Medicare premiums and surcharge tiers are the 2027 published figures moved with inflation, though premiums have usually risen faster. The surcharge uses taxable income, not the exact income measure Medicare uses.
- **Homes.** The gain on a sale is measured from one purchase price, with the full main-home exclusion; renting is an Expense account you add yourself.
- **Monte Carlo.** Returns are drawn from a normal distribution, independently each year (or taken from market history in replay mode), with one shock shared by all accounts. Inflation, wages and spending do not vary between runs.
- **Employer match follows the account's tax status.** A match into a Roth account is modeled as Roth money (never taxed). Real employer matches are pre-tax and taxed at withdrawal.
- **"Taxed Yearly" accounts realize earnings annually.** All earnings are taxed in the year they are earned. *Taxed When Sold* defers tax and tracks one average cost basis for the account, not individual lots.
- **College withdrawals beyond the entered education expenses settle off-ledger.** They are assumed to pay education costs you have not entered. Non-qualified withdrawals (tax and penalty on earnings) are not modelled.
- **Net worth counts homes entered on a Mortgage account**, from the mortgage's Start Year. Other property, vehicles and businesses are not included.
- **Annual timing.** Results are reported once per year. Loans and mortgages are the exception inside the year: interest and payments are applied period by period, so balances match a lender's schedule. Contributions and withdrawals elsewhere happen once, after the year's earnings.
- **Shortfall withdrawals estimate tax once.** *Cover Shortfall* sizes withdrawals from the income known at that point in the year. Any small remainder is picked up by *Cover cash shortfalls from savings*, if that is on.
- **Non-amortizing debt is flagged, not fixed.** If a loan or mortgage payment doesn't cover its interest, or the payment window ends with a balance outstanding, the simulation continues and a warning appears in the sidebar.

---

## Tips

**Link retirement contributions to income.** Set Contribution Type to *% of Income* and select your salary under Income Link. This keeps contributions proportional to your pay automatically.

**Use "Cover Shortfall" for the accounts you will live on.** It withdraws only what your other income does not cover. Use "Draw Down to Zero" instead when you want an account emptied by a set year regardless of need.

**Put idle cash to work.** In Settings, choose a savings account under *Sweep Surplus Cash Into*; otherwise surplus income accumulates as cash earning nothing.

**Mark medical costs as healthcare expenses.** Create your HSA account, then open each medical Expense and check *Healthcare expense*. The simulation will draw from your HSA accounts first and charge any remainder to your cash balance.

**Test the plan against bad markets.** *Run Monte Carlo* on the Dashboard shows how often the money lasts when returns vary. A plan that only works with average returns every year is fragile.

**Keep it current.** Once a year, open *Yearly Update* and enter each account's balance from its statement; close the accounts you no longer hold. If you keep your transactions in the Ledger app, *Import Actuals* fills in last year's spending and the cash you hold as well.

**Compare scenarios side by side.** Add a scenario on the Dashboard for a different retirement age, spending level or market. For changes a scenario cannot make (a Roth conversion, a different house), save a copy of the plan and use *Compare With...* to overlay the two.

**Hover over any field label for a tooltip** explaining what the field does and what units it expects.

**Enter amounts as they are today.** Charts show future (inflated) dollars unless *Today's dollars* is ticked on the Dashboard. Income grows by its raise, Social Security by its cost-of-living adjustment, and escrow by inflation automatically. For contributions, withdrawals, expenses and payments, choose *Fixed + Inflation* to have the amount keep pace with inflation — *Fixed Amount* stays at the same number of dollars forever.
