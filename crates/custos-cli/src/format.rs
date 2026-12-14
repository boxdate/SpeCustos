use std::collections::BTreeMap;
use std::fmt::Write as _;

use custos_verify::{CounterexampleValue, VerificationReport};
use miette::{Diagnostic, GraphicalReportHandler, GraphicalTheme};
use thiserror::Error;

use crate::error::CliError;

/// Formats a [`VerificationReport`] as pretty-printed JSON.
pub fn format_json(report: &VerificationReport) -> Result<String, CliError> {
    Ok(serde_json::to_string_pretty(report)?)
}

#[derive(Debug, Error, Diagnostic)]
#[error("{message}")]
struct FindingDiagnostic {
    message: String,
    code_str: &'static str,
    help_str: String,
}

impl FindingDiagnostic {
    fn render(&self) -> String {
        let mut buf = String::new();
        let handler = GraphicalReportHandler::new_themed(GraphicalTheme::unicode_nocolor());
        let diag = miette::miette!(
            code = self.code_str,
            help = self.help_str.clone(),
            "{}",
            self.message
        );
        let _ = handler.render_report(&mut buf, diag.as_ref());
        buf
    }
}

/// Formats a [`VerificationReport`] into a human-readable report with summary header
/// and `miette`-styled diagnostic blocks for each detected violation.
pub fn format_human(report: &VerificationReport) -> String {
    let mut out = String::new();
    let status = if report.passed { "PASS" } else { "FAIL" };
    let asm_count = usize::from(report.assumption_conflict.is_some());

    let _ = writeln!(out, "SpeCustos Verification Result: {status}");
    let _ = writeln!(
        out,
        "  Assumption conflicts : {asm_count}\n  Rule conflicts       : {}\n  Completeness gaps    : {}\n  Ambiguities          : {}\n  Unreachable rules    : {}",
        report.conflicts.len(),
        report.gaps.len(),
        report.ambiguities.len(),
        report.unreachable_rules.len(),
    );

    if report.passed {
        let _ = writeln!(
            out,
            "\nAll 4 Lv1 static verification checks passed (consistency, completeness, determinism, reachability)."
        );
        return out;
    }

    if let Some(ids) = &report.assumption_conflict {
        let diag = FindingDiagnostic {
            code_str: "custos::lv1::assumption_conflict",
            message: format!("Unsatisfiable assumptions: [{}]", ids.join(", ")),
            help_str: "These environmental assumptions contradict each other (or input domains). Subsequent checks were skipped.".to_string(),
        };
        out.push('\n');
        out.push_str(&diag.render());
    }

    for conflict in &report.conflicts {
        let diag = FindingDiagnostic {
            code_str: "custos::lv1::rule_conflict",
            message: format!(
                "Conflicting rules [{}] under inputs: {}",
                conflict.unsat_core_ids.join(", "),
                format_inputs(&conflict.trigger_inputs)
            ),
            help_str: "No valid output satisfies all rules simultaneously for the counterexample input above.".to_string(),
        };
        out.push('\n');
        out.push_str(&diag.render());
    }

    for gap in &report.gaps {
        let diag = FindingDiagnostic {
            code_str: "custos::lv1::completeness_gap",
            message: format!(
                "No rule fires for target '{}' under inputs: {}",
                gap.target,
                format_inputs(&gap.inputs)
            ),
            help_str: format!(
                "Add a rule (or widen an existing rule's `when` condition) to cover target '{}' for this input.",
                gap.target
            ),
        };
        out.push('\n');
        out.push_str(&diag.render());
    }

    for amb in &report.ambiguities {
        let diag = FindingDiagnostic {
            code_str: "custos::lv1::non_determinism",
            message: format!(
                "Ambiguous output for target '{}' under inputs: {} (candidate_a={} vs candidate_b={})",
                amb.target,
                format_inputs(&amb.inputs),
                amb.candidate_a,
                amb.candidate_b
            ),
            help_str: format!(
                "Tighten the `then` constraint for target '{}' so a single unique value is determined.",
                amb.target
            ),
        };
        out.push('\n');
        out.push_str(&diag.render());
    }

    for rule_id in &report.unreachable_rules {
        let diag = FindingDiagnostic {
            code_str: "custos::lv1::unreachable_rule",
            message: format!("Rule '{rule_id}' can never fire under the declared assumptions"),
            help_str: "Its `when` condition is unsatisfiable given input domains, assumptions, and upstream derived rules.".to_string(),
        };
        out.push('\n');
        out.push_str(&diag.render());
    }

    out
}

fn format_inputs(inputs: &BTreeMap<String, CounterexampleValue>) -> String {
    if inputs.is_empty() {
        return "(none)".to_string();
    }
    inputs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(", ")
}
