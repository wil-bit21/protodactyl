use std::path::PathBuf;

use protodactyl_context::{ContextBundle, ContextNode, ExportTarget, build_context, to_markdown};
use protodactyl_model::{DiskAssets, Project, ScreenRef};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render")
}

fn bundle(screen: &str, target: ExportTarget) -> ContextBundle {
    let project = Project::load(&root()).unwrap();
    let assets = DiskAssets::new(root().join("design"));
    build_context(
        &project,
        &ScreenRef::parse(screen).unwrap(),
        target,
        None,
        &assets,
    )
    .unwrap()
}

fn find<'a>(node: &'a ContextNode, id: &str) -> Option<&'a ContextNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

#[test]
fn bundled_icons_report_their_canonical_name_and_the_export_note() {
    let bundle = bundle("m10-icons", ExportTarget::Web);
    let alias = find(&bundle.tree, "alias").unwrap();
    assert_eq!(alias.icon.as_deref(), Some("lucide:house"));
    assert_eq!(
        alias.icon_note.as_deref(),
        Some("export with protodactyl icon show house --out <path>")
    );
    let prefixed = find(&bundle.tree, "prefixed").unwrap();
    assert_eq!(prefixed.icon.as_deref(), Some("lucide:bell"));
    let json = serde_json::to_value(&bundle).unwrap();
    let text = json.to_string();
    assert!(text.contains("\"icon\":\"lucide:house\""), "{text}");
    assert!(text.contains("\"iconNote\":\"export with protodactyl icon show house --out <path>\""));
}

#[test]
fn asset_icons_keep_their_output() {
    let bundle = bundle("effects-cases", ExportTarget::Web);
    let star = find(&bundle.tree, "star").unwrap();
    assert!(star.icon.is_none());
    assert!(star.icon_note.is_none());
    assert_eq!(star.src.as_deref(), Some("icons/star.svg"));
    let markdown = to_markdown(&bundle);
    assert!(markdown.contains("src icons/star.svg"));
    assert!(!markdown.contains("protodactyl icon show"));
    assert!(!markdown.contains("## Icons"));
}

#[test]
fn every_target_tells_the_agent_how_to_get_the_same_icon() {
    let words = [
        (ExportTarget::Web, "`<img>`"),
        (ExportTarget::Rn, "SVG support"),
        (ExportTarget::Flutter, "flutter:"),
        (ExportTarget::Compose, "vector drawable"),
    ];
    for (target, word) in words {
        let markdown = to_markdown(&bundle("m10-icons", target));
        assert!(markdown.contains("## Icons"), "{target:?}");
        assert!(
            markdown.contains("protodactyl icon show search --out <path>"),
            "{target:?}"
        );
        assert!(markdown.contains("lucide:house"), "{target:?}");
        assert!(markdown.contains(word), "{target:?}: {word}");
        assert!(!markdown.contains("src search"), "{target:?}");
    }
}
