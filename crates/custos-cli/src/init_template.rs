/// Minimal valid Verification IR v0.1.0 template emitted by `custos init`.
///
/// Designed to pass `custos verify` with exit code 0 out of the box.
pub const INIT_TEMPLATE: &str = r#"{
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
    },
    {
      "id": "REQ-02",
      "target": "discount_rate",
      "when": {
        "op": "and",
        "args": [
          { "op": "eq", "left": { "op": "var", "name": "member_rank" }, "right": { "op": "enum_lit", "value": "Gold" } },
          { "op": "lt", "left": { "op": "var", "name": "order_amount" }, "right": { "op": "int_lit", "value": 10000 } }
        ]
      },
      "then": {
        "op": "eq",
        "left": { "op": "var", "name": "discount_rate" },
        "right": { "op": "int_lit", "value": 10 }
      }
    },
    {
      "id": "REQ-03",
      "target": "discount_rate",
      "when": {
        "op": "eq",
        "left": { "op": "var", "name": "member_rank" },
        "right": { "op": "enum_lit", "value": "Regular" }
      },
      "then": {
        "op": "eq",
        "left": { "op": "var", "name": "discount_rate" },
        "right": { "op": "int_lit", "value": 5 }
      }
    },
    {
      "id": "REQ-04",
      "target": "discount_rate",
      "when": {
        "op": "eq",
        "left": { "op": "var", "name": "member_rank" },
        "right": { "op": "enum_lit", "value": "Guest" }
      },
      "then": {
        "op": "eq",
        "left": { "op": "var", "name": "discount_rate" },
        "right": { "op": "int_lit", "value": 0 }
      }
    }
  ]
}
"#;
