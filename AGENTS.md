# AGENTS.md — SpeCustos (`custos`)

## 1. Project Identity & Scope
- **Project:** SpeCustos (CLI binary name: `custos`)
- **Role:** Deterministic static specification verifier ("後の先" gatekeeper) using SMT solving (Z3).
- **Source of Truth:** `docs/specustos_v0_1_0.md` is the authoritative specification for v0.1.0.
- **Strict Scope Control:** Implement **only** v0.1.0 (Lv1 static logical verification). Do **not** implement Non-Goals (ReqPipeline overlay, Lv2 box/emit/gate, FSM/temporal logic, TUI, non-linear arithmetic).

## 2. Architecture & Dependency Guardrails
1. **Workspace Layout:**
   - `crates/custos-ir` — IR types, JSON Schema (`schemars`), static validator. **MUST NOT depend on `z3`.**
   - `crates/custos-verify` — Z3 solver integration and 4 verification checks. **ONLY crate allowed to depend on `z3`.**
   - `crates/custos-cli` — `custos` binary (`clap`), human/json formatters, exit code mapping. **MUST NOT depend on `z3` directly.**
2. **Z3 Build Features:**
   - `default = []` links against system Z3 (`libz3`) for fast local iteration.
   - Forward `z3-gh-release = ["z3/gh-release"]` and `z3-vendored = ["z3/vendored"]` from `custos-cli` to `custos-verify`.
   - Before compiling `custos-verify`, check if system `libz3` is available. If missing, report to the user before falling back to `z3-gh-release` or `z3-vendored`.
3. **Solver Engineering Rules:**
   - Never use raw `REQ-ID` / `ASM-ID` strings directly as Z3 tracker names in `assert_and_track`; assign safe internal names (`__trk_0`, etc.) and resolve back via `HashMap` to avoid SMT-LIB quoting issues.
   - Keep Stage 1B (`∀Y` conditional conflict finder) on a dedicated **non-incremental** solver (no `push`/`pop` on the finder solver).
   - Wrap `push`/`pop` in an RAII scope guard (or handle `pop` errors cleanly according to the resolved `z3` crate version) so early returns never leave unbalanced stacks.
   - Use `model.eval(&ast, true)` (model completion enabled) when extracting concrete counterexamples.
   - Avoid `.unwrap()` / `.expect()` on fallible user inputs or solver `Unknown` results in production code; return typed errors (`thiserror`) and map them to exit code `10`.

## 3. Verification & Quality Gates
Run all of the following before marking any phase complete:
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`

### Anti-Cheating Rules
- Never weaken test assertions, skip failing fixtures, or hardcode fixture-specific logic to make tests pass.
- All 6 integration fixtures (`valid`, `assumption_conflict`, `conditional_conflict`, `gap`, `ambiguity`, `unreachable`) must execute real Z3 queries and verify concrete counterexample semantics.
- Keep `custos init` output valid so `custos init | custos verify` (or temp file roundtrip) passes with exit code `0`.

## 4. Communication & Change Discipline
- Work in small, verifiable phases; run tests after each crate before proceeding to the next.
- If `docs/specustos_v0_1_0.md` has an ambiguity or a `z3` crate API version discrepancy, state the concrete issue and proposed resolution explicitly instead of guessing silently.
