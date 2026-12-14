# SpeCustos (`custos`) v0.1.0 実装仕様書

## 1. プロジェクト概要とスコープ

**SpeCustos**（Specification + Custos: Latin for Guardian / Gatekeeper）は、AI実装着手前の「後の先」で仕様の論理的欠陥を数理的に潰す、ヘッドレスCLI形式検証ゲートキーパーである。

### v0.1.0 の責務（Lv1 コアのみ）

* `Verification IR`（JSON）を読み込み、静的スキーマ・型バリデーションを行う。

* SMTソルバ（Z3）を用い、時間軸を持たない静的論理世界で以下4観点を検証する。

  1. **整合性（前提矛盾 / 条件付き矛盾 ＋ Unsat Core抽出）**

  2. **網羅性（どのルールにも該当しない入力の検知）**

  3. **決定性（同一入力で複数出力を許す曖昧さの検知）**

  4. **到達可能性（環境前提のもとで絶対に発動しないルールの検知）**

* 人間向け整形レポートおよび機械可読JSONレポートを出力し、規約通りの終了コードを返す。

### Non-Goals（v0.1.0 で実装しないもの）

* ReqPipeline連携・Overlay JSON・SHA-256ハッシュ照合（v0.2.0）

* 5±1入力の箱名寄せLint・Mermaid出力・テストベクタ生成（v0.3.0）

* 契約スケルトン生成・検収ゲート `gate`（v0.4.0）

* 時相論理・状態遷移（FSM）・TUI

## 2. 技術スタック・Cargoワークスペース構成

* **言語:** Rust（Edition 2024, MSRV 1.85+）

* **バイナリ名:** `custos`

* **アーキテクチャ原則:** Z3依存は `custos-verify` クレートのみに完全隔離する。

```
SpeCustos/
├── Cargo.toml                  # Workspace root
└── crates/
    ├── custos-ir/              # [Z3非依存] IR定義・JSON Schema・静的型/参照バリデータ
    ├── custos-verify/          # [Z3依存]   Z3ソルバ連携・4観点検証エンジン
    └── custos-cli/             # [バイナリ] CLI引数・出力整形・終了コード制御

```

### 主要クレート

* `z3`（v0.20系以上、`default-features = false`）

* `clap`（`derive`）

* `serde`, `serde_json`, `schemars`

* `thiserror`, `miette`（`fancy`）

* `insta`（dev-dependency: スナップショットテスト用）

### Z3 Feature 切替設計

`custos-verify` および `custos-cli` で以下3モードを切り替える。

* `default = []`: システム導入済みZ3（`libz3-dev` / `z3`）を動的リンク（ローカル開発用）

* `z3-gh-release = ["z3/gh-release"]`: プリコンパイル済み静的ライブラリ取得（CI・リリース用）

* `z3-vendored = ["z3/vendored"]`: 同梱ソースからCMake静的ビルド（オフライン・単一バイナリ用）

## 3. CLI仕様

### サブコマンド

1. `custos verify --ir <PATH> [--format human|json] [--timeout-ms <U64>] [--max-conflicts <USIZE>]`

   * デフォルト: `--format human`, `--timeout-ms 5000`, `--max-conflicts 5`

   * 検証結果を標準出力へ出力する。

2. `custos schema`

   * `schemars` で生成した `VerificationIr` のJSON Schemaを標準出力へ出力する。

3. `custos init [--out <PATH>]`

   * 動作確認可能な最小の `spec.ir.json` テンプレートを出力する（`--out` 省略時は標準出力）。

### 終了コード規約

* `0`: 全検証パス（または `schema` / `init` 成功）

* `1`: Lv1 仕様違反を1件以上検知（`report.passed == false`）

* `10`: I/Oエラー、JSONパースエラー、IR静的バリデーションエラー、Z3タイムアウト（`Unknown`）

## 4. Verification IR スキーマと静的バリデーション（`custos-ir`）

### JSON 構造

```
{
  "schema_version": "0.1.0",
  "symbols": {
    "order_amount": { "role": "input", "type": "int", "min": 0, "max": 1000000 },
    "member_rank": { "role": "input", "type": "enum", "values": ["Guest", "Regular", "Gold"] },
    "discount_rate": { "role": "output", "type": "int", "min": 0, "max": 50 }
  },
  "assumptions": [
    {
      "id": "ASM-01",
      "expr": {
        "op": "implies",
        "left": { "op": "eq", "left": { "op": "var", "name": "order_amount" }, "right": { "op": "int_lit", "value": 0 } },
        "right": { "op": "neq", "left": { "op": "var", "name": "member_rank" }, "right": { "op": "enum_lit", "value": "Gold" } }
      }
    }
  ],
  "rules": [
    {
      "id": "REQ-01",
      "target": "discount_rate",
      "when": {
        "op": "and",
        "args": [
          { "op": "eq", "left": { "op": "var", "name": "member_rank" }, "right": { "op": "enum_lit", "value": "Gold" } },
          { "op": "gte", "left": { "op": "var", "name": "order_amount" }, "right": { "op": "int_lit", "value": 10000 } }
        ]
      },
      "then": {
        "op": "eq",
        "left": { "op": "var", "name": "discount_rate" },
        "right": { "op": "int_lit", "value": 20 }
      }
    }
  ]
}

```

### 型と式AST（v0.1.0 固定範囲）

* **SymbolRole:** `input`, `derived`, `output`

* **SymbolType:**

  * `bool`

  * `int`（`min: Option<i64>`, `max: Option<i64>`）

  * `enum`（`values: Vec<String>`, 1要素以上、重複不可）

* **Expr (`#[serde(tag = "op", rename_all = "snake_case")]`):**

  * リテラル・参照: `var`, `bool_lit`, `int_lit`, `enum_lit`

  * 論理演算: `not`, `and`, `or`, `implies`

  * 比較演算: `eq`, `neq`, `lt`, `lte`, `gt`, `gte`

  * 線形算術（任意）: `add`, `sub`（乗除算はv0.1.0対象外）

### 静的バリデーション規約（Z3投入前に必ず実行し、違反時は終了コード10）

1. `schema_version` が `"0.1.0"` であること。

2. `assumptions[].id` と `rules[].id` がそれぞれ一意かつ空文字でないこと。

3. すべての `var` が `symbols` に定義済みであること。

4. `int` の `min`・`max` が両方指定されている場合、`min <= max` であること。

5. `enum` の `values` が空でなく、重複がないこと。`enum_lit` が比較対象シンボルの `values` に含まれること。

6. `rules[].target` が `symbols` に存在し、`role` が `output` または `derived` であること。

7. 型整合性: 論理演算子は `bool`、大小比較は `int`、等価比較は同型同士のみ許可。

8. 依存関係:

   * `assumptions` 内では `input` シンボルのみ参照可。

   * `rules[].when` で自身の `target` を参照する自己ループを禁止（`derived` 間の循環依存も禁止）。

   * `rules[].then` は `target` シンボルを含むブール式であること。

## 5. 形式検証エンジン仕様（`custos-verify`）

### エンコーディング方針

* `Enum` 型は Z3 の `Int`（値域 $0 \le v < \text{values.len()}$）としてエンコードし、モデル復元時に文字列バリアントへ戻す。

* `assert_and_track` のトラッカーシンボル名は `__trk_0` 等の安全な内部識別子を使い、`HashMap` で元の `ASM-ID` / `REQ-ID` / 値域ラベルへ逆引きする。

* モデル復元時は `model.eval(&ast, true)`（model completion有効）を使用し、未指定変数も値域内の具体値で埋める。

* `push`/`pop` は RAII ガード等で確実にペア実行し、早期リターン時のリークを防ぐ。

### 検証ステップと数理定式化

入力変数を $X$、出力・派生変数を $Y$、値域制約を $D_X(X), D_Y(Y)$、環境前提を $A(X)$、各ルールを $R_i(X, Y) \equiv \text{when}_i \implies \text{then}_i$ とする。

1. **1A. 環境前提の無矛盾チェック（専用ソルバ + `assert_and_track`）**

   * $D_X(X) \land A(X)$ を判定。

   * `Unsat` なら `assumption_conflict` に Unsat Core のID一覧を格納し、以降の検証をスキップして即座に `passed = false` で返す。

2. **1B & 1C. ルール間の条件付き矛盾検知（非インクリメンタル専用ソルバ + トラッカーソルバ）**

   * **1B:** 独立ソルバで $D_X(X) \land A(X) \land \forall Y.\; (D_Y(Y) \implies \neg \bigwedge_i R_i(X, Y))$ を判定。

   * **1C:** `Sat` なら入力モデル $X^*$ を復元し、別ソルバ（$D_Y(Y)$ と各 $R_i$ を `assert_and_track` 済み）で `push` → $X = X^*$ を固定 → `check`（必ず `Unsat`）→ `get_unsat_core` で衝突ID集合を抽出 → `pop`。

   * 衝突したルール組の `when` の連言の否定を1Bソルバへブロッキング節として追加し、最大 `max_conflicts` 件まで別原因の矛盾を列挙する。

3. **2. 網羅性チェック（ベースソルバ** $D_X \land D_Y \land A$ **上でターゲットごとに `push`/`pop`）**

   * `output` / `derived` の各ターゲット $t$ に対し、$t$ 以外のルール $R_r$ は肯定投入、$t$ を対象とする全ルールの $\neg \text{when}_r$ を投入して判定。

   * `Sat` なら「どのルールも発動しない入力例 $X^*$」を `gaps` に追加（対象ルールが0件の場合も同様に検知される）。

4. **3. 決定性チェック（2-Copy 専用ソルバ上でターゲットごとに `push`/`pop`）**

   * $Y$ のみ $Y^{(1)}, Y^{(2)}$ の2系統を複製し、$D_X(X) \land A(X)$ と両系統の $D_Y(Y^{(k)}) \land \bigwedge_i R_i(X, Y^{(k)})$ を投入。

   * ターゲット $t$ ごとに `push` → $y_t^{(1)} \neq y_t^{(2)}$ → `check` → `pop`。

   * `Sat` なら入力 $X^*$ と異なる2つの出力候補 `candidate_a`, `candidate_b` を `ambiguities` に追加。

5. **4. 到達可能性チェック（ベースソルバ上でルールごとに `push`/`pop`）**

   * 各ルール $r_i$ について `push` → $\text{when}_i$ のみ投入（必要なら上流 `derived` ルールを含める）→ `check` → `pop`。

   * `Unsat` なら `unreachable_rules` に `r_i.id` を追加。

## 6. 出力レポートフォーマット

### JSON 出力（`--format json`）

```
{
  "passed": false,
  "assumption_conflict": null,
  "conflicts": [
    {
      "trigger_inputs": { "member_rank": "Gold", "order_amount": 15000 },
      "unsat_core_ids": ["REQ-01", "REQ-02"]
    }
  ],
  "gaps": [
    {
      "target": "discount_rate",
      "inputs": { "member_rank": "Regular", "order_amount": 5000 }
    }
  ],
  "ambiguities": [
    {
      "target": "discount_rate",
      "inputs": { "member_rank": "Guest", "order_amount": 1000 },
      "candidate_a": 0,
      "candidate_b": 10
    }
  ],
  "unreachable_rules": ["REQ-99"]
}

```

### Human 出力（`--format human`）

* 冒頭にサマリ（`PASS` / `FAIL` と各カテゴリの件数）を表示。

* 各違反ごとに「該当 `REQ-ID` / `target`」「反例となる入力の具体値（キー=値）」「矛盾理由または出力候補 A vs B」を視覚的に分かりやすく整形表示する。

## 7. 完了条件（Definition of Done）

以下すべてが `cargo test` でパスすること。

1. **単体テスト（`custos-ir`）:** 静的バリデーション規約（未定義シンボル、型不一致、不正Enum値、範囲逆転、自己ループ）がすべてエラーになること。

2. **結合テスト（`custos-verify` / 料金・割引計算フィクスチャ6種）:**

   * `valid.json`: 全4観点パス（`passed == true`）

   * `assumption_conflict.json`: `assumption_conflict` が該当 `ASM-ID` を返す

   * `conditional_conflict.json`: 特定条件でのみ衝突する2ルールを検知し、`unsat_core_ids` が正確に2件を特定し、`trigger_inputs` が両ルールの条件を満たす

   * `gap.json`: どのルールにも該当しない入力レンジを `gaps` で具体値提示する

   * `ambiguity.json`: 出力を一意に絞らないルール（例: `discount_rate >= 10`）に対し、`candidate_a != candidate_b` を提示する

   * `unreachable.json`: 前提条件と矛盾して発動不能なルールIDを `unreachable_rules` に列挙する

3. **CLIテスト（`custos-cli`）:**

   * `custos verify` が正常時 `0`、仕様違反時 `1`、不正JSON時 `10` を返すこと。

   * `custos schema` が妥当なJSON Schemaを出力すること。

   * `custos init` の出力をそのまま `custos verify` へ通して終了コード `0` になること。