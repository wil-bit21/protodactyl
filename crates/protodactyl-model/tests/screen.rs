use protodactyl_model::{ErrorCode, Node, Screen, from_json_bytes, to_canonical_bytes};
use serde_json::json;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/../../fixtures/basic/design/screens/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn login_fixture_round_trips_byte_identical() {
    let bytes = fixture("login.json");
    let s: Screen = from_json_bytes(&bytes, "screens/login.json").unwrap();
    assert_eq!(
        s.root.find("submit").unwrap().component.as_deref(),
        Some("button")
    );
    assert_eq!(to_canonical_bytes(&s), bytes);
}

#[test]
fn home_fixture_round_trips_byte_identical() {
    let bytes = fixture("home.json");
    let s: Screen = from_json_bytes(&bytes, "screens/home.json").unwrap();
    assert_eq!(
        s.root.find("greeting").unwrap().text.as_deref(),
        Some("Hi, Sam")
    );
    assert_eq!(to_canonical_bytes(&s), bytes);
}

#[test]
fn bom_and_crlf_load_the_same() {
    let lf = fixture("login.json");
    let mut crlf = vec![0xEF, 0xBB, 0xBF];
    crlf.extend(
        String::from_utf8(lf.clone())
            .unwrap()
            .replace('\n', "\r\n")
            .into_bytes(),
    );
    let a: Screen = from_json_bytes(&lf, "a").unwrap();
    let b: Screen = from_json_bytes(&crlf, "b").unwrap();
    assert_eq!(to_canonical_bytes(&a), to_canonical_bytes(&b));
}

#[test]
fn unknown_node_field_is_rejected_by_name() {
    let e = from_json_bytes::<Node>(br#"{"id":"a","type":"frame","layot":{}}"#, "x").unwrap_err();
    assert_eq!(e.code, ErrorCode::ParseError);
    assert!(e.message.contains("layot"));
    assert!(e.message.starts_with("x: "));
    assert!(e.message.contains("line 1 column"));
}

#[test]
fn canonical_order_and_unicode() {
    let n: Node = serde_json::from_value(
        json!({"children":[],"text":"こんにちは 👋","type":"text","id":"t"}),
    )
    .unwrap();
    let out = String::from_utf8(to_canonical_bytes(&n)).unwrap();
    assert!(out.starts_with("{\n  \"id\": \"t\",\n  \"type\": \"text\""));
    assert!(out.contains("こんにちは 👋"));
    assert!(!out.contains("children"));
    assert!(out.ends_with("}\n"));
}

#[test]
fn absolute_position() {
    let n: Node = serde_json::from_value(
        json!({"id":"badge","type":"frame","position":{"x":4,"y":4,"absolute":true}}),
    )
    .unwrap();
    assert!(n.position.unwrap().absolute);
}

#[test]
fn whole_numbers_have_no_fraction_and_false_absolute_is_omitted() {
    let n: Node = serde_json::from_value(json!({
        "id":"a","type":"rect","opacity":1.0,
        "position":{"x":4.0,"y":2.5},
        "stroke":{"color":"#000000","width":2.0,"dash":[4.0,2.5]},
        "effects":[{"type":"drop-shadow","x":0,"y":2,"blur":4.0,"spread":0,"color":"#00000040"}],
        "compare":{"colorDeltaE":3.0}
    }))
    .unwrap();
    let out = String::from_utf8(to_canonical_bytes(&n)).unwrap();
    assert!(out.contains("\"opacity\": 1,"));
    assert!(out.contains("\"x\": 4,"));
    assert!(out.contains("\"y\": 2.5"));
    assert!(!out.contains("absolute"));
    assert!(out.contains("\"width\": 2"));
    assert!(!out.contains("2.0"));
    assert!(!out.contains("4.0"));
    assert!(!out.contains("3.0"));
}

#[test]
fn find_walk_and_parent_include_the_node_itself() {
    let mut n: Node = serde_json::from_value(json!({
        "id":"root","type":"frame","children":[
            {"id":"a","type":"frame","children":[{"id":"b","type":"text"}]},
            {"id":"c","type":"text"}
        ]
    }))
    .unwrap();
    assert_eq!(n.find("root").unwrap().id.as_str(), "root");
    assert_eq!(n.find("b").unwrap().id.as_str(), "b");
    assert!(n.find("zz").is_none());
    let order: Vec<&str> = n.walk().map(|x| x.id.as_str()).collect();
    assert_eq!(order, ["root", "a", "b", "c"]);
    n.find_mut("b").unwrap().text = Some("hi".into());
    assert_eq!(n.find("b").unwrap().text.as_deref(), Some("hi"));
    assert_eq!(n.find_parent_mut("b").unwrap().id.as_str(), "a");
    assert_eq!(n.find_parent_mut("a").unwrap().id.as_str(), "root");
    assert!(n.find_parent_mut("root").is_none());
}

#[test]
fn free_form_whole_floats_are_normalized() {
    let s: Screen = serde_json::from_value(json!({
        "schema":"protodactyl/1","id":"s",
        "root":{"id":"root","type":"instance","props":{"w":2.0,"nested":{"b":1.0,"a":[3.0,0.5]},"sorted":{"b":1,"a":2}},"variant":{"v":4.0}},
        "states":{"x":{"overrides":[{"target":"root","set":{"opacity":1.0,"gap":1.5}}]}}
    }))
    .unwrap();
    let out = String::from_utf8(to_canonical_bytes(&s)).unwrap();
    assert!(out.contains("\"opacity\": 1\n"));
    assert!(out.contains("\"w\": 2\n"));
    assert!(out.contains("\"v\": 4"));
    assert!(out.contains("\"gap\": 1.5"));
    assert!(out.contains("\"b\": 1\n"));
    assert!(!out.contains(".0"));
    let sorted = out.find("\"sorted\"").unwrap();
    assert!(out[sorted..].find("\"a\": 2").unwrap() < out[sorted..].find("\"b\": 1").unwrap());
    let token_like = json!({"$value": 8.0, "$extensions": {"k": [2.0]}});
    let out = String::from_utf8(to_canonical_bytes(&token_like)).unwrap();
    assert!(out.contains("\"$value\": 8\n"));
    assert!(out.contains("2\n"));
    assert!(!out.contains(".0"));
}

#[test]
fn text_align_serializes_as_align() {
    let n: Node = serde_json::from_value(json!({"id":"t","type":"text","align":"center"})).unwrap();
    assert!(n.text_align.is_some());
    let out = String::from_utf8(to_canonical_bytes(&n)).unwrap();
    assert!(out.contains("\"align\": \"center\""));
    assert!(!out.contains("textAlign"));
}

#[test]
fn node_survives_value_round_trip() {
    let n: Node = serde_json::from_value(json!({
        "id":"n","type":"frame",
        "layout":{"mode":"row","gap":8,"padding":[1,2,3,4]},
        "radius":["{radius.md}",2,3,4.5],
        "style":{"fontFamily":"Inter","fontSize":16,"fontWeight":600,"lineHeight":24,"letterSpacing":0.5},
        "effects":[{"type":"drop-shadow","x":0,"y":2,"blur":4,"spread":0,"color":"#00000040"},{"type":"layer-blur","radius":3}],
        "fill":{"type":"linear","angle":90,"stops":[{"at":0,"color":"#FF0000"},{"at":1,"color":"{color.primary}"}]},
        "stroke":{"color":"#000000","width":2,"align":"outside","dash":[4,2.5]},
        "constraints":{"h":"left-right","v":"top"},
        "position":{"x":4,"y":4,"absolute":true}
    }))
    .unwrap();
    let back: Node = serde_json::from_value(serde_json::to_value(&n).unwrap()).unwrap();
    assert_eq!(back, n);
}

fn collect_screen_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_screen_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "json")
            && path
                .parent()
                .and_then(|parent| parent.file_name())
                .is_some_and(|name| name == "screens")
            && path.components().any(|part| part.as_os_str() == "design")
        {
            out.push(path);
        }
    }
}

#[test]
fn existing_overrides_round_trip_bytes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    collect_screen_files(&root.join("fixtures"), &mut files);
    collect_screen_files(&root.join("examples"), &mut files);
    assert!(files.len() > 10, "found {} screens", files.len());
    let mut with_overrides = 0;
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let screen: Screen = from_json_bytes(&bytes, &path.display().to_string()).unwrap();
        if screen.states.values().any(|s| !s.overrides.is_empty()) {
            with_overrides += 1;
        }
        let written = to_canonical_bytes(&screen);
        let before: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let after: serde_json::Value = serde_json::from_slice(&written).unwrap();
        assert_eq!(
            before.get("states"),
            after.get("states"),
            "{} changes its states",
            path.display()
        );
        let again: Screen = from_json_bytes(&written, "again").unwrap();
        assert_eq!(to_canonical_bytes(&again), written);
        let lf: Vec<u8> = String::from_utf8(bytes.clone())
            .unwrap()
            .replace("\r\n", "\n")
            .into_bytes();
        let text = path.to_string_lossy().replace('\\', "/");
        let hand_formatted = [
            "/large-project/",
            "/flows-demo/design/screens/home.json",
            "/flows-demo/design/screens/sheet.json",
            "/render/design/screens/m10-scroll.json",
        ];
        if before["states"].as_object().is_some_and(|s| !s.is_empty())
            && !hand_formatted.iter().any(|part| text.contains(part))
        {
            assert_eq!(written, lf, "{} does not round-trip", path.display());
        }
    }
    assert!(with_overrides > 0);
}

#[test]
fn structural_override_serialises_op_target_index_node_set_and_never_writes_set_op() {
    let bytes = br#"{
  "schema": "protodactyl/1",
  "id": "feed",
  "root": {
    "id": "root",
    "type": "frame"
  },
  "states": {
    "loading": {
      "overrides": [
        {
          "target": "root",
          "set": {
            "visible": true
          }
        },
        {
          "op": "add",
          "target": "root",
          "index": 0,
          "node": {
            "id": "skeleton",
            "type": "rect"
          }
        },
        {
          "op": "remove",
          "target": "skeleton"
        },
        {
          "op": "replace",
          "target": "root",
          "node": {
            "id": "root",
            "type": "frame"
          }
        }
      ]
    }
  }
}
"#
    .to_vec();
    let screen: Screen = from_json_bytes(&bytes, "feed.json").unwrap();
    let overrides = &screen.states["loading"].overrides;
    assert_eq!(overrides[0].op, protodactyl_model::OverrideOp::Set);
    assert_eq!(overrides[1].op, protodactyl_model::OverrideOp::Add);
    assert_eq!(overrides[1].index, Some(0));
    assert_eq!(overrides[2].op, protodactyl_model::OverrideOp::Remove);
    assert_eq!(overrides[3].op, protodactyl_model::OverrideOp::Replace);
    assert_eq!(to_canonical_bytes(&screen), bytes);
    let written = String::from_utf8(to_canonical_bytes(&screen)).unwrap();
    assert!(!written.contains("\"op\": \"set\""));
}

#[test]
fn unknown_override_op_lists_the_choices() {
    let error = from_json_bytes::<Screen>(
        br#"{"schema":"protodactyl/1","id":"a","root":{"id":"root","type":"frame"},"states":{"s":{"overrides":[{"op":"delete","target":"root"}]}}}"#,
        "a.json",
    )
    .unwrap_err();
    for choice in ["set", "add", "remove", "replace"] {
        assert!(error.message.contains(choice), "{}", error.message);
    }
    assert!(error.message.contains("delete"));
}

#[test]
fn spec_structural_example_is_stable_under_canonical_rewrite() {
    let source = json!({
        "schema": "protodactyl/1",
        "id": "feed",
        "root": {
            "id": "root", "type": "frame",
            "children": [
                {"id": "feed", "type": "frame", "children": [
                    {"id": "list", "type": "frame"},
                    {"id": "promo-banner", "type": "rect"},
                    {"id": "hero", "type": "rect"}
                ]}
            ]
        },
        "states": {
            "loading": {
                "statusBar": "dark-content",
                "overrides": [
                    { "target": "list", "set": { "visible": false } },
                    { "op": "add", "target": "feed", "index": 0, "node": { "id": "skeleton", "type": "frame", "size": { "w": "fill", "h": 160 }, "fill": "{color.surface-container}", "radius": 16 } },
                    { "op": "remove", "target": "promo-banner" },
                    { "op": "replace", "target": "hero", "node": { "id": "hero", "type": "image", "src": "placeholder:hero", "size": { "w": "fill", "h": 240 } } }
                ]
            }
        }
    });
    let first: Screen = serde_json::from_value(source).unwrap();
    let bytes = to_canonical_bytes(&first);
    let second: Screen = from_json_bytes(&bytes, "feed.json").unwrap();
    assert_eq!(first, second);
    assert_eq!(to_canonical_bytes(&second), bytes);
    let text = String::from_utf8(bytes).unwrap();
    let add = text.find("\"op\": \"add\"").unwrap();
    let target = text[add..].find("\"target\"").unwrap();
    let index = text[add..].find("\"index\"").unwrap();
    let node = text[add..].find("\"node\"").unwrap();
    assert!(target < index && index < node);
    assert_eq!(text.matches("\"op\"").count(), 3);
}
