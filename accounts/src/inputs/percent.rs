//! User input percent values
//!
//! Some fields are allowed to be input as a percent.  These types parse those
//! fields to return meaningful values based on text, calculate, and contant value inputs.

use serde::{Deserialize, Serialize};

use super::settings;

/// These values can be input as constants or as computed values (strings)
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum PercentInput {
    /// Calculated value based on suggested options
    Calculate(PercentSuggestions),
    /// Constant value
    ConstantFloat(f64),
    /// Constant string
    ConstantString(String),
}

impl PercentInput {
    pub fn value(&self, settings: &settings::Settings) -> f64 {
        match self {
            Self::Calculate(input) => input.value(settings),
            Self::ConstantFloat(input) => *input,
            // Not a number: NaN, which every account's validation rejects
            // with the field's name.  (Quietly reading it as 0% would turn a
            // typo into a zero return or an interest-free loan.)
            Self::ConstantString(input) => input.trim().parse().unwrap_or(f64::NAN),
        }
    }
}

/// Options for strings on percent inputs
///
/// These are smart values that correlate to values previously defined in the application.
/// When selected by the user the correlating value will be returned.  For example,
/// the base inflation rate is defined in the general application settings but can be
/// selected as the value for any field that is a percent such that if you change the base
/// inflation setting then that account's percent value (such as increase in an expense) will
/// change to reflect the newly set value.
#[derive(Debug, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum PercentSuggestions {
    InflationBase,
}

impl PercentSuggestions {
    pub fn value(&self, settings: &settings::Settings) -> f64 {
        match self {
            Self::InflationBase => settings.inflation_base,
        }
    }
}

/// A yearly return that changes with age: the account's own return until
/// `from_age`, then a straight line to `end_return` at `to_age`, and
/// `end_return` from then on (moving from stocks toward bonds)
#[derive(Debug, Copy, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Glide {
    /// Last age at the account's own return
    pub from_age: u32,
    /// Age from which the return is `end_return`
    pub to_age: u32,
    /// The return at the end of the path, as a percent
    pub end_return: f64,
}

impl Glide {
    /// The expected return at `age`, given the account's own return `base`
    pub fn apply(&self, base: f64, age: u32) -> f64 {
        if age <= self.from_age {
            base
        } else if age >= self.to_age {
            self.end_return
        } else {
            let done = (age - self.from_age) as f64 / (self.to_age - self.from_age) as f64;
            base + (self.end_return - base) * done
        }
    }
    /// Check the path makes sense
    pub fn validate(&self) -> Result<(), crate::Error> {
        if self.to_age < self.from_age {
            return Err(crate::Error::config(format!(
                "the return glide path must end at or after the age it starts (got {} to {})",
                self.from_age, self.to_age
            )));
        }
        crate::require_rate_above_neg_100(self.end_return, "glide path end return")
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_fixtures::test_settings_values;
    use super::*;
    use float_cmp::assert_approx_eq;

    #[test]
    fn percent_input() {
        let p1 = PercentInput::Calculate(PercentSuggestions::InflationBase);
        let p2 = PercentInput::ConstantFloat(75_f64);
        let p3 = PercentInput::ConstantString("40".into());

        assert_approx_eq!(f64, p1.value(&test_settings_values()), 5_f64);
        assert_approx_eq!(f64, p2.value(&test_settings_values()), 75_f64);
        assert_approx_eq!(f64, p3.value(&test_settings_values()), 40_f64);
    }

    #[test]
    fn unparseable_percent_string_is_not_a_number() {
        // NaN, so that the account's validation rejects it by name instead
        // of the plan quietly running with 0%
        let p = PercentInput::ConstantString("not a number".into());
        assert!(p.value(&test_settings_values()).is_nan());
        assert!(
            crate::require_rate_above_neg_100(p.value(&test_settings_values()), "rate").is_err()
        );
        // a number written as text still reads
        let p = PercentInput::ConstantString(" 4.5 ".into());
        assert_approx_eq!(f64, p.value(&test_settings_values()), 4.5_f64);
    }

    #[test]
    fn glide_path_moves_the_return_in_a_straight_line() {
        let glide = Glide {
            from_age: 55,
            to_age: 65,
            end_return: 4.0,
        };
        assert_eq!(glide.apply(7.0, 40), 7.0);
        assert_eq!(glide.apply(7.0, 55), 7.0);
        assert!((glide.apply(7.0, 60) - 5.5).abs() < 1e-12);
        assert_eq!(glide.apply(7.0, 65), 4.0);
        assert_eq!(glide.apply(7.0, 90), 4.0);
        assert!(glide.validate().is_ok());
        assert!(
            Glide {
                from_age: 70,
                to_age: 60,
                end_return: 4.0
            }
            .validate()
            .is_err()
        );
    }
}
