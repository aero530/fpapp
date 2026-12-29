# financial planning app

A financial planning & simulation application.

### [Try it in your browser →](https://aero530.github.io/fpapp/)

The full app, nothing to install. There is no backend: your plan file is read
from and written to your own computer and is never uploaded anywhere.

![screenshot_loan](https://github.com/aero530/fpapp/raw/main/egui/screenshot.png "Retirement")

[User Manual](https://github.com/aero530/fpapp/raw/main/USER_MANUAL.md)

## Features

- Simulate income and expenses through retirement
- Track historic account balances
- Support multiple account types
  - Income
  - Retirement (IRA, Roth IRA, 401K)
  - Social Security
  - Pensions and annuities
  - College Savings (529)
  - Expenses (such as grocery, car, utilities, insurance, entertainment, rent, etc.)
  - Loans (student, car, etc.)
  - Mortgage
  - Savings
  - Health Savings Account (HSA)
- Make pretty graphs
- Financial data saved locally as human readable json file
- Run as a desktop app, or self-host it as a WebAssembly page on any web server


## Installing it

**Windows** — download `FinancialPlanner-<version>-x64.msi` from the
[latest release](https://github.com/aero530/fpapp/releases/latest) and run it.

It installs for the current user only, into
`%LOCALAPPDATA%\Programs\Financial Planner`, so there is no UAC prompt. A new
version replaces the old one in place. The installer is not code-signed, so
SmartScreen warns the first time it is downloaded. If the retired Tauri version
(4.x, "fpapp") is still installed, uninstall it separately — it lives in
Program Files under a different name and this package leaves it alone.

To build the MSI locally:

```powershell
.\installer\build.ps1            # -> target\installer\FinancialPlanner-5.2.0-x64.msi
.\installer\verify.ps1           # installs it, launches it, uninstalls it again
```

`build.ps1` provisions a pinned, checksummed WiX 3.14 into `target/` on first
run; nothing is installed system-wide and no administrator rights are needed.
The wizard artwork, the application icon and the licence page are all generated
from `egui/assets/icon-256.png` and `LICENSE` at build time, so there is no
second copy of either to drift.

Pushing a `v*` tag runs [.github/workflows/release.yml](.github/workflows/release.yml),
which builds and verifies the MSI on a Windows runner and attaches it to the
matching GitHub release. It can also be run by hand from the Actions tab.


## Running it

**Desktop** — `cargo run --release` starts the native app (eframe/wgpu).

**Browser** — the same app also compiles to WebAssembly. The
[online demo](https://aero530.github.io/fpapp/) is that build, published to
GitHub Pages from `main` by
[.github/workflows/pages.yml](.github/workflows/pages.yml).

It can equally be self-hosted as static files on any web server:

```powershell
.\egui\web\build.ps1        # or ./egui/web/build.sh on Linux
```

then copy `egui/web/dist/` into the document root. There is no backend and no
uploading: plans are opened from and saved back to the machine running the
browser. See [egui/web/README.md](egui/web/README.md) for Apache configuration
and the details of how saving works per browser.


## Computation Flow

The engine (`accounts/`) runs the plan one year at a time. [accounts/README.md](accounts/README.md) has the detail; in outline:

- Accounts marked closed are left out (the app does this before the engine sees the plan).
- Validate the settings, then fix the simulation order: accounts grouped by type
  (Income → Pension → Event → Social Security → Expense → HSA → Mortgage → Loan →
  College → Retirement → Savings), by name within a type, so results are reproducible.
- Initialise every account from its historical data, hand each Social Security
  estimate its owner's earnings, and link spouses' benefits.
- For each year from the plan's first to the later of the two deaths:
  - Carry cash forward (the first year starts from the cash held today).
  - Add the health-insurance premiums the plan charges itself.
  - Simulate each account in order; each returns its effect on the year's
    totals (income, taxable income, gains, expenses, penalties), which later
    accounts can see. Accounts that withdraw "whatever the year needs" run last.
  - Work out payroll tax on wages.
  - Settle the year: tax Social Security once for the household, deposit
    income, pay federal, state and payroll tax and penalties, pay expenses and
    whatever healthcare and education costs the HSA and College accounts did
    not cover, and deliver Roth conversions.
  - Cover a cash shortfall from savings (in the chosen order, with the tax and
    any penalty the withdrawal causes), then sweep cash above the buffer into
    savings.
  - Record the balance sheet: savings, HSA, College, debt, home value, net worth.
- Return each account's chart data and the year-by-year totals.

## Data file format

The app reads and writes a single JSON file. Top-level structure:

```json
{
  "settings": {
    "ageRetire": 65,
    "ageDie": 90,
    "yearBorn": 1975,
    "yearStart": 2020,
    "inflationBase": 3.0,
    "taxIncome": 22.0,
    "taxCapitalGains": 15.0,
    "retirementCostOfLiving": 80.0,
    "ssa": {
      "breakpoints":             { "low": 25000, "high": 34000 },
      "taxableIncomePercentage": { "low": 50,    "high": 85    }
    }
  },
  "accounts": {
    "<uuid>": {
      "type": "retirement",
      "name": "My 401k",
      "startIn": "yearStart",
      "endIn": { "base": "yearRetire", "delta": -1 },
      "startOut": "yearRetire",
      "endOut": "yearDie",
      "contributionValue": 19500,
      "contributionType": "fixed",
      "yearlyReturn": 6.0,
      "withdrawalType": "end_at_zero",
      "taxStatus": "contribute_pretax_taxed_when_used",
      "table": { "2020": 85000 },
      "incomeLink": "<uuid> | null"
    }
  }
}
```

The UI holds this entire blob as a `serde_json::Value`. It is only deserialised into typed Rust structs when `analyze::run_analysis()` is called.


## To do

- [ ] Improve tests to verify calculations for all account types


## Revision History ##

### v0.0.1 - 8.3.12 ###

- Initial development in Octave

### v0.0.2 - 8.27.12 ###

- Convert to SciLab.

### v0.0.3 - 9.1.12 ###

- Update input numbers

### v0.0.4 - 12.22.12 ###

- Update input numbers

### v0.0.5 - 10.27.13 ###

- Update input numbers - <http://money.msn.com/retirement/retirement-calculator.aspx>

### v0.1.0 - 12.30.13 ###

- Convert to Python

### v0.1.1 - 6.1.14 ###

- Update input numbers

### v0.1.2 - 12.7.14 ###

- Update input numbers

### v0.1.3 - 12.1.15 ###

- Update input numbers

### v0.1.4 - 3.10.17 ###

- Update input numbers

### v1.0.0 - 10.5.18 ###

- Convert to JS / electron
- Save user data as json instead of at the beginning of the code file
- Release v1.0.0

### v1.0.1 - 10.9.18 ###

- Added social security account type

### v1.0.2 - 10.10.18 ###

- Update with new theme

### v1.0.3 - 11.14.18 ###

- Update to electron 3.0

### v1.0.4 - 12.29.18 ###

- Update to babel 7
- Migrate from 2 package.json to single package.json
- Replace react-router-redux with connected-react-router
- Remove unused dependencies

### v2.0.0 - 10.3.19 ###

- Change to new project template
- Update dependencies
- Fix calculation bugs
- Add social security income source

### v2.1.0 - 10.17.19 ###

- Add file-new
- Refresh pages on file-open or file-new

### v2.1.1 - 12.9.19 ###

- Fix data type storage bug from MUI Editable table fields

### v3.0.0 - ________ ###

- Convert to Rust & Tauri

### v4.0.0 - ________ ###

- Update to Tauri 2.0

### v5.0.0 - 6/30/26 ###

- Convert to egui
- Leave depricated tauri version in place for now

### v5.1.0 - 8/4/26 ###

- Add a WebAssembly build of the egui app, self-hostable as static files
- Open and save plans from the browser without uploading them anywhere
- Retire the deprecated tauri version (tagged `tauri-final` before removal)
- Add a per-user Windows installer (MSI), built and verified by CI on a `v*` tag
- Publish the web build to GitHub Pages as an online demo

### v5.2.0 - 12/27/26 ###

- Fix the modelling issues found in a code review (see `CODE_REVIEW.md`): Social Security indexing and household taxation, shortfall-driven withdrawals, loan and mortgage amortisation
- Add cash rules: a buffer, sweeping surplus cash into savings, and covering shortfalls from savings
- Add Social Security claiming age, spousal and survivor benefits, the earnings test and a benefit-cut what-if
- Estimate Social Security benefits from earnings (or enter your own figure, or switch the benefit off)
- Saved plans list every setting, including ones left at their default
- Chart axes show dollar amounts with thousands separators
- Tax brackets, standard deduction and capital-gains tiers are editable in Settings, starting from the published federal figures (2025-2027)
- HSA accounts choose self-only or family cover and start at the federal contribution limit
- Add a spouse / partner, federal tax brackets by filing status, contribution limits, required minimum distributions, the early-withdrawal penalty and Roth conversions
- Add education expenses paid from college accounts, one-off events, net worth and CSV export
- Add a plan-health summary, a today's-dollars view, Monte Carlo analysis and plan comparison to the dashboard
- Warn before discarding unsaved changes
- Fix the issues found in a second code review (see `CODE_REVIEW_2.md`): plan files can no longer be corrupted or overwritten by mistake, shortfall withdrawals pay the early-withdrawal penalty, Monte Carlo and Plan Health use the same test
- Add cash on hand today, payroll and state tax, filing status that follows the household, Medicare premiums, pensions, buying and selling a home, and savings taxed when sold
- Add a claiming-age comparison, bracket-filling Roth conversions, withdrawal order by tax type, goal seek, scenarios, returns that change with age and a market-history Monte Carlo
- Add Social Security statement import, Cash Flow, Checks and Built-in Figures pages, undo and redo, autosave and backups, and a printable report
- Add closed accounts, a Yearly Update page, estimating a balance forward from an old one, and rolling one account into another
- Add an Import Actuals page that fills in past years' spending and income, and Cash Today, from a file saved by the Ledger app
- Contribution limits can be shared across one person's accounts, with the larger catch-up at 60 to 63; add the 2025-2028 deduction for over-65s, tax on a home-sale gain, and the couple's threshold for the additional Medicare tax
- Work after claiming raises a Social Security estimate; compare both claiming ages for a couple, with break-even ages; add a market-drop scenario
