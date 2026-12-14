use custos_verify::VerifyError;
use miette::Diagnostic;
use thiserror::Error;

/// CLI operational / validation / solver errors mapped to exit code `10`.
#[derive(Debug, Error, Diagnostic)]
pub enum CliError {
    #[error("I/O error while accessing '{path}': {source}")]
    #[diagnostic(code(custos::io))]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse Verification IR JSON: {0}")]
    #[diagnostic(
        code(custos::json_parse),
        help("Check JSON syntax or run `custos schema` to inspect the expected IR structure.")
    )]
    JsonParse(#[from] serde_json::Error),

    #[error("IR static validation failed: {0}")]
    #[diagnostic(
        code(custos::ir_validation),
        help("Fix the reported symbol, type, or dependency error before running Z3 verification.")
    )]
    Validation(#[from] custos_ir::ValidationError),

    #[error("Z3 solver timed out or returned unknown during {step}: {reason}")]
    #[diagnostic(
        code(custos::solver_unknown),
        help("Try increasing `--timeout-ms` or simplifying the specification constraints.")
    )]
    SolverUnknown { step: &'static str, reason: String },

    #[error("verification engine error: {0}")]
    #[diagnostic(code(custos::solver_error))]
    Solver(String),
}

impl From<VerifyError> for CliError {
    fn from(err: VerifyError) -> Self {
        match err {
            VerifyError::Validation(v) => CliError::Validation(v),
            VerifyError::SolverUnknown { step, reason } => CliError::SolverUnknown { step, reason },
            other => CliError::Solver(other.to_string()),
        }
    }
}
