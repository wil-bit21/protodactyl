use std::path::PathBuf;

use protodactyl_context::{
    ContextBundle, ExportTarget, StateEntry, StyleEntry, build_context, to_markdown,
};
use protodactyl_model::{DiskAssets, Node, Project, ScreenRef};
use serde_json::json;

fn design_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic/design")
}

fn load_basic() -> Project {
    Project::load(&design_dir().join("..")).unwrap()
}

fn assets() -> DiskAssets {
    DiskAssets::new(design_dir())
}

fn sref(value: &str) -> ScreenRef {
    ScreenRef::parse(value).unwrap()
}

fn login() -> ContextBundle {
    build_context(
        &load_basic(),
        &sref("login"),
        ExportTarget::Flutter,
        None,
        &assets(),
    )
    .unwrap()
}

#[test]
fn login_markdown_matches_golden() {
    assert_eq!(
        to_markdown(&login()).as_bytes(),
        include_bytes!("expected/basic/context-login-flutter.md")
    );
}

#[test]
fn empty_sections_say_none() {
    let mut project = load_basic();
    project.flows.links.clear();
    let bundle = build_context(
        &project,
        &sref("home"),
        ExportTarget::Flutter,
        None,
        &assets(),
    )
    .unwrap();
    assert!(bundle.flows.incoming.is_empty());
    assert!(bundle.flows.outgoing.is_empty());
    assert!(bundle.states.is_empty());
    assert!(bundle.annotations.is_empty());

    let markdown = to_markdown(&bundle);
    assert!(markdown.contains("## Flows\n\nnone\n"));
    assert!(markdown.contains("## States\n\nnone\n"));
    assert!(markdown.ends_with('\n'));

    let mut bundle = bundle;
    bundle.components.clear();
    bundle.annotations.clear();
    bundle.tokens.clear();
    let markdown = to_markdown(&bundle);
    assert!(markdown.contains("## Components\n\nnone\n"));
    assert!(markdown.contains("## Annotations\n\nnone\n"));
    assert!(markdown.contains("## Tokens\n\nnone\n"));
}

fn style(value: serde_json::Value, token: Option<&str>) -> StyleEntry {
    StyleEntry {
        value,
        token: token.map(str::to_string),
    }
}

fn title_line(bundle: &ContextBundle) -> String {
    to_markdown(bundle)
        .lines()
        .find(|line| line.starts_with("  `title`"))
        .unwrap()
        .to_string()
}

#[test]
fn stroke_radius_opacity_and_effects_parts() {
    let mut bundle = login();
    let title = bundle
        .tree
        .children
        .iter_mut()
        .find(|node| node.id == "title")
        .unwrap();
    title.style.insert(
        "stroke".to_string(),
        style(
            json!({"color": "#112233", "width": 2, "align": "outside", "dash": [4, 2]}),
            None,
        ),
    );
    title
        .style
        .insert("radius".to_string(), style(json!([1, 2, 3, 4]), None));
    title
        .style
        .insert("opacity".to_string(), style(json!(0.5), None));
    title.style.insert(
        "effects".to_string(),
        style(
            json!([
                {"kind": "dropShadow", "x": 0, "y": 2, "blur": 4, "spread": 0, "color": "#000000"},
                {"kind": "layerBlur", "radius": 3}
            ]),
            None,
        ),
    );
    assert_eq!(
        title_line(&bundle),
        "  `title`  text role=heading  hug(364)×hug(32)  fill #0F172A (color.on-surface → AppColors.onSurface)  stroke 2 #112233 outside dash 4,2  radius 1,2,3,4  opacity 0.5  effects 2 (drop-shadow, layer-blur)  text \"Welcome back\" (type.headline → AppTypography.headline)  text-align left  [tag]"
    );
}

#[test]
fn stroke_and_radius_tokens_and_single_effect() {
    let mut bundle = login();
    let title = bundle
        .tree
        .children
        .iter_mut()
        .find(|node| node.id == "title")
        .unwrap();
    title.style.insert(
        "stroke".to_string(),
        style(
            json!({"color": "#2563EB", "width": 1, "align": "inside", "dash": []}),
            Some("color.primary"),
        ),
    );
    title
        .style
        .insert("radius".to_string(), style(json!(12), Some("radius.md")));
    title.style.insert(
        "effects".to_string(),
        style(
            json!([{"kind": "dropShadow", "x": 0, "y": 2, "blur": 4, "spread": 0, "color": "#000000"}]),
            None,
        ),
    );
    let line = title_line(&bundle);
    assert!(line.contains(
        "  stroke 1 #2563EB inside (color.primary → AppColors.primary)  radius 12 (radius.md → AppRadius.md)  effects 1 (drop-shadow)  text "
    ));
    assert!(!line.contains("opacity"));
}

#[test]
fn typography_cell_is_compact() {
    let markdown = to_markdown(&login());
    assert!(markdown.contains("| `type.headline` | Inter 24/700/32 | Inter 24/700/32 |"));
    assert!(!markdown.contains("fontFamily"));
}

#[test]
fn multi_line_text_is_flattened_and_backticks_replaced() {
    let mut bundle = login();
    bundle.header.notes = Some("first\nsecond\r\nthird".to_string());
    bundle.header.states = vec!["we`ird".to_string()];
    bundle.annotations[0].text = "line one\nline two".to_string();
    bundle.states = vec![StateEntry {
        name: "multi\nline".to_string(),
        changes: Vec::new(),
    }];
    let markdown = to_markdown(&bundle);
    assert!(markdown.contains("- Notes: first second third\n"));
    assert!(markdown.contains("- States: `we'ird`\n"));
    assert!(markdown.contains("- `submit`: line one line two\n"));
    assert!(markdown.contains("### multi line\n"));
}

fn login_with(children: Vec<serde_json::Value>) -> ContextBundle {
    let mut project = load_basic();
    let root = &mut project.screens.get_mut("login").unwrap().root;
    for child in children {
        root.children
            .push(serde_json::from_value::<Node>(child).unwrap());
    }
    build_context(
        &project,
        &sref("login"),
        ExportTarget::Flutter,
        None,
        &assets(),
    )
    .unwrap()
}

fn line_of(markdown: &str, id: &str) -> String {
    markdown
        .lines()
        .find(|line| line.trim_start().starts_with(&format!("`{id}`")))
        .unwrap_or_else(|| {
            panic!(
                "no line for {id}
{markdown}"
            )
        })
        .to_string()
}

#[test]
fn extra_node_facts_are_printed() {
    let bundle = login_with(vec![
        json!({
            "id": "note1", "type": "text", "text": "Hi", "align": "center",
            "notes": "check\nthis",
            "style": {"fontFamily": "Inter", "fontSize": 20, "fontWeight": 500, "lineHeight": 28}
        }),
        json!({"id": "star", "type": "icon", "src": "icons/star.svg"}),
        json!({
            "id": "hero", "type": "frame", "clip": true,
            "fill": {"type": "image", "src": "images/hero.png", "fit": "contain"}
        }),
        json!({
            "id": "canvas", "type": "frame", "layout": {"mode": "none"},
            "children": [
                {"id": "dot", "type": "frame", "position": {"x": 10, "y": 20},
                 "size": {"w": 8, "h": 8}}
            ]
        }),
    ]);
    let markdown = to_markdown(&bundle);
    let note = line_of(&markdown, "note1");
    assert!(
        note.contains("text \"Hi\" Inter 20/500/28  text-align center"),
        "{note}"
    );
    assert!(note.ends_with("  — note: check this"), "{note}");
    assert!(line_of(&markdown, "star").contains("  src icons/star.svg"));
    let hero = line_of(&markdown, "hero");
    assert!(
        hero.contains("fill image images/hero.png contain"),
        "{hero}"
    );
    assert!(hero.contains("  clip"), "{hero}");
    let canvas = line_of(&markdown, "canvas");
    assert!(
        canvas.contains("layout none gap 0 pad 0,0,0,0 align start justify start"),
        "{canvas}"
    );
    assert!(
        line_of(&markdown, "dot").contains("  at 10,20"),
        "{markdown}"
    );
    assert!(!line_of(&markdown, "canvas").contains("  at "));
}

#[test]
fn backticks_in_text_cannot_close_the_layout_fence() {
    let bundle = login_with(vec![
        json!({"id": "code", "type": "text", "text": "use ```x``` here"}),
    ]);
    let markdown = to_markdown(&bundle);
    assert!(
        markdown.contains(
            "## Layout

````
`root`"
        ),
        "{markdown}"
    );
    assert!(
        markdown.contains(
            "
````

## Components"
        ),
        "{markdown}"
    );
    assert!(markdown.contains("use ```x``` here"));
    let plain = to_markdown(&login());
    assert!(plain.contains(
        "## Layout

```
`root`"
    ));
}

#[test]
fn access_note_is_printed_under_the_tokens_table_per_target() {
    let expected = [
        (
            ExportTarget::Flutter,
            "final colors = Theme.of(context).extension<AppColors>()!;",
        ),
        (ExportTarget::Compose, "LocalAppColors.current"),
        (ExportTarget::Rn, "const colors = useColors();"),
        (ExportTarget::Web, "var(--color-primary)"),
    ];
    for (target, needle) in expected {
        let bundle = build_context(&load_basic(), &sref("login"), target, None, &assets()).unwrap();
        assert!(
            bundle.access.contains(needle),
            "{target:?}: {}",
            bundle.access
        );
        let markdown = to_markdown(&bundle);
        let table_end = markdown
            .find(
                "

Access: ",
            )
            .unwrap_or_else(|| panic!("{markdown}"));
        assert!(markdown[..table_end].ends_with("` |"), "{target:?}");
        assert!(markdown[table_end..].contains(needle));
    }
}

fn add_brand_mode(value: &mut serde_json::Value) {
    if let serde_json::Value::Object(map) = value {
        if let Some(light) = map.get("light").cloned() {
            map.insert("brand".to_string(), light);
        }
        for child in map.values_mut() {
            add_brand_mode(child);
        }
    }
}

#[test]
fn rn_access_note_asks_for_the_mode_with_custom_modes() {
    let mut project = load_basic();
    let mut doc = project.tokens.to_json();
    doc["$modes"] = json!(["light", "dark", "brand"]);
    add_brand_mode(&mut doc);
    project.tokens = protodactyl_model::Tokens::from_json(&doc).unwrap();
    let custom =
        build_context(&project, &sref("login"), ExportTarget::Rn, None, &assets()).unwrap();
    assert!(
        custom.access.contains("useColors(mode)"),
        "{}",
        custom.access
    );
    let standard = build_context(
        &load_basic(),
        &sref("login"),
        ExportTarget::Rn,
        None,
        &assets(),
    )
    .unwrap();
    assert!(
        standard.access.contains("useColors();"),
        "{}",
        standard.access
    );
}
