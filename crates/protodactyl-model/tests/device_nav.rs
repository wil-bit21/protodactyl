use protodactyl_model::{Cutout, DeviceProfile, NavStyle, Platform, builtin_devices};
use serde_json::json;

fn profile(nav_bar: f64) -> DeviceProfile {
    serde_json::from_value(json!({
        "id": "acme", "width": 400, "height": 800, "density": 2, "platform": "android",
        "navBar": nav_bar
    }))
    .unwrap()
}

#[test]
fn builtin_profiles_have_the_spec_table_values() {
    let expected = [
        ("iphone-15", Cutout::Island, NavStyle::Gesture),
        ("iphone-se", Cutout::None, NavStyle::None),
        ("pixel-8", Cutout::PunchHole, NavStyle::Gesture),
        ("galaxy-s24", Cutout::PunchHole, NavStyle::Gesture),
        ("small-android", Cutout::None, NavStyle::Buttons),
        ("tablet-android", Cutout::None, NavStyle::Buttons),
        ("web-mobile", Cutout::None, NavStyle::None),
        ("web-desktop", Cutout::None, NavStyle::None),
    ];
    let devices = builtin_devices();
    assert_eq!(devices.len(), expected.len());
    for (id, cutout, nav) in expected {
        let device = devices.iter().find(|d| d.id == id).unwrap();
        assert_eq!(device.effective_cutout(), cutout, "{id}");
        assert_eq!(device.effective_nav_style(), nav, "{id}");
        assert_eq!(device.cutout, Some(cutout), "{id}");
        assert_eq!(device.nav_style, Some(nav), "{id}");
    }
}

#[test]
fn absent_cutout_is_none_and_nav_style_follows_the_nav_bar() {
    assert_eq!(profile(0.0).effective_cutout(), Cutout::None);
    assert_eq!(profile(0.0).effective_nav_style(), NavStyle::None);
    assert_eq!(profile(1.0).effective_nav_style(), NavStyle::Gesture);
    assert_eq!(profile(24.0).effective_nav_style(), NavStyle::Gesture);
    assert_eq!(profile(39.0).effective_nav_style(), NavStyle::Gesture);
    assert_eq!(profile(40.0).effective_nav_style(), NavStyle::Buttons);
    assert_eq!(profile(48.0).effective_nav_style(), NavStyle::Buttons);
}

#[test]
fn explicit_values_win_over_the_defaults() {
    let device: DeviceProfile = serde_json::from_value(json!({
        "id": "acme", "width": 400, "height": 800, "density": 2, "platform": "ios",
        "navBar": 48, "cutout": "notch", "navStyle": "gesture"
    }))
    .unwrap();
    assert_eq!(device.platform, Platform::Ios);
    assert_eq!(device.effective_cutout(), Cutout::Notch);
    assert_eq!(device.effective_nav_style(), NavStyle::Gesture);
}

#[test]
fn profiles_without_the_new_keys_serialise_as_before() {
    let device = profile(24.0);
    let value = serde_json::to_value(&device).unwrap();
    assert!(value.get("cutout").is_none());
    assert!(value.get("navStyle").is_none());
    let with: DeviceProfile = serde_json::from_value(json!({
        "id": "acme", "width": 400, "height": 800, "density": 2, "platform": "android",
        "cutout": "punch-hole", "navStyle": "buttons"
    }))
    .unwrap();
    let value = serde_json::to_value(&with).unwrap();
    assert_eq!(value["cutout"], "punch-hole");
    assert_eq!(value["navStyle"], "buttons");
}

#[test]
fn a_wrong_cutout_or_nav_style_names_the_values() {
    let error = serde_json::from_value::<DeviceProfile>(json!({
        "id": "acme", "width": 400, "height": 800, "density": 2, "platform": "android",
        "cutout": "dynamic-island"
    }))
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("punch-hole") && error.contains("island"),
        "{error}"
    );
    let error = serde_json::from_value::<DeviceProfile>(json!({
        "id": "acme", "width": 400, "height": 800, "density": 2, "platform": "android",
        "navStyle": "3-button"
    }))
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("gesture") && error.contains("buttons"),
        "{error}"
    );
}
