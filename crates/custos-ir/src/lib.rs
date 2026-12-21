//! Verification IR types, JSON Schema generation, and static validator for SpeCustos.

pub mod error;
pub mod expr;
pub mod types;
pub mod validate;

pub use error::ValidationError;
pub use expr::Expr;
pub use types::{
    Assumption, Rule, SCHEMA_VERSION, SymbolDef, SymbolRole, SymbolType, VerificationIr,
};
pub use validate::validate;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn sample_valid_json() -> &'static str {
        r#"{
          "schema_version": "0.1.0",
          "symbols": {
            "order_amount": { "role": "input", "type": "int", "min": 0, "max": 1000000 },
            "member_rank": { "role": "input", "type": "enum", "values": ["Guest", "Regular", "Gold"] },
            "is_vip": { "role": "derived", "type": "bool" },
            "discount_rate": { "role": "output", "type": "int", "min": 0, "max": 50 }
          },
          "assumptions": [
            {
              "id": "ASM-01",
              "expr": {
                "op": "implies",
                "left": { "op": "eq", "left": { "op": "var", "name": "order_amount" }, "right": { "op": "int_lit", "value": 0 } },
                "right": { "op": "neq", "left": { "op": "var", "name": "member_rank" }, "right": { "op": "enum_lit", "value": "Gold" } }
              }
            }
          ],
          "rules": [
            {
              "id": "REQ-DERIVED-01",
              "target": "is_vip",
              "when": {
                "op": "eq",
                "left": { "op": "var", "name": "member_rank" },
                "right": { "op": "enum_lit", "value": "Gold" }
              },
              "then": {
                "op": "eq",
                "left": { "op": "var", "name": "is_vip" },
                "right": { "op": "bool_lit", "value": true }
              }
            },
            {
              "id": "REQ-01",
              "target": "discount_rate",
              "when": {
                "op": "and",
                "args": [
                  { "op": "var", "name": "is_vip" },
                  { "op": "gte", "left": { "op": "var", "name": "order_amount" }, "right": { "op": "int_lit", "value": 10000 } }
                ]
              },
              "then": {
                "op": "eq",
                "left": { "op": "var", "name": "discount_rate" },
                "right": {
                  "op": "add",
                  "left": { "op": "int_lit", "value": 10 },
                  "right": { "op": "int_lit", "value": 10 }
                }
              }
            }
          ]
        }"#
    }

    fn parse_sample() -> VerificationIr {
        serde_json::from_str(sample_valid_json()).expect("sample IR must parse")
    }

    #[test]
    fn valid_ir_passes_and_roundtrips() {
        let ir = parse_sample();
        assert_eq!(ir.validate(), Ok(()));

        let serialized = serde_json::to_string_pretty(&ir).expect("serialize");
        let reparsed: VerificationIr = serde_json::from_str(&serialized).expect("reparse");
        assert_eq!(ir, reparsed);
    }

    #[test]
    fn json_schema_generation_succeeds() {
        let schema = VerificationIr::json_schema();
        let json = serde_json::to_value(&schema).expect("schema to json");
        assert!(json.is_object());
        assert!(json.get("properties").is_some());
    }

    #[test]
    fn rule1_rejects_wrong_schema_version() {
        let mut ir = parse_sample();
        ir.schema_version = "0.2.0".to_string();
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::UnsupportedSchemaVersion { .. })
        ));
    }

    #[test]
    fn rule2_rejects_empty_and_duplicate_ids() {
        let mut ir = parse_sample();
        ir.assumptions[0].id = "   ".to_string();
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::EmptyId { kind: "assumption" })
        ));

        let mut ir = parse_sample();
        let dup = ir.assumptions[0].clone();
        ir.assumptions.push(dup);
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::DuplicateId {
                kind: "assumption",
                ..
            })
        ));

        let mut ir = parse_sample();
        ir.rules[0].id = "".to_string();
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::EmptyId { kind: "rule" })
        ));

        let mut ir = parse_sample();
        let dup = ir.rules[0].clone();
        ir.rules.push(dup);
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::DuplicateId { kind: "rule", .. })
        ));
    }

    #[test]
    fn rule3_rejects_undefined_symbol() {
        let mut ir = parse_sample();
        ir.rules[0].when = Expr::Eq {
            left: Box::new(Expr::Var {
                name: "non_existent".to_string(),
            }),
            right: Box::new(Expr::IntLit { value: 1 }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::UndefinedSymbol { symbol, .. }) if symbol == "non_existent"
        ));
    }

    #[test]
    fn rule4_rejects_inverted_int_range() {
        let mut ir = parse_sample();
        ir.symbols.insert(
            "bad_int".to_string(),
            SymbolDef {
                role: SymbolRole::Input,
                ty: SymbolType::Int {
                    min: Some(100),
                    max: Some(10),
                },
            },
        );
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::InvalidIntRange {
                symbol,
                min: 100,
                max: 10
            }) if symbol == "bad_int"
        ));
    }

    #[test]
    fn rule5_rejects_empty_duplicate_and_invalid_enum() {
        let mut ir = parse_sample();
        ir.symbols.insert(
            "empty_enum".to_string(),
            SymbolDef {
                role: SymbolRole::Input,
                ty: SymbolType::Enum { values: vec![] },
            },
        );
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::EmptyEnumValues { symbol }) if symbol == "empty_enum"
        ));

        let mut ir = parse_sample();
        ir.symbols.insert(
            "dup_enum".to_string(),
            SymbolDef {
                role: SymbolRole::Input,
                ty: SymbolType::Enum {
                    values: vec!["A".to_string(), "A".to_string()],
                },
            },
        );
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::DuplicateEnumValue { symbol, value })
                if symbol == "dup_enum" && value == "A"
        ));

        let mut ir = parse_sample();
        ir.rules[0].when = Expr::Eq {
            left: Box::new(Expr::Var {
                name: "member_rank".to_string(),
            }),
            right: Box::new(Expr::EnumLit {
                value: "Platinum".to_string(),
            }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::InvalidEnumLiteral { symbol, value, .. })
                if symbol == "member_rank" && value == "Platinum"
        ));
    }

    #[test]
    fn rule6_rejects_undefined_or_input_rule_target() {
        let mut ir = parse_sample();
        ir.rules[0].target = "missing_target".to_string();
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::UndefinedRuleTarget { target, .. }) if target == "missing_target"
        ));

        let mut ir = parse_sample();
        ir.rules[0].target = "order_amount".to_string();
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::InputAsRuleTarget { target, .. }) if target == "order_amount"
        ));
    }

    #[test]
    fn rule7_rejects_type_mismatches() {
        // Logical op with int operand
        let mut ir = parse_sample();
        ir.rules[0].when = Expr::Not {
            arg: Box::new(Expr::Var {
                name: "order_amount".to_string(),
            }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::TypeMismatch { .. })
        ));

        // Ordering op with bool operand
        let mut ir = parse_sample();
        ir.rules[0].when = Expr::Lt {
            left: Box::new(Expr::Var {
                name: "is_vip".to_string(),
            }),
            right: Box::new(Expr::IntLit { value: 10 }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::TypeMismatch { .. })
        ));

        // Equality between int and bool
        let mut ir = parse_sample();
        ir.rules[0].when = Expr::Eq {
            left: Box::new(Expr::Var {
                name: "order_amount".to_string(),
            }),
            right: Box::new(Expr::BoolLit { value: true }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::TypeMismatch { .. })
        ));

        // Unbound enum_lit compared to enum_lit
        let mut ir = parse_sample();
        ir.rules[0].when = Expr::Eq {
            left: Box::new(Expr::EnumLit {
                value: "Gold".to_string(),
            }),
            right: Box::new(Expr::EnumLit {
                value: "Gold".to_string(),
            }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::UnboundEnumLiteral { .. })
        ));

        // Arithmetic with bool operand
        let mut ir = parse_sample();
        ir.rules[1].then = Expr::Eq {
            left: Box::new(Expr::Var {
                name: "discount_rate".to_string(),
            }),
            right: Box::new(Expr::Sub {
                left: Box::new(Expr::Var {
                    name: "is_vip".to_string(),
                }),
                right: Box::new(Expr::IntLit { value: 1 }),
            }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::TypeMismatch { .. })
        ));
    }

    #[test]
    fn rule7_enum_equality_requires_matching_values() {
        let make_ir = |other_values: &[&str], use_neq: bool| {
            let mut ir = parse_sample();
            ir.symbols.insert(
                "other_rank".to_string(),
                SymbolDef {
                    role: SymbolRole::Input,
                    ty: SymbolType::Enum {
                        values: other_values.iter().map(|s| (*s).to_string()).collect(),
                    },
                },
            );
            let left = Box::new(Expr::Var {
                name: "member_rank".to_string(),
            });
            let right = Box::new(Expr::Var {
                name: "other_rank".to_string(),
            });
            ir.rules[0].when = if use_neq {
                Expr::Neq { left, right }
            } else {
                Expr::Eq { left, right }
            };
            ir
        };

        // Identical variant list and order: accepted for both eq and neq.
        assert!(
            make_ir(&["Guest", "Regular", "Gold"], false)
                .validate()
                .is_ok()
        );
        assert!(
            make_ir(&["Guest", "Regular", "Gold"], true)
                .validate()
                .is_ok()
        );

        // Different variant sets: rejected for both eq and neq.
        assert!(matches!(
            make_ir(&["Guest", "Regular", "Silver"], false).validate(),
            Err(ValidationError::TypeMismatch { .. })
        ));
        assert!(matches!(
            make_ir(&["Guest", "Regular", "Silver"], true).validate(),
            Err(ValidationError::TypeMismatch { .. })
        ));

        // Same variants in different order: rejected for both eq and neq.
        assert!(matches!(
            make_ir(&["Regular", "Guest", "Gold"], false).validate(),
            Err(ValidationError::TypeMismatch { .. })
        ));
        assert!(matches!(
            make_ir(&["Regular", "Guest", "Gold"], true).validate(),
            Err(ValidationError::TypeMismatch { .. })
        ));
    }

    #[test]
    fn rule8a_rejects_output_or_derived_in_assumptions() {
        let mut ir = parse_sample();
        ir.assumptions[0].expr = Expr::Gte {
            left: Box::new(Expr::Var {
                name: "discount_rate".to_string(),
            }),
            right: Box::new(Expr::IntLit { value: 0 }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::NonInputInAssumption {
                symbol,
                role: SymbolRole::Output,
                ..
            }) if symbol == "discount_rate"
        ));

        let mut ir = parse_sample();
        ir.assumptions[0].expr = Expr::Var {
            name: "is_vip".to_string(),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::NonInputInAssumption {
                symbol,
                role: SymbolRole::Derived,
                ..
            }) if symbol == "is_vip"
        ));
    }

    #[test]
    fn rule8b_rejects_self_loop_in_rule_when() {
        let mut ir = parse_sample();
        ir.rules[1].when = Expr::Gte {
            left: Box::new(Expr::Var {
                name: "discount_rate".to_string(),
            }),
            right: Box::new(Expr::IntLit { value: 10 }),
        };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::SelfLoopInRuleWhen { target, .. }) if target == "discount_rate"
        ));
    }

    #[test]
    fn rule8b_rejects_circular_derived_dependency() {
        let mut symbols = BTreeMap::new();
        symbols.insert(
            "d_a".to_string(),
            SymbolDef {
                role: SymbolRole::Derived,
                ty: SymbolType::Bool,
            },
        );
        symbols.insert(
            "d_b".to_string(),
            SymbolDef {
                role: SymbolRole::Derived,
                ty: SymbolType::Bool,
            },
        );

        let ir = VerificationIr {
            schema_version: SCHEMA_VERSION.to_string(),
            symbols,
            assumptions: vec![],
            rules: vec![
                Rule {
                    id: "R1".to_string(),
                    target: "d_a".to_string(),
                    when: Expr::Var {
                        name: "d_b".to_string(),
                    },
                    then: Expr::Eq {
                        left: Box::new(Expr::Var {
                            name: "d_a".to_string(),
                        }),
                        right: Box::new(Expr::BoolLit { value: true }),
                    },
                },
                Rule {
                    id: "R2".to_string(),
                    target: "d_b".to_string(),
                    when: Expr::Var {
                        name: "d_a".to_string(),
                    },
                    then: Expr::Eq {
                        left: Box::new(Expr::Var {
                            name: "d_b".to_string(),
                        }),
                        right: Box::new(Expr::BoolLit { value: true }),
                    },
                },
            ],
        };

        assert!(matches!(
            ir.validate(),
            Err(ValidationError::CircularDependency { .. })
        ));
    }

    #[test]
    fn rule8b_rejects_circular_output_dependency() {
        let mut symbols = BTreeMap::new();
        symbols.insert(
            "out_a".to_string(),
            SymbolDef {
                role: SymbolRole::Output,
                ty: SymbolType::Int {
                    min: Some(0),
                    max: Some(10),
                },
            },
        );
        symbols.insert(
            "out_b".to_string(),
            SymbolDef {
                role: SymbolRole::Output,
                ty: SymbolType::Int {
                    min: Some(0),
                    max: Some(10),
                },
            },
        );

        let ir = VerificationIr {
            schema_version: SCHEMA_VERSION.to_string(),
            symbols,
            assumptions: vec![],
            rules: vec![
                Rule {
                    id: "R1".to_string(),
                    target: "out_a".to_string(),
                    when: Expr::Gte {
                        left: Box::new(Expr::Var {
                            name: "out_b".to_string(),
                        }),
                        right: Box::new(Expr::IntLit { value: 5 }),
                    },
                    then: Expr::Eq {
                        left: Box::new(Expr::Var {
                            name: "out_a".to_string(),
                        }),
                        right: Box::new(Expr::IntLit { value: 1 }),
                    },
                },
                Rule {
                    id: "R2".to_string(),
                    target: "out_b".to_string(),
                    when: Expr::Gte {
                        left: Box::new(Expr::Var {
                            name: "out_a".to_string(),
                        }),
                        right: Box::new(Expr::IntLit { value: 1 }),
                    },
                    then: Expr::Eq {
                        left: Box::new(Expr::Var {
                            name: "out_b".to_string(),
                        }),
                        right: Box::new(Expr::IntLit { value: 5 }),
                    },
                },
            ],
        };

        assert!(matches!(
            ir.validate(),
            Err(ValidationError::CircularDependency { .. })
        ));
    }

    #[test]
    fn empty_and_or_args_are_accepted() {
        let mut ir = parse_sample();
        ir.rules[0].when = Expr::And { args: vec![] };
        assert_eq!(ir.validate(), Ok(()));

        ir.rules[0].when = Expr::Or { args: vec![] };
        assert_eq!(ir.validate(), Ok(()));
    }

    #[test]
    fn rule8c_rejects_then_without_target() {
        let mut ir = parse_sample();
        ir.rules[1].then = Expr::BoolLit { value: true };
        assert!(matches!(
            ir.validate(),
            Err(ValidationError::TargetMissingInRuleThen { target, .. })
                if target == "discount_rate"
        ));
    }
}
