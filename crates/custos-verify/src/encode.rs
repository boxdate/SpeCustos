use std::collections::BTreeMap;

use custos_ir::{Expr, Rule, SymbolRole, SymbolType, VerificationIr};
use z3::{
    Model,
    ast::{Ast, Bool, Int},
};

use crate::error::VerifyError;
use crate::report::CounterexampleValue;

/// Z3 variable representation for a declared IR symbol.
#[derive(Clone)]
pub(crate) enum Z3Var {
    Bool(Bool),
    Int(Int),
    Enum { ast: Int, values: Vec<String> },
}

impl Z3Var {
    pub(crate) fn as_dyn_ast(&self) -> &dyn Ast {
        match self {
            Z3Var::Bool(b) => b,
            Z3Var::Int(i) | Z3Var::Enum { ast: i, .. } => i,
        }
    }

    pub(crate) fn ne_var(&self, other: &Z3Var) -> Result<Bool, VerifyError> {
        match (self, other) {
            (Z3Var::Bool(a), Z3Var::Bool(b)) => Ok(a.ne(b)),
            (Z3Var::Int(a), Z3Var::Int(b)) => Ok(a.ne(b)),
            (Z3Var::Enum { ast: a, values: va }, Z3Var::Enum { ast: b, values: vb }) => {
                if va != vb {
                    return Err(VerifyError::Encoding(format!(
                        "cannot compare enum variables with incompatible variants: {va:?} vs {vb:?}"
                    )));
                }
                Ok(a.ne(b))
            }
            _ => Err(VerifyError::Encoding(
                "attempted to compare Z3 variables of incompatible sorts".to_string(),
            )),
        }
    }
}

/// Mapping from IR symbol names to Z3 AST variables.
pub(crate) struct SymbolEnv {
    vars: BTreeMap<String, Z3Var>,
}

enum EncodedVal {
    Bool(Bool),
    Int(Int),
    Enum { ast: Int, values: Vec<String> },
    EnumLit(String),
}

impl SymbolEnv {
    /// Builds a symbol environment where `input` variables use prefix `x_` and
    /// `output`/`derived` variables use `{y_prefix}_`.
    pub(crate) fn from_ir(ir: &VerificationIr, y_prefix: &str) -> Self {
        let mut vars = BTreeMap::new();
        for (name, def) in &ir.symbols {
            let z3_name = match def.role {
                SymbolRole::Input => format!("x_{name}"),
                SymbolRole::Derived | SymbolRole::Output => format!("{y_prefix}_{name}"),
            };
            let var = match &def.ty {
                SymbolType::Bool => Z3Var::Bool(Bool::new_const(z3_name.as_str())),
                SymbolType::Int { .. } => Z3Var::Int(Int::new_const(z3_name.as_str())),
                SymbolType::Enum { values } => Z3Var::Enum {
                    ast: Int::new_const(z3_name.as_str()),
                    values: values.clone(),
                },
            };
            vars.insert(name.clone(), var);
        }
        Self { vars }
    }

    pub(crate) fn get(&self, name: &str) -> Result<&Z3Var, VerifyError> {
        self.vars
            .get(name)
            .ok_or_else(|| VerifyError::Encoding(format!("missing Z3 variable for '{name}'")))
    }

    /// Collects domain constraints for symbols matching `role_pred`.
    pub(crate) fn domain_constraints(
        &self,
        ir: &VerificationIr,
        role_pred: impl Fn(SymbolRole) -> bool,
    ) -> Result<Vec<Bool>, VerifyError> {
        let mut constraints = Vec::new();
        for (name, def) in &ir.symbols {
            if !role_pred(def.role) {
                continue;
            }
            let var = self.get(name)?;
            match (&def.ty, var) {
                (SymbolType::Bool, Z3Var::Bool(_)) => {}
                (SymbolType::Int { min, max }, Z3Var::Int(ast)) => {
                    if let Some(lo) = min {
                        constraints.push(ast.ge(Int::from_i64(*lo)));
                    }
                    if let Some(hi) = max {
                        constraints.push(ast.le(Int::from_i64(*hi)));
                    }
                }
                (SymbolType::Enum { values }, Z3Var::Enum { ast, .. }) => {
                    constraints.push(ast.ge(Int::from_i64(0)));
                    constraints.push(ast.lt(Int::from_i64(values.len() as i64)));
                }
                _ => {
                    return Err(VerifyError::Encoding(format!(
                        "sort mismatch while building domain constraint for '{name}'"
                    )));
                }
            }
        }
        Ok(constraints)
    }

    /// Collects Z3 AST references for all non-input (`output` / `derived`) symbols.
    pub(crate) fn non_input_asts(&self, ir: &VerificationIr) -> Result<Vec<&dyn Ast>, VerifyError> {
        let mut asts = Vec::new();
        for (name, def) in &ir.symbols {
            if def.role != SymbolRole::Input {
                asts.push(self.get(name)?.as_dyn_ast());
            }
        }
        Ok(asts)
    }

    pub(crate) fn encode_bool(&self, expr: &Expr) -> Result<Bool, VerifyError> {
        match self.encode_expr(expr)? {
            EncodedVal::Bool(b) => Ok(b),
            _ => Err(VerifyError::Encoding(
                "expected boolean expression during Z3 encoding".to_string(),
            )),
        }
    }

    pub(crate) fn encode_rule(&self, rule: &Rule) -> Result<Bool, VerifyError> {
        let when = self.encode_bool(&rule.when)?;
        let then = self.encode_bool(&rule.then)?;
        Ok(when.implies(&then))
    }

    fn encode_int(&self, expr: &Expr) -> Result<Int, VerifyError> {
        match self.encode_expr(expr)? {
            EncodedVal::Int(i) => Ok(i),
            _ => Err(VerifyError::Encoding(
                "expected integer expression during Z3 encoding".to_string(),
            )),
        }
    }

    fn encode_expr(&self, expr: &Expr) -> Result<EncodedVal, VerifyError> {
        match expr {
            Expr::Var { name } => match self.get(name)? {
                Z3Var::Bool(b) => Ok(EncodedVal::Bool(b.clone())),
                Z3Var::Int(i) => Ok(EncodedVal::Int(i.clone())),
                Z3Var::Enum { ast, values } => Ok(EncodedVal::Enum {
                    ast: ast.clone(),
                    values: values.clone(),
                }),
            },
            Expr::BoolLit { value } => Ok(EncodedVal::Bool(Bool::from_bool(*value))),
            Expr::IntLit { value } => Ok(EncodedVal::Int(Int::from_i64(*value))),
            Expr::EnumLit { value } => Ok(EncodedVal::EnumLit(value.clone())),

            Expr::Not { arg } => Ok(EncodedVal::Bool(self.encode_bool(arg)?.not())),
            Expr::And { args } => {
                if args.is_empty() {
                    Ok(EncodedVal::Bool(Bool::from_bool(true)))
                } else {
                    let encoded: Vec<Bool> = args
                        .iter()
                        .map(|a| self.encode_bool(a))
                        .collect::<Result<_, _>>()?;
                    Ok(EncodedVal::Bool(Bool::and(&encoded)))
                }
            }
            Expr::Or { args } => {
                if args.is_empty() {
                    Ok(EncodedVal::Bool(Bool::from_bool(false)))
                } else {
                    let encoded: Vec<Bool> = args
                        .iter()
                        .map(|a| self.encode_bool(a))
                        .collect::<Result<_, _>>()?;
                    Ok(EncodedVal::Bool(Bool::or(&encoded)))
                }
            }
            Expr::Implies { left, right } => {
                let l = self.encode_bool(left)?;
                let r = self.encode_bool(right)?;
                Ok(EncodedVal::Bool(l.implies(&r)))
            }

            Expr::Eq { left, right } => self.encode_eq(left, right, false),
            Expr::Neq { left, right } => self.encode_eq(left, right, true),

            Expr::Lt { left, right } => {
                let l = self.encode_int(left)?;
                let r = self.encode_int(right)?;
                Ok(EncodedVal::Bool(l.lt(&r)))
            }
            Expr::Lte { left, right } => {
                let l = self.encode_int(left)?;
                let r = self.encode_int(right)?;
                Ok(EncodedVal::Bool(l.le(&r)))
            }
            Expr::Gt { left, right } => {
                let l = self.encode_int(left)?;
                let r = self.encode_int(right)?;
                Ok(EncodedVal::Bool(l.gt(&r)))
            }
            Expr::Gte { left, right } => {
                let l = self.encode_int(left)?;
                let r = self.encode_int(right)?;
                Ok(EncodedVal::Bool(l.ge(&r)))
            }

            Expr::Add { left, right } => {
                let l = self.encode_int(left)?;
                let r = self.encode_int(right)?;
                Ok(EncodedVal::Int(Int::add(&[&l, &r])))
            }
            Expr::Sub { left, right } => {
                let l = self.encode_int(left)?;
                let r = self.encode_int(right)?;
                Ok(EncodedVal::Int(Int::sub(&[&l, &r])))
            }
        }
    }

    fn encode_eq(
        &self,
        left: &Expr,
        right: &Expr,
        negate: bool,
    ) -> Result<EncodedVal, VerifyError> {
        let l = self.encode_expr(left)?;
        let r = self.encode_expr(right)?;
        let eq = match (l, r) {
            (EncodedVal::Bool(a), EncodedVal::Bool(b)) => a.eq(&b),
            (EncodedVal::Int(a), EncodedVal::Int(b)) => a.eq(&b),
            (EncodedVal::Enum { ast: a, values: va }, EncodedVal::Enum { ast: b, values: vb }) => {
                if va != vb {
                    return Err(VerifyError::Encoding(format!(
                        "cannot compare enum symbols with incompatible variants: {va:?} vs {vb:?}"
                    )));
                }
                a.eq(&b)
            }
            (EncodedVal::Enum { ast, values }, EncodedVal::EnumLit(lit))
            | (EncodedVal::EnumLit(lit), EncodedVal::Enum { ast, values }) => {
                let idx = values.iter().position(|v| v == &lit).ok_or_else(|| {
                    VerifyError::Encoding(format!("invalid enum literal '{lit}'"))
                })?;
                ast.eq(Int::from_i64(idx as i64))
            }
            _ => {
                return Err(VerifyError::Encoding(
                    "incompatible operand types for equality comparison".to_string(),
                ));
            }
        };
        Ok(EncodedVal::Bool(if negate { eq.not() } else { eq }))
    }

    /// Extracts concrete values for all `input` symbols using model completion.
    pub(crate) fn extract_inputs(
        &self,
        ir: &VerificationIr,
        model: &Model,
    ) -> Result<BTreeMap<String, CounterexampleValue>, VerifyError> {
        let mut out = BTreeMap::new();
        for (name, def) in &ir.symbols {
            if def.role == SymbolRole::Input {
                let val = self.extract_symbol_value(name, model)?;
                out.insert(name.clone(), val);
            }
        }
        Ok(out)
    }

    /// Extracts a concrete value for a single symbol using `model.eval(&ast, true)`.
    pub(crate) fn extract_symbol_value(
        &self,
        name: &str,
        model: &Model,
    ) -> Result<CounterexampleValue, VerifyError> {
        match self.get(name)? {
            Z3Var::Bool(ast) => {
                let val = model
                    .eval(ast, true)
                    .and_then(|v| v.as_bool())
                    .ok_or_else(|| VerifyError::ModelExtraction {
                        symbol: name.to_string(),
                        reason: "could not evaluate bool constant".to_string(),
                    })?;
                Ok(CounterexampleValue::Bool(val))
            }
            Z3Var::Int(ast) => {
                let val = model
                    .eval(ast, true)
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| VerifyError::ModelExtraction {
                        symbol: name.to_string(),
                        reason: "could not evaluate int constant as i64".to_string(),
                    })?;
                Ok(CounterexampleValue::Int(val))
            }
            Z3Var::Enum { ast, values } => {
                let idx = model
                    .eval(ast, true)
                    .and_then(|v| v.as_i64())
                    .ok_or_else(|| VerifyError::ModelExtraction {
                        symbol: name.to_string(),
                        reason: "could not evaluate enum constant as i64".to_string(),
                    })?;
                let variant = usize::try_from(idx)
                    .ok()
                    .and_then(|i| values.get(i))
                    .ok_or_else(|| VerifyError::ModelExtraction {
                        symbol: name.to_string(),
                        reason: format!("enum index {idx} out of bounds (len {})", values.len()),
                    })?;
                Ok(CounterexampleValue::Enum(variant.clone()))
            }
        }
    }

    /// Builds equality constraints fixing each input symbol to its concrete value.
    pub(crate) fn input_assignment_constraints(
        &self,
        inputs: &BTreeMap<String, CounterexampleValue>,
    ) -> Result<Vec<Bool>, VerifyError> {
        let mut eqs = Vec::with_capacity(inputs.len());
        for (name, val) in inputs {
            let constraint = match (self.get(name)?, val) {
                (Z3Var::Bool(ast), CounterexampleValue::Bool(b)) => ast.eq(Bool::from_bool(*b)),
                (Z3Var::Int(ast), CounterexampleValue::Int(i)) => ast.eq(Int::from_i64(*i)),
                (Z3Var::Enum { ast, values }, CounterexampleValue::Enum(s)) => {
                    let idx = values.iter().position(|v| v == s).ok_or_else(|| {
                        VerifyError::Encoding(format!(
                            "enum value '{s}' not found for symbol '{name}'"
                        ))
                    })?;
                    ast.eq(Int::from_i64(idx as i64))
                }
                _ => {
                    return Err(VerifyError::Encoding(format!(
                        "mismatched value type for input symbol '{name}'"
                    )));
                }
            };
            eqs.push(constraint);
        }
        Ok(eqs)
    }
}

/// Conjoins a slice of boolean constraints (`true` when empty).
pub(crate) fn conjoin(exprs: &[Bool]) -> Bool {
    if exprs.is_empty() {
        Bool::from_bool(true)
    } else {
        Bool::and(exprs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use custos_ir::{SCHEMA_VERSION, SymbolDef};

    fn enum_ir(a_vals: &[&str], b_vals: &[&str]) -> VerificationIr {
        let mut symbols = BTreeMap::new();
        symbols.insert(
            "enum_a".to_string(),
            SymbolDef {
                role: SymbolRole::Input,
                ty: SymbolType::Enum {
                    values: a_vals.iter().map(|s| (*s).to_string()).collect(),
                },
            },
        );
        symbols.insert(
            "enum_b".to_string(),
            SymbolDef {
                role: SymbolRole::Input,
                ty: SymbolType::Enum {
                    values: b_vals.iter().map(|s| (*s).to_string()).collect(),
                },
            },
        );
        VerificationIr {
            schema_version: SCHEMA_VERSION.to_string(),
            symbols,
            assumptions: vec![],
            rules: vec![],
        }
    }

    #[test]
    fn encode_eq_rejects_mismatched_enum_variants_and_order() {
        let eq_expr = Expr::Eq {
            left: Box::new(Expr::Var {
                name: "enum_a".to_string(),
            }),
            right: Box::new(Expr::Var {
                name: "enum_b".to_string(),
            }),
        };
        let neq_expr = Expr::Neq {
            left: Box::new(Expr::Var {
                name: "enum_a".to_string(),
            }),
            right: Box::new(Expr::Var {
                name: "enum_b".to_string(),
            }),
        };

        // Identical variants and order: allowed.
        let same_ir = enum_ir(&["A", "B"], &["A", "B"]);
        let same_env = SymbolEnv::from_ir(&same_ir, "y");
        assert!(same_env.encode_bool(&eq_expr).is_ok());
        assert!(same_env.encode_bool(&neq_expr).is_ok());

        // Different variant sets: rejected.
        let diff_ir = enum_ir(&["A", "B"], &["A", "C"]);
        let diff_env = SymbolEnv::from_ir(&diff_ir, "y");
        assert!(matches!(
            diff_env.encode_bool(&eq_expr),
            Err(VerifyError::Encoding(_))
        ));
        assert!(matches!(
            diff_env.encode_bool(&neq_expr),
            Err(VerifyError::Encoding(_))
        ));

        // Same variants in different order: rejected.
        let reordered_ir = enum_ir(&["A", "B"], &["B", "A"]);
        let reordered_env = SymbolEnv::from_ir(&reordered_ir, "y");
        assert!(matches!(
            reordered_env.encode_bool(&eq_expr),
            Err(VerifyError::Encoding(_))
        ));
        assert!(matches!(
            reordered_env.encode_bool(&neq_expr),
            Err(VerifyError::Encoding(_))
        ));
    }
}
