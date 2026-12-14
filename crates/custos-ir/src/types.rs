use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, schema_for};
use serde::{Deserialize, Serialize};

use crate::error::ValidationError;
use crate::expr::Expr;
use crate::validate;

/// Supported Verification IR schema version for v0.1.0.
pub const SCHEMA_VERSION: &str = "0.1.0";

/// Top-level Verification IR document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VerificationIr {
    pub schema_version: String,
    pub symbols: BTreeMap<String, SymbolDef>,
    #[serde(default)]
    pub assumptions: Vec<Assumption>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

impl VerificationIr {
    /// Validates this IR against all static v0.1.0 specification rules.
    pub fn validate(&self) -> Result<(), ValidationError> {
        validate::validate(self)
    }

    /// Generates the JSON Schema for [`VerificationIr`].
    pub fn json_schema() -> Schema {
        schema_for!(VerificationIr)
    }
}

/// Role of a symbol in the static specification world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SymbolRole {
    Input,
    Derived,
    Output,
}

/// Type and domain definition of a symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SymbolType {
    Bool,
    Int {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<i64>,
    },
    Enum {
        values: Vec<String>,
    },
}

/// Symbol declaration combining its role and type/domain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SymbolDef {
    pub role: SymbolRole,
    #[serde(flatten)]
    pub ty: SymbolType,
}

/// Environmental assumption over input symbols.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Assumption {
    pub id: String,
    pub expr: Expr,
}

/// Specification rule constraining a target (`output` or `derived`) symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rule {
    pub id: String,
    pub target: String,
    pub when: Expr,
    pub then: Expr,
}
