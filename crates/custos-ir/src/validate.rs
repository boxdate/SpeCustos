use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::error::ValidationError;
use crate::expr::Expr;
use crate::types::{SCHEMA_VERSION, SymbolDef, SymbolRole, SymbolType, VerificationIr};

#[derive(Debug, Clone, PartialEq, Eq)]
enum ExprType<'a> {
    Bool,
    Int,
    Enum {
        symbol: &'a str,
        values: &'a [String],
    },
    EnumLit(&'a str),
}

impl ExprType<'_> {
    fn display_name(&self) -> String {
        match self {
            ExprType::Bool => "bool".to_string(),
            ExprType::Int => "int".to_string(),
            ExprType::Enum { symbol, .. } => format!("enum({symbol})"),
            ExprType::EnumLit(v) => format!("enum_lit({v})"),
        }
    }
}

/// Runs all static validation rules (Section 4, rules 1–8) on `ir`.
pub fn validate(ir: &VerificationIr) -> Result<(), ValidationError> {
    validate_schema_version(ir)?;
    validate_symbols(ir)?;
    validate_ids(ir)?;
    validate_assumptions(ir)?;
    validate_rules(ir)?;
    validate_dependency_graph(ir)?;
    Ok(())
}

/// Rule 1: `schema_version` must be `"0.1.0"`.
fn validate_schema_version(ir: &VerificationIr) -> Result<(), ValidationError> {
    if ir.schema_version != SCHEMA_VERSION {
        return Err(ValidationError::UnsupportedSchemaVersion {
            expected: SCHEMA_VERSION.to_string(),
            found: ir.schema_version.clone(),
        });
    }
    Ok(())
}

/// Rules 4 & 5 (symbol-level): valid symbol names, int ranges (`min <= max`),
/// non-empty & duplicate-free enum values.
fn validate_symbols(ir: &VerificationIr) -> Result<(), ValidationError> {
    for (name, def) in &ir.symbols {
        if name.trim().is_empty() {
            return Err(ValidationError::EmptySymbolName);
        }
        match &def.ty {
            SymbolType::Bool => {}
            SymbolType::Int { min, max } => {
                if let (Some(lo), Some(hi)) = (min, max)
                    && lo > hi
                {
                    return Err(ValidationError::InvalidIntRange {
                        symbol: name.clone(),
                        min: *lo,
                        max: *hi,
                    });
                }
            }
            SymbolType::Enum { values } => {
                if values.is_empty() {
                    return Err(ValidationError::EmptyEnumValues {
                        symbol: name.clone(),
                    });
                }
                let mut seen = HashSet::with_capacity(values.len());
                for v in values {
                    if !seen.insert(v.as_str()) {
                        return Err(ValidationError::DuplicateEnumValue {
                            symbol: name.clone(),
                            value: v.clone(),
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

/// Rule 2: `assumptions[].id` and `rules[].id` must each be unique and non-empty.
fn validate_ids(ir: &VerificationIr) -> Result<(), ValidationError> {
    let mut asm_ids = HashSet::with_capacity(ir.assumptions.len());
    for asm in &ir.assumptions {
        if asm.id.trim().is_empty() {
            return Err(ValidationError::EmptyId { kind: "assumption" });
        }
        if !asm_ids.insert(asm.id.as_str()) {
            return Err(ValidationError::DuplicateId {
                kind: "assumption",
                id: asm.id.clone(),
            });
        }
    }

    let mut rule_ids = HashSet::with_capacity(ir.rules.len());
    for rule in &ir.rules {
        if rule.id.trim().is_empty() {
            return Err(ValidationError::EmptyId { kind: "rule" });
        }
        if !rule_ids.insert(rule.id.as_str()) {
            return Err(ValidationError::DuplicateId {
                kind: "rule",
                id: rule.id.clone(),
            });
        }
    }
    Ok(())
}

/// Rules 3, 5, 7, 8a for `assumptions`.
fn validate_assumptions(ir: &VerificationIr) -> Result<(), ValidationError> {
    for asm in &ir.assumptions {
        let ctx = format!("assumption '{}'", asm.id);
        expect_bool(&asm.expr, &ir.symbols, &ctx)?;

        let mut vars = BTreeSet::new();
        asm.expr.collect_vars(&mut vars);
        for var_name in vars {
            if let Some(def) = ir.symbols.get(&var_name)
                && def.role != SymbolRole::Input
            {
                return Err(ValidationError::NonInputInAssumption {
                    assumption_id: asm.id.clone(),
                    symbol: var_name,
                    role: def.role,
                });
            }
        }
    }
    Ok(())
}

/// Rules 3, 5, 6, 7, 8b (self-loop), 8c for `rules`.
fn validate_rules(ir: &VerificationIr) -> Result<(), ValidationError> {
    for rule in &ir.rules {
        // Rule 6: target must exist and be output or derived.
        let target_def =
            ir.symbols
                .get(&rule.target)
                .ok_or_else(|| ValidationError::UndefinedRuleTarget {
                    rule_id: rule.id.clone(),
                    target: rule.target.clone(),
                })?;

        if target_def.role == SymbolRole::Input {
            return Err(ValidationError::InputAsRuleTarget {
                rule_id: rule.id.clone(),
                target: rule.target.clone(),
            });
        }

        // Rules 3, 5, 7: type-check `when` and `then` as boolean expressions.
        let when_ctx = format!("rule '{}' (when)", rule.id);
        expect_bool(&rule.when, &ir.symbols, &when_ctx)?;

        let then_ctx = format!("rule '{}' (then)", rule.id);
        expect_bool(&rule.then, &ir.symbols, &then_ctx)?;

        // Rule 8b (self-loop): `when` must not reference its own target.
        if rule.when.references_var(&rule.target) {
            return Err(ValidationError::SelfLoopInRuleWhen {
                rule_id: rule.id.clone(),
                target: rule.target.clone(),
            });
        }

        // Rule 8c: `then` must reference its target symbol.
        if !rule.then.references_var(&rule.target) {
            return Err(ValidationError::TargetMissingInRuleThen {
                rule_id: rule.id.clone(),
                target: rule.target.clone(),
            });
        }
    }
    Ok(())
}

/// Rule 8b (graph cycles): detect circular dependencies among non-input symbols
/// (especially `derived` symbols).
fn validate_dependency_graph(ir: &VerificationIr) -> Result<(), ValidationError> {
    let mut adj: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();

    for rule in &ir.rules {
        let entry = adj.entry(rule.target.as_str()).or_default();
        let mut referenced = BTreeSet::new();
        rule.when.collect_vars(&mut referenced);
        rule.then.collect_vars(&mut referenced);

        for sym in referenced {
            if sym == rule.target {
                continue;
            }
            if let Some((key, def)) = ir.symbols.get_key_value(&sym)
                && def.role != SymbolRole::Input
            {
                entry.insert(key.as_str());
            }
        }
    }

    // 3-color DFS: 0 = unvisited, 1 = visiting, 2 = visited.
    let mut color: BTreeMap<&str, u8> = BTreeMap::new();
    let mut stack: Vec<&str> = Vec::new();

    for &node in adj.keys() {
        if color.get(node).copied().unwrap_or(0) == 0 {
            dfs_cycle(node, &adj, &mut color, &mut stack)?;
        }
    }
    Ok(())
}

fn dfs_cycle<'a>(
    node: &'a str,
    adj: &BTreeMap<&'a str, BTreeSet<&'a str>>,
    color: &mut BTreeMap<&'a str, u8>,
    stack: &mut Vec<&'a str>,
) -> Result<(), ValidationError> {
    color.insert(node, 1);
    stack.push(node);

    if let Some(neighbors) = adj.get(node) {
        for &next in neighbors {
            match color.get(next).copied().unwrap_or(0) {
                0 => dfs_cycle(next, adj, color, stack)?,
                1 => {
                    let start = stack.iter().position(|&n| n == next).unwrap_or(0);
                    let mut cycle_nodes: Vec<&str> = stack[start..].to_vec();
                    cycle_nodes.push(next);
                    return Err(ValidationError::CircularDependency {
                        cycle: cycle_nodes.join(" -> "),
                    });
                }
                _ => {}
            }
        }
    }

    stack.pop();
    color.insert(node, 2);
    Ok(())
}

fn expect_bool<'a>(
    expr: &'a Expr,
    symbols: &'a BTreeMap<String, SymbolDef>,
    context: &str,
) -> Result<(), ValidationError> {
    let ty = infer_type(expr, symbols, context)?;
    match ty {
        ExprType::Bool => Ok(()),
        ExprType::EnumLit(v) => Err(ValidationError::UnboundEnumLiteral {
            context: context.to_string(),
            value: v.to_string(),
        }),
        other => Err(ValidationError::TypeMismatch {
            context: context.to_string(),
            expected: "bool".to_string(),
            found: other.display_name(),
        }),
    }
}

fn expect_int<'a>(
    expr: &'a Expr,
    symbols: &'a BTreeMap<String, SymbolDef>,
    context: &str,
) -> Result<(), ValidationError> {
    let ty = infer_type(expr, symbols, context)?;
    match ty {
        ExprType::Int => Ok(()),
        ExprType::EnumLit(v) => Err(ValidationError::UnboundEnumLiteral {
            context: context.to_string(),
            value: v.to_string(),
        }),
        other => Err(ValidationError::TypeMismatch {
            context: context.to_string(),
            expected: "int".to_string(),
            found: other.display_name(),
        }),
    }
}

fn infer_type<'a>(
    expr: &'a Expr,
    symbols: &'a BTreeMap<String, SymbolDef>,
    context: &str,
) -> Result<ExprType<'a>, ValidationError> {
    match expr {
        Expr::Var { name } => {
            let (sym_key, def) =
                symbols
                    .get_key_value(name)
                    .ok_or_else(|| ValidationError::UndefinedSymbol {
                        context: context.to_string(),
                        symbol: name.clone(),
                    })?;
            Ok(match &def.ty {
                SymbolType::Bool => ExprType::Bool,
                SymbolType::Int { .. } => ExprType::Int,
                SymbolType::Enum { values } => ExprType::Enum {
                    symbol: sym_key.as_str(),
                    values: values.as_slice(),
                },
            })
        }
        Expr::BoolLit { .. } => Ok(ExprType::Bool),
        Expr::IntLit { .. } => Ok(ExprType::Int),
        Expr::EnumLit { value } => Ok(ExprType::EnumLit(value.as_str())),

        Expr::Not { arg } => {
            expect_bool(arg, symbols, context)?;
            Ok(ExprType::Bool)
        }
        Expr::And { args } | Expr::Or { args } => {
            for arg in args {
                expect_bool(arg, symbols, context)?;
            }
            Ok(ExprType::Bool)
        }
        Expr::Implies { left, right } => {
            expect_bool(left, symbols, context)?;
            expect_bool(right, symbols, context)?;
            Ok(ExprType::Bool)
        }

        Expr::Eq { left, right } | Expr::Neq { left, right } => {
            let lt = infer_type(left, symbols, context)?;
            let rt = infer_type(right, symbols, context)?;
            validate_equality_types(lt, rt, context)?;
            Ok(ExprType::Bool)
        }

        Expr::Lt { left, right }
        | Expr::Lte { left, right }
        | Expr::Gt { left, right }
        | Expr::Gte { left, right } => {
            expect_int(left, symbols, context)?;
            expect_int(right, symbols, context)?;
            Ok(ExprType::Bool)
        }

        Expr::Add { left, right } | Expr::Sub { left, right } => {
            expect_int(left, symbols, context)?;
            expect_int(right, symbols, context)?;
            Ok(ExprType::Int)
        }
    }
}

fn validate_equality_types(
    left: ExprType<'_>,
    right: ExprType<'_>,
    context: &str,
) -> Result<(), ValidationError> {
    match (left, right) {
        (ExprType::Bool, ExprType::Bool) | (ExprType::Int, ExprType::Int) => Ok(()),
        (
            ExprType::Enum {
                symbol: sym_a,
                values: vals_a,
            },
            ExprType::Enum {
                symbol: sym_b,
                values: vals_b,
            },
        ) => {
            if vals_a == vals_b {
                Ok(())
            } else {
                Err(ValidationError::TypeMismatch {
                    context: context.to_string(),
                    expected: format!("enum({sym_a}) with values {vals_a:?}"),
                    found: format!("enum({sym_b}) with values {vals_b:?}"),
                })
            }
        }
        (ExprType::Enum { symbol, values }, ExprType::EnumLit(lit))
        | (ExprType::EnumLit(lit), ExprType::Enum { symbol, values }) => {
            if values.iter().any(|v| v == lit) {
                Ok(())
            } else {
                Err(ValidationError::InvalidEnumLiteral {
                    context: context.to_string(),
                    symbol: symbol.to_string(),
                    value: lit.to_string(),
                    allowed: values.to_vec(),
                })
            }
        }
        (ExprType::EnumLit(lit), ExprType::EnumLit(_)) => {
            Err(ValidationError::UnboundEnumLiteral {
                context: context.to_string(),
                value: lit.to_string(),
            })
        }
        (l, r) => Err(ValidationError::TypeMismatch {
            context: context.to_string(),
            expected: l.display_name(),
            found: r.display_name(),
        }),
    }
}
