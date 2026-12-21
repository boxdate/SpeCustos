//! Mathematical Edge-Case & Boundary Regression Suite (Pillar 2A — runs on every CI build).
//!
//! Locks down subtle boundary conditions in IR validation, SMT encoding, and
//! the 4 verification stages to prevent both false negatives and false positives.

use std::collections::BTreeMap;

use custos_ir::{
    Assumption, Expr, Rule, SCHEMA_VERSION, SymbolDef, SymbolRole, SymbolType, ValidationError,
    VerificationIr,
};
use custos_verify::{CounterexampleValue, VerifyError, VerifyOptions, verify};

fn var(name: &str) -> Expr {
    Expr::Var {
        name: name.to_string(),
    }
}

fn int_lit(value: i64) -> Expr {
    Expr::IntLit { value }
}

fn bool_lit(value: bool) -> Expr {
    Expr::BoolLit { value }
}

fn eq(left: Expr, right: Expr) -> Expr {
    Expr::Eq {
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn neq(left: Expr, right: Expr) -> Expr {
    Expr::Neq {
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn lt(left: Expr, right: Expr) -> Expr {
    Expr::Lt {
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn lte(left: Expr, right: Expr) -> Expr {
    Expr::Lte {
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn gt(left: Expr, right: Expr) -> Expr {
    Expr::Gt {
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn gte(left: Expr, right: Expr) -> Expr {
    Expr::Gte {
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn sub(left: Expr, right: Expr) -> Expr {
    Expr::Sub {
        left: Box::new(left),
        right: Box::new(right),
    }
}

fn int_sym(role: SymbolRole, min: Option<i64>, max: Option<i64>) -> SymbolDef {
    SymbolDef {
        role,
        ty: SymbolType::Int { min, max },
    }
}

fn bool_sym(role: SymbolRole) -> SymbolDef {
    SymbolDef {
        role,
        ty: SymbolType::Bool,
    }
}

fn enum_sym(role: SymbolRole, values: &[&str]) -> SymbolDef {
    SymbolDef {
        role,
        ty: SymbolType::Enum {
            values: values.iter().map(|s| (*s).to_string()).collect(),
        },
    }
}

/// E1: Empty `assumptions` and zero `rules` for an `output` must report a `gap`
/// (and an `ambiguity` when the output domain has >= 2 values) with no crashes.
#[test]
fn empty_assumptions_and_zero_rules_detects_gap() {
    let mut symbols = BTreeMap::new();
    symbols.insert(
        "x".to_string(),
        int_sym(SymbolRole::Input, Some(0), Some(10)),
    );
    symbols.insert(
        "y".to_string(),
        int_sym(SymbolRole::Output, Some(0), Some(10)),
    );

    let ir = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols,
        assumptions: vec![],
        rules: vec![],
    };

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert!(report.unreachable_rules.is_empty());
    assert_eq!(report.gaps.len(), 1);
    assert_eq!(report.gaps[0].target, "y");
    match report.gaps[0].inputs.get("x") {
        Some(CounterexampleValue::Int(v)) => assert!((0..=10).contains(v)),
        other => panic!("expected int x in 0..=10, got {other:?}"),
    }
    assert_eq!(report.ambiguities.len(), 1);
    assert_ne!(
        report.ambiguities[0].candidate_a,
        report.ambiguities[0].candidate_b
    );
}

/// E2: All outputs `bool` or unbounded `int` (`min: None, max: None`) produce
/// an empty `D_Y` slice (`conjoin(&[]) == true`). Neither false positives on
/// valid specs nor false negatives on conflicting specs may occur.
#[test]
fn empty_dy_bool_and_unbounded_int_outputs() {
    // Subcase A: Bool-only output.
    let mut bool_symbols = BTreeMap::new();
    bool_symbols.insert("x".to_string(), bool_sym(SymbolRole::Input));
    bool_symbols.insert("flag".to_string(), bool_sym(SymbolRole::Output));

    let mut bool_ir = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: bool_symbols,
        assumptions: vec![],
        rules: vec![
            Rule {
                id: "B-01".to_string(),
                target: "flag".to_string(),
                when: eq(var("x"), bool_lit(true)),
                then: eq(var("flag"), bool_lit(true)),
            },
            Rule {
                id: "B-02".to_string(),
                target: "flag".to_string(),
                when: eq(var("x"), bool_lit(false)),
                then: eq(var("flag"), bool_lit(false)),
            },
        ],
    };

    let ok_report = verify(&bool_ir, &VerifyOptions::default()).expect("bool valid verify");
    assert!(ok_report.passed, "expected pass, got: {ok_report:?}");

    bool_ir.rules.push(Rule {
        id: "B-03".to_string(),
        target: "flag".to_string(),
        when: eq(var("x"), bool_lit(true)),
        then: eq(var("flag"), bool_lit(false)),
    });
    let conflict_report =
        verify(&bool_ir, &VerifyOptions::default()).expect("bool conflict verify");
    assert!(!conflict_report.passed);
    assert_eq!(conflict_report.conflicts.len(), 1);
    assert_eq!(
        conflict_report.conflicts[0].unsat_core_ids,
        vec!["B-01".to_string(), "B-03".to_string()]
    );
    assert_eq!(
        conflict_report.conflicts[0].trigger_inputs.get("x"),
        Some(&CounterexampleValue::Bool(true))
    );

    // Subcase B: Unbounded int input & output (min: None, max: None).
    let mut int_symbols = BTreeMap::new();
    int_symbols.insert("x".to_string(), int_sym(SymbolRole::Input, None, None));
    int_symbols.insert("y".to_string(), int_sym(SymbolRole::Output, None, None));

    let mut int_ir = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: int_symbols,
        assumptions: vec![],
        rules: vec![
            Rule {
                id: "I-01".to_string(),
                target: "y".to_string(),
                when: gte(var("x"), int_lit(0)),
                then: eq(var("y"), add(var("x"), int_lit(1))),
            },
            Rule {
                id: "I-02".to_string(),
                target: "y".to_string(),
                when: lt(var("x"), int_lit(0)),
                then: eq(var("y"), sub(var("x"), int_lit(1))),
            },
        ],
    };

    let ok_int = verify(&int_ir, &VerifyOptions::default()).expect("unbounded int valid verify");
    assert!(ok_int.passed, "expected pass, got: {ok_int:?}");

    // Introduce single-point overlap at x == 0 (`< 0` -> `<= 0`).
    int_ir.rules[1].when = lte(var("x"), int_lit(0));
    let conflict_int =
        verify(&int_ir, &VerifyOptions::default()).expect("unbounded int conflict verify");
    assert!(!conflict_int.passed);
    assert_eq!(conflict_int.conflicts.len(), 1);
    assert_eq!(
        conflict_int.conflicts[0].unsat_core_ids,
        vec!["I-01".to_string(), "I-02".to_string()]
    );
    assert_eq!(
        conflict_int.conflicts[0].trigger_inputs.get("x"),
        Some(&CounterexampleValue::Int(0))
    );
}

/// E3: Negative integer ranges, singleton (`min == max`) domains, and `add`/`sub`
/// arithmetic boundaries.
#[test]
fn negative_int_range_singleton_domain_and_arithmetic() {
    let mut symbols = BTreeMap::new();
    symbols.insert(
        "temp".to_string(),
        int_sym(SymbolRole::Input, Some(-100), Some(-10)),
    );
    symbols.insert(
        "fixed_code".to_string(),
        int_sym(SymbolRole::Output, Some(-42), Some(-42)),
    );
    symbols.insert(
        "adjusted".to_string(),
        int_sym(SymbolRole::Output, Some(-200), Some(0)),
    );

    let mut ir = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols,
        assumptions: vec![],
        rules: vec![
            Rule {
                id: "FIX-01".to_string(),
                target: "fixed_code".to_string(),
                when: bool_lit(true),
                // Weakened inequality, yet singleton domain [-42, -42] ensures determinism.
                then: gte(var("fixed_code"), int_lit(-100)),
            },
            Rule {
                id: "ADJ-LOW".to_string(),
                target: "adjusted".to_string(),
                when: lt(var("temp"), int_lit(-50)),
                then: eq(var("adjusted"), sub(var("temp"), int_lit(5))),
            },
            Rule {
                id: "ADJ-HIGH".to_string(),
                target: "adjusted".to_string(),
                // Off-by-one hole at temp == -50.
                when: gt(var("temp"), int_lit(-50)),
                then: eq(var("adjusted"), add(var("temp"), int_lit(5))),
            },
        ],
    };

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert!(report.conflicts.is_empty());
    assert!(report.unreachable_rules.is_empty());
    assert_eq!(report.gaps.len(), 1);
    assert_eq!(report.gaps[0].target, "adjusted");
    assert_eq!(
        report.gaps[0].inputs.get("temp"),
        Some(&CounterexampleValue::Int(-50))
    );
    // Singleton `fixed_code` must NOT appear in ambiguities.
    assert!(
        report.ambiguities.iter().all(|a| a.target != "fixed_code"),
        "singleton output must not be ambiguous: {:?}",
        report.ambiguities
    );

    // Close the gap (`> -50` -> `>= -50`) and verify full pass.
    ir.rules[2].when = gte(var("temp"), int_lit(-50));
    let fixed_report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(
        fixed_report.passed,
        "expected pass after closing negative boundary gap, got: {fixed_report:?}"
    );
}

/// E4: End-to-end `verify()` rejects comparing `Enum` symbols with different
/// variant sets or identical sets in different orders (for both `eq` and `neq`),
/// while accepting identical variant lists in the same order.
#[test]
fn enum_mismatch_and_reordered_values_rejected_end_to_end() {
    let make_ir = |b_vals: &[&str], use_neq: bool| {
        let mut symbols = BTreeMap::new();
        symbols.insert("ea".to_string(), enum_sym(SymbolRole::Input, &["A", "B"]));
        symbols.insert("eb".to_string(), enum_sym(SymbolRole::Input, b_vals));
        symbols.insert("same".to_string(), bool_sym(SymbolRole::Output));

        let cond = if use_neq {
            neq(var("ea"), var("eb"))
        } else {
            eq(var("ea"), var("eb"))
        };
        let neg_cond = if use_neq {
            eq(var("ea"), var("eb"))
        } else {
            neq(var("ea"), var("eb"))
        };

        VerificationIr {
            schema_version: SCHEMA_VERSION.to_string(),
            symbols,
            assumptions: vec![],
            rules: vec![
                Rule {
                    id: "R1".to_string(),
                    target: "same".to_string(),
                    when: cond,
                    then: eq(var("same"), bool_lit(true)),
                },
                Rule {
                    id: "R2".to_string(),
                    target: "same".to_string(),
                    when: neg_cond,
                    then: eq(var("same"), bool_lit(false)),
                },
            ],
        }
    };

    // Different variant sets -> rejected.
    for use_neq in [false, true] {
        let err = verify(&make_ir(&["A", "C"], use_neq), &VerifyOptions::default())
            .expect_err("mismatched enum sets must fail validation");
        assert!(matches!(
            err,
            VerifyError::Validation(ValidationError::TypeMismatch { .. })
        ));
    }

    // Reordered variant lists -> rejected.
    for use_neq in [false, true] {
        let err = verify(&make_ir(&["B", "A"], use_neq), &VerifyOptions::default())
            .expect_err("reordered enum variants must fail validation");
        assert!(matches!(
            err,
            VerifyError::Validation(ValidationError::TypeMismatch { .. })
        ));
    }

    // Identical variant lists and order -> passes.
    for use_neq in [false, true] {
        let report = verify(&make_ir(&["A", "B"], use_neq), &VerifyOptions::default())
            .expect("matching enums must succeed");
        assert!(report.passed, "expected pass, got: {report:?}");
    }
}

/// E5: Multi-stage `derived` pipeline (`input -> d1 -> d2 -> out`) covering:
/// 1) Transitive reachability (including `then`-mediated dependency),
/// 2) Transitive determinism propagation,
/// 3) Intermediate `derived` completeness gap,
/// 4) Point-blocking clause behavior & `max_conflicts` cap when `when` references `derived`.
#[test]
fn multistage_derived_reachability_determinism_completeness_and_blocking() {
    let base_symbols = || {
        let mut s = BTreeMap::new();
        s.insert(
            "x".to_string(),
            int_sym(SymbolRole::Input, Some(0), Some(100)),
        );
        s.insert(
            "d1".to_string(),
            int_sym(SymbolRole::Derived, Some(0), Some(200)),
        );
        s.insert(
            "d2".to_string(),
            int_sym(SymbolRole::Derived, Some(0), Some(200)),
        );
        s.insert(
            "out".to_string(),
            int_sym(SymbolRole::Output, Some(0), Some(200)),
        );
        s
    };

    // 1. Transitive reachability through `then`-mediated dependency:
    //    x <= 20 => d1 = x + 10 (<= 30) => d2 = d1 + 10 (<= 40) => OUT-DEAD (d2 > 50) unreachable.
    let reach_ir = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: base_symbols(),
        assumptions: vec![Assumption {
            id: "ASM-CAP".to_string(),
            expr: lte(var("x"), int_lit(20)),
        }],
        rules: vec![
            Rule {
                id: "D1".to_string(),
                target: "d1".to_string(),
                when: bool_lit(true),
                then: eq(var("d1"), add(var("x"), int_lit(10))),
            },
            Rule {
                id: "D2".to_string(),
                target: "d2".to_string(),
                when: bool_lit(true),
                // References `d1` in `then` rather than `when`.
                then: eq(var("d2"), add(var("d1"), int_lit(10))),
            },
            Rule {
                id: "OUT-LIVE".to_string(),
                target: "out".to_string(),
                when: lte(var("d2"), int_lit(50)),
                then: eq(var("out"), var("d2")),
            },
            Rule {
                id: "OUT-DEAD".to_string(),
                target: "out".to_string(),
                when: gt(var("d2"), int_lit(50)),
                then: eq(var("out"), int_lit(200)),
            },
        ],
    };
    let reach_report = verify(&reach_ir, &VerifyOptions::default()).expect("reach verify");
    assert!(!reach_report.passed);
    assert!(reach_report.conflicts.is_empty());
    assert!(reach_report.gaps.is_empty());
    assert!(reach_report.ambiguities.is_empty());
    assert_eq!(reach_report.unreachable_rules, vec!["OUT-DEAD".to_string()]);

    // 2. Ambiguity propagation from `d1` -> `d2` -> `out`.
    let amb_ir = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: base_symbols(),
        assumptions: vec![],
        rules: vec![
            Rule {
                id: "D1".to_string(),
                target: "d1".to_string(),
                when: bool_lit(true),
                then: gte(var("d1"), var("x")),
            },
            Rule {
                id: "D2".to_string(),
                target: "d2".to_string(),
                when: bool_lit(true),
                then: eq(var("d2"), var("d1")),
            },
            Rule {
                id: "OUT".to_string(),
                target: "out".to_string(),
                when: bool_lit(true),
                then: eq(var("out"), var("d2")),
            },
        ],
    };
    let amb_report = verify(&amb_ir, &VerifyOptions::default()).expect("amb verify");
    assert!(!amb_report.passed);
    assert!(amb_report.conflicts.is_empty());
    assert!(amb_report.gaps.is_empty());
    let amb_targets: Vec<&str> = amb_report
        .ambiguities
        .iter()
        .map(|a| a.target.as_str())
        .collect();
    assert_eq!(amb_targets, vec!["d1", "d2", "out"]);

    // 3. Intermediate `d2` completeness gap at pinpoint `d1 == 50` (i.e. `x == 40`).
    let gap_ir = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: base_symbols(),
        assumptions: vec![],
        rules: vec![
            Rule {
                id: "D1".to_string(),
                target: "d1".to_string(),
                when: bool_lit(true),
                then: eq(var("d1"), add(var("x"), int_lit(10))),
            },
            Rule {
                id: "D2-LOW".to_string(),
                target: "d2".to_string(),
                when: lt(var("d1"), int_lit(50)),
                then: eq(var("d2"), int_lit(0)),
            },
            Rule {
                id: "D2-HIGH".to_string(),
                target: "d2".to_string(),
                when: gt(var("d1"), int_lit(50)),
                then: eq(var("d2"), int_lit(1)),
            },
            Rule {
                id: "OUT".to_string(),
                target: "out".to_string(),
                when: bool_lit(true),
                then: eq(var("out"), var("d2")),
            },
        ],
    };
    let gap_report = verify(&gap_ir, &VerifyOptions::default()).expect("gap verify");
    assert!(!gap_report.passed);
    assert!(gap_report.conflicts.is_empty());
    assert_eq!(gap_report.gaps.len(), 1);
    assert_eq!(gap_report.gaps[0].target, "d2");
    assert_eq!(
        gap_report.gaps[0].inputs.get("x"),
        Some(&CounterexampleValue::Int(40))
    );

    // 4. Derived-referencing conflict triggers point-blocking fallback and
    //    produces distinct trigger inputs up to `max_conflicts`.
    let block_ir = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: base_symbols(),
        assumptions: vec![],
        rules: vec![
            Rule {
                id: "D1".to_string(),
                target: "d1".to_string(),
                when: bool_lit(true),
                then: eq(var("d1"), var("x")),
            },
            Rule {
                id: "D2".to_string(),
                target: "d2".to_string(),
                when: bool_lit(true),
                then: eq(var("d2"), var("d1")),
            },
            Rule {
                id: "OUT-A".to_string(),
                target: "out".to_string(),
                when: gte(var("d2"), int_lit(10)),
                then: eq(var("out"), int_lit(1)),
            },
            Rule {
                id: "OUT-B".to_string(),
                target: "out".to_string(),
                when: gte(var("d2"), int_lit(10)),
                then: eq(var("out"), int_lit(2)),
            },
            Rule {
                id: "OUT-C".to_string(),
                target: "out".to_string(),
                when: lt(var("d2"), int_lit(10)),
                then: eq(var("out"), int_lit(0)),
            },
        ],
    };
    let opts = VerifyOptions {
        timeout_ms: 5000,
        max_conflicts: 3,
    };
    let block_report = verify(&block_ir, &opts).expect("blocking verify");
    assert!(!block_report.passed);
    assert_eq!(block_report.conflicts.len(), 3);
    let mut seen_x = std::collections::BTreeSet::new();
    for c in &block_report.conflicts {
        assert!(c.unsat_core_ids.contains(&"OUT-A".to_string()));
        assert!(c.unsat_core_ids.contains(&"OUT-B".to_string()));
        match c.trigger_inputs.get("x") {
            Some(CounterexampleValue::Int(x_val)) => {
                assert!(*x_val >= 10);
                assert!(
                    seen_x.insert(*x_val),
                    "point blocking must not repeat trigger input x={x_val}"
                );
            }
            other => panic!("expected int x, got {other:?}"),
        }
    }
}

/// E6: Pin down Ambiguity behavior with vs. without a Gap on the same input space:
/// (a) Gap on multi-value domain -> both `gaps` and `ambiguities` reported.
/// (b) Gap on singleton domain   -> only `gaps` reported (`ambiguities` empty).
/// (c) No gap + weakened `then`  -> only `ambiguities` reported (`gaps` empty).
#[test]
fn ambiguity_behavior_with_gap_vs_without_gap() {
    let make_symbols = |y_min: i64, y_max: i64| {
        let mut s = BTreeMap::new();
        s.insert(
            "x".to_string(),
            int_sym(SymbolRole::Input, Some(0), Some(10)),
        );
        s.insert(
            "y".to_string(),
            int_sym(SymbolRole::Output, Some(y_min), Some(y_max)),
        );
        s
    };

    // (a) Gap on multi-value domain [0, 10].
    let ir_a = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: make_symbols(0, 10),
        assumptions: vec![],
        rules: vec![Rule {
            id: "R1".to_string(),
            target: "y".to_string(),
            when: gt(var("x"), int_lit(5)),
            then: eq(var("y"), int_lit(1)),
        }],
    };
    let rep_a = verify(&ir_a, &VerifyOptions::default()).expect("case (a)");
    assert!(!rep_a.passed);
    assert_eq!(rep_a.gaps.len(), 1);
    assert_eq!(rep_a.ambiguities.len(), 1);
    assert_ne!(
        rep_a.ambiguities[0].candidate_a,
        rep_a.ambiguities[0].candidate_b
    );
    match rep_a.ambiguities[0].inputs.get("x") {
        Some(CounterexampleValue::Int(v)) => assert!((0..=5).contains(v)),
        other => panic!("expected x in 0..=5, got {other:?}"),
    }

    // (b) Gap on singleton domain [7, 7].
    let ir_b = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: make_symbols(7, 7),
        assumptions: vec![],
        rules: vec![Rule {
            id: "R1".to_string(),
            target: "y".to_string(),
            when: gt(var("x"), int_lit(5)),
            then: eq(var("y"), int_lit(7)),
        }],
    };
    let rep_b = verify(&ir_b, &VerifyOptions::default()).expect("case (b)");
    assert!(!rep_b.passed);
    assert_eq!(rep_b.gaps.len(), 1);
    assert!(
        rep_b.ambiguities.is_empty(),
        "singleton domain must not report ambiguity even when a gap exists"
    );

    // (c) No gap, weakened `then` (`y >= 2` for `x <= 5`).
    let ir_c = VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols: make_symbols(0, 10),
        assumptions: vec![],
        rules: vec![
            Rule {
                id: "R1".to_string(),
                target: "y".to_string(),
                when: gt(var("x"), int_lit(5)),
                then: eq(var("y"), int_lit(1)),
            },
            Rule {
                id: "R2".to_string(),
                target: "y".to_string(),
                when: lte(var("x"), int_lit(5)),
                then: gte(var("y"), int_lit(2)),
            },
        ],
    };
    let rep_c = verify(&ir_c, &VerifyOptions::default()).expect("case (c)");
    assert!(!rep_c.passed);
    assert!(rep_c.gaps.is_empty());
    assert_eq!(rep_c.ambiguities.len(), 1);
    assert_ne!(
        rep_c.ambiguities[0].candidate_a,
        rep_c.ambiguities[0].candidate_b
    );
    match (
        &rep_c.ambiguities[0].candidate_a,
        &rep_c.ambiguities[0].candidate_b,
    ) {
        (CounterexampleValue::Int(a), CounterexampleValue::Int(b)) => {
            assert!((2..=10).contains(a));
            assert!((2..=10).contains(b));
        }
        other => panic!("expected int candidates in 2..=10, got {other:?}"),
    }
}
