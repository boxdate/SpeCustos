use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Expression AST for Verification IR v0.1.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Expr {
    /// Reference to a declared symbol.
    Var { name: String },
    /// Boolean literal.
    BoolLit { value: bool },
    /// 64-bit signed integer literal.
    IntLit { value: i64 },
    /// Enum variant literal (validated against the compared enum symbol).
    EnumLit { value: String },

    /// Logical negation.
    Not { arg: Box<Expr> },
    /// Logical conjunction.
    And { args: Vec<Expr> },
    /// Logical disjunction.
    Or { args: Vec<Expr> },
    /// Logical implication (`left => right`).
    Implies { left: Box<Expr>, right: Box<Expr> },

    /// Equality comparison (`left == right`).
    Eq { left: Box<Expr>, right: Box<Expr> },
    /// Inequality comparison (`left != right`).
    Neq { left: Box<Expr>, right: Box<Expr> },
    /// Less-than comparison (`left < right`).
    Lt { left: Box<Expr>, right: Box<Expr> },
    /// Less-than-or-equal comparison (`left <= right`).
    Lte { left: Box<Expr>, right: Box<Expr> },
    /// Greater-than comparison (`left > right`).
    Gt { left: Box<Expr>, right: Box<Expr> },
    /// Greater-than-or-equal comparison (`left >= right`).
    Gte { left: Box<Expr>, right: Box<Expr> },

    /// Linear integer addition (`left + right`).
    Add { left: Box<Expr>, right: Box<Expr> },
    /// Linear integer subtraction (`left - right`).
    Sub { left: Box<Expr>, right: Box<Expr> },
}

impl Expr {
    /// Collects all symbol names referenced by `Expr::Var` nodes in this expression.
    pub fn collect_vars(&self, out: &mut BTreeSet<String>) {
        match self {
            Expr::Var { name } => {
                out.insert(name.clone());
            }
            Expr::BoolLit { .. } | Expr::IntLit { .. } | Expr::EnumLit { .. } => {}
            Expr::Not { arg } => arg.collect_vars(out),
            Expr::And { args } | Expr::Or { args } => {
                for arg in args {
                    arg.collect_vars(out);
                }
            }
            Expr::Implies { left, right }
            | Expr::Eq { left, right }
            | Expr::Neq { left, right }
            | Expr::Lt { left, right }
            | Expr::Lte { left, right }
            | Expr::Gt { left, right }
            | Expr::Gte { left, right }
            | Expr::Add { left, right }
            | Expr::Sub { left, right } => {
                left.collect_vars(out);
                right.collect_vars(out);
            }
        }
    }

    /// Returns true if this expression contains a `Var` referencing `symbol_name`.
    pub fn references_var(&self, symbol_name: &str) -> bool {
        match self {
            Expr::Var { name } => name == symbol_name,
            Expr::BoolLit { .. } | Expr::IntLit { .. } | Expr::EnumLit { .. } => false,
            Expr::Not { arg } => arg.references_var(symbol_name),
            Expr::And { args } | Expr::Or { args } => {
                args.iter().any(|arg| arg.references_var(symbol_name))
            }
            Expr::Implies { left, right }
            | Expr::Eq { left, right }
            | Expr::Neq { left, right }
            | Expr::Lt { left, right }
            | Expr::Lte { left, right }
            | Expr::Gt { left, right }
            | Expr::Gte { left, right }
            | Expr::Add { left, right }
            | Expr::Sub { left, right } => {
                left.references_var(symbol_name) || right.references_var(symbol_name)
            }
        }
    }
}
