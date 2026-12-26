use protodactyl_model::{
    Component, FlowLink, Flows, Manifest, Tokens, builtin_devices, from_json_bytes,
    to_canonical_bytes,
};
use serde::de::DeserializeOwned;
use serde_json::json;

fn read(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/../../fixtures/basic/design/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn load<T: DeserializeOwned>(name: &str) -> T {
    from_json_bytes(&read(name), name).unwrap()
}

fn assert_canonical(name: &str) {
    let bytes = read(name);
    let canonical = if name == "tokens.json" {
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        to_canonical_bytes(&Tokens::from_json(&value).unwrap().to_json())
    } else if name == "protodactyl.json" {
        to_canonical_bytes(&load::<Manifest>(name))
    } else if name == "flows.json" {
        to_canonical_bytes(&load::<Flows>(name))
    } else {
        to_canonical_bytes(&load::<Component>(name))
    };
    assert_eq!(
        String::from_utf8(canonical).unwrap(),
        String::from_utf8(bytes).unwrap(),
        "{name} is not canonical"
    );
}

#[test]
fn button_component_parses_with_variants() {
    let c: Component = load("components/button.json");
    assert_eq!(
        c.variants["kind"],
        vec![json!("primary"), json!("secondary"), json!("ghost")]
    );
    assert_eq!(c.variant_rules.len(), 2);
}

#[test]
fn flows_parse_and_reject_unknown_trigger() {
    let f: Flows = load("flows.json");
    assert_eq!(f.links[0].from.to_string(), "login/submit");
    assert!(
        serde_json::from_value::<FlowLink>(json!({"from":"a/b","on":"hover","action":"back"}))
            .is_err()
    );
}

#[test]
fn manifest_defaults_tolerances() {
    let m: Manifest = serde_json::from_value(
        json!({"schema":"protodactyl/1","name":"X","defaultDevice":"pixel-8"}),
    )
    .unwrap();
    assert_eq!(m.tolerances.position, 2.0);
    assert_eq!(m.tolerances.pixel_threshold, 0.1);
    assert!(m.targets.is_empty());
}

#[test]
fn builtin_devices_pinned() {
    let d = builtin_devices();
    assert_eq!(d.len(), 8);
    let p = d.iter().find(|d| d.id == "pixel-8").unwrap();
    assert_eq!((p.width, p.height, p.density), (412.0, 915.0, 2.625));
    let i = d.iter().find(|d| d.id == "iphone-15").unwrap();
    assert_eq!(i.safe_area, [59.0, 0.0, 34.0, 0.0]);
    assert_eq!(i.frame_radius, Some(55.0));
    let se = d.iter().find(|d| d.id == "iphone-se").unwrap();
    assert_eq!(
        (se.status_bar, se.nav_bar, se.frame_radius),
        (20.0, 0.0, None)
    );
}

#[test]
fn project_device_overrides_lookup_order() {
    let m: Manifest = load("protodactyl.json");
    assert_eq!(m.device("acme-tablet").unwrap().width, 800.0);
    assert_eq!(m.device("pixel-8").unwrap().width, 412.0);
    assert!(m.device("nokia").is_none());
}

#[test]
fn every_fixture_file_is_canonical() {
    for f in [
        "protodactyl.json",
        "tokens.json",
        "flows.json",
        "components/button.json",
        "components/text-field.json",
    ] {
        assert_canonical(f);
    }
}

#[test]
fn partial_tolerances_fall_back_to_defaults() {
    let m: Manifest = serde_json::from_value(json!({
        "schema": "protodactyl/1",
        "name": "X",
        "defaultDevice": "pixel-8",
        "tolerances": {"position": 3}
    }))
    .unwrap();
    assert_eq!(m.tolerances.position, 3.0);
    assert_eq!(m.tolerances.size, 2.0);
}
