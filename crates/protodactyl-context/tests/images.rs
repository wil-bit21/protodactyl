use std::path::PathBuf;

use protodactyl_context::{ContextBundle, ExportTarget, build_context, to_markdown};
use protodactyl_model::{DiskAssets, Project, ScreenRef};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render")
}

fn bundle(target: ExportTarget) -> ContextBundle {
    let project = Project::load(&root()).unwrap();
    let assets = DiskAssets::new(root().join("design"));
    build_context(
        &project,
        &ScreenRef::parse("m10-images").unwrap(),
        target,
        None,
        &assets,
    )
    .unwrap()
}

#[test]
fn placeholders_say_what_to_use_instead() {
    let markdown = to_markdown(&bundle(ExportTarget::Web));
    assert!(
        markdown.contains(
            "image placeholder \"Smash Burger\" (photo): use a real image of this subject; size and radius matter"
        ),
        "{markdown}"
    );
    assert!(
        markdown.contains("image placeholder \"pizza\" (photo)"),
        "{markdown}"
    );
    assert!(
        markdown.contains("image placeholder \"Sam Lee\" (avatar)"),
        "{markdown}"
    );
    assert!(
        markdown.contains("image placeholder \"hero\" (photo)"),
        "{markdown}"
    );
    assert!(!markdown.contains("src placeholder:"), "{markdown}");
    let hero = markdown
        .lines()
        .find(|l| l.contains("`hero`  image"))
        .unwrap();
    assert!(hero.contains("fit contain"), "{hero}");
    let photo = markdown.lines().find(|l| l.contains("`photo`")).unwrap();
    assert!(
        photo.contains("fit contain") && photo.contains("src images/photo.png"),
        "{photo}"
    );
}

#[test]
fn text_decoration_is_in_the_text_style_line() {
    let markdown = to_markdown(&bundle(ExportTarget::Web));
    let was = markdown.lines().find(|l| l.contains("`was`")).unwrap();
    assert!(
        was.contains("text \"$12.00\"") && was.contains("line-through"),
        "{was}"
    );
    let all = markdown.lines().find(|l| l.contains("`all`")).unwrap();
    assert!(all.contains("underline"), "{all}");
    let now = markdown.lines().find(|l| l.contains("`now`")).unwrap();
    assert!(
        !now.contains("underline") && !now.contains("line-through"),
        "{now}"
    );
}

#[test]
fn every_target_names_its_own_fit_and_clip_api() {
    let words = [
        (
            ExportTarget::Web,
            [
                "`object-fit: cover`",
                "`object-fit: contain`",
                "border-radius",
            ],
        ),
        (
            ExportTarget::Rn,
            [
                "`resizeMode=\"cover\"`",
                "`resizeMode=\"contain\"`",
                "borderRadius",
            ],
        ),
        (
            ExportTarget::Flutter,
            ["`BoxFit.cover`", "`BoxFit.contain`", "ClipRRect"],
        ),
        (
            ExportTarget::Compose,
            [
                "`ContentScale.Crop`",
                "`ContentScale.Fit`",
                "RoundedCornerShape",
            ],
        ),
    ];
    for (target, expected) in words {
        let markdown = to_markdown(&bundle(target));
        assert!(markdown.contains("## Images"), "{target:?}");
        for word in expected {
            assert!(markdown.contains(word), "{target:?}: {word}\n{markdown}");
        }
    }
}

fn find<'a>(value: &'a serde_json::Value, id: &str) -> Option<&'a serde_json::Value> {
    if value["id"] == id {
        return Some(value);
    }
    value["children"]
        .as_array()?
        .iter()
        .find_map(|child| find(child, id))
}

#[test]
fn json_carries_fit_decoration_and_the_placeholder_fill() {
    let json = serde_json::to_value(bundle(ExportTarget::Web)).unwrap();
    let tree = &json["tree"];
    let hero = find(tree, "hero").unwrap();
    assert_eq!(hero["style"]["fit"]["value"], "contain");
    assert_eq!(hero["style"]["fill"]["value"]["kind"], "placeholder");
    assert_eq!(hero["style"]["fill"]["value"]["seed"], "hero");
    let burger = find(tree, "burger").unwrap();
    assert_eq!(burger["style"]["fill"]["value"]["label"], "Smash Burger");
    assert!(burger["style"].get("fit").is_none());
    assert_eq!(
        find(tree, "was").unwrap()["style"]["textDecoration"]["value"],
        "line-through"
    );
    assert!(
        find(tree, "now").unwrap()["style"]
            .get("textDecoration")
            .is_none()
    );
}

#[test]
fn screens_without_placeholders_have_no_images_section() {
    let project = Project::load(&root()).unwrap();
    let assets = DiskAssets::new(root().join("design"));
    let bundle = build_context(
        &project,
        &ScreenRef::parse("m10-icons").unwrap(),
        ExportTarget::Web,
        None,
        &assets,
    )
    .unwrap();
    assert!(!to_markdown(&bundle).contains("## Images"));
}
