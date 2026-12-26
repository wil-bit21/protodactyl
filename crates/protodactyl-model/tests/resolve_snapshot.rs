mod common;

use protodactyl_model::{Project, ScreenRef, resolve_screen};
use serde_json::{Value, json};

const SNAPSHOT: &str = include_str!("snapshots/flows_demo_resolved.json");
const IMAGES: &str = include_str!("snapshots/render_images_resolved.json");

#[test]
fn screens_without_photos_resolve_exactly_as_before_photos_existed() {
    let dir = common::copy_fixture("flows-demo");
    let project = Project::load(dir.path()).unwrap();
    let expected: Vec<Value> = serde_json::from_str(SNAPSHOT).unwrap();
    let addresses = ["login", "login@error", "login@loading", "home", "home@busy"];
    assert_eq!(expected.len(), addresses.len());
    for (address, expected) in addresses.iter().zip(&expected) {
        let resolved =
            resolve_screen(&project, &ScreenRef::parse(address).unwrap(), None, None).unwrap();
        let actual = json!({ "screen": address, "root": resolved.root });
        assert_eq!(&actual, expected, "{address} resolves differently");
    }
}

#[test]
fn image_nodes_image_fills_and_placeholders_resolve_exactly_as_before_photos_existed() {
    let dir = common::copy_fixture("render");
    let project = Project::load(dir.path()).unwrap();
    let expected: Vec<Value> = serde_json::from_str(IMAGES).unwrap();
    let addresses = ["m10-images", "effects-cases"];
    assert_eq!(expected.len(), addresses.len());
    for (address, expected) in addresses.iter().zip(&expected) {
        let resolved =
            resolve_screen(&project, &ScreenRef::parse(address).unwrap(), None, None).unwrap();
        let actual = json!({ "screen": address, "root": resolved.root });
        assert_eq!(&actual, expected, "{address} resolves differently");
    }
}
