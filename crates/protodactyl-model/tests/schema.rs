use protodactyl_model::schema::{FileKind, field_names_at, schema_for};

#[test]
fn every_kind_has_a_schema() {
    for k in ["manifest", "tokens", "screen", "component", "flows"] {
        let s = schema_for(k.parse().unwrap());
        assert!(s.get("$schema").is_some(), "{k}");
    }
}

#[test]
fn node_schema_is_closed() {
    let s = schema_for(FileKind::Screen).to_string();
    assert!(s.contains("\"additionalProperties\":false"));
}

#[test]
fn field_names_follow_nested_paths() {
    let root = field_names_at(FileKind::Screen, &["root"]);
    assert!(root.contains(&"layout".to_string()) && root.contains(&"children".to_string()));
    let layout = field_names_at(FileKind::Screen, &["root", "layout"]);
    assert!(layout.contains(&"gap".to_string()));
    let child = field_names_at(FileKind::Screen, &["root", "children", "layout"]);
    assert_eq!(child, layout);
}

#[test]
fn unknown_kind_is_rejected() {
    assert!("nope".parse::<FileKind>().is_err());
}

#[test]
fn node_uses_serde_names() {
    let root = field_names_at(FileKind::Screen, &["root"]);
    assert!(root.contains(&"align".to_string()));
    assert!(!root.contains(&"textAlign".to_string()));
    assert!(root.contains(&"maxLines".to_string()));
    let size = field_names_at(FileKind::Screen, &["root", "size"]);
    assert!(size.contains(&"minW".to_string()));
}

#[test]
fn union_types_merge_branch_properties() {
    let fill = field_names_at(FileKind::Screen, &["root", "fill"]);
    assert!(fill.contains(&"stops".to_string()) && fill.contains(&"src".to_string()));
}

#[test]
fn tokens_schema_describes_modes_and_leaves() {
    let s = schema_for(FileKind::Tokens);
    assert_eq!(s["properties"]["$modes"]["type"], "array");
    let text = s.to_string();
    assert!(text.contains("$type") && text.contains("$value"));
}

#[test]
fn imported_fields_round_trip_and_in_schema() {
    let root = field_names_at(FileKind::Screen, &["root"]);
    assert!(root.contains(&"imported".to_string()));
    assert!(root.contains(&"idSource".to_string()));
    let node: protodactyl_model::Node = serde_json::from_value(serde_json::json!({
        "id": "a", "type": "frame", "imported": "sampled", "idSource": "generated"
    }))
    .unwrap();
    assert_eq!(
        node.imported,
        Some(protodactyl_model::ImportedMark::Sampled)
    );
    assert_eq!(node.id_source, Some(protodactyl_model::IdSource::Generated));
    let back = serde_json::to_value(&node).unwrap();
    assert_eq!(back["imported"], "sampled");
    assert_eq!(back["idSource"], "generated");
    let plain: protodactyl_model::Node =
        serde_json::from_value(serde_json::json!({"id": "a", "type": "frame"})).unwrap();
    let plain = serde_json::to_value(&plain).unwrap();
    assert!(plain.get("imported").is_none() && plain.get("idSource").is_none());
}

#[test]
fn rn_params_round_trip_and_count_for_emptiness() {
    let config: protodactyl_model::RnCaptureConfig = serde_json::from_value(serde_json::json!({
        "params": {"/user/[id]": {"id": "42"}}
    }))
    .unwrap();
    assert!(!config.is_empty());
    assert_eq!(config.params["/user/[id]"]["id"], "42");
    let back = serde_json::to_value(&config).unwrap();
    assert_eq!(back["params"]["/user/[id]"]["id"], "42");
    assert!(protodactyl_model::RnCaptureConfig::default().is_empty());
}
