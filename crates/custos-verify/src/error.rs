use custos_ir::ValidationError;
use thiserror::Error;

/// Errors that can occur during formal verification.
#[derive(Debug, Error)]
pub enum VerifyError {
    #[error("IR static validation failed: {0}")]
    Validation(#[from] ValidationError),

    #[error("Z3 solver returned unknown during {step}: {reason}")]
    SolverUnknown { step: &'static str, reason: String },

    #[error("Z3 solver error during {step}: {message}")]
    SolverError { step: &'static str, message: String },

    #[error("failed to extract model value for symbol '{symbol}': {reason}")]
    ModelExtraction { symbol: String, reason: String },

    #[error("internal encoding error: {0}")]
    Encoding(String),
}
