use std::collections::HashMap;

use z3::{
    Params, SatResult, Solver,
    ast::{Ast, Bool},
};

use crate::error::VerifyError;

/// Creates a Z3 solver with timeout configured.
pub(crate) fn new_solver(timeout_ms: u64) -> Result<Solver, VerifyError> {
    let solver = Solver::new();
    let mut params = Params::new();
    let timeout_u32 = u32::try_from(timeout_ms).unwrap_or(u32::MAX);
    params.set_u32("timeout", timeout_u32);
    solver
        .set_params(&params)
        .map_err(|e| VerifyError::SolverError {
            step: "solver_init",
            message: e.to_string(),
        })?;
    Ok(solver)
}

/// Checks a solver and converts `SatResult::Unknown` into [`VerifyError::SolverUnknown`].
pub(crate) fn check_solver(solver: &Solver, step: &'static str) -> Result<SatResult, VerifyError> {
    let res = solver.check();
    if res == SatResult::Unknown {
        let reason = solver
            .get_reason_unknown()
            .unwrap_or_else(|| "unknown".to_string());
        return Err(VerifyError::SolverUnknown { step, reason });
    }
    Ok(res)
}

/// RAII scope guard for `Solver::push()` / `Solver::pop(1)`.
///
/// Call [`SolverScope::exit`] on the normal path to propagate any `pop` error.
/// If dropped early (e.g. via `?` or unwind), `Drop` guarantees `pop(1)` is still called.
pub(crate) struct SolverScope<'a> {
    solver: &'a Solver,
    active: bool,
}

impl<'a> SolverScope<'a> {
    pub(crate) fn enter(solver: &'a Solver) -> Self {
        solver.push();
        Self {
            solver,
            active: true,
        }
    }

    pub(crate) fn exit(mut self, step: &'static str) -> Result<(), VerifyError> {
        self.active = false;
        self.solver.pop(1).map_err(|e| VerifyError::SolverError {
            step,
            message: e.to_string(),
        })
    }
}

impl Drop for SolverScope<'_> {
    fn drop(&mut self) {
        if self.active {
            let _ = self.solver.pop(1);
            self.active = false;
        }
    }
}

/// Maps safe internal Z3 tracker identifiers (`__trk_0`, ...) back to user IDs (`ASM-*` / `REQ-*`).
#[derive(Default)]
pub(crate) struct TrackerMap {
    next_id: usize,
    labels: HashMap<String, String>,
}

impl TrackerMap {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn assert_tracked(&mut self, solver: &Solver, expr: &Bool, label: &str) {
        let trk_name = format!("__trk_{}", self.next_id);
        self.next_id += 1;
        let trk = Bool::new_const(trk_name.as_str());
        self.labels.insert(trk_name, label.to_string());
        solver.assert_and_track(expr, &trk);
    }

    pub(crate) fn resolve_core(&self, core: &[Bool]) -> Vec<String> {
        let mut ids: Vec<String> = core
            .iter()
            .filter_map(|b| {
                let name = b.decl().name();
                self.labels.get(&name).cloned()
            })
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }
}
