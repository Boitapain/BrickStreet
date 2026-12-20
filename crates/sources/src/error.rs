//! One error type for the whole crate.
//!
//! We use `thiserror` so each variant gets a readable message for free.
//! Important: no variant ever contains an API key, a token or a full URL with
//! secrets in it. `reqwest` errors normally embed the request URL, so we strip
//! it with `without_url()` before wrapping them (see `From` impl below).

use thiserror::Error;

/// Everything that can go wrong while talking to a data source.
#[derive(Debug, Error)]
pub enum SourceError {
    /// Network-level failure (DNS, TLS, timeout, connection reset...).
    #[error("network error: {0}")]
    Network(reqwest::Error),

    /// The server answered with an HTTP status we did not expect.
    #[error("unexpected HTTP status {status} from {host}")]
    HttpStatus { host: String, status: u16 },

    /// The server answered, but the body did not have the shape we expect.
    #[error("could not parse response from {source_name}: {detail}")]
    Parse {
        source_name: &'static str,
        detail: String,
    },

    /// The API itself returned an error message (bad key, bad parameter...).
    #[error("{source_name} API error: {message}")]
    Api {
        source_name: &'static str,
        message: String,
    },

    /// The source told us we used up our quota for today.
    #[error("{source_name} quota exceeded")]
    QuotaExceeded { source_name: &'static str },

    /// A value we were given (currency code, set number...) is not valid.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// Reading a local file (e.g. a Rebrickable CSV dump) failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// The CSV file is malformed.
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
}

impl From<brickstreet_core::CoreError> for SourceError {
    /// A core validation error (bad currency code, bad amount, bad set
    /// number) is an invalid input from the point of view of a source client.
    fn from(err: brickstreet_core::CoreError) -> Self {
        SourceError::InvalidInput(err.to_string())
    }
}

impl From<reqwest::Error> for SourceError {
    fn from(err: reqwest::Error) -> Self {
        // `without_url` removes the URL (which may contain `?apiKey=...`)
        // from the error, so it can be logged safely.
        SourceError::Network(err.without_url())
    }
}

impl SourceError {
    /// Shortcut to build a [`SourceError::Parse`].
    pub(crate) fn parse(source_name: &'static str, detail: impl ToString) -> Self {
        SourceError::Parse {
            source_name,
            detail: detail.to_string(),
        }
    }
}
