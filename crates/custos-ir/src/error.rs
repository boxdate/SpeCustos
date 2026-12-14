use thiserror::Error;

use crate::types::SymbolRole;

/// Static validation errors for [`crate::VerificationIr`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    #[error("unsupported schema_version '{found}'; expected '{expected}'")]
    UnsupportedSchemaVersion { expected: String, found: String },

    #[error("symbol name must not be empty")]
    EmptySymbolName,

    #[error("{kind} id must not be empty")]
    EmptyId { kind: &'static str },

    #[error("duplicate {kind} id '{id}'")]
    DuplicateId { kind: &'static str, id: String },

    #[error("undefined symbol '{symbol}' referenced in {context}")]
    UndefinedSymbol { context: String, symbol: String },

    #[error("invalid integer range for symbol '{symbol}': min ({min}) > max ({max})")]
    InvalidIntRange { symbol: String, min: i64, max: i64 },

    #[error("enum symbol '{symbol}' must define at least one value")]
    EmptyEnumValues { symbol: String },

    #[error("enum symbol '{symbol}' contains duplicate value '{value}'")]
    DuplicateEnumValue { symbol: String, value: String },

    #[error(
        "invalid enum literal '{value}' for symbol '{symbol}' in {context}; allowed values: {allowed:?}"
    )]
    InvalidEnumLiteral {
        context: String,
        symbol: String,
        value: String,
        allowed: Vec<String>,
    },

    #[error("rule '{rule_id}' target symbol '{target}' is not defined in symbols")]
    UndefinedRuleTarget { rule_id: String, target: String },

    #[error(
        "rule '{rule_id}' target symbol '{target}' has role 'input'; target must be 'output' or 'derived'"
    )]
    InputAsRuleTarget { rule_id: String, target: String },

    #[error("type mismatch in {context}: expected {expected}, found {found}")]
    TypeMismatch {
        context: String,
        expected: String,
        found: String,
    },

    #[error(
        "unbound enum literal '{value}' in {context}: enum_lit must be compared against an enum symbol"
    )]
    UnboundEnumLiteral { context: String, value: String },

    #[error("assumption '{assumption_id}' references non-input symbol '{symbol}' (role: {role:?})")]
    NonInputInAssumption {
        assumption_id: String,
        symbol: String,
        role: SymbolRole,
    },

    #[error("rule '{rule_id}' has a self-loop: 'when' references its own target '{target}'")]
    SelfLoopInRuleWhen { rule_id: String, target: String },

    #[error("circular dependency detected among symbols: {cycle}")]
    CircularDependency { cycle: String },

    #[error("rule '{rule_id}' 'then' expression must reference its target symbol '{target}'")]
    TargetMissingInRuleThen { rule_id: String, target: String },
}
