//! External CLI Contract Regression Tests (Pillar 2B — runs on every CI build).
//!
//! Locks down the public contract of `custos`:
//! - JSON Schema integrity (`custos schema`) and `custos init` compliance
//! - Exit codes (`0`, `1`, `10`) across all violation & error categories
//! - Strict `stdout` / `stderr` separation

use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use custos_ir::VerificationIr;
use serde_json::Value;

fn custos_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_custos"))
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../custos-verify/tests/fixtures")
        .join(name)
}

fn run_stdin(args: &[&str], input: &[u8]) -> std::process::Output {
    let mut child = Command::new(custos_bin())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn custos");
    child
        .stdin
        .as_mut()
        .expect("stdin pipe")
        .write_all(input)
        .expect("write stdin");
    child.wait_with_output().expect("wait custos")
}

fn expected_report_keys() -> BTreeSet<String> {
    [
        "passed",
        "assumption_conflict",
        "conflicts",
        "gaps",
        "ambiguities",
        "unreachable_rules",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

/// C1: `custos schema` matches `VerificationIr::json_schema()` and `custos init`
/// produces a valid IR that passes both static validation and `custos verify`.
#[test]
fn cli_schema_matches_ir_and_init_template() {
    let schema_out = Command::new(custos_bin())
        .arg("schema")
        .output()
        .expect("run custos schema");
    assert_eq!(schema_out.status.code(), Some(0));
    assert!(
        schema_out.stderr.is_empty(),
        "schema must not write to stderr: {}",
        String::from_utf8_lossy(&schema_out.stderr)
    );

    let cli_schema: Value = serde_json::from_slice(&schema_out.stdout).expect("valid JSON schema");
    let lib_schema: Value =
        serde_json::to_value(VerificationIr::json_schema()).expect("serialize library schema");
    assert_eq!(
        cli_schema, lib_schema,
        "CLI schema output must exactly match custos_ir::VerificationIr::json_schema()"
    );

    let required_props = ["schema_version", "symbols", "assumptions", "rules"];
    let props = cli_schema["properties"]
        .as_object()
        .expect("schema properties object");
    for key in required_props {
        assert!(props.contains_key(key), "schema missing property '{key}'");
    }
    let defs = cli_schema["$defs"]
        .as_object()
        .expect("schema $defs object");
    for def_name in ["Expr", "Rule", "Assumption", "SymbolDef"] {
        assert!(
            defs.contains_key(def_name),
            "schema $defs missing '{def_name}'"
        );
    }

    // `custos init` -> deserialize -> validate -> `custos verify --ir - --format json`
    let init_out = Command::new(custos_bin())
        .arg("init")
        .output()
        .expect("run custos init");
    assert_eq!(init_out.status.code(), Some(0));
    assert!(init_out.stderr.is_empty());

    let parsed_ir: VerificationIr =
        serde_json::from_slice(&init_out.stdout).expect("init template must parse as IR");
    parsed_ir
        .validate()
        .expect("init template must pass static validation");

    let verify_out = run_stdin(
        &["verify", "--ir", "-", "--format", "json"],
        &init_out.stdout,
    );
    assert_eq!(verify_out.status.code(), Some(0));
    assert!(verify_out.stderr.is_empty());
    let report: Value = serde_json::from_slice(&verify_out.stdout).expect("valid JSON report");
    assert_eq!(report["passed"], Value::Bool(true));
}

/// C2: Exit codes `0`, `1`, `10` and `stdout`/`stderr` separation hold across
/// all 5 violation categories and all error classes.
#[test]
fn cli_exit_codes_and_stderr_isolation_all_categories() {
    // Exit 0 (valid) for both json and human formats.
    for format in ["json", "human"] {
        let out = Command::new(custos_bin())
            .args([
                "verify",
                "--ir",
                fixture_path("valid.json").to_str().unwrap(),
                "--format",
                format,
            ])
            .output()
            .expect("run custos verify valid");
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stderr.is_empty(), "stderr must be empty on exit 0");
        assert!(!out.stdout.is_empty(), "stdout must be non-empty on exit 0");
    }

    // Exit 1 across ALL 5 violation categories with empty stderr & exact JSON keys.
    let violation_cases = [
        ("assumption_conflict.json", "assumption_conflict"),
        ("conditional_conflict.json", "conflicts"),
        ("gap.json", "gaps"),
        ("ambiguity.json", "ambiguities"),
        ("unreachable.json", "unreachable_rules"),
    ];
    for (fixture, expected_populated_key) in violation_cases {
        let out = Command::new(custos_bin())
            .args([
                "verify",
                "--ir",
                fixture_path(fixture).to_str().unwrap(),
                "--format",
                "json",
            ])
            .output()
            .expect("run custos verify violation");
        assert_eq!(
            out.status.code(),
            Some(1),
            "expected exit 1 for {fixture}, stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.stderr.is_empty(),
            "stderr must be empty on exit 1 for {fixture}"
        );

        let report: Value = serde_json::from_slice(&out.stdout).expect("valid JSON report");
        let obj = report.as_object().expect("report object");
        let keys: BTreeSet<String> = obj.keys().cloned().collect();
        assert_eq!(keys, expected_report_keys());
        assert_eq!(obj["passed"], Value::Bool(false));

        let field = &obj[expected_populated_key];
        let populated = match field {
            Value::Array(arr) => !arr.is_empty(),
            _ => false,
        };
        assert!(
            populated,
            "expected '{expected_populated_key}' to be non-empty for {fixture}, got: {field}"
        );
    }

    // Exit 10: I/O error -> empty stdout, non-empty stderr.
    let io_out = Command::new(custos_bin())
        .args([
            "verify",
            "--ir",
            "/nonexistent/custos_missing_ir.json",
            "--format",
            "json",
        ])
        .output()
        .expect("run custos verify missing");
    assert_eq!(io_out.status.code(), Some(10));
    assert!(io_out.stdout.is_empty());
    assert!(!io_out.stderr.is_empty());

    // Exit 10: Malformed JSON -> empty stdout, non-empty stderr.
    let parse_out = run_stdin(&["verify", "--ir", "-", "--format", "json"], b"{ invalid");
    assert_eq!(parse_out.status.code(), Some(10));
    assert!(parse_out.stdout.is_empty());
    assert!(!parse_out.stderr.is_empty());

    // Exit 10: Static validation errors (inverted int range, reordered enum comparison).
    let validation_payloads = [
        r#"{
          "schema_version": "0.1.0",
          "symbols": {
            "x": { "role": "input", "type": "int", "min": 10, "max": 5 }
          },
          "assumptions": [],
          "rules": []
        }"#,
        r#"{
          "schema_version": "0.1.0",
          "symbols": {
            "a": { "role": "input", "type": "enum", "values": ["X", "Y"] },
            "b": { "role": "input", "type": "enum", "values": ["Y", "X"] },
            "out": { "role": "output", "type": "bool" }
          },
          "assumptions": [],
          "rules": [
            {
              "id": "R1",
              "target": "out",
              "when": { "op": "eq", "left": { "op": "var", "name": "a" }, "right": { "op": "var", "name": "b" } },
              "then": { "op": "eq", "left": { "op": "var", "name": "out" }, "right": { "op": "bool_lit", "value": true } }
            }
          ]
        }"#,
    ];

    for payload in validation_payloads {
        let out = run_stdin(
            &["verify", "--ir", "-", "--format", "json"],
            payload.as_bytes(),
        );
        assert_eq!(out.status.code(), Some(10));
        assert!(
            out.stdout.is_empty(),
            "stdout must stay empty on exit 10 validation error"
        );
        assert!(
            !out.stderr.is_empty(),
            "stderr must explain validation error on exit 10"
        );
    }
}
