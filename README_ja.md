# SpeCustos (`custos`)

[English](README.md)

**SpeCustos**（Specification + Custos：ラテン語で「守護者・門番」）は、**Z3 SMT ソルバ**を用いて仕様の論理的欠陥を実装着手前に数理的に検知する、決定論的ヘッドレス CLI 形式検証ゲートキーパーです。

人間・AI を問わず実装に入る前の「後の先」で `Verification IR`（JSON）を静的検証し、矛盾・漏れ・曖昧さ・到達不能ルールを反例の具体値とともに報告します。

---

## 主な機能（v0.1.0 — Lv1 静的論理検証）

1. **静的スキーマ・型バリデーション（`custos-ir`）**
   - Z3 投入前に `schema_version`、ID の一意性、シンボル定義、整数範囲（`min <= max`）、Enum 値域、式 AST の型整合性、`assumptions` の `input` 限定、自己ループ、循環依存を検査します。
2. **整合性チェック ＋ 最小 Unsat Core 抽出**
   - **前提矛盾（1A）:** 環境前提同士（および入力値域）の矛盾を検知し、最小原因となる `ASM-ID` 集合を返します。
   - **条件付きルール矛盾（1B/1C）:** 全称量化（$\forall Y$）を用いて「どの妥当な出力も全ルールを同時に満たせない入力例」を検知し、最小衝突 `REQ-ID` 集合を抽出、ブロッキング節により別原因の矛盾を列挙します。
3. **網羅性チェック（抜け漏れ検知）**
   - `output` / `derived` ターゲットごとに、どのルールも発動しない入力の具体例を提示します。
4. **決定性チェック（2-Copy 曖昧さ検知）**
   - 出力変数を 2 系統複製し、同一入力に対して異なる 2 つの出力候補（`candidate_a != candidate_b`）を許す曖昧な仕様を検知します。
5. **到達可能性チェック**
   - 値域・環境前提・上流 `derived` ルールのもとで絶対に発動しないルール ID を列挙します。

---

## 動作要件とビルド方法

- **Rust:** Edition 2024（`z3` v0.25 利用のため MSRV 1.88+）
- **Z3:** 用途に応じて 3 つのビルドモードを選択できます。`default`（システム `libz3`）には **Z3 4.13.3+** が必要です。Ubuntu 24.04 LTS など 4.13.3 未満の環境では `--features z3-gh-release` を使用してください。

| モード | コマンド | 用途 |
| :--- | :--- | :--- |
| システム `libz3`（デフォルト） | `cargo build -p custos-cli` | システム導入済み `libz3`（Z3 4.13.3+）による高速なローカル開発 |
| プリコンパイル済み静的ライブラリ | `cargo build -p custos-cli --features z3-gh-release` | CI / リリースビルド、または Z3 4.13.3 未満の環境（Ubuntu 24.04 LTS 等） |
| 同梱ソース CMake 静的ビルド | `cargo build -p custos-cli --features z3-vendored` | オフライン・単一バイナリ生成 |

`custos` コマンドを `PATH` へインストールする場合：

```bash
cargo install --path crates/custos-cli
# システム Z3 4.13.3+ がない環境（Ubuntu 24.04 LTS 等）の場合:
cargo install --path crates/custos-cli --features z3-gh-release
```

---

## クイックスタート

最小の有効な仕様テンプレートを生成し、そのまま検証できます。

```bash
# テンプレートをファイル出力して検証
custos init --out spec.ir.json
custos verify --ir spec.ir.json

# 標準入力経由でのパイプ検証
custos init | custos verify --ir -

# 機械可読 JSON レポート出力
custos verify --ir spec.ir.json --format json

# Verification IR の JSON Schema を出力
custos schema
```

### 実行例: 条件付きルール矛盾の検知（`FAIL`）

リポジトリ同梱のフィクスチャ [`conditional_conflict.json`](crates/custos-verify/tests/fixtures/conditional_conflict.json) を検証すると、衝突するルール集合と反例入力の具体値が出力されます（終了コード `1`）：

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

## CLI リファレンス

### サブコマンド

- `custos verify --ir <PATH> [--format human|json] [--timeout-ms 5000] [--max-conflicts 5]`
  - `--ir -` を指定すると標準入力から IR JSON を読み込みます。
- `custos schema`
  - `schemars` で生成した `VerificationIr` の JSON Schema を標準出力へ出力します。
- `custos init [--out <PATH>]`
  - 動作確認可能な最小 `spec.ir.json` テンプレートを出力します（`--out` 省略時は標準出力）。

### 終了コード

| コード | 意味 |
| :--- | :--- |
| `0` | 全検証パス（または `schema` / `init` 成功） |
| `1` | Lv1 仕様違反を 1 件以上検知（`passed == false`） |
| `10` | I/O エラー、JSON パースエラー、IR 静的バリデーションエラー、Z3 タイムアウト（`Unknown`）— `stderr` のみへ出力 |

---

## ワークスペース構成

Z3 依存は `custos-verify` クレートのみに完全隔離されています。

```text
SpeCustos/
├── Cargo.toml
└── crates/
    ├── custos-ir/       # [Z3非依存] IR定義・JSON Schema・静的バリデータ
    ├── custos-verify/   # [Z3依存]   SMTエンコード・4観点検証エンジン
    └── custos-cli/      # [バイナリ] `custos` CLI・human/json 整形・終了コード制御
```

詳細な仕様および数理定式化は [docs/specustos_v0_1_0.md](docs/specustos_v0_1_0.md) を参照してください。

---

## ライセンス

以下のいずれかのライセンスの下でデュアルライセンスされています。

- [MIT License](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)
