use std::collections::BTreeMap;

use protodactyl_model::{ErrorCode, Token, TokenValue, Tokens};
use serde_json::json;

const SPEC_TOKENS: &str = r##"{
  "$modes": ["light", "dark"],
  "color": {
    "primary": { "$type": "color", "$value": { "light": "#2563EB", "dark": "#60A5FA" } },
    "surface": { "$type": "color", "$value": { "light": "#FFFFFF", "dark": "#0B1220" } }
  },
  "space": {
    "sm": { "$type": "dimension", "$value": 8 },
    "md": { "$type": "dimension", "$value": 16 }
  },
  "radius": { "md": { "$type": "dimension", "$value": 12 } },
  "type": {
    "headline": { "$type": "typography", "$value": { "fontFamily": "Inter", "fontSize": 24, "fontWeight": 700, "lineHeight": 32 } },
    "body": { "$type": "typography", "$value": { "fontFamily": "Inter", "fontSize": 16, "fontWeight": 400, "lineHeight": 24 } }
  }
}"##;

#[test]
fn resolves_per_mode_and_default_mode() {
    let t = Tokens::from_json(&serde_json::from_str(SPEC_TOKENS).unwrap()).unwrap();
    assert_eq!(
        t.resolve("color.primary", Some("dark")).unwrap(),
        json!("#60A5FA")
    );
    assert_eq!(t.resolve("color.primary", None).unwrap(), json!("#2563EB"));
    assert_eq!(t.resolve("space.md", Some("dark")).unwrap(), json!(16));
}

#[test]
fn typography_is_not_mistaken_for_modes() {
    let t = Tokens::from_json(&serde_json::from_str(SPEC_TOKENS).unwrap()).unwrap();
    assert!(matches!(
        t.get("type.headline").unwrap().value,
        TokenValue::Single(_)
    ));
    assert_eq!(
        t.resolve("type.headline", None).unwrap()["fontSize"],
        json!(24)
    );
}

#[test]
fn aliases_resolve_and_cycles_fail() {
    let t = Tokens::from_json(&json!({
        "$modes": ["light"],
        "color": {
            "brand": { "$type": "color", "$value": "#112233" },
            "primary": { "$type": "color", "$value": "{color.brand}" },
            "a": { "$type": "color", "$value": "{color.b}" },
            "b": { "$type": "color", "$value": "{color.a}" }
        }
    }))
    .unwrap();
    assert_eq!(t.resolve("color.primary", None).unwrap(), json!("#112233"));
    let e = t.resolve("color.a", None).unwrap_err();
    assert_eq!(e.code, ErrorCode::InvalidValue);
    assert!(e.message.contains("cycle"));
}

#[test]
fn unknown_token_and_mode() {
    let t = Tokens::from_json(&serde_json::from_str(SPEC_TOKENS).unwrap()).unwrap();
    assert_eq!(
        t.resolve("color.nope", None).unwrap_err().code,
        ErrorCode::TokenNotFound
    );
    assert_eq!(
        t.resolve("color.primary", Some("sepia")).unwrap_err().code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn round_trips_to_sorted_json() {
    let v: serde_json::Value = serde_json::from_str(SPEC_TOKENS).unwrap();
    assert_eq!(Tokens::from_json(&v).unwrap().to_json(), v);
}

#[test]
fn to_json_writes_modes_first() {
    let v: serde_json::Value = serde_json::from_str(SPEC_TOKENS).unwrap();
    let out = Tokens::from_json(&v).unwrap().to_json();
    let keys: Vec<&String> = out.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["$modes", "color", "radius", "space", "type"]);
}

#[test]
fn set_mode_value_splits_single_value() {
    let mut t = Tokens::from_json(&serde_json::from_str(SPEC_TOKENS).unwrap()).unwrap();
    t.set_mode_value("space.md", "dark", json!(20)).unwrap();
    assert_eq!(t.resolve("space.md", Some("light")).unwrap(), json!(16));
    assert_eq!(t.resolve("space.md", Some("dark")).unwrap(), json!(20));
}

#[test]
fn set_get_remove_and_path_validation() {
    let mut t = Tokens::from_json(&serde_json::from_str(SPEC_TOKENS).unwrap()).unwrap();
    let token = t.get("space.sm").unwrap().clone();
    t.set("space.xs", token.clone()).unwrap();
    assert_eq!(t.resolve("space.xs", None).unwrap(), json!(8));
    assert_eq!(
        t.set("Space..xs", token).unwrap_err().code,
        ErrorCode::InvalidValue
    );
    assert!(t.remove("space.xs").is_some());
    assert!(t.get("space.xs").is_none());
    assert_eq!(
        t.set_mode_value("space.nope", "dark", json!(1))
            .unwrap_err()
            .code,
        ErrorCode::TokenNotFound
    );
    assert_eq!(
        t.set_mode_value("space.md", "sepia", json!(1))
            .unwrap_err()
            .code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn from_json_rejects_bad_input() {
    let bad = [
        json!([]),
        json!({ "color": { "x": { "$type": "color", "$value": "#fff" } } }),
        json!({ "$modes": ["light"], "color": { "x": { "$type": "bogus", "$value": 1 } } }),
        json!({ "$modes": ["light"], "color": { "x": { "$type": "color" } } }),
        json!({ "$modes": ["light"], "Bad Name": { "x": { "$type": "color", "$value": "#fff" } } }),
    ];
    for v in bad {
        assert_eq!(
            Tokens::from_json(&v).unwrap_err().code,
            ErrorCode::InvalidValue,
            "{v}"
        );
    }
}

#[test]
fn set_rejects_group_leaf_collisions() {
    let mut t = Tokens::from_json(&serde_json::from_str(SPEC_TOKENS).unwrap()).unwrap();
    let token = t.get("space.sm").unwrap().clone();
    assert_eq!(
        t.set("space.sm.x", token.clone()).unwrap_err().code,
        ErrorCode::InvalidValue
    );
    assert_eq!(
        t.set("space", token).unwrap_err().code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn set_rejects_values_that_would_change_shape_on_reload() {
    let mut t = Tokens::from_json(&serde_json::from_str(SPEC_TOKENS).unwrap()).unwrap();
    let kind = t.get("space.sm").unwrap().kind;
    let unknown_mode = Token {
        kind,
        value: TokenValue::PerMode(BTreeMap::from([("sepia".to_string(), json!(1))])),
    };
    assert_eq!(
        t.set("space.x", unknown_mode).unwrap_err().code,
        ErrorCode::InvalidValue
    );
    let mode_keyed_single = Token {
        kind,
        value: TokenValue::Single(json!({ "light": 1, "dark": 2 })),
    };
    assert_eq!(
        t.set("space.y", mode_keyed_single).unwrap_err().code,
        ErrorCode::InvalidValue
    );
    let subset = Token {
        kind,
        value: TokenValue::PerMode(BTreeMap::from([("dark".to_string(), json!(1))])),
    };
    t.set("space.z", subset).unwrap();
    assert!(t.entries().contains_key("space.z"));
}

#[test]
fn description_and_extensions_survive_a_round_trip() {
    let source = json!({
        "$modes": ["light"],
        "color": {
            "$description": "brand colors",
            "$extensions": {"org.example": {"owner": "design"}},
            "primary": {
                "$description": "main brand color",
                "$extensions": {"org.example": {"id": 7}},
                "$type": "color",
                "$value": "#2563EB"
            }
        }
    });
    let mut tokens = Tokens::from_json(&source).unwrap();
    assert_eq!(tokens.to_json(), source);
    tokens
        .set(
            "color.accent",
            Token {
                kind: protodactyl_model::TokenType::Color,
                value: TokenValue::Single(json!("#F97316")),
            },
        )
        .unwrap();
    let out = tokens.to_json();
    assert_eq!(out["color"]["$description"], "brand colors");
    assert_eq!(
        out["color"]["primary"]["$extensions"]["org.example"]["id"],
        7
    );
    tokens.remove("color.primary");
    assert!(tokens.to_json()["color"].get("primary").is_none());
    assert_eq!(tokens.to_json()["color"]["$description"], "brand colors");
}

#[test]
fn group_type_is_inherited_by_untyped_children() {
    let source = json!({
        "$modes": ["light"],
        "color": {
            "$type": "color",
            "primary": {"$value": "#2563EB"},
            "nested": {"deep": {"$value": "#000000"}}
        }
    });
    let tokens = Tokens::from_json(&source).unwrap();
    assert_eq!(
        tokens.get("color.primary").unwrap().kind,
        protodactyl_model::TokenType::Color
    );
    assert_eq!(
        tokens.get("color.nested.deep").unwrap().kind,
        protodactyl_model::TokenType::Color
    );
    assert!(tokens.get("color.$type").is_none());
}

use protodactyl_model::{ColorValue, TokenType, shadow_layers};

const ELEVATION_MD: &str = r##"{
  "$modes": ["light", "dark"],
  "elevation": {
    "md": { "$type": "shadow", "$value": {
      "light": [ { "color": "#0000001F", "offsetX": 0, "offsetY": 2, "blur": 8, "spread": 0 },
                 { "color": "#0000000F", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": 0 } ],
      "dark":  { "color": "#00000066", "offsetX": 0, "offsetY": 2, "blur": 10, "spread": 0 } } }
  }
}"##;

#[test]
fn shadow_token_reads_object_and_array() {
    let tokens = Tokens::from_json(&serde_json::from_str(ELEVATION_MD).unwrap()).unwrap();
    assert_eq!(tokens.get("elevation.md").unwrap().kind, TokenType::Shadow);
    let light = shadow_layers(&tokens.resolve("elevation.md", Some("light")).unwrap()).unwrap();
    assert_eq!(light.len(), 2);
    assert_eq!(light[0].offset_y, 2.0);
    assert_eq!(light[0].blur, 8.0);
    assert_eq!(light[1].offset_y, 1.0);
    assert!(!light[0].inset);
    let dark = shadow_layers(&tokens.resolve("elevation.md", Some("dark")).unwrap()).unwrap();
    assert_eq!(dark.len(), 1);
    assert_eq!(dark[0].blur, 10.0);
    assert!(matches!(dark[0].color, ColorValue::Hex(_)));
    let round_trip = tokens.to_json();
    assert_eq!(round_trip["elevation"]["md"]["$type"], json!("shadow"));
}

#[test]
fn shadow_token_rejects_string_lengths() {
    let error = shadow_layers(&json!({
        "color": "#00000033", "offsetX": "2px", "offsetY": 2, "blur": 8, "spread": 0
    }))
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.hint.unwrap().contains("numbers"));
    assert!(error.message.contains("offsetX"));
    assert!(error.message.contains("2px"));
}

#[test]
fn shadow_color_may_be_a_token_reference() {
    let layers = shadow_layers(&json!({
        "color": "{color.shadow}", "offsetX": 0, "offsetY": 1, "blur": 2
    }))
    .unwrap();
    assert!(matches!(layers[0].color, ColorValue::Token(_)));
    assert_eq!(layers[0].spread, 0.0);
}

#[test]
fn shadow_rejects_negative_blur_and_allows_negative_spread_and_offsets() {
    let error = shadow_layers(&json!({
        "color": "#000000", "offsetX": 0, "offsetY": 2, "blur": -1, "spread": 0
    }))
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.message.contains("blur"));
    let layers = shadow_layers(&json!([{
        "color": "#000000", "offsetX": -2, "offsetY": -3, "blur": 4, "spread": -4
    }]))
    .unwrap();
    assert_eq!(layers[0].spread, -4.0);
    assert_eq!(layers[0].offset_x, -2.0);
}

#[test]
fn shadow_x_and_y_are_named_offsetx_and_offsety() {
    let error = shadow_layers(&json!({
        "color": "#000000", "x": 0, "y": 2, "blur": 4, "spread": 0
    }))
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.message.contains("\"x\""));
    assert!(error.message.contains("offsetX"));
    assert!(error.hint.unwrap().contains("offsetY"));
}

#[test]
fn shadow_rejects_missing_fields_empty_arrays_and_non_objects() {
    assert!(
        shadow_layers(&json!({ "offsetX": 0, "offsetY": 2, "blur": 4 }))
            .unwrap_err()
            .message
            .contains("color")
    );
    assert!(
        shadow_layers(&json!({ "color": "#000000", "offsetY": 2, "blur": 4 }))
            .unwrap_err()
            .message
            .contains("offsetX")
    );
    assert!(shadow_layers(&json!([])).is_err());
    assert!(shadow_layers(&json!(4)).is_err());
    assert!(shadow_layers(&json!("#000000")).is_err());
}

#[test]
fn shadow_with_every_field_is_never_read_as_per_mode() {
    let tokens = Tokens::from_json(
        &serde_json::from_str(
            r##"{ "$modes": ["light", "dark"], "elevation": { "sm": { "$type": "shadow",
            "$value": { "color": "#000000", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": 0, "inset": true } } } }"##,
        )
        .unwrap(),
    )
    .unwrap();
    assert!(matches!(
        tokens.get("elevation.sm").unwrap().value,
        TokenValue::Single(_)
    ));
}

#[test]
fn modes_named_like_shadow_fields_are_rejected_when_a_shadow_token_exists() {
    let error = Tokens::from_json(
        &serde_json::from_str(
            r##"{ "$modes": ["color", "blur"], "elevation": { "sm": { "$type": "shadow",
            "$value": { "color": [], "blur": [] } } } }"##,
        )
        .unwrap(),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert!(error.message.contains("shadow field"));
    assert!(error.hint.unwrap().contains("rename the mode"));
    let fine = Tokens::from_json(
        &serde_json::from_str(r##"{ "$modes": ["color", "blur"], "space": { "sm": { "$type": "dimension", "$value": 4 } } }"##).unwrap(),
    );
    assert!(fine.is_ok());
}

#[test]
fn shadow_token_missing_a_mode_is_an_error() {
    let tokens = Tokens::from_json(
        &serde_json::from_str(
            r##"{ "$modes": ["light", "dark"], "elevation": { "sm": { "$type": "shadow",
            "$value": { "light": { "color": "#000000", "offsetX": 0, "offsetY": 1, "blur": 2 } } } } }"##,
        )
        .unwrap(),
    )
    .unwrap();
    assert!(tokens.resolve("elevation.sm", Some("light")).is_ok());
    let error = tokens.resolve("elevation.sm", Some("dark")).unwrap_err();
    assert!(error.message.contains("no value for mode"));
}

#[test]
fn resolve_shadow_resolves_color_tokens_per_mode() {
    let tokens = Tokens::from_json(
        &serde_json::from_str(
            r##"{ "$modes": ["light", "dark"],
            "color": { "shade": { "$type": "color", "$value": { "light": "#112233", "dark": "#445566" } } },
            "elevation": { "sm": { "$type": "shadow",
              "$value": { "color": "{color.shade}", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": -1 } } } }"##,
        )
        .unwrap(),
    )
    .unwrap();
    let light = tokens
        .resolve_shadow("elevation.sm", Some("light"))
        .unwrap();
    let dark = tokens.resolve_shadow("elevation.sm", Some("dark")).unwrap();
    assert_eq!(light[0].color.to_hex(), "#112233");
    assert_eq!(dark[0].color.to_hex(), "#445566");
    assert_eq!(light[0].spread, -1.0);
    let error = tokens.resolve_shadow("color.shade", None).unwrap_err();
    assert!(error.message.contains("not a shadow"));
}
