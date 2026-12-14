use std::path::PathBuf;

use custos_ir::VerificationIr;
use custos_verify::{CounterexampleValue, VerifyOptions, verify};

fn load_fixture(name: &str) -> VerificationIr {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let content = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read fixture {}: {e}", path.display()));
    serde_json::from_str(&content)
        .unwrap_or_else(|e| panic!("failed to parse fixture {}: {e}", path.display()))
}

#[test]
fn fixture_valid_passes_all_four_checks() {
    let ir = load_fixture("valid.json");
    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");

    assert!(report.passed, "expected passed=true, got: {report:?}");
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert!(report.ambiguities.is_empty());
    assert!(report.unreachable_rules.is_empty());
}

#[test]
fn fixture_assumption_conflict_identifies_minimal_asm_core() {
    let ir = load_fixture("assumption_conflict.json");
    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");

    assert!(!report.passed);
    let core = report
        .assumption_conflict
        .as_ref()
        .expect("assumption_conflict must be Some");
    assert_eq!(core, &vec!["ASM-01".to_string(), "ASM-02".to_string()]);
    // Subsequent checks must be skipped on assumption conflict.
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert!(report.ambiguities.is_empty());
    assert!(report.unreachable_rules.is_empty());
}

#[test]
fn fixture_conditional_conflict_detects_exact_pair_and_trigger_inputs() {
    let ir = load_fixture("conditional_conflict.json");
    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");

    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert_eq!(report.conflicts.len(), 1, "expected 1 distinct conflict");

    let conflict = &report.conflicts[0];
    assert_eq!(
        conflict.unsat_core_ids,
        vec!["REQ-01".to_string(), "REQ-06".to_string()]
    );

    // Concrete trigger inputs must satisfy both REQ-01 and REQ-06:
    // member_rank == "Gold" && order_amount >= 15000 (and <= 1_000_000).
    assert_eq!(
        conflict.trigger_inputs.get("member_rank"),
        Some(&CounterexampleValue::Enum("Gold".to_string()))
    );
    match conflict.trigger_inputs.get("order_amount") {
        Some(CounterexampleValue::Int(amount)) => {
            assert!(
                (15000..=1_000_000).contains(amount),
                "expected order_amount in 15000..=1000000, got {amount}"
            );
        }
        other => panic!("expected integer order_amount, got {other:?}"),
    }
}

#[test]
fn fixture_gap_reports_uncovered_regular_low_amount_input() {
    let ir = load_fixture("gap.json");
    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");

    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert_eq!(report.gaps.len(), 1);

    let gap = &report.gaps[0];
    assert_eq!(gap.target, "discount_rate");
    assert_eq!(
        gap.inputs.get("member_rank"),
        Some(&CounterexampleValue::Enum("Regular".to_string()))
    );
    match gap.inputs.get("order_amount") {
        Some(CounterexampleValue::Int(amount)) => {
            assert!(
                (0..5000).contains(amount),
                "expected order_amount in 0..5000, got {amount}"
            );
        }
        other => panic!("expected integer order_amount, got {other:?}"),
    }
}

#[test]
fn fixture_ambiguity_reports_distinct_candidates_for_same_input() {
    let ir = load_fixture("ambiguity.json");
    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");

    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert_eq!(report.ambiguities.len(), 1);

    let amb = &report.ambiguities[0];
    assert_eq!(amb.target, "discount_rate");
    assert_eq!(
        amb.inputs.get("member_rank"),
        Some(&CounterexampleValue::Enum("Gold".to_string()))
    );
    match amb.inputs.get("order_amount") {
        Some(CounterexampleValue::Int(amount)) => {
            assert!(
                (10000..=1_000_000).contains(amount),
                "expected order_amount >= 10000, got {amount}"
            );
        }
        other => panic!("expected integer order_amount, got {other:?}"),
    }
    assert_ne!(amb.candidate_a, amb.candidate_b);

    match (&amb.candidate_a, &amb.candidate_b) {
        (CounterexampleValue::Int(a), CounterexampleValue::Int(b)) => {
            assert!((10..=50).contains(a), "candidate_a {a} out of 10..=50");
            assert!((10..=50).contains(b), "candidate_b {b} out of 10..=50");
        }
        other => panic!("expected integer candidates, got {other:?}"),
    }
}

#[test]
fn fixture_unreachable_detects_req_99_blocked_by_assumption() {
    let ir = load_fixture("unreachable.json");
    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");

    assert!(!report.passed);
    assert!(report.assumption_conflict.is_none());
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert!(report.ambiguities.is_empty());
    assert_eq!(report.unreachable_rules, vec!["REQ-99".to_string()]);
}

#[test]
fn blocking_clauses_enumerate_multiple_distinct_conflicts() {
    // Two disjoint conflict regions:
    // 1) Gold && order_amount >= 15000: REQ-01 (20) vs REQ-06 (30)
    // 2) Guest && order_amount >= 50000: REQ-05 (0) vs REQ-07 (15)
    let mut ir = load_fixture("conditional_conflict.json");
    ir.rules.push(custos_ir::Rule {
        id: "REQ-07".to_string(),
        target: "discount_rate".to_string(),
        when: custos_ir::Expr::And {
            args: vec![
                custos_ir::Expr::Eq {
                    left: Box::new(custos_ir::Expr::Var {
                        name: "member_rank".to_string(),
                    }),
                    right: Box::new(custos_ir::Expr::EnumLit {
                        value: "Guest".to_string(),
                    }),
                },
                custos_ir::Expr::Gte {
                    left: Box::new(custos_ir::Expr::Var {
                        name: "order_amount".to_string(),
                    }),
                    right: Box::new(custos_ir::Expr::IntLit { value: 50000 }),
                },
            ],
        },
        then: custos_ir::Expr::Eq {
            left: Box::new(custos_ir::Expr::Var {
                name: "discount_rate".to_string(),
            }),
            right: Box::new(custos_ir::Expr::IntLit { value: 15 }),
        },
    });

    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");
    assert!(!report.passed);
    assert_eq!(report.conflicts.len(), 2, "expected 2 distinct conflicts");

    let cores: Vec<&Vec<String>> = report.conflicts.iter().map(|c| &c.unsat_core_ids).collect();
    assert!(cores.contains(&&vec!["REQ-01".to_string(), "REQ-06".to_string()]));
    assert!(cores.contains(&&vec!["REQ-05".to_string(), "REQ-07".to_string()]));
}

#[test]
fn derived_symbol_upstream_reachability_and_arithmetic_work() {
    let json = r#"{
      "schema_version": "0.1.0",
      "symbols": {
        "order_amount": { "role": "input", "type": "int", "min": 0, "max": 10000 },
        "is_large": { "role": "derived", "type": "bool" },
        "bonus": { "role": "output", "type": "int", "min": 0, "max": 100 }
      },
      "assumptions": [
        {
          "id": "ASM-CAP",
          "expr": {
            "op": "lte",
            "left": { "op": "var", "name": "order_amount" },
            "right": { "op": "int_lit", "value": 5000 }
          }
        }
      ],
      "rules": [
        {
          "id": "DER-01",
          "target": "is_large",
          "when": {
            "op": "gt",
            "left": { "op": "var", "name": "order_amount" },
            "right": { "op": "int_lit", "value": 8000 }
          },
          "then": {
            "op": "eq",
            "left": { "op": "var", "name": "is_large" },
            "right": { "op": "bool_lit", "value": true }
          }
        },
        {
          "id": "DER-02",
          "target": "is_large",
          "when": {
            "op": "lte",
            "left": { "op": "var", "name": "order_amount" },
            "right": { "op": "int_lit", "value": 8000 }
          },
          "then": {
            "op": "eq",
            "left": { "op": "var", "name": "is_large" },
            "right": { "op": "bool_lit", "value": false }
          }
        },
        {
          "id": "OUT-01",
          "target": "bonus",
          "when": { "op": "var", "name": "is_large" },
          "then": {
            "op": "eq",
            "left": { "op": "var", "name": "bonus" },
            "right": {
              "op": "add",
              "left": { "op": "int_lit", "value": 40 },
              "right": { "op": "int_lit", "value": 10 }
            }
          }
        },
        {
          "id": "OUT-02",
          "target": "bonus",
          "when": { "op": "not", "arg": { "op": "var", "name": "is_large" } },
          "then": {
            "op": "eq",
            "left": { "op": "var", "name": "bonus" },
            "right": {
              "op": "sub",
              "left": { "op": "int_lit", "value": 10 },
              "right": { "op": "int_lit", "value": 10 }
            }
          }
        }
      ]
    }"#;

    let ir: VerificationIr = serde_json::from_str(json).expect("parse");
    let report = verify(&ir, &VerifyOptions::default()).expect("verify must succeed");

    assert!(!report.passed);
    assert!(report.conflicts.is_empty());
    assert!(report.gaps.is_empty());
    assert!(report.ambiguities.is_empty());
    // Both DER-01 (order_amount > 8000) and OUT-01 (is_large == true via upstream derived rules)
    // are unreachable under ASM-CAP (order_amount <= 5000).
    assert_eq!(
        report.unreachable_rules,
        vec!["DER-01".to_string(), "OUT-01".to_string()]
    );
}
