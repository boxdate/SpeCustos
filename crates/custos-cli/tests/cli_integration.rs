use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

fn custos_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_custos"))
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../custos-verify/tests/fixtures")
        .join(name)
}

fn key_set(obj: &serde_json::Map<String, Value>) -> BTreeSet<String> {
    obj.keys().cloned().collect()
}

fn expected_top_level_keys() -> BTreeSet<String> {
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

#[test]
fn verify_valid_json_exits_0_with_exact_spec_keys() {
    let output = Command::new(custos_bin())
        .args([
            "verify",
            "--ir",
            fixture_path("valid.json").to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run custos verify");

    assert_eq!(output.status.code(), Some(0));
    assert!(
        output.stderr.is_empty(),
        "expected empty stderr, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let json: Value = serde_json::from_slice(&output.stdout).expect("valid JSON stdout");
    let obj = json.as_object().expect("top-level JSON object");
    assert_eq!(key_set(obj), expected_top_level_keys());
    assert_eq!(obj["passed"], Value::Bool(true));
    assert_eq!(obj["assumption_conflict"], Value::Null);
    assert_eq!(obj["conflicts"].as_array().unwrap().len(), 0);
    assert_eq!(obj["gaps"].as_array().unwrap().len(), 0);
    assert_eq!(obj["ambiguities"].as_array().unwrap().len(), 0);
    assert_eq!(obj["unreachable_rules"].as_array().unwrap().len(), 0);
}

#[test]
fn verify_violations_exit_1_with_exact_nested_spec_keys() {
    // 1. Conditional conflict
    let output = Command::new(custos_bin())
        .args([
            "verify",
            "--ir",
            fixture_path("conditional_conflict.json").to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run custos verify");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());

    let json: Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    let obj = json.as_object().unwrap();
    assert_eq!(key_set(obj), expected_top_level_keys());
    assert_eq!(obj["passed"], Value::Bool(false));
    let conflict = obj["conflicts"][0].as_object().unwrap();
    assert_eq!(
        key_set(conflict),
        ["trigger_inputs", "unsat_core_ids"]
            .into_iter()
            .map(String::from)
            .collect()
    );

    // 2. Gap
    let output = Command::new(custos_bin())
        .args([
            "verify",
            "--ir",
            fixture_path("gap.json").to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run custos verify");
    assert_eq!(output.status.code(), Some(1));
    let json: Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    let gap = json["gaps"][0].as_object().unwrap();
    assert_eq!(
        key_set(gap),
        ["target", "inputs"].into_iter().map(String::from).collect()
    );

    // 3. Ambiguity
    let output = Command::new(custos_bin())
        .args([
            "verify",
            "--ir",
            fixture_path("ambiguity.json").to_str().unwrap(),
            "--format",
            "json",
        ])
        .output()
        .expect("run custos verify");
    assert_eq!(output.status.code(), Some(1));
    let json: Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    let amb = json["ambiguities"][0].as_object().unwrap();
    assert_eq!(
        key_set(amb),
        ["target", "inputs", "candidate_a", "candidate_b"]
            .into_iter()
            .map(String::from)
            .collect()
    );
}

#[test]
fn verify_errors_exit_10_to_stderr_without_polluting_stdout() {
    // 1. Missing file (I/O error)
    let output = Command::new(custos_bin())
        .args([
            "verify",
            "--ir",
            "/nonexistent/path/to/spec.ir.json",
            "--format",
            "json",
        ])
        .output()
        .expect("run custos verify");
    assert_eq!(output.status.code(), Some(10));
    assert!(
        output.stdout.is_empty(),
        "stdout must stay empty on exit 10"
    );
    assert!(!output.stderr.is_empty());

    // 2. Malformed JSON via stdin
    let mut child = Command::new(custos_bin())
        .args(["verify", "--ir", "-", "--format", "json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn custos");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"{ not valid json")
        .unwrap();
    let output = child.wait_with_output().expect("wait custos");
    assert_eq!(output.status.code(), Some(10));
    assert!(
        output.stdout.is_empty(),
        "stdout must stay empty on JSON parse error"
    );
    assert!(!output.stderr.is_empty());

    // 3. Static IR validation error (wrong schema_version)
    let invalid_ir = r#"{"schema_version":"9.9.9","symbols":{},"assumptions":[],"rules":[]}"#;
    let mut child = Command::new(custos_bin())
        .args(["verify", "--ir", "-", "--format", "json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn custos");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(invalid_ir.as_bytes())
        .unwrap();
    let output = child.wait_with_output().expect("wait custos");
    assert_eq!(output.status.code(), Some(10));
    assert!(
        output.stdout.is_empty(),
        "stdout must stay empty on validation error"
    );
    assert!(!output.stderr.is_empty());
}

#[test]
fn schema_subcommand_outputs_valid_json_schema() {
    let output = Command::new(custos_bin())
        .arg("schema")
        .output()
        .expect("run custos schema");

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());

    let schema: Value = serde_json::from_slice(&output.stdout).expect("valid JSON schema");
    let props = schema["properties"].as_object().expect("schema properties");
    assert!(props.contains_key("schema_version"));
    assert!(props.contains_key("symbols"));
    assert!(props.contains_key("assumptions"));
    assert!(props.contains_key("rules"));
}

#[test]
fn init_roundtrip_passes_verify_with_exit_0() {
    // 1. File roundtrip via `custos init --out <tmp>`
    let tmp_path = std::env::temp_dir().join(format!(
        "custos_init_roundtrip_{}.ir.json",
        std::process::id()
    ));

    let init_out = Command::new(custos_bin())
        .args(["init", "--out", tmp_path.to_str().unwrap()])
        .output()
        .expect("run custos init --out");
    assert_eq!(init_out.status.code(), Some(0));

    let verify_out = Command::new(custos_bin())
        .args(["verify", "--ir", tmp_path.to_str().unwrap()])
        .output()
        .expect("run custos verify on init output");
    let _ = std::fs::remove_file(&tmp_path);

    assert_eq!(
        verify_out.status.code(),
        Some(0),
        "init template must pass verify; stdout={}, stderr={}",
        String::from_utf8_lossy(&verify_out.stdout),
        String::from_utf8_lossy(&verify_out.stderr)
    );

    // 2. Stdout -> stdin pipe roundtrip
    let init_stdout = Command::new(custos_bin())
        .arg("init")
        .output()
        .expect("run custos init");
    assert_eq!(init_stdout.status.code(), Some(0));

    let mut verify_child = Command::new(custos_bin())
        .args(["verify", "--ir", "-", "--format", "json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn custos verify");
    verify_child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(&init_stdout.stdout)
        .unwrap();
    let pipe_out = verify_child.wait_with_output().expect("wait verify");
    assert_eq!(pipe_out.status.code(), Some(0));
}

#[test]
fn human_format_renders_pass_and_fail_summaries() {
    let pass_out = Command::new(custos_bin())
        .args([
            "verify",
            "--ir",
            fixture_path("valid.json").to_str().unwrap(),
            "--format",
            "human",
        ])
        .output()
        .expect("run custos verify valid");
    assert_eq!(pass_out.status.code(), Some(0));
    let pass_str = String::from_utf8_lossy(&pass_out.stdout);
    assert!(pass_str.contains("PASS"));

    let fail_out = Command::new(custos_bin())
        .args([
            "verify",
            "--ir",
            fixture_path("conditional_conflict.json").to_str().unwrap(),
            "--format",
            "human",
        ])
        .output()
        .expect("run custos verify conditional_conflict");
    assert_eq!(fail_out.status.code(), Some(1));
    let fail_str = String::from_utf8_lossy(&fail_out.stdout);
    assert!(fail_str.contains("FAIL"));
    assert!(fail_str.contains("REQ-01"));
    assert!(fail_str.contains("REQ-06"));
}
