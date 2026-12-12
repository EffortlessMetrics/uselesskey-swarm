//! Infallible entry points share this single compatibility boundary.
//! Keep all construction and caching fallible, including negative variants.

use super::{ChainError, X509Chain};

impl X509Chain {
    pub(crate) fn require_chain(result: Result<Self, ChainError>) -> Self {
        result.expect("X.509 chain generation failed (use try_new or try_negative for errors)")
    }
}
