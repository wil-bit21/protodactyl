use std::path::PathBuf;

use protodactyl_context::{ContextBundle, ExportTarget, build_context, to_markdown};
use protodactyl_model::{DiskAssets, Node, Project, ScreenRef, Token, TokenType, TokenValue};
use serde_json::json;

fn design_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic/design")
}

fn shadow(value: serde_json::Value) -> Token {
    Token {
        kind: TokenType::Shadow,
        value: TokenValue::Single(value),
    }
}

fn bundle(target: ExportTarget, inset: bool) -> ContextBundle {
    let mut project = Project::load(&design_dir().join("..")).unwrap();
    project
        .tokens
        .set(
            "elevation.md",
            shadow(json!([
                { "color": "#0000001F", "offsetX": 0, "offsetY": 2, "blur": 8, "spread": 0 },
                { "color": "#0000000F", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": 0 }
            ])),
        )
        .unwrap();
    if inset {
        project
            .tokens
            .set(
                "elevation.well",
                shadow(json!({
                    "color": "#00000033", "offsetX": 0, "offsetY": 1, "blur": 3, "spread": 0, "inset": true
                })),
            )
            .unwrap();
    }
    let effects = if inset {
        json!(["{elevation.md}", "{elevation.well}"])
    } else {
        json!(["{elevation.md}"])
    };
    let card: Node = serde_json::from_value(json!({
        "id": "promo", "type": "frame", "size": { "w": 100, "h": 60 }, "effects": effects
    }))
    .unwrap();
    project
        .screens
        .get_mut("home")
        .unwrap()
        .root
        .children
        .push(card);
    build_context(
        &project,
        &ScreenRef::parse("home").unwrap(),
        target,
        None,
        &DiskAssets::new(design_dir()),
    )
    .unwrap()
}

#[test]
fn the_card_line_names_the_shadow_token_and_its_exported_symbol() {
    for (target, export) in [
        (ExportTarget::Web, "var(--elevation-md)"),
        (ExportTarget::Flutter, "AppShadows.elevationMd"),
        (ExportTarget::Compose, "AppShadows.elevationMd"),
        (ExportTarget::Rn, "shadows.elevationMd"),
    ] {
        let markdown = to_markdown(&bundle(target, false));
        let line = markdown.lines().find(|l| l.contains("`promo`")).unwrap();
        assert!(
            line.contains(&format!(
                "effects 2 (drop-shadow, drop-shadow) shadow token (elevation.md → {export})"
            )),
            "{line}"
        );
    }
}

#[test]
fn each_target_says_how_to_apply_the_shadow_in_its_own_terms() {
    let web = to_markdown(&bundle(ExportTarget::Web, false));
    assert!(web.contains("## Shadows"), "{web}");
    assert!(web.contains("`box-shadow: var(--elevation-md);`"), "{web}");
    let flutter = to_markdown(&bundle(ExportTarget::Flutter, false));
    assert!(
        flutter.contains(
            "`BoxDecoration(boxShadow: Theme.of(context).brightness == Brightness.dark ? AppShadows.dark.elevationMd : AppShadows.light.elevationMd)`"
        ),
        "{flutter}"
    );
    let compose = to_markdown(&bundle(ExportTarget::Compose, false));
    assert!(
        compose.contains("`AppShadows.elevationMd` is a `List<ProtodactylShadow>`"),
        "{compose}"
    );
    assert!(
        compose.contains("import protodactyl.tokens.elevationMd"),
        "{compose}"
    );
    let rn = to_markdown(&bundle(ExportTarget::Rn, false));
    assert!(
        rn.contains("`const shadows = useShadows();` then `style={shadows.elevationMd}`"),
        "{rn}"
    );
}

#[test]
fn flutter_inset_layers_point_at_the_inset_member() {
    let flutter = to_markdown(&bundle(ExportTarget::Flutter, true));
    assert!(flutter.contains("`elevationWellInset`"), "{flutter}");
    let compose = to_markdown(&bundle(ExportTarget::Compose, true));
    assert!(compose.contains("`inset = true`"), "{compose}");
}

#[test]
fn the_tokens_table_shows_every_layer_per_mode() {
    let markdown = to_markdown(&bundle(ExportTarget::Web, false));
    let row = markdown
        .lines()
        .find(|l| l.starts_with("| `elevation.md`"))
        .unwrap();
    assert!(
        row.contains("0 2 8 0 #0000001F; 0 1 2 0 #0000000F"),
        "{row}"
    );
    assert!(row.contains("`var(--elevation-md)`"), "{row}");
}

#[test]
fn json_effects_carry_the_token_name() {
    let bundle = bundle(ExportTarget::Web, false);
    let promo = bundle
        .tree
        .children
        .iter()
        .find(|child| child.id == "promo")
        .unwrap();
    let effects = promo.style["effects"].value.as_array().unwrap();
    assert_eq!(effects.len(), 2);
    assert!(effects.iter().all(|e| e["token"] == "elevation.md"));
}

#[test]
fn screens_without_shadow_tokens_get_no_shadow_section() {
    let project = Project::load(&design_dir().join("..")).unwrap();
    let bundle = build_context(
        &project,
        &ScreenRef::parse("home").unwrap(),
        ExportTarget::Web,
        None,
        &DiskAssets::new(design_dir()),
    )
    .unwrap();
    let markdown = to_markdown(&bundle);
    assert!(!markdown.contains("## Shadows"));
    assert!(!markdown.contains("shadow token"));
}
