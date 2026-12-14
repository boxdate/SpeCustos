use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Concrete value extracted from a Z3 counterexample model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CounterexampleValue {
    Bool(bool),
    Int(i64),
    Enum(String),
}

impl fmt::Display for CounterexampleValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CounterexampleValue::Bool(b) => write!(f, "{b}"),
            CounterexampleValue::Int(i) => write!(f, "{i}"),
            CounterexampleValue::Enum(s) => write!(f, "{s}"),
        }
    }
}

/// Conditional conflict between rules under a concrete triggering input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictReport {
    pub trigger_inputs: BTreeMap<String, CounterexampleValue>,
    pub unsat_core_ids: Vec<String>,
}

/// Completeness gap where no rule fires for a target under a concrete input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapReport {
    pub target: String,
    pub inputs: BTreeMap<String, CounterexampleValue>,
}

/// Non-determinism (ambiguity) where two distinct outputs are permitted for the same input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmbiguityReport {
    pub target: String,
    pub inputs: BTreeMap<String, CounterexampleValue>,
    pub candidate_a: CounterexampleValue,
    pub candidate_b: CounterexampleValue,
}

/// Full Lv1 verification report matching Section 6 JSON specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    pub passed: bool,
    pub assumption_conflict: Option<Vec<String>>,
    pub conflicts: Vec<ConflictReport>,
    pub gaps: Vec<GapReport>,
    pub ambiguities: Vec<AmbiguityReport>,
    pub unreachable_rules: Vec<String>,
}

impl VerificationReport {
    pub(crate) fn empty() -> Self {
        Self {
            passed: true,
            assumption_conflict: None,
            conflicts: Vec::new(),
            gaps: Vec::new(),
            ambiguities: Vec::new(),
            unreachable_rules: Vec::new(),
        }
    }

    pub(crate) fn recompute_passed(&mut self) {
        self.passed = self.assumption_conflict.is_none()
            && self.conflicts.is_empty()
            && self.gaps.is_empty()
            && self.ambiguities.is_empty()
            && self.unreachable_rules.is_empty();
    }
}
