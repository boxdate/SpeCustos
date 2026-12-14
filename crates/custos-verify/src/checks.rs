use std::collections::{BTreeSet, HashMap, VecDeque};

use custos_ir::{Rule, SymbolRole, VerificationIr};
use z3::{
    SatResult,
    ast::{self, Bool},
};

use crate::VerifyOptions;
use crate::encode::{SymbolEnv, conjoin};
use crate::error::VerifyError;
use crate::report::{AmbiguityReport, ConflictReport, GapReport, VerificationReport};
use crate::solver::{SolverScope, TrackerMap, check_solver, new_solver};

/// Executes all 4 Lv1 verification checks on a validated IR inside the active Z3 context.
pub(crate) fn run_all_checks(
    ir: &VerificationIr,
    options: &VerifyOptions,
) -> Result<VerificationReport, VerifyError> {
    let mut report = VerificationReport::empty();

    // 1A: Assumption consistency check (short-circuits on Unsat).
    if let Some(conflict_ids) = check_assumptions(ir, options.timeout_ms)? {
        report.assumption_conflict = Some(conflict_ids);
        report.recompute_passed();
        return Ok(report);
    }

    // 1B & 1C: Conditional rule conflicts + Unsat Core extraction.
    report.conflicts = check_conditional_conflicts(ir, options)?;

    // 2: Completeness (gap) check.
    report.gaps = check_completeness(ir, options.timeout_ms)?;

    // 3: Determinism (2-Copy ambiguity) check.
    report.ambiguities = check_determinism(ir, options.timeout_ms)?;

    // 4: Reachability check.
    report.unreachable_rules = check_reachability(ir, options.timeout_ms)?;

    report.recompute_passed();
    Ok(report)
}

/// Step 1A: Check D_X(X) ∧ A(X) with assert_and_track on assumptions.
fn check_assumptions(
    ir: &VerificationIr,
    timeout_ms: u64,
) -> Result<Option<Vec<String>>, VerifyError> {
    let env = SymbolEnv::from_ir(ir, "y");
    let solver = new_solver(timeout_ms)?;
    let mut tracker = TrackerMap::new();

    for c in env.domain_constraints(ir, |r| r == SymbolRole::Input)? {
        solver.assert(&c);
    }
    for asm in &ir.assumptions {
        let expr = env.encode_bool(&asm.expr)?;
        tracker.assert_tracked(&solver, &expr, &asm.id);
    }

    match check_solver(&solver, "1A_assumptions")? {
        SatResult::Unsat => {
            let core = solver.get_unsat_core();
            Ok(Some(tracker.resolve_core(&core)))
        }
        SatResult::Sat => Ok(None),
        SatResult::Unknown => unreachable!("check_solver maps Unknown to Err"),
    }
}

/// Step 1B & 1C: Detect conditional conflicts using a non-incremental ∀Y finder solver
/// and a separate tracker solver for minimal Unsat Core extraction.
fn check_conditional_conflicts(
    ir: &VerificationIr,
    options: &VerifyOptions,
) -> Result<Vec<ConflictReport>, VerifyError> {
    if options.max_conflicts == 0 || ir.rules.is_empty() {
        return Ok(Vec::new());
    }

    let env_1b = SymbolEnv::from_ir(ir, "y");
    let y_bounds = env_1b.non_input_asts(ir)?;
    if y_bounds.is_empty() {
        return Ok(Vec::new());
    }

    // 1B solver: strictly non-incremental (no push/pop).
    let solver_1b = new_solver(options.timeout_ms)?;
    for c in env_1b.domain_constraints(ir, |r| r == SymbolRole::Input)? {
        solver_1b.assert(&c);
    }
    for asm in &ir.assumptions {
        solver_1b.assert(env_1b.encode_bool(&asm.expr)?);
    }

    let d_y = conjoin(&env_1b.domain_constraints(ir, |r| r != SymbolRole::Input)?);
    let encoded_rules: Vec<Bool> = ir
        .rules
        .iter()
        .map(|r| env_1b.encode_rule(r))
        .collect::<Result<_, _>>()?;
    let all_rules_conj = conjoin(&encoded_rules);
    let forall_body = d_y.implies(all_rules_conj.not());
    let forall_formula = ast::forall_const(&y_bounds, &[], &forall_body);
    solver_1b.assert(&forall_formula);

    // 1C tracker solver: D_Y(Y) untracked, each rule tracked by its REQ-ID.
    let env_1c = SymbolEnv::from_ir(ir, "y_trk");
    let solver_1c = new_solver(options.timeout_ms)?;
    let mut tracker_1c = TrackerMap::new();

    for c in env_1c.domain_constraints(ir, |r| r != SymbolRole::Input)? {
        solver_1c.assert(&c);
    }
    for rule in &ir.rules {
        let r_ast = env_1c.encode_rule(rule)?;
        tracker_1c.assert_tracked(&solver_1c, &r_ast, &rule.id);
    }

    let rule_by_id: HashMap<&str, &Rule> = ir.rules.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut conflicts = Vec::new();

    for _ in 0..options.max_conflicts {
        match check_solver(&solver_1b, "1B_conditional_conflict")? {
            SatResult::Unsat => break,
            SatResult::Unknown => unreachable!("check_solver maps Unknown to Err"),
            SatResult::Sat => {}
        }

        let model = solver_1b
            .get_model()
            .ok_or_else(|| VerifyError::SolverError {
                step: "1B_conditional_conflict",
                message: "solver returned Sat without a model".to_string(),
            })?;
        let trigger_inputs = env_1b.extract_inputs(ir, &model)?;

        // 1C: Fix X = X* on tracker solver and extract minimal Unsat Core.
        let unsat_core_ids = {
            let scope = SolverScope::enter(&solver_1c);
            for eq in env_1c.input_assignment_constraints(&trigger_inputs)? {
                solver_1c.assert(&eq);
            }
            let res = check_solver(&solver_1c, "1C_unsat_core")?;
            let ids = match res {
                SatResult::Unsat => tracker_1c.resolve_core(&solver_1c.get_unsat_core()),
                SatResult::Sat => {
                    return Err(VerifyError::SolverError {
                        step: "1C_unsat_core",
                        message: "expected Unsat for conflict trigger input, got Sat".to_string(),
                    });
                }
                SatResult::Unknown => unreachable!("check_solver maps Unknown to Err"),
            };
            scope.exit("1C_unsat_core")?;
            ids
        };

        // Add blocking clause to 1B solver to enumerate distinct conflict causes.
        let blocking_clause =
            build_blocking_clause(ir, &env_1b, &rule_by_id, &unsat_core_ids, &trigger_inputs)?;
        solver_1b.assert(&blocking_clause);

        conflicts.push(ConflictReport {
            trigger_inputs,
            unsat_core_ids,
        });
    }

    Ok(conflicts)
}

fn build_blocking_clause(
    ir: &VerificationIr,
    env: &SymbolEnv,
    rule_by_id: &HashMap<&str, &Rule>,
    unsat_core_ids: &[String],
    trigger_inputs: &std::collections::BTreeMap<String, crate::report::CounterexampleValue>,
) -> Result<Bool, VerifyError> {
    // Prefer blocking ¬(∧_{r ∈ core} when_r(X)) when all core `when` conditions
    // depend solely on input symbols X (safe to assert outside ∀Y).
    if !unsat_core_ids.is_empty() {
        let mut core_whens = Vec::with_capacity(unsat_core_ids.len());
        let mut all_input_only = true;

        for id in unsat_core_ids {
            if let Some(rule) = rule_by_id.get(id.as_str()) {
                let mut vars = BTreeSet::new();
                rule.when.collect_vars(&mut vars);
                let input_only = vars.iter().all(|v| {
                    ir.symbols
                        .get(v)
                        .is_some_and(|def| def.role == SymbolRole::Input)
                });
                if !input_only {
                    all_input_only = false;
                    break;
                }
                core_whens.push(env.encode_bool(&rule.when)?);
            } else {
                all_input_only = false;
                break;
            }
        }

        if all_input_only && !core_whens.is_empty() {
            return Ok(conjoin(&core_whens).not());
        }
    }

    // Fallback when a core rule's `when` references derived symbols: block the concrete X*.
    let point_eqs = env.input_assignment_constraints(trigger_inputs)?;
    Ok(conjoin(&point_eqs).not())
}

/// Step 2: Completeness (gap) check per output/derived target.
fn check_completeness(ir: &VerificationIr, timeout_ms: u64) -> Result<Vec<GapReport>, VerifyError> {
    let env = SymbolEnv::from_ir(ir, "y");
    let solver = new_solver(timeout_ms)?;

    // Base assertions: D_X(X) ∧ D_Y(Y) ∧ A(X)
    for c in env.domain_constraints(ir, |_| true)? {
        solver.assert(&c);
    }
    for asm in &ir.assumptions {
        solver.assert(env.encode_bool(&asm.expr)?);
    }

    let encoded_rules: Vec<(&Rule, Bool, Bool)> = ir
        .rules
        .iter()
        .map(|r| {
            let when = env.encode_bool(&r.when)?;
            let then = env.encode_bool(&r.then)?;
            let imp = when.implies(&then);
            Ok((r, when, imp))
        })
        .collect::<Result<_, VerifyError>>()?;

    let mut gaps = Vec::new();
    for (target_name, def) in &ir.symbols {
        if def.role == SymbolRole::Input {
            continue;
        }

        let scope = SolverScope::enter(&solver);
        for (rule, when, imp) in &encoded_rules {
            if rule.target == *target_name {
                solver.assert(when.not());
            } else {
                solver.assert(imp);
            }
        }

        match check_solver(&solver, "2_completeness")? {
            SatResult::Sat => {
                let model = solver.get_model().ok_or_else(|| VerifyError::SolverError {
                    step: "2_completeness",
                    message: "solver returned Sat without a model".to_string(),
                })?;
                let inputs = env.extract_inputs(ir, &model)?;
                gaps.push(GapReport {
                    target: target_name.clone(),
                    inputs,
                });
            }
            SatResult::Unsat => {}
            SatResult::Unknown => unreachable!("check_solver maps Unknown to Err"),
        }
        scope.exit("2_completeness")?;
    }

    Ok(gaps)
}

/// Step 3: Determinism (2-Copy ambiguity) check per output/derived target.
fn check_determinism(
    ir: &VerificationIr,
    timeout_ms: u64,
) -> Result<Vec<AmbiguityReport>, VerifyError> {
    let env1 = SymbolEnv::from_ir(ir, "y1");
    let env2 = SymbolEnv::from_ir(ir, "y2");
    let solver = new_solver(timeout_ms)?;

    // Shared input domains & assumptions: D_X(X) ∧ A(X)
    for c in env1.domain_constraints(ir, |r| r == SymbolRole::Input)? {
        solver.assert(&c);
    }
    for asm in &ir.assumptions {
        solver.assert(env1.encode_bool(&asm.expr)?);
    }

    // Two copies of Y domains and rules: D_Y(Y^(k)) ∧ ∧_i R_i(X, Y^(k))
    for c in env1.domain_constraints(ir, |r| r != SymbolRole::Input)? {
        solver.assert(&c);
    }
    for c in env2.domain_constraints(ir, |r| r != SymbolRole::Input)? {
        solver.assert(&c);
    }
    for rule in &ir.rules {
        solver.assert(env1.encode_rule(rule)?);
        solver.assert(env2.encode_rule(rule)?);
    }

    let mut ambiguities = Vec::new();
    for (target_name, def) in &ir.symbols {
        if def.role == SymbolRole::Input {
            continue;
        }

        let scope = SolverScope::enter(&solver);
        let y1 = env1.get(target_name)?;
        let y2 = env2.get(target_name)?;
        solver.assert(y1.ne_var(y2)?);

        match check_solver(&solver, "3_determinism")? {
            SatResult::Sat => {
                let model = solver.get_model().ok_or_else(|| VerifyError::SolverError {
                    step: "3_determinism",
                    message: "solver returned Sat without a model".to_string(),
                })?;
                let inputs = env1.extract_inputs(ir, &model)?;
                let candidate_a = env1.extract_symbol_value(target_name, &model)?;
                let candidate_b = env2.extract_symbol_value(target_name, &model)?;
                ambiguities.push(AmbiguityReport {
                    target: target_name.clone(),
                    inputs,
                    candidate_a,
                    candidate_b,
                });
            }
            SatResult::Unsat => {}
            SatResult::Unknown => unreachable!("check_solver maps Unknown to Err"),
        }
        scope.exit("3_determinism")?;
    }

    Ok(ambiguities)
}

/// Step 4: Reachability check per rule (including transitive upstream derived/output rules).
fn check_reachability(ir: &VerificationIr, timeout_ms: u64) -> Result<Vec<String>, VerifyError> {
    let env = SymbolEnv::from_ir(ir, "y");
    let solver = new_solver(timeout_ms)?;

    // Base assertions: D_X(X) ∧ D_Y(Y) ∧ A(X)
    for c in env.domain_constraints(ir, |_| true)? {
        solver.assert(&c);
    }
    for asm in &ir.assumptions {
        solver.assert(env.encode_bool(&asm.expr)?);
    }

    // Pre-encode rules and index by target for upstream dependency traversal.
    let mut rules_by_target: HashMap<&str, Vec<(&Rule, Bool)>> = HashMap::new();
    let mut encoded_whens: Vec<(&Rule, Bool)> = Vec::with_capacity(ir.rules.len());

    for rule in &ir.rules {
        let when = env.encode_bool(&rule.when)?;
        let imp = env.encode_rule(rule)?;
        rules_by_target
            .entry(rule.target.as_str())
            .or_default()
            .push((rule, imp));
        encoded_whens.push((rule, when));
    }

    let mut unreachable_rules = Vec::new();
    for (rule, when) in &encoded_whens {
        let upstream_targets = collect_upstream_targets(ir, rule, &rules_by_target);

        let scope = SolverScope::enter(&solver);
        for target in &upstream_targets {
            if let Some(target_rules) = rules_by_target.get(target.as_str()) {
                for (_, imp) in target_rules {
                    solver.assert(imp);
                }
            }
        }
        solver.assert(when);

        match check_solver(&solver, "4_reachability")? {
            SatResult::Unsat => unreachable_rules.push(rule.id.clone()),
            SatResult::Sat => {}
            SatResult::Unknown => unreachable!("check_solver maps Unknown to Err"),
        }
        scope.exit("4_reachability")?;
    }

    Ok(unreachable_rules)
}

/// Collects all non-input symbols transitively referenced by `rule.when` (and upstream rules).
fn collect_upstream_targets(
    ir: &VerificationIr,
    rule: &Rule,
    rules_by_target: &HashMap<&str, Vec<(&Rule, Bool)>>,
) -> BTreeSet<String> {
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();

    let mut initial_vars = BTreeSet::new();
    rule.when.collect_vars(&mut initial_vars);
    for v in initial_vars {
        if ir
            .symbols
            .get(&v)
            .is_some_and(|def| def.role != SymbolRole::Input)
            && visited.insert(v.clone())
        {
            queue.push_back(v);
        }
    }

    while let Some(sym) = queue.pop_front() {
        if let Some(target_rules) = rules_by_target.get(sym.as_str()) {
            for (r, _) in target_rules {
                let mut refs = BTreeSet::new();
                r.when.collect_vars(&mut refs);
                r.then.collect_vars(&mut refs);
                for v in refs {
                    if v != sym
                        && ir
                            .symbols
                            .get(&v)
                            .is_some_and(|def| def.role != SymbolRole::Input)
                        && visited.insert(v.clone())
                    {
                        queue.push_back(v);
                    }
                }
            }
        }
    }

    visited
}
