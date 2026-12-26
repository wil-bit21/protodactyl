use protodactyl_import::{
    AnalyseCtx, Analysis, analyse, apply_inferred, infer_tokens, match_tokens,
};
use protodactyl_model::{
    Capture, CaptureSource, CapturedStyle, Color, ColorValue, Element, StyleSource, SystemUi,
    TokenRef, Tokens, Tolerances, Viewport,
};
use serde_json::json;

fn hex(s: &str) -> Color {
    Color::parse_hex(s).unwrap()
}

fn el(id: &str, bounds: [f64; 4]) -> Element {
    Element {
        id: Some(id.to_string()),
        native_type: "div".to_string(),
        role: "none".to_string(),
        bounds: Some(bounds),
        text: None,
        style: CapturedStyle::default(),
        style_source: StyleSource::Exact,
        visible: true,
        window: None,
        children: Vec::new(),
    }
}

fn page(root_fill: &str, children: Vec<Element>) -> Capture {
    let mut root = el("root", [0.0, 0.0, 400.0, 800.0]);
    root.style.background = Some(hex(root_fill));
    root.style.padding = Some([16.0; 4]);
    root.children = children;
    Capture {
        schema: "protodactyl.capture/1".to_string(),
        source: CaptureSource::Web,
        adapter: None,
        screen: "s".to_string(),
        state: "default".to_string(),
        device: "d".to_string(),
        viewport: Viewport {
            width: 400.0,
            height: 800.0,
            density: 1.0,
            safe_area: None,
        },
        image: None,
        system_ui: SystemUi::Excluded,
        elements: vec![root],
        device_info: None,
    }
}

fn card(fill: &str) -> Element {
    let mut c = el("card", [16.0, 16.0, 368.0, 200.0]);
    c.style.background = Some(hex(fill));
    c
}

fn ctx() -> AnalyseCtx {
    AnalyseCtx {
        tolerances: Tolerances::default(),
        known_families: vec!["Inter".to_string()],
        device: "d".to_string(),
        density: 1.0,
    }
}

fn run(c: &Capture) -> Analysis {
    analyse(c, None, &ctx())
}

fn reference(path: &str) -> ColorValue {
    ColorValue::Token(TokenRef::parse(&format!("{{{path}}}")).unwrap())
}

fn white_tokens() -> Tokens {
    Tokens::from_json(&json!({
        "$modes": ["light"],
        "color": {
            "on-primary": {"$type": "color", "$value": "#FFFFFF"},
            "surface": {"$type": "color", "$value": "#FFFFFF"}
        }
    }))
    .unwrap()
}

#[test]
fn adjacent_near_equal_fills_are_not_merged_when_matching() {
    let a_capture = page("#F8FAFC", vec![card("#FFFFFF")]);
    let mut a = run(&a_capture);
    match_tokens(&mut a, &white_tokens(), "light", &Tolerances::default());
    assert_eq!(
        a.styles[&vec![0usize]].fill,
        Some(reference("color.surface"))
    );
    assert_eq!(
        a.styles[&Vec::<usize>::new()].fill,
        Some(ColorValue::Hex(hex("#F8FAFC")))
    );
}

#[test]
fn adjacent_near_equal_fills_keep_two_tokens_when_inferring() {
    let a_capture = page("#F8FAFC", vec![card("#FFFFFF")]);
    let mut a = run(&a_capture);
    let inferred = infer_tokens(&[&a], &Tokens::default(), &Tolerances::default());
    apply_inferred(&mut a, &inferred);
    let root = a.styles[&Vec::<usize>::new()].fill.clone();
    let inner = a.styles[&vec![0usize]].fill.clone();
    assert_ne!(root, inner);
    let values: Vec<String> = inferred
        .tokens
        .iter()
        .filter(|t| t.path.starts_with("color."))
        .map(|t| t.value.to_string())
        .collect();
    assert!(values.contains(&"\"#F8FAFC\"".to_string()), "{values:?}");
    assert!(values.contains(&"\"#FFFFFF\"".to_string()), "{values:?}");
}

#[test]
fn non_adjacent_near_equal_fills_still_merge() {
    let mut a_card = card("#FFFFFF");
    a_card.style.padding = Some([8.0; 4]);
    let mut inner = el("inner", [24.0, 24.0, 352.0, 100.0]);
    inner.style.background = Some(hex("#0F172A"));
    a_card.children = vec![inner];
    let mut other = el("other", [16.0, 232.0, 368.0, 100.0]);
    other.style.background = Some(hex("#FFFFFE"));
    let c = page("#0F172A", vec![a_card, other]);
    let a = run(&c);
    let inferred = infer_tokens(&[&a], &Tokens::default(), &Tolerances::default());
    let whites = inferred
        .tokens
        .iter()
        .filter(|t| {
            t.path.starts_with("color.") && t.sources.iter().any(|s| s.starts_with("#FFFF"))
        })
        .count();
    assert_eq!(whites, 1);
}

#[test]
fn equal_value_tokens_prefer_an_on_token_for_text() {
    let tokens = Tokens::from_json(&json!({
        "$modes": ["light"],
        "color": {
            "background": {"$type": "color", "$value": "#FFFFFF"},
            "on-primary": {"$type": "color", "$value": "#FFFFFF"}
        }
    }))
    .unwrap();
    let mut label = el("label", [16.0, 16.0, 368.0, 24.0]);
    label.text = Some("Hello".to_string());
    label.style.color = Some(hex("#FFFFFF"));
    label.style.font_size = Some(16.0);
    label.style.font_weight = Some(400);
    label.style.font_family = Some("Inter".to_string());
    label.style.line_height = Some(24.0);
    let c = page("#FFFFFF", vec![label]);
    let mut a = run(&c);
    match_tokens(&mut a, &tokens, "light", &Tolerances::default());
    assert_eq!(
        a.styles[&vec![0usize]].text_color,
        Some(reference("color.on-primary"))
    );
    assert_eq!(
        a.styles[&Vec::<usize>::new()].fill,
        Some(reference("color.background"))
    );
}

#[test]
fn a_role_named_in_an_inner_segment_counts() {
    let tokens = Tokens::from_json(&json!({
        "$modes": ["light"],
        "color": {
            "accent": {"$type": "color", "$value": "#FFFFFF"},
            "surface": {"default": {"$type": "color", "$value": "#FFFFFF"}}
        }
    }))
    .unwrap();
    let mut a = run(&page("#FFFFFF", vec![]));
    match_tokens(&mut a, &tokens, "light", &Tolerances::default());
    assert_eq!(
        a.styles[&Vec::<usize>::new()].fill,
        Some(reference("color.surface.default"))
    );
}

#[test]
fn equal_value_tokens_prefer_the_role_of_the_slot() {
    let c = page("#FFFFFF", vec![]);
    let mut a = run(&c);
    match_tokens(&mut a, &white_tokens(), "light", &Tolerances::default());
    assert_eq!(
        a.styles[&Vec::<usize>::new()].fill,
        Some(reference("color.surface"))
    );
}
