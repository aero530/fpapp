//! Crate error type

/// Errors produced while loading, validating, or simulating a plan.
///
/// The variants let a UI distinguish "your file is malformed" from "your plan
/// is inconsistent" from "the simulation itself failed".
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// Malformed data in the user's data file (bad year keys, unparseable values)
    #[error("invalid data: {0}")]
    Data(String),
    /// Configuration that cannot be simulated (validation failures)
    #[error("invalid configuration: {0}")]
    Config(String),
    /// A failure during the year-by-year simulation
    #[error("account '{account}', year {year}: {message}")]
    Simulation {
        account: String,
        year: u32,
        message: String,
    },
    /// An internal invariant was violated (a bug, not a user error)
    #[error("internal error: {0}")]
    Internal(String),
}

impl Error {
    pub fn data(message: impl Into<String>) -> Self {
        Error::Data(message.into())
    }
    pub fn config(message: impl Into<String>) -> Self {
        Error::Config(message.into())
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Error::Internal(message.into())
    }
    /// The bare message, without the variant's Display prefix.  Use this when
    /// nesting an error inside another so prefixes don't stack up.
    pub fn message(&self) -> &str {
        match self {
            Error::Data(m) | Error::Config(m) | Error::Internal(m) => m,
            Error::Simulation { message, .. } => message,
        }
    }
    /// Prepend context to the message while keeping the variant (so wrapping
    /// does not turn everything into a differently-typed error or duplicate
    /// the Display prefix).
    pub(crate) fn with_context(self, context: impl std::fmt::Display) -> Self {
        match self {
            Error::Data(m) => Error::Data(format!("{context}: {m}")),
            Error::Config(m) => Error::Config(format!("{context}: {m}")),
            Error::Internal(m) => Error::Internal(format!("{context}: {m}")),
            e @ Error::Simulation { .. } => e,
        }
    }
}

/// Config error when a user-supplied dollar amount is negative.  Used by
/// account `init` validation so bad inputs fail fast with a clear message
/// instead of surfacing as mid-simulation internal errors.
pub(crate) fn require_non_negative(value: f64, field: &str) -> Result<(), Error> {
    // written so that NaN and infinity fail too
    if !(value >= 0_f64 && value.is_finite()) {
        Err(Error::config(format!(
            "{} must be a number that is not negative (got {})",
            field, value
        )))
    } else {
        Ok(())
    }
}

/// Config error when a rate/return is -100% or below (a yearly factor of
/// zero or less makes balances go negative or oscillate in sign).
pub(crate) fn require_rate_above_neg_100(value: f64, field: &str) -> Result<(), Error> {
    // written so that NaN (an unreadable percentage) and infinity fail too
    if !(value > -100_f64 && value.is_finite()) {
        Err(Error::config(format!(
            "{} must be a number greater than -100 percent (got {})",
            field, value
        )))
    } else {
        Ok(())
    }
}

/// Say so when an account's newest recorded balance is more than a year
/// older than the plan's start: it is used as the opening balance as it
/// stands, with nothing applied for the years in between.  A balance of
/// zero is left alone: the account is paid off, or was moved elsewhere, and
/// is kept for the record.
pub(crate) fn warn_if_stale(
    table: &crate::simulation::Table,
    name: &str,
    settings: &crate::inputs::Settings,
) {
    let year_start = settings.year_start();
    let Some((latest, _)) = table.iter().last() else {
        return;
    };
    if is_stale(table, year_start) {
        log::warn!(
            "'{}': the latest recorded balance is from {} and is used unchanged as the {} opening balance — add a row for {} to bring it up to date",
            name,
            latest,
            year_start,
            year_start - 1
        );
    }
}

/// Whether the newest recorded balance is non-zero and more than a year
/// older than `year_start`
fn is_stale(table: &crate::simulation::Table, year_start: u32) -> bool {
    table
        .iter()
        .last()
        .is_some_and(|(latest, balance)| latest + 1 < year_start && balance != 0.0)
}

#[cfg(test)]
mod stale_tests {
    use crate::simulation::Table;

    fn stale(rows: &[(u32, f64)], year_start: u32) -> bool {
        let table = Table(rows.iter().copied().collect());
        super::is_stale(&table, year_start)
    }

    #[test]
    fn an_old_balance_is_stale_unless_it_is_zero() {
        assert!(stale(&[(2020, 5000.0)], 2026));
        // last year's balance is up to date
        assert!(!stale(&[(2025, 5000.0)], 2026));
        // paid off or rolled over: kept for the record, nothing to update
        assert!(!stale(&[(2019, 5000.0), (2020, 0.0)], 2026));
        assert!(!stale(&[], 2026));
    }
}
