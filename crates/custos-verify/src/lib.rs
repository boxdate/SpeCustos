//! Z3-backed Lv1 static formal verification engine for SpeCustos.

pub mod checks;
pub mod encode;
pub mod error;
pub mod report;
pub mod solver;

use custos_ir::VerificationIr;
use z3::{Config, with_z3_config};

pub use error::VerifyError;
pub use report::{
    AmbiguityReport, ConflictReport, CounterexampleValue, GapReport, VerificationReport,
};

/// Verification engine options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifyOptions {
    /// Per-query Z3 solver timeout in milliseconds (default: 5000).
    pub timeout_ms: u64,
    /// Maximum number of distinct conditional conflicts to enumerate (default: 5).
    pub max_conflicts: usize,
}

impl Default for VerifyOptions {
    fn default() -> Self {
        Self {
            timeout_ms: 5000,
            max_conflicts: 5,
        }
    }
}

/// Validates and formally verifies a [`VerificationIr`] using Z3.
pub fn verify(
    ir: &VerificationIr,
    options: &VerifyOptions,
) -> Result<VerificationReport, VerifyError> {
    // Always run static validation before invoking Z3.
    ir.validate()?;

    let mut cfg = Config::new();
    cfg.set_model_generation(true);
    cfg.set_timeout_msec(options.timeout_ms);

    let opts = *options;
    with_z3_config(&cfg, || checks::run_all_checks(ir, &opts))
}
