//! Specification Mutation Testing (Pillar 1 — runs on every CI build).
//!
//! Starts from a verified-valid baseline IR and injects single adversarial
//! specification defects (mutants). Every mutant must be reliably killed under
//! the expected violation category with pinpoint counterexamples / minimal cores.

use std::collections::BTreeMap;

use custos_ir::{
    Assumption, Expr, Rule, SCHEMA_VERSION, SymbolDef, SymbolRole, SymbolType, VerificationIr,
};
use custos_verify::{CounterexampleValue, VerifyOptions, verify};

fn var(name: &str) -> Expr {
    Expr::Var {
        name: name.to_string(),
    }
}

fn int_lit(value: i64) -> Expr {
    Expr::IntLit { value }
}

fn enum_lit(value: &str) -> Expr {
    Expr::EnumLit {
        value: value.to_string(),
    }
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

fn and(args: Vec<Expr>) -> Expr {
    Expr::And { args }
}

fn or(args: Vec<Expr>) -> Expr {
    Expr::Or { args }
}

fn not(arg: Expr) -> Expr {
    Expr::Not { arg: Box::new(arg) }
}

fn implies(left: Expr, right: Expr) -> Expr {
    Expr::Implies {
        left: Box::new(left),
        right: Box::new(right),
    }
}

/// Clean baseline IR covering all `(member_rank, order_amount)` combinations
/// deterministically and without conflicts or unreachable rules.
fn baseline_ir() -> VerificationIr {
    let mut symbols = BTreeMap::new();
    symbols.insert(
        "order_amount".to_string(),
        SymbolDef {
            role: SymbolRole::Input,
            ty: SymbolType::Int {
                min: Some(0),
                max: Some(1_000_000),
            },
        },
    );
    symbols.insert(
        "member_rank".to_string(),
        SymbolDef {
            role: SymbolRole::Input,
            ty: SymbolType::Enum {
                values: vec![
                    "Guest".to_string(),
                    "Regular".to_string(),
                    "Gold".to_string(),
                ],
            },
        },
    );
    symbols.insert(
        "discount_rate".to_string(),
        SymbolDef {
            role: SymbolRole::Output,
            ty: SymbolType::Int {
                min: Some(0),
                max: Some(50),
            },
        },
    );

    VerificationIr {
        schema_version: SCHEMA_VERSION.to_string(),
        symbols,
        assumptions: vec![Assumption {
            id: "ASM-01".to_string(),
            expr: implies(
                eq(var("order_amount"), int_lit(0)),
                neq(var("member_rank"), enum_lit("Gold")),
            ),
        }],
        rules: vec![
            Rule {
                id: "REQ-01".to_string(),
                target: "discount_rate".to_string(),
                when: and(vec![
                    eq(var("member_rank"), enum_lit("Gold")),
                    gte(var("order_amount"), int_lit(10000)),
                ]),
                then: eq(var("discount_rate"), int_lit(20)),
            },
            Rule {
                id: "REQ-02".to_string(),
                target: "discount_rate".to_string(),
                when: and(vec![
                    eq(var("member_rank"), enum_lit("Gold")),
                    lt(var("order_amount"), int_lit(10000)),
                ]),
                then: eq(var("discount_rate"), int_lit(10)),
            },
            Rule {
                id: "REQ-03".to_string(),
                target: "discount_rate".to_string(),
                when: and(vec![
                    eq(var("member_rank"), enum_lit("Regular")),
                    gte(var("order_amount"), int_lit(5000)),
                ]),
                then: eq(var("discount_rate"), int_lit(5)),
            },
            Rule {
                id: "REQ-04".to_string(),
                target: "discount_rate".to_string(),
                when: and(vec![
                    eq(var("member_rank"), enum_lit("Regular")),
                    lt(var("order_amount"), int_lit(5000)),
                ]),
                then: eq(var("discount_rate"), int_lit(0)),
            },
            Rule {
                id: "REQ-05".to_string(),
                target: "discount_rate".to_string(),
                when: eq(var("member_rank"), enum_lit("Guest")),
                then: eq(var("discount_rate"), int_lit(0)),
            },
        ],
    }
}

fn find_rule_mut<'a>(ir: &'a mut VerificationIr, id: &str) -> &'a mut Rule {
    ir.rules
        .iter_mut()
        .find(|r| r.id == id)
        .unwrap_or_else(|| panic!("rule '{id}' not found in baseline IR"))
}

#[test]
fn baseline_ir_passes_all_checks() {
    let ir = baseline_ir();
    let report = verify(&ir, &VerifyOptions::default()).expect("baseline verify must succeed");
    assert!(report.passed, "baseline must pass, got: {report:?}");
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert!(report.ambiguities.is_empty());
    assert!(report.unreachable_rules.is_empty());
}

/// M1: Off-by-one boundary hole (`>= 10000` -> `> 10000`, paired with `< 10000`)
/// must be killed as a `gap` pinpointing `order_amount == 10000`.
#[test]
fn mutant_off_by_one_gap_captures_exact_boundary() {
    let mut ir = baseline_ir();
    find_rule_mut(&mut ir, "REQ-01").when = and(vec![
        eq(var("member_rank"), enum_lit("Gold")),
        gt(var("order_amount"), int_lit(10000)),
    ]);

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert!(report.unreachable_rules.is_empty());
    assert_eq!(report.gaps.len(), 1);

    let gap = &report.gaps[0];
    assert_eq!(gap.target, "discount_rate");
    assert_eq!(
        gap.inputs.get("member_rank"),
        Some(&CounterexampleValue::Enum("Gold".to_string()))
    );
    assert_eq!(
        gap.inputs.get("order_amount"),
        Some(&CounterexampleValue::Int(10000))
    );
}

/// M2: Single-point overlap (`< 10000` -> `<= 10000`, overlapping `>= 10000`)
/// with distinct outputs must be killed as a `conflict` pinpointing `10000`.
#[test]
fn mutant_single_point_overlap_conflict_captures_exact_point() {
    let mut ir = baseline_ir();
    find_rule_mut(&mut ir, "REQ-02").when = and(vec![
        eq(var("member_rank"), enum_lit("Gold")),
        lte(var("order_amount"), int_lit(10000)),
    ]);

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert!(report.gaps.is_empty());
    assert!(report.ambiguities.is_empty());
    assert!(report.unreachable_rules.is_empty());
    assert_eq!(report.conflicts.len(), 1);

    let conflict = &report.conflicts[0];
    assert_eq!(
        conflict.unsat_core_ids,
        vec!["REQ-01".to_string(), "REQ-02".to_string()]
    );
    assert_eq!(
        conflict.trigger_inputs.get("member_rank"),
        Some(&CounterexampleValue::Enum("Gold".to_string()))
    );
    assert_eq!(
        conflict.trigger_inputs.get("order_amount"),
        Some(&CounterexampleValue::Int(10000))
    );
}

/// M3: Output domain (`D_Y`) violation (`max: 50`, `then: discount_rate == 60`)
/// must be killed as a single-rule `conflict`.
#[test]
fn mutant_output_domain_violation_detected_as_conflict() {
    let mut ir = baseline_ir();
    find_rule_mut(&mut ir, "REQ-01").then = eq(var("discount_rate"), int_lit(60));

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert_eq!(report.conflicts.len(), 1);

    let conflict = &report.conflicts[0];
    assert_eq!(conflict.unsat_core_ids, vec!["REQ-01".to_string()]);
    assert_eq!(
        conflict.trigger_inputs.get("member_rank"),
        Some(&CounterexampleValue::Enum("Gold".to_string()))
    );
    match conflict.trigger_inputs.get("order_amount") {
        Some(CounterexampleValue::Int(amount)) => {
            assert!(
                (10000..=1_000_000).contains(amount),
                "expected order_amount in 10000..=1000000, got {amount}"
            );
        }
        other => panic!("expected integer order_amount, got {other:?}"),
    }
}

/// M4: Weakened output postcondition (`eq 20` -> `gte 20`) must be killed as
/// an `ambiguity` with `candidate_a != candidate_b`.
#[test]
fn mutant_weakened_output_condition_detected_as_ambiguity() {
    let mut ir = baseline_ir();
    find_rule_mut(&mut ir, "REQ-01").then = gte(var("discount_rate"), int_lit(20));

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert!(report.unreachable_rules.is_empty());
    assert_eq!(report.ambiguities.len(), 1);

    let amb = &report.ambiguities[0];
    assert_eq!(amb.target, "discount_rate");
    assert_eq!(
        amb.inputs.get("member_rank"),
        Some(&CounterexampleValue::Enum("Gold".to_string()))
    );
    assert_ne!(amb.candidate_a, amb.candidate_b);
    match (&amb.candidate_a, &amb.candidate_b) {
        (CounterexampleValue::Int(a), CounterexampleValue::Int(b)) => {
            assert!((20..=50).contains(a), "candidate_a {a} out of 20..=50");
            assert!((20..=50).contains(b), "candidate_b {b} out of 20..=50");
        }
        other => panic!("expected integer candidates, got {other:?}"),
    }
}

/// M5: Injecting tautological assumptions and unrelated rules must NOT pollute
/// `unsat_core_ids` for either conditional rule conflicts or assumption conflicts.
#[test]
fn mutant_tautology_and_unrelated_rules_do_not_pollute_unsat_core() {
    // Part A: Rule conflict with tautological assumption + unrelated target/rule.
    let mut rule_conflict_ir = baseline_ir();
    find_rule_mut(&mut rule_conflict_ir, "REQ-02").when = and(vec![
        eq(var("member_rank"), enum_lit("Gold")),
        lte(var("order_amount"), int_lit(10000)),
    ]);
    rule_conflict_ir.assumptions.push(Assumption {
        id: "ASM-TAUT".to_string(),
        expr: or(vec![
            gte(var("order_amount"), int_lit(0)),
            lt(var("order_amount"), int_lit(0)),
        ]),
    });
    rule_conflict_ir.symbols.insert(
        "shipping_fee".to_string(),
        SymbolDef {
            role: SymbolRole::Output,
            ty: SymbolType::Int {
                min: Some(0),
                max: Some(1000),
            },
        },
    );
    rule_conflict_ir.rules.push(Rule {
        id: "REQ-NOISE".to_string(),
        target: "shipping_fee".to_string(),
        when: Expr::BoolLit { value: true },
        then: eq(var("shipping_fee"), int_lit(500)),
    });

    let report = verify(&rule_conflict_ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(
        report.conflicts[0].unsat_core_ids,
        vec!["REQ-01".to_string(), "REQ-02".to_string()],
        "unrelated REQ-NOISE must not pollute unsat_core_ids"
    );

    // Part B: Assumption conflict with tautological & unrelated assumptions.
    let mut asm_conflict_ir = baseline_ir();
    asm_conflict_ir.assumptions.push(Assumption {
        id: "ASM-TAUT".to_string(),
        expr: or(vec![
            gte(var("order_amount"), int_lit(0)),
            lt(var("order_amount"), int_lit(0)),
        ]),
    });
    asm_conflict_ir.assumptions.push(Assumption {
        id: "ASM-UNREL".to_string(),
        expr: lte(var("order_amount"), int_lit(999_999)),
    });
    asm_conflict_ir.assumptions.push(Assumption {
        id: "ASM-CONTR".to_string(),
        expr: and(vec![
            eq(var("order_amount"), int_lit(0)),
            eq(var("member_rank"), enum_lit("Gold")),
        ]),
    });

    let report = verify(&asm_conflict_ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert_eq!(
        report.assumption_conflict,
        Some(vec!["ASM-01".to_string(), "ASM-CONTR".to_string()]),
        "tautological/unrelated assumptions must not pollute assumption_conflict core"
    );
}

/// M6: Adding a rule whose guard never intersects the assumptions must be
/// killed solely under `unreachable_rules` with the exact rule ID.
#[test]
fn mutant_unreachable_guard_detects_exact_rule_id() {
    let mut ir = baseline_ir();
    ir.rules.push(Rule {
        id: "REQ-DEAD".to_string(),
        target: "discount_rate".to_string(),
        when: and(vec![
            eq(var("order_amount"), int_lit(0)),
            eq(var("member_rank"), enum_lit("Gold")),
        ]),
        then: eq(var("discount_rate"), int_lit(50)),
    });

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert!(report.ambiguities.is_empty());
    assert_eq!(report.unreachable_rules, vec!["REQ-DEAD".to_string()]);
}

/// M7: Contradictory assumptions must short-circuit before Stages 1B–4 even
/// when downstream rules also contain a gap.
#[test]
fn mutant_assumption_contradiction_short_circuits_other_checks() {
    let mut ir = baseline_ir();
    ir.assumptions.push(Assumption {
        id: "ASM-CONTR".to_string(),
        expr: and(vec![
            eq(var("order_amount"), int_lit(0)),
            eq(var("member_rank"), enum_lit("Gold")),
        ]),
    });
    // Also introduce a gap by dropping REQ-05.
    ir.rules.retain(|r| r.id != "REQ-05");

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert_eq!(
        report.assumption_conflict,
        Some(vec!["ASM-01".to_string(), "ASM-CONTR".to_string()])
    );
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert!(report.ambiguities.is_empty());
    assert!(report.unreachable_rules.is_empty());
}

/// M8: Logically equivalent refactoring (and tautological assumption) must NOT
/// trigger any false positives.
#[test]
fn equivalent_refactor_produces_no_false_positives() {
    let mut ir = baseline_ir();
    // Rewrite `order_amount >= 10000` as `!(order_amount < 10000)`.
    find_rule_mut(&mut ir, "REQ-01").when = and(vec![
        eq(var("member_rank"), enum_lit("Gold")),
        not(lt(var("order_amount"), int_lit(10000))),
    ]);
    ir.assumptions.push(Assumption {
        id: "ASM-TAUT".to_string(),
        expr: or(vec![
            gte(var("order_amount"), int_lit(0)),
            lt(var("order_amount"), int_lit(0)),
        ]),
    });

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(
        report.passed,
        "equivalent refactor must not cause false positives: {report:?}"
    );
}
