//! A printable report: one self-contained web page with the assumptions,
//! the main charts and the year-by-year table.  Opened in a browser it can
//! be printed or saved as a PDF.

use accounts::{Table, YearlyTotals};
use serde_json::Value;

use crate::dashboard::Deflator;
use crate::widgets::fmt_dollars;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const COLORS: [&str; 4] = ["#1f77b4", "#d62728", "#2ca02c", "#9467bd"];

/// A line chart as inline SVG
fn chart(title: &str, series: &[(&str, &Table)], deflator: &Deflator) -> String {
    const WIDTH: f64 = 900.0;
    const HEIGHT: f64 = 300.0;
    const LEFT: f64 = 90.0;
    const BOTTOM: f64 = 30.0;
    const TOP: f64 = 10.0;
    let points: Vec<Vec<(u32, f64)>> = series
        .iter()
        .map(|(_, table)| {
            table
                .iter()
                .map(|(year, value)| (year, deflator.apply(year, value)))
                .collect()
        })
        .collect();
    let all = points.iter().flatten();
    let first_year = all.clone().map(|(year, _)| *year).min().unwrap_or(0);
    let last_year = all.clone().map(|(year, _)| *year).max().unwrap_or(0);
    let low = all.clone().map(|(_, v)| *v).fold(0.0, f64::min);
    let high = all.clone().map(|(_, v)| *v).fold(1.0, f64::max);
    let x = |year: u32| {
        let span = (last_year - first_year).max(1) as f64;
        LEFT + (year - first_year) as f64 / span * (WIDTH - LEFT - 10.0)
    };
    let y = |value: f64| TOP + (high - value) / (high - low) * (HEIGHT - TOP - BOTTOM);

    let mut svg = format!(
        "<h3>{}</h3>\n<svg viewBox=\"0 0 {WIDTH} {HEIGHT}\" role=\"img\">\n",
        escape(title)
    );
    // horizontal guides with their amounts
    for step in 0..=4 {
        let value = low + (high - low) * step as f64 / 4.0;
        svg.push_str(&format!(
            "<line x1=\"{LEFT}\" x2=\"{}\" y1=\"{:.1}\" y2=\"{:.1}\" stroke=\"#ddd\"/>\
             <text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"11\">{}</text>\n",
            WIDTH - 10.0,
            y(value),
            y(value),
            LEFT - 6.0,
            y(value) + 4.0,
            fmt_dollars(value)
        ));
    }
    // a year label every ten years
    for year in (first_year..=last_year).filter(|year| year % 10 == 0) {
        svg.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\" font-size=\"11\">{}</text>\n",
            x(year),
            HEIGHT - 10.0,
            year
        ));
    }
    for (index, line) in points.iter().enumerate() {
        let path: Vec<String> = line
            .iter()
            .map(|(year, value)| format!("{:.1},{:.1}", x(*year), y(*value)))
            .collect();
        svg.push_str(&format!(
            "<polyline fill=\"none\" stroke=\"{}\" stroke-width=\"2\" points=\"{}\"/>\n",
            COLORS[index % COLORS.len()],
            path.join(" ")
        ));
    }
    svg.push_str("</svg>\n<p class=\"legend\">");
    for (index, (name, _)) in series.iter().enumerate() {
        svg.push_str(&format!(
            "<span style=\"color:{}\">&#9632;</span> {} &nbsp; ",
            COLORS[index % COLORS.len()],
            escape(name)
        ));
    }
    svg.push_str("</p>\n");
    svg
}

fn row(label: &str, value: String) -> String {
    format!(
        "<tr><th>{}</th><td>{}</td></tr>\n",
        escape(label),
        escape(&value)
    )
}

fn assumptions(settings: &Value) -> String {
    let number = |key: &str| settings[key].as_f64().unwrap_or(0.0);
    let born = number("yearBorn");
    let mut out = String::from("<table class=\"facts\">\n");
    out += &row(
        "Plan years",
        format!(
            "{:.0} to {:.0}",
            number("yearStart"),
            (born + number("ageDie")).max(
                settings["spouse"]["yearBorn"].as_f64().unwrap_or(0.0)
                    + settings["spouse"]["ageDie"].as_f64().unwrap_or(0.0)
            )
        ),
    );
    out += &row(
        "You",
        format!(
            "born {:.0}, retire at {:.0}, plan to age {:.0}",
            born,
            number("ageRetire"),
            number("ageDie")
        ),
    );
    if settings["spouse"].is_object() {
        let spouse = &settings["spouse"];
        out += &row(
            "Spouse",
            format!(
                "born {}, retire at {}, plan to age {}",
                spouse["yearBorn"], spouse["ageRetire"], spouse["ageDie"]
            ),
        );
    }
    out += &row("Inflation", format!("{}% a year", number("inflationBase")));
    out += &row(
        "Income tax",
        if settings["taxMode"].as_str() == Some("brackets") {
            format!(
                "federal brackets, {}",
                if settings["filingStatus"].as_str() == Some("married_joint") {
                    "married filing jointly"
                } else {
                    "single"
                }
            )
        } else {
            format!(
                "flat {}% on income, {}% on capital gains",
                number("taxIncome"),
                number("taxCapitalGains")
            )
        },
    );
    if number("stateTaxRate") > 0.0 {
        out += &row("State income tax", format!("{}%", number("stateTaxRate")));
    }
    out += &row(
        "Payroll tax on wages",
        String::from(if settings["payrollTax"].as_bool().unwrap_or(false) {
            "included"
        } else {
            "not included"
        }),
    );
    out += &row(
        "Spending in retirement",
        format!(
            "{}% of spending before it",
            number("retirementCostOfLiving")
        ),
    );
    let cash = &settings["cash"];
    out += &row(
        "Cash",
        format!(
            "{} to start, {} kept as a buffer, shortfalls {} from savings",
            fmt_dollars(cash["starting"].as_f64().unwrap_or(0.0)),
            fmt_dollars(cash["buffer"].as_f64().unwrap_or(0.0)),
            if cash["coverShortfalls"].as_bool().unwrap_or(false) {
                "covered"
            } else {
                "not covered"
            }
        ),
    );
    let healthcare = &settings["healthcare"];
    if healthcare["medicarePremiums"].as_bool().unwrap_or(false)
        || healthcare["pre65Premium"].as_f64().unwrap_or(0.0) > 0.0
    {
        out += &row(
            "Health insurance",
            format!(
                "Medicare premiums {}, {} a year each before 65",
                if healthcare["medicarePremiums"].as_bool().unwrap_or(false) {
                    "included"
                } else {
                    "not included"
                },
                fmt_dollars(healthcare["pre65Premium"].as_f64().unwrap_or(0.0))
            ),
        );
    }
    out += "</table>\n";
    out
}

fn account_list(data: &Value) -> String {
    let mut accounts: Vec<(&str, &str)> = data["accounts"]
        .as_object()
        .map(|map| {
            map.values()
                .map(|account| {
                    (
                        account["type"].as_str().unwrap_or(""),
                        account["name"].as_str().unwrap_or("Unnamed"),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    accounts.sort();
    let mut out = String::from("<table class=\"facts\">\n");
    for (type_key, name) in accounts {
        out += &row(type_key, name.to_string());
    }
    out += "</table>\n";
    out
}

/// The whole report as one HTML document
pub fn build(
    name: &str,
    data: &Value,
    totals: &YearlyTotals,
    warnings: &[String],
    real_dollars: bool,
) -> String {
    let settings = &data["settings"];
    let deflator = Deflator::new(settings, real_dollars);
    let summary = totals.summary();
    let dollars = |year: u32, value: f64| fmt_dollars(deflator.apply(year, value));
    let born = settings["yearBorn"].as_u64().unwrap_or(0) as u32;

    let mut html =
        String::from("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n");
    html += &format!("<title>{} - financial plan</title>\n", escape(name));
    html += "<style>\n\
        body{font-family:system-ui,Segoe UI,Helvetica,Arial,sans-serif;margin:2em auto;max-width:960px;color:#222}\n\
        h1{margin-bottom:0} h2{margin-top:1.6em;border-bottom:1px solid #ccc}\n\
        table{border-collapse:collapse;width:100%} td,th{padding:3px 8px;text-align:right;font-size:13px}\n\
        table.facts th{text-align:left;width:14em;font-weight:600} table.facts td{text-align:left}\n\
        table.years tr:nth-child(even){background:#f4f4f4} table.years th{border-bottom:1px solid #999}\n\
        .good{color:#2a7d46;font-weight:600} .bad{color:#c0392b;font-weight:600}\n\
        .legend{font-size:13px} svg{width:100%;height:auto} .note{color:#666;font-size:13px}\n\
        @media print{body{margin:0;max-width:none} h2{break-after:avoid} svg,table.facts{break-inside:avoid} thead{display:table-header-group}}\n\
        </style></head><body>\n";
    html += &format!("<h1>{}</h1>\n", escape(name));
    html += &format!(
        "<p class=\"note\">Financial plan projection. All amounts are in {}.</p>\n",
        if real_dollars {
            "today's dollars (inflation taken out)"
        } else {
            "the dollars of each year (not adjusted for inflation)"
        }
    );

    html += "<h2>Summary</h2>\n";
    html += &match summary.first_negative_cash_year {
        None => format!(
            "<p class=\"good\">The plan is funded through {}.</p>\n",
            summary.end_year
        ),
        Some(year) => format!("<p class=\"bad\">Cash runs out in {}.</p>\n", year),
    };
    html += "<table class=\"facts\">\n";
    html += &row(
        "Net worth at the end",
        dollars(summary.end_year, summary.end_net_worth),
    );
    html += &row(
        "Savings at the end",
        dollars(summary.end_year, summary.end_savings),
    );
    let lifetime_tax: f64 = totals
        .tax_burden
        .iter()
        .map(|(year, tax)| deflator.apply(year, tax))
        .sum();
    html += &row("Lifetime tax", fmt_dollars(lifetime_tax));
    if let Some(year) = summary.savings_depleted_year {
        html += &row("Savings are empty from", year.to_string());
    }
    html += "</table>\n";

    html += "<h2>Assumptions</h2>\n";
    html += &assumptions(settings);
    html += "<h2>Accounts</h2>\n";
    html += &account_list(data);

    html += "<h2>Charts</h2>\n";
    html += &chart(
        "Cash, income and expenses",
        &[
            ("Cash", &totals.net),
            ("Income", &totals.income),
            ("Expenses", &totals.expense),
        ],
        &deflator,
    );
    html += &chart(
        "Savings",
        &[("Savings", &totals.saving), ("HSA", &totals.hsa)],
        &deflator,
    );
    html += &chart(
        "Net worth",
        &[
            ("Net worth", &totals.net_worth),
            ("Debt", &totals.debt),
            ("Home value", &totals.home_value),
        ],
        &deflator,
    );

    html += "<h2>Year by year</h2>\n<table class=\"years\"><thead><tr>\
             <th>Year</th><th>Age</th><th>Income</th><th>Social Security</th><th>Tax</th>\
             <th>Expenses</th><th>Cash</th><th>Savings</th><th>Net worth</th></tr></thead><tbody>\n";
    for year in totals.years() {
        let cell = |table: &Table| dollars(year, table.get(year).unwrap_or_default());
        html += &format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
            year,
            year.saturating_sub(born),
            cell(&totals.income),
            cell(&totals.ssa_benefit),
            cell(&totals.tax_burden),
            cell(&totals.expense),
            cell(&totals.net),
            cell(&totals.saving),
            cell(&totals.net_worth),
        );
    }
    html += "</tbody></table>\n";

    if !warnings.is_empty() {
        html += "<h2>Things to check</h2>\n<ul>\n";
        for warning in warnings {
            html += &format!("<li>{}</li>\n", escape(warning));
        }
        html += "</ul>\n";
    }
    html += "<p class=\"note\">A projection from the figures entered, not a forecast or advice. \
             Print this page, or save it as a PDF from the print dialog.</p>\n</body></html>\n";
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_is_a_complete_page_with_every_year() {
        let data: Value =
            serde_json::from_str(include_str!("../../examples/sample_plan.json")).unwrap();
        let (_, totals) = crate::analyze::run_analysis(&data).unwrap();
        let html = build(
            "Alex & Jordan <plan>",
            &data,
            &totals,
            &[String::from("a warning")],
            true,
        );
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.trim_end().ends_with("</html>"));
        assert!(html.contains("Alex &amp; Jordan &lt;plan&gt;"));
        assert!(html.contains("today's dollars"));
        assert_eq!(html.matches("<svg").count(), 3);
        for year in totals.years() {
            assert!(html.contains(&format!("<tr><td>{}</td>", year)));
        }
        assert!(html.contains("a warning"));
    }
}
