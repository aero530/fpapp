//! Reading the earnings record out of a Social Security statement: either
//! the table copied from the ssa.gov earnings page, or the XML file the
//! site offers as a download.

/// Years the Social Security wage index covers, and a little beyond
const YEARS: std::ops::RangeInclusive<u32> = 1951..=2100;

/// Earnings by year found in `text`, oldest first.  Empty when nothing in
/// it looks like an earnings record.
pub fn parse_earnings(text: &str) -> Vec<(u32, f64)> {
    let mut found = if text.contains("FicaEarnings") {
        parse_xml(text)
    } else {
        parse_table(text)
    };
    found.sort_by_key(|(year, _)| *year);
    found.dedup_by_key(|(year, _)| *year);
    found
}

/// The statement's XML: each year is an element carrying `startYear="…"`
/// with a `FicaEarnings` element inside it.  A year not yet on record is
/// given as -1.
fn parse_xml(text: &str) -> Vec<(u32, f64)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("startYear=\"") {
        rest = &rest[at + "startYear=\"".len()..];
        let year: Option<u32> = rest.get(..4).and_then(|digits| digits.parse().ok());
        // only up to the next year's element
        let scope = &rest[..rest.find("startYear=\"").unwrap_or(rest.len())];
        let amount = scope.find("FicaEarnings>").and_then(|at| {
            let value = &scope[at + "FicaEarnings>".len()..];
            value[..value.find('<')?].trim().parse::<f64>().ok()
        });
        if let (Some(year), Some(amount)) = (year, amount)
            && YEARS.contains(&year)
            && amount >= 0.0
        {
            found.push((year, amount));
        }
    }
    found
}

/// A copied table: one year per line, the year first and the earnings taxed
/// for Social Security in the next column.  Dollar signs and thousands
/// separators are ignored; lines without both are skipped.
fn parse_table(text: &str) -> Vec<(u32, f64)> {
    let mut found = Vec::new();
    for line in text.lines() {
        let mut tokens = line
            .split(|c: char| c.is_whitespace() || c == ';')
            .filter(|token| !token.is_empty());
        let Some(year) = tokens
            .next()
            .and_then(|token| token.trim_end_matches([':', ',']).parse::<u32>().ok())
            .filter(|year| YEARS.contains(year))
        else {
            continue;
        };
        let amount = tokens.find_map(|token| {
            let cleaned: String = token.chars().filter(|c| !matches!(c, '$' | ',')).collect();
            cleaned
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
        });
        if let Some(amount) = amount {
            found.push((year, amount));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_copied_table() {
        let text = "Work Year\tEarnings Taxed for Social Security\tEarnings Taxed for Medicare\n\
                    2023\t$168,600\t$212,345\n\
                    2022\t$147,000\t$190,000\n\
                    2021 $ 98,500.50 $98,500.50\n\
                    2020\tNot yet recorded\n\
                    1999: 12,000\n\
                    Total 123\n";
        assert_eq!(
            parse_earnings(text),
            vec![
                (1999, 12000.0),
                (2021, 98500.5),
                (2022, 147000.0),
                (2023, 168600.0)
            ]
        );
    }

    #[test]
    fn reads_the_xml_download() {
        let text = r#"<osss:EarningsRecord>
            <osss:Earnings startYear="2001" endYear="2001">
              <osss:FicaEarnings>31000</osss:FicaEarnings>
              <osss:MedicareEarnings>31000</osss:MedicareEarnings>
            </osss:Earnings>
            <osss:Earnings startYear="2002" endYear="2002">
              <osss:FicaEarnings>-1</osss:FicaEarnings>
              <osss:MedicareEarnings>-1</osss:MedicareEarnings>
            </osss:Earnings>
            <osss:Earnings startYear="2000" endYear="2000">
              <osss:FicaEarnings>28500</osss:FicaEarnings>
            </osss:Earnings>
        </osss:EarningsRecord>"#;
        assert_eq!(parse_earnings(text), vec![(2000, 28500.0), (2001, 31000.0)]);
    }

    #[test]
    fn other_text_gives_nothing() {
        assert!(parse_earnings("hello world\n12 apples").is_empty());
        assert!(parse_earnings("").is_empty());
    }
}
