use std::path::Path;

use protodactyl_model::{DiskAssets, Node, Project, ScreenRef, Token, TokenType, TokenValue};
use protodactyl_render::{RenderOptions, Rendered, render_screen};
use serde_json::{Value, json};

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render")
}

fn project_with(effects: Value) -> Project {
    let mut project = Project::load(&root()).unwrap();
    project
        .tokens
        .set(
            "elevation.md",
            Token {
                kind: TokenType::Shadow,
                value: TokenValue::PerMode(
                    [
                        (
                            "light".to_string(),
                            json!([
                                { "color": "#0000001F", "offsetX": 0, "offsetY": 2, "blur": 8, "spread": 0 },
                                { "color": "#0000000F", "offsetX": 0, "offsetY": 1, "blur": 2, "spread": 0 }
                            ]),
                        ),
                        (
                            "dark".to_string(),
                            json!([
                                { "color": "#000000CC", "offsetX": 0, "offsetY": 2, "blur": 10, "spread": 0 }
                            ]),
                        ),
                    ]
                    .into_iter()
                    .collect(),
                ),
            },
        )
        .unwrap();
    let card: Node = serde_json::from_value(json!({
        "id": "card", "type": "frame", "size": { "w": 100, "h": 60 },
        "position": { "absolute": true, "x": 150, "y": 300 },
        "fill": "#FFFFFF", "effects": effects
    }))
    .unwrap();
    project
        .screens
        .get_mut("effects-cases")
        .unwrap()
        .root
        .children
        .push(card);
    project
}

fn render(project: &Project, mode: &str) -> Rendered {
    render_screen(
        project,
        &ScreenRef::parse("effects-cases").unwrap(),
        Some(mode),
        None,
        &DiskAssets::new(root().join("design")),
        &RenderOptions {
            scale: 1.0,
            ..RenderOptions::default()
        },
    )
    .unwrap()
}

fn pixel(rendered: &Rendered, x: u32, y: u32) -> [u8; 4] {
    let image = &rendered.image;
    let i = ((y * image.width + x) * 4) as usize;
    [
        image.rgba[i],
        image.rgba[i + 1],
        image.rgba[i + 2],
        image.rgba[i + 3],
    ]
}

#[test]
fn negative_spread_pulls_the_shadow_inside_the_box() {
    let hard = |spread: i32| {
        render(
            &project_with(json!([{
                "type": "drop-shadow", "x": 0, "y": 8, "blur": 0, "spread": spread, "color": "#000000"
            }])),
            "light",
        )
    };
    let flat = hard(0);
    let pulled = hard(-4);
    let card = flat.layout.find("card").unwrap();
    let below = (card.y + card.h + 2.0) as u32;
    let corner = (card.x + 2.0) as u32;
    let middle = (card.x + card.w / 2.0) as u32;
    let covered = |rendered: &Rendered, x: u32, y: u32| pixel(rendered, x, y)[3] > 200;
    assert!(covered(&flat, corner, below));
    assert!(!covered(&pulled, corner, below));
    assert!(covered(&pulled, middle, below));
    let past_inner_edge = (card.y + card.h + 3.0) as u32;
    assert!(covered(&pulled, middle, past_inner_edge));
    let far = (card.y + card.h + 7.0) as u32;
    assert!(!covered(&pulled, middle, far));
    assert!(covered(&flat, middle, far));
}

#[test]
fn a_shadow_token_draws_exactly_like_its_layers_in_each_mode() {
    let by_token = project_with(json!(["{elevation.md}"]));
    let by_hand_light = project_with(json!([
        { "type": "drop-shadow", "x": 0, "y": 2, "blur": 8, "spread": 0, "color": "#0000001F" },
        { "type": "drop-shadow", "x": 0, "y": 1, "blur": 2, "spread": 0, "color": "#0000000F" }
    ]));
    let by_hand_dark = project_with(json!([
        { "type": "drop-shadow", "x": 0, "y": 2, "blur": 10, "spread": 0, "color": "#000000CC" }
    ]));
    assert_eq!(
        render(&by_token, "light").image,
        render(&by_hand_light, "light").image
    );
    assert_eq!(
        render(&by_token, "dark").image,
        render(&by_hand_dark, "dark").image
    );
    assert_ne!(
        render(&by_token, "light").image,
        render(&by_token, "dark").image
    );
}
