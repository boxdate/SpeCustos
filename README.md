# SpeCustos (`custos`)

[日本語](README_ja.md)

**SpeCustos** (*Specification + Custos*, Latin for *Guardian / Gatekeeper*) is a deterministic, headless CLI formal specification verifier powered by the **Z3 SMT solver**.

It mathematically detects logical defects in structured specifications (`Verification IR` JSON) *before* implementation begins — acting as a formal gatekeeper for both human and AI-assisted engineering workflows.

---

## Features (v0.1.0 — Lv1 Static Verification)

1. **Static Schema & Type Validation (`custos-ir`)**
   - Validates `schema_version`, ID uniqueness, symbol definitions, integer bounds (`min <= max`), enum domains, expression types, assumption input isolation, self-loops, and circular dependencies before invoking Z3.
2. **Consistency & Minimal Unsat Core**
   - **Assumption Consistency:** Detects contradictory environmental assumptions and reports the minimal conflicting `ASM-ID` set.
   - **Conditional Rule Conflicts:** Uses universal quantification ($\forall Y$) to find concrete triggering inputs where no valid output satisfies all rules simultaneously, extracts the minimal conflicting `REQ-ID` core, and enumerates distinct conflict causes via blocking clauses.
3. **Completeness (Gap Detection)**
   - Finds concrete inputs where no rule fires for a declared `output` or `derived` target.
4. **Determinism (2-Copy Ambiguity Detection)**
   - Uses a 2-copy encoding to detect inputs that allow two distinct valid outputs (`candidate_a != candidate_b`).
5. **Reachability**
   - Identifies rules whose `when` conditions can never be satisfied under the declared domains, assumptions, and upstream `derived` rules.

---

## Prerequisites & Build

- **Rust:** Edition 2024 (MSRV 1.88+ due to `z3` v0.25)
- **Z3:** Choose one of the three build modes. The `default` mode (system `libz3`) requires **Z3 4.13.3+**; on environments shipping an older Z3 (such as Ubuntu 24.04 LTS), use `--features z3-gh-release`.

| Mode | Command | Use Case |
| :--- | :--- | :--- |
| System `libz3` (default) | `cargo build -p custos-cli` | Fast local development with system-installed `libz3` (Z3 4.13.3+) |
| Prebuilt GitHub Release | `cargo build -p custos-cli --features z3-gh-release` | CI / release builds or environments with Z3 < 4.13.3 (e.g., Ubuntu 24.04 LTS) |
| Vendored CMake build | `cargo build -p custos-cli --features z3-vendored` | Offline / self-contained static binary |

To install the `custos` binary onto your `PATH`:

```bash
cargo install --path crates/custos-cli
# Or on environments without system Z3 4.13.3+ (e.g., Ubuntu 24.04 LTS):
cargo install --path crates/custos-cli --features z3-gh-release
```

---

## Quickstart

Generate a minimal valid specification and verify it immediately:

```bash
# Generate a template to a file and verify it
custos init --out spec.ir.json
custos verify --ir spec.ir.json

# Or pipe directly via stdin
custos init | custos verify --ir -

# Emit machine-readable JSON report
custos verify --ir spec.ir.json --format json

# Export the Verification IR JSON Schema
custos schema
```

### Example: Detecting a Conditional Rule Conflict (`FAIL`)

Running `custos verify` against the bundled [`conditional_conflict.json`](crates/custos-verify/tests/fixtures/conditional_conflict.json) fixture detects a conflicting pair of rules and reports a concrete counterexample input (exits with code `1`):

```bash
custos verify --ir crates/custos-verify/tests/fixtures/conditional_conflict.json --format human
```

```text
SpeCustos Verification Result: FAIL
  Assumption conflicts : 0
  Rule conflicts       : 1
  Completeness gaps    : 0
  Ambiguities          : 0
  Unreachable rules    : 0

custos::lv1::rule_conflict

  × Conflicting rules [REQ-01, REQ-06] under inputs: member_rank=Gold, order_amount=15000
  help: No valid output satisfies all rules simultaneously for the counterexample input above.
```

---

## CLI Reference

### Subcommands

- `custos verify --ir <PATH> [--format human|json] [--timeout-ms 5000] [--max-conflicts 5]`
  - Pass `--ir -` to read IR JSON from `stdin`.
- `custos schema`
  - Prints the `schemars`-generated JSON Schema for `VerificationIr` to `stdout`.
- `custos init [--out <PATH>]`
  - Emits a minimal valid `spec.ir.json` template (`stdout` if `--out` is omitted).

### Exit Codes

| Code | Meaning |
| :--- | :--- |
| `0` | All verification checks passed (or `schema` / `init` succeeded) |
| `1` | One or more Lv1 specification violations detected (`passed == false`) |
| `10` | I/O error, JSON parse error, static IR validation error, or Z3 timeout (`Unknown`) — printed to `stderr` only |

---

## Workspace Architecture

Z3 dependencies are strictly isolated to `custos-verify`:

```text
SpeCustos/
├── Cargo.toml
└── crates/
    ├── custos-ir/       # [No Z3] IR types, JSON Schema, static validator
    ├── custos-verify/   # [Z3]    SMT encoding and 4-aspect verification engine
    └── custos-cli/      # [CLI]   `custos` binary, human/json formatters, exit codes
```

For full mathematical and IR details, see [docs/specustos_v0_1_0.md](docs/specustos_v0_1_0.md).

---

## License

Dual-licensed under either:

- [MIT License](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)

at your option.
