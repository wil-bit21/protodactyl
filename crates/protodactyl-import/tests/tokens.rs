use protodactyl_import::{
    AnalyseCtx, Analysis, Confidence, FitEnv, Slot, TokenMode, analyse, analyse_inferred,
    analyse_with, apply_inferred, default_token_mode, infer_tokens, match_tokens,
};
use protodactyl_model::{
    Capture, CaptureSource, CapturedStyle, Color, ColorValue, Dim, Effect, Element, FontDecl,
    LayoutMode, MemoryAssets, Padding, SizeValue, StyleSource, SystemUi, TextStyleValue, Tokens,
    Tolerances, Viewport,
};
use protodactyl_render::Image;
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

fn text(id: &str, bounds: [f64; 4], s: &str, color: &str, size: f64, weight: u16) -> Element {
    let mut e = el(id, bounds);
    e.text = Some(s.to_string());
    e.style.color = Some(hex(color));
    e.style.font_size = Some(size);
    e.style.font_weight = Some(weight);
    e.style.font_family = Some("Inter".to_string());
    e.style.line_height = Some(size + 8.0);
    e
}

fn button(id: &str, bounds: [f64; 4], fill: &str, label: &str, label_color: &str) -> Element {
    let mut b = el(id, bounds);
    b.role = "button".to_string();
    b.style.background = Some(hex(fill));
    b.style.radius = Some(12.0);
    let [x, y, w, h] = bounds;
    b.children.push(text(
        &format!("{id}-label"),
        [x + 10.0, y + 8.0, w - 20.0, h - 16.0],
        label,
        label_color,
        16.0,
        600,
    ));
    b
}

fn capture(children: Vec<Element>, bg: &str) -> Capture {
    let mut root = el("root", [0.0, 0.0, 400.0, 800.0]);
    root.style.background = Some(hex(bg));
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

fn stacked(gap: f64) -> Capture {
    capture(
        vec![
            el("a", [0.0, 0.0, 400.0, 20.0]),
            el("b", [0.0, 20.0 + gap, 400.0, 20.0]),
        ],
        "#FFFFFF",
    )
}

fn tokens_from(value: serde_json::Value) -> Tokens {
    Tokens::from_json(&value).unwrap()
}

fn space_tokens(items: &[(&str, f64)]) -> Tokens {
    let mut map = serde_json::Map::new();
    for (name, v) in items {
        map.insert(
            (*name).to_string(),
            json!({"$type": "dimension", "$value": v}),
        );
    }
    tokens_from(json!({"$modes": ["light", "dark"], "space": map}))
}

fn gap_of(a: &Analysis) -> Dim {
    a.containers[0].layout.gap.clone().unwrap()
}

fn tok(path: &str) -> Dim {
    Dim::Token(protodactyl_model::TokenRef::parse(&format!("{{{path}}}")).unwrap())
}

#[test]
fn match_picks_closest_or_keeps_raw() {
    let tol = Tolerances::default();

    let mut a = run(&stacked(14.0));
    assert_eq!(gap_of(&a), Dim::Px(14.0));
    let used = match_tokens(
        &mut a,
        &space_tokens(&[("m12", 12.0), ("m16", 16.0)]),
        "light",
        &tol,
    );
    assert_eq!(gap_of(&a), Dim::Px(14.0));
    let gap_unmatched: Vec<_> = used
        .unmatched
        .iter()
        .filter(|u| u.slot == Slot::Gap)
        .collect();
    assert_eq!(gap_unmatched.len(), 1);
    assert_eq!(gap_unmatched[0].value, "14");

    let mut a = run(&stacked(12.0));
    let used = match_tokens(
        &mut a,
        &space_tokens(&[("m12", 12.0), ("m16", 16.0)]),
        "light",
        &tol,
    );
    assert_eq!(gap_of(&a), tok("space.m12"));
    assert!(
        used.matched
            .iter()
            .any(|u| u.slot == Slot::Gap && u.token.as_deref() == Some("space.m12"))
    );
    assert!(used.unmatched.iter().all(|u| u.slot != Slot::Gap));

    let mut a = run(&stacked(14.2));
    match_tokens(
        &mut a,
        &space_tokens(&[("a", 13.7), ("b", 14.2)]),
        "light",
        &tol,
    );
    assert_eq!(gap_of(&a), tok("space.b"));

    let mut a = run(&stacked(14.0));
    match_tokens(
        &mut a,
        &space_tokens(&[("a", 14.5), ("b", 13.5)]),
        "light",
        &tol,
    );
    assert_eq!(gap_of(&a), tok("space.a"));

    let mut a = run(&stacked(14.0));
    match_tokens(
        &mut a,
        &space_tokens(&[("a", 13.5), ("b", 14.5)]),
        "light",
        &tol,
    );
    assert_eq!(gap_of(&a), tok("space.a"));
}

fn fill_of(a: &Analysis, path: &[usize]) -> Option<ColorValue> {
    a.styles[path].fill.clone()
}

fn color_ref(path: &str) -> ColorValue {
    ColorValue::Token(protodactyl_model::TokenRef::parse(&format!("{{{path}}}")).unwrap())
}

#[test]
fn match_respects_delta_e() {
    let c = capture(vec![], "#2563EB");
    let tol = Tolerances::default();
    let near = tokens_from(json!({
        "$modes": ["light"],
        "color": {"brand": {"$type": "color", "$value": "#2765EA"}}
    }));
    let mut a = run(&c);
    let used = match_tokens(&mut a, &near, "light", &tol);
    assert_eq!(fill_of(&a, &[]), Some(color_ref("color.brand")));
    assert_eq!(used.matched[0].slot, Slot::Fill);

    let far = tokens_from(json!({
        "$modes": ["light"],
        "color": {"brand": {"$type": "color", "$value": "#3B82F6"}}
    }));
    let mut a = run(&c);
    let used = match_tokens(&mut a, &far, "light", &tol);
    assert_eq!(fill_of(&a, &[]), Some(ColorValue::Hex(hex("#2563EB"))));
    assert!(used.unmatched.iter().any(|u| u.slot == Slot::Fill));

    let loose = Tolerances {
        color_delta_e: 20.0,
        ..Tolerances::default()
    };
    let mut a = run(&c);
    match_tokens(&mut a, &far, "light", &loose);
    assert_eq!(fill_of(&a, &[]), Some(color_ref("color.brand")));
}

#[test]
fn match_uses_the_given_mode() {
    let c = capture(vec![], "#0B1220");
    let tokens = tokens_from(json!({
        "$modes": ["light", "dark"],
        "color": {"surface": {"$type": "color", "$value": {"light": "#FFFFFF", "dark": "#0B1220"}}}
    }));
    let tol = Tolerances::default();
    let mut a = run(&c);
    match_tokens(&mut a, &tokens, "dark", &tol);
    assert_eq!(fill_of(&a, &[]), Some(color_ref("color.surface")));
    let mut a = run(&c);
    match_tokens(&mut a, &tokens, "light", &tol);
    assert_eq!(fill_of(&a, &[]), Some(ColorValue::Hex(hex("#0B1220"))));
}

#[test]
fn match_typography_and_radius() {
    let c = capture(
        vec![button(
            "go",
            [20.0, 100.0, 200.0, 48.0],
            "#2563EB",
            "Go",
            "#FFFFFF",
        )],
        "#FFFFFF",
    );
    let tokens = tokens_from(json!({
        "$modes": ["light"],
        "radius": {"md": {"$type": "dimension", "$value": 12}},
        "type": {
            "label": {"$type": "typography", "$value": {"fontFamily": "Inter", "fontSize": 16, "fontWeight": 600, "lineHeight": 24}},
            "other": {"$type": "typography", "$value": {"fontFamily": "Inter", "fontSize": 16, "fontWeight": 400, "lineHeight": 24}}
        }
    }));
    let mut a = run(&c);
    let used = match_tokens(&mut a, &tokens, "light", &Tolerances::default());
    let button_path = &a.tree.root.children[0].path;
    assert_eq!(a.styles[button_path].radius, Some(tok("radius.md")));
    let label_path = &a.tree.root.children[0].children[0].path;
    assert!(matches!(
        a.styles[label_path].typography,
        Some(TextStyleValue::Token(ref t)) if t.path() == "type.label"
    ));
    assert!(used.matched.iter().any(|u| u.slot == Slot::Typography));

    let weight_only = tokens_from(json!({
        "$modes": ["light"],
        "type": {"other": {"$type": "typography", "$value": {"fontFamily": "Inter", "fontSize": 16, "fontWeight": 400, "lineHeight": 24}}}
    }));
    let mut a = run(&c);
    match_tokens(&mut a, &weight_only, "light", &Tolerances::default());
    assert!(matches!(
        a.styles[label_path].typography,
        Some(TextStyleValue::Inline(_))
    ));
}

fn screen_fixture() -> Capture {
    capture(
        vec![
            text(
                "title",
                [20.0, 20.0, 360.0, 24.0],
                "Welcome",
                "#111827",
                24.0,
                700,
            ),
            text("l1", [20.0, 60.0, 360.0, 24.0], "One", "#111827", 16.0, 400),
            text(
                "l2",
                [20.0, 100.0, 360.0, 24.0],
                "Two",
                "#111827",
                16.0,
                400,
            ),
            text(
                "l3",
                [20.0, 140.0, 360.0, 24.0],
                "Three",
                "#6B7280",
                16.0,
                400,
            ),
            button(
                "b1",
                [20.0, 200.0, 360.0, 48.0],
                "#2563EB",
                "Sign in",
                "#FFFFFF",
            ),
            button(
                "b2",
                [20.0, 264.0, 360.0, 48.0],
                "#2563EB",
                "Join",
                "#FFFFFF",
            ),
        ],
        "#FFFFFF",
    )
}

fn json_of<'a>(t: &'a protodactyl_import::InferredTokens, path: &str) -> &'a serde_json::Value {
    &t.tokens.iter().find(|x| x.path == path).unwrap().value
}

#[test]
fn a_gap_changed_by_the_fit_is_not_rounded_back_to_a_token() {
    let fitted = || {
        let mut a = run(&stacked(16.0));
        let path = a.containers[0].path.clone();
        a.containers[0].layout.gap = Some(Dim::Px(15.6));
        a.fit.gaps.insert(path, [16.0, 15.6]);
        a
    };
    let tol = Tolerances::default();
    let mut a = fitted();
    let used = match_tokens(&mut a, &space_tokens(&[("m16", 16.0)]), "light", &tol);
    assert_eq!(gap_of(&a), Dim::Px(15.6));
    assert!(
        used.unmatched
            .iter()
            .any(|u| u.slot == Slot::Gap && u.value == "15.6")
    );
    let mut a = fitted();
    let inferred = infer_tokens(&[&a], &Tokens::default(), &tol);
    assert!(
        !inferred.tokens.iter().any(|t| t.value == json!(15.6)),
        "{:?}",
        inferred.tokens
    );
    apply_inferred(&mut a, &inferred);
    assert_eq!(gap_of(&a), Dim::Px(15.6));
}

#[test]
fn infer_names_roles_first() {
    let a = run(&screen_fixture());
    let inferred = infer_tokens(&[&a], &Tokens::default(), &Tolerances::default());
    assert_eq!(json_of(&inferred, "color.surface"), &json!("#FFFFFF"));
    assert_eq!(json_of(&inferred, "color.text"), &json!("#111827"));
    assert_eq!(json_of(&inferred, "color.text-muted"), &json!("#6B7280"));
    assert_eq!(json_of(&inferred, "color.primary"), &json!("#2563EB"));
    assert_eq!(json_of(&inferred, "color.on-primary"), &json!("#FFFFFF"));
    assert!(
        inferred
            .tokens
            .iter()
            .all(|t| !t.path.starts_with("color.c"))
    );
    assert_eq!(
        json_of(&inferred, "type.body"),
        &json!({"fontFamily": "Inter", "fontSize": 16, "fontWeight": 400, "lineHeight": 24})
    );
    assert_eq!(json_of(&inferred, "type.headline")["fontSize"], json!(24));
    assert_eq!(json_of(&inferred, "type.label")["fontWeight"], json!(600));
    assert_eq!(json_of(&inferred, "radius.r1"), &json!(12));
    let primary = inferred
        .tokens
        .iter()
        .find(|t| t.path == "color.primary")
        .unwrap();
    assert_eq!(primary.uses, 2);
    assert_eq!(primary.sources, vec!["#2563EB".to_string()]);
}

#[test]
fn infer_numbered_names_and_clusters() {
    let mut with_extra = capture(
        vec![
            el("a", [0.0, 0.0, 400.0, 20.0]),
            el("b", [0.0, 28.0, 400.0, 20.0]),
            el("c", [0.0, 56.0, 400.0, 20.0]),
            el("d", [0.0, 84.0, 400.0, 716.0]),
        ],
        "#FFFFFF",
    );
    with_extra.elements[0].children[1].style.background = Some(hex("#FF0000"));
    with_extra.elements[0].children[2].style.background = Some(hex("#FF0001"));
    with_extra.elements[0].children[3].style.background = Some(hex("#00AA00"));
    let a = run(&with_extra);
    let other = run(&stacked(16.0));
    let inferred = infer_tokens(&[&a, &other], &Tokens::default(), &Tolerances::default());
    let paths: Vec<&str> = inferred.tokens.iter().map(|t| t.path.as_str()).collect();
    assert!(paths.contains(&"color.c1"));
    assert!(paths.contains(&"color.c2"));
    assert!(!paths.contains(&"color.c3"));
    let c1 = inferred
        .tokens
        .iter()
        .find(|t| t.path == "color.c1")
        .unwrap();
    assert_eq!(c1.sources.len(), 2);
    assert_eq!(c1.uses, 2);
    assert_eq!(json_of(&inferred, "space.s1"), &json!(8));
    assert_eq!(json_of(&inferred, "space.s2"), &json!(16));
}

fn shuffled(c: &Capture) -> Capture {
    let mut out = c.clone();
    out.elements[0].children.reverse();
    out
}

#[test]
fn infer_is_deterministic() {
    let base = screen_fixture();
    let flipped = shuffled(&base);
    let other = capture(
        vec![
            text(
                "t",
                [20.0, 20.0, 360.0, 24.0],
                "Hello",
                "#111827",
                16.0,
                400,
            ),
            button("b", [20.0, 80.0, 360.0, 48.0], "#10B981", "Go", "#FFFFFF"),
        ],
        "#F9FAFB",
    );
    let a1 = run(&base);
    let a2 = run(&other);
    let a3 = run(&flipped);
    let tol = Tolerances::default();
    let reference = infer_tokens(&[&a1, &a2], &Tokens::default(), &tol);
    assert!(!reference.tokens.is_empty());
    assert_eq!(
        reference,
        infer_tokens(&[&a2, &a1], &Tokens::default(), &tol)
    );
    assert_eq!(
        reference,
        infer_tokens(&[&a3, &a2], &Tokens::default(), &tol)
    );
    assert_eq!(
        reference,
        infer_tokens(&[&a2, &a3], &Tokens::default(), &tol)
    );
    assert_ne!(reference, infer_tokens(&[&a1], &Tokens::default(), &tol));
}

#[test]
fn infer_does_not_overwrite_existing_tokens() {
    let a = run(&screen_fixture());
    let mut existing = tokens_from(json!({
        "$modes": ["light"],
        "color": {"primary": {"$type": "color", "$value": "#000000"}}
    }));
    let inferred = infer_tokens(&[&a], &existing, &Tolerances::default());
    assert_eq!(inferred.collisions.len(), 1);
    assert_eq!(inferred.collisions[0].wanted, "color.primary");
    assert_eq!(inferred.collisions[0].assigned, "color.primary-2");
    assert!(inferred.tokens.iter().any(|t| t.path == "color.primary-2"));
    assert!(!inferred.tokens.iter().any(|t| t.path == "color.primary"));
    inferred.write_into(&mut existing).unwrap();
    assert_eq!(
        existing.resolve("color.primary", Some("light")).unwrap(),
        json!("#000000")
    );
    assert_eq!(
        existing.resolve("color.primary-2", Some("light")).unwrap(),
        json!("#2563EB")
    );

    let clean = infer_tokens(&[&a], &Tokens::default(), &Tolerances::default());
    assert!(clean.collisions.is_empty());
}

#[test]
fn infer_suffix_skips_taken_suffixes() {
    let a = run(&screen_fixture());
    let existing = tokens_from(json!({
        "$modes": ["light"],
        "color": {
            "primary": {"$type": "color", "$value": "#000000"},
            "primary-2": {"$type": "color", "$value": "#000001"}
        }
    }));
    let inferred = infer_tokens(&[&a], &existing, &Tolerances::default());
    assert_eq!(inferred.collisions[0].assigned, "color.primary-3");
}

#[test]
fn write_into_refuses_existing_paths() {
    let a = run(&screen_fixture());
    let inferred = infer_tokens(&[&a], &Tokens::default(), &Tolerances::default());
    let mut target = tokens_from(json!({
        "$modes": ["light"],
        "color": {"primary": {"$type": "color", "$value": "#000000"}}
    }));
    let before = target.clone();
    let error = inferred.write_into(&mut target).unwrap_err();
    assert_eq!(error.code, protodactyl_model::ErrorCode::DuplicateId);
    assert_eq!(target, before);
    let mut empty = Tokens::from_json(&json!({"$modes": ["light"]})).unwrap();
    inferred.write_into(&mut empty).unwrap();
    assert!(empty.get("color.primary").is_some());
}

#[test]
fn apply_inferred_substitutes_references() {
    let mut a = run(&screen_fixture());
    let inferred = infer_tokens(&[&a], &Tokens::default(), &Tolerances::default());
    apply_inferred(&mut a, &inferred);
    assert_eq!(a.styles[&vec![]].fill, Some(color_ref("color.surface")));
    let b1 = &a.tree.root.children[4];
    assert_eq!(a.styles[&b1.path].fill, Some(color_ref("color.primary")));
    assert_eq!(a.styles[&b1.path].radius, Some(tok("radius.r1")));
    let label = &b1.children[0];
    assert_eq!(
        a.styles[&label.path].text_color,
        Some(color_ref("color.on-primary"))
    );
    assert!(matches!(
        a.styles[&label.path].typography,
        Some(TextStyleValue::Token(ref t)) if t.path() == "type.label"
    ));
    let title = &a.tree.root.children[0];
    assert_eq!(
        a.styles[&title.path].text_color,
        Some(color_ref("color.text"))
    );
    assert!(matches!(
        a.styles[&title.path].typography,
        Some(TextStyleValue::Token(ref t)) if t.path() == "type.headline"
    ));
    let gap = a.containers[0].layout.gap.clone();
    assert!(matches!(gap, Some(Dim::Token(_))));
}

fn solid(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Image {
    let mut rgba = Vec::new();
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&f(x, y));
        }
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}

#[test]
fn sampled_styles_marked() {
    let mut synthetic = capture(vec![], "#FFFFFF");
    let mut root = el("root", [0.0, 0.0, 40.0, 20.0]);
    root.style_source = StyleSource::None;
    let mut label = el("label", [10.0, 0.0, 4.0, 20.0]);
    label.style_source = StyleSource::None;
    label.text = Some("Hi".to_string());
    label.style.font_size = Some(10.0);
    root.children = vec![label];
    synthetic.viewport.width = 40.0;
    synthetic.viewport.height = 20.0;
    synthetic.elements = vec![root];
    let image = solid(40, 20, |x, _| {
        if (10..14).contains(&x) {
            [255, 255, 255, 255]
        } else {
            [37, 99, 235, 255]
        }
    });
    let a = analyse(&synthetic, Some(&image), &ctx());
    let s = &a.styles[&vec![]];
    assert!(s.sampled);
    assert_eq!(s.fill, Some(ColorValue::Hex(hex("#2563EB"))));
    let l = &a.styles[&vec![0]];
    assert!(l.sampled);
    assert_eq!(l.text_color, Some(ColorValue::Hex(hex("#FFFFFF"))));
    assert_eq!(l.fill, None);

    let mut exact = synthetic.clone();
    exact.elements[0].style_source = StyleSource::Exact;
    exact.elements[0].style.background = Some(hex("#112233"));
    exact.elements[0].children[0].style_source = StyleSource::Exact;
    exact.elements[0].children[0].style.color = Some(hex("#445566"));
    let a = analyse(&exact, Some(&image), &ctx());
    assert!(!a.styles[&vec![]].sampled);
    assert!(!a.styles[&vec![0]].sampled);
    assert_eq!(
        a.styles[&vec![]].fill,
        Some(ColorValue::Hex(hex("#112233")))
    );
    assert_eq!(
        a.styles[&vec![0]].text_color,
        Some(ColorValue::Hex(hex("#445566")))
    );

    let mut declared = exact.clone();
    declared.elements[0].style_source = StyleSource::Sampled;
    assert!(analyse(&declared, None, &ctx()).styles[&vec![]].sampled);

    let a = analyse(&synthetic, None, &ctx());
    assert!(!a.styles[&vec![]].sampled);
    assert_eq!(a.styles[&vec![]].fill, None);
}

#[test]
fn shadow_becomes_drop_shadow_flagged() {
    let mut c = capture(vec![el("card", [20.0, 20.0, 200.0, 100.0])], "#FFFFFF");
    c.elements[0].children[0].style.shadow = Some(true);
    c.elements[0].children[0].style.background = Some(hex("#EEEEEE"));
    let a = run(&c);
    let card = &a.styles[&vec![0]];
    assert!(card.shadow_unknown);
    assert_eq!(
        card.effects,
        vec![Effect::DropShadow {
            x: 0.0,
            y: 2.0,
            blur: 4.0,
            spread: 0.0,
            color: ColorValue::Hex(hex("#00000033")),
        }]
    );
    assert_eq!(
        protodactyl_import::SHADOW_NOTE,
        "shadow: parameters unknown"
    );
    let plain = run(&capture(
        vec![el("card", [20.0, 20.0, 200.0, 100.0])],
        "#FFFFFF",
    ));
    assert!(!plain.styles[&vec![0]].shadow_unknown);
    assert!(plain.styles[&vec![0]].effects.is_empty());
}

#[test]
fn default_mode_follows_tokens() {
    assert_eq!(default_token_mode(&Tokens::default()), TokenMode::Infer);
    assert_eq!(
        default_token_mode(&space_tokens(&[("a", 4.0)])),
        TokenMode::Match
    );
}

fn text_container(font: &str, width: f64) -> Capture {
    let mut t = text(
        "t",
        [20.0, 20.0, width, 24.0],
        "Hello",
        "#111111",
        16.0,
        400,
    );
    t.style.font_family = Some(font.to_string());
    let mut c = capture(vec![t], "#FFFFFF");
    c.elements[0].style.padding = Some([20.0, 20.0, 20.0, 20.0]);
    c
}

fn text_w(a: &Analysis) -> Option<SizeValue> {
    a.containers[0].child_sizes[0].w.clone()
}

#[test]
fn text_width_known_family_hugs_or_fills() {
    let a = run(&text_container("Inter", 38.5));
    assert_eq!(text_w(&a), Some(SizeValue::Hug));
    assert_eq!(a.containers[0].confidence, Confidence::High);
    assert_eq!(a.containers[0].note, None);

    let a = run(&text_container("Inter", 360.0));
    assert_eq!(text_w(&a), Some(SizeValue::Fill));

    let a = run(&text_container("\"inter\", sans-serif", 38.5));
    assert_eq!(text_w(&a), Some(SizeValue::Hug));

    let a = run(&text_container("Inter", 120.0));
    assert_eq!(text_w(&a), Some(SizeValue::Px(120.0)));
}

#[test]
fn text_width_rule_fixes_a_known_family_text_in_a_wider_box() {
    let inferred = |width: f64| {
        let c = text_container("Inter", width);
        analyse_inferred(&c, None, &ctx(), &FitEnv::none())
    };
    let wide = inferred(120.0);
    assert_eq!(text_w(&wide), Some(SizeValue::Px(120.0)));
    assert!(wide.fit.fitted.is_empty());
    assert_eq!(text_w(&inferred(38.5)), Some(SizeValue::Hug));
    assert_eq!(text_w(&inferred(39.4)), Some(SizeValue::Hug));
    assert_eq!(text_w(&inferred(40.0)), Some(SizeValue::Px(40.0)));
    let fitted = run(&text_container("Inter", 120.0));
    assert!(fitted.fit.fitted.is_empty(), "{:?}", fitted.fit.fitted);
}

const MYSTERY_HELLO: f64 = 39.97;

#[test]
fn text_width_unknown_family_is_fixed_with_note() {
    let a = run(&text_container("Mystery Sans", 120.0));
    assert_eq!(text_w(&a), Some(SizeValue::Px(120.0)));
    assert_eq!(a.containers[0].confidence, Confidence::Low);
    assert_eq!(
        a.containers[0].note.as_deref(),
        Some("low confidence: font not available")
    );

    let a = run(&text_container("Mystery Sans", 360.0));
    assert_eq!(text_w(&a), Some(SizeValue::Fill));
    assert_eq!(a.containers[0].note, None);

    let bold = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../protodactyl-text/fonts/Inter-Bold.ttf"),
    )
    .unwrap();
    let mut files = std::collections::BTreeMap::new();
    files.insert("assets/fonts/mystery.ttf".to_string(), bold);
    let assets = MemoryAssets::new(files);
    let fonts = vec![FontDecl {
        family: "Mystery Sans".to_string(),
        files: vec!["assets/fonts/mystery.ttf".to_string()],
    }];
    let env = FitEnv {
        fonts: &fonts,
        assets: Some(&assets),
        device: None,
    };
    let mut c = ctx();
    c.known_families.push("Mystery Sans".to_string());
    let a = analyse_with(&text_container("Mystery Sans", 38.5), None, &c, &env);
    assert_eq!(text_w(&a), Some(SizeValue::Px(38.5)));
    let hello = text_container("Mystery Sans", MYSTERY_HELLO);
    let a = analyse_with(&hello, None, &c, &env);
    assert_eq!(text_w(&a), Some(SizeValue::Hug));
    assert_eq!(a.containers[0].layout.mode, LayoutMode::Column);
    assert!(matches!(
        a.containers[0].layout.padding,
        Some(Padding::All(Dim::Px(20.0)))
    ));
}

fn line_height_of(a: &Analysis, path: &[usize]) -> Option<f64> {
    match &a.styles[path].typography {
        Some(TextStyleValue::Inline(t)) => t.line_height,
        _ => None,
    }
}

#[test]
fn line_height_is_captured_or_box_over_lines() {
    let mut one = text("t", [20.0, 20.0, 200.0, 20.0], "Hi", "#111111", 16.0, 400);
    one.style.line_height = None;
    let mut two = text(
        "u",
        [20.0, 60.0, 200.0, 38.0],
        "Hi\nthere",
        "#111111",
        16.0,
        400,
    );
    two.style.line_height = None;
    let captured = text("v", [20.0, 120.0, 200.0, 30.0], "Hi", "#111111", 16.0, 400);
    let a = run(&capture(vec![one, two, captured], "#FFFFFF"));
    assert_eq!(line_height_of(&a, &[0]), Some(20.0));
    assert_eq!(line_height_of(&a, &[1]), Some(19.0));
    assert_eq!(line_height_of(&a, &[2]), Some(24.0));
}

fn field(id: &str, bounds: [f64; 4], fill: &str) -> Element {
    let mut f = el(id, bounds);
    f.role = "textfield".to_string();
    f.style.background = Some(hex(fill));
    f
}

fn infer_one(c: &Capture) -> protodactyl_import::InferredTokens {
    let a = run(c);
    infer_tokens(&[&a], &Tokens::default(), &Tolerances::default())
}

fn has(t: &protodactyl_import::InferredTokens, path: &str) -> bool {
    t.tokens.iter().any(|x| x.path == path)
}

#[test]
fn spacing_candidates_have_no_catch_all() {
    let mixed = tokens_from(json!({
        "$modes": ["light"],
        "font": {"size": {"16": {"$type": "dimension", "$value": 16}}},
        "opacity": {"half": {"$type": "number", "$value": 0.5}},
        "motion": {"fast": {"$type": "number", "$value": 1}}
    }));
    let tol = Tolerances::default();
    let mut a = run(&stacked(16.0));
    let used = match_tokens(&mut a, &mixed, "light", &tol);
    assert_eq!(gap_of(&a), Dim::Px(16.0));
    assert!(used.unmatched.iter().any(|u| u.slot == Slot::Gap));
    assert!(used.matched.iter().all(|u| u.slot != Slot::Gap));

    for group in ["space", "spacing", "gap", "size"] {
        let t = tokens_from(json!({
            "$modes": ["light"],
            group: {"x": {"$type": "dimension", "$value": 16}}
        }));
        let mut a = run(&stacked(16.0));
        match_tokens(&mut a, &t, "light", &tol);
        assert_eq!(gap_of(&a), tok(&format!("{group}.x")), "{group}");
    }

    let radius_only = tokens_from(json!({
        "$modes": ["light"],
        "radius": {"x": {"$type": "dimension", "$value": 16}}
    }));
    let mut a = run(&stacked(16.0));
    match_tokens(&mut a, &radius_only, "light", &tol);
    assert_eq!(gap_of(&a), Dim::Px(16.0));

    let mut c = capture(vec![el("card", [20.0, 20.0, 200.0, 100.0])], "#FFFFFF");
    c.elements[0].children[0].style.radius = Some(8.0);
    for group in ["radius", "radii", "corner", "rounded"] {
        let t = tokens_from(json!({
            "$modes": ["light"],
            group: {"x": {"$type": "dimension", "$value": 8}}
        }));
        let mut a = run(&c);
        match_tokens(&mut a, &t, "light", &tol);
        assert_eq!(
            a.styles[&vec![0]].radius,
            Some(tok(&format!("{group}.x"))),
            "{group}"
        );
    }
    let space_only = space_tokens(&[("x", 8.0)]);
    let mut a = run(&c);
    match_tokens(&mut a, &space_only, "light", &tol);
    assert_eq!(a.styles[&vec![0]].radius, Some(Dim::Px(8.0)));
}

#[test]
fn zero_values_are_never_matched_or_listed() {
    let c = capture(vec![el("a", [20.0, 0.0, 380.0, 20.0])], "#FFFFFF");
    let mut a = run(&c);
    assert!(matches!(
        a.containers[0].layout.padding,
        Some(Padding::Sides(_))
    ));
    let t = space_tokens(&[("zero", 0.0), ("twenty", 20.0)]);
    let used = match_tokens(&mut a, &t, "light", &Tolerances::default());
    let Some(Padding::Sides(sides)) = a.containers[0].layout.padding.clone() else {
        panic!("sides")
    };
    assert_eq!(sides[0], Dim::Px(0.0));
    assert_eq!(sides[3], tok("space.twenty"));
    assert!(used.matched.iter().all(|u| u.value != "0"));
    assert!(used.unmatched.iter().all(|u| u.value != "0"));
}

#[test]
fn pill_radii_stay_raw() {
    let mut c = capture(vec![el("pill", [20.0, 20.0, 200.0, 40.0])], "#FFFFFF");
    c.elements[0].children[0].style.radius = Some(9999.0);
    let t = tokens_from(json!({
        "$modes": ["light"],
        "radius": {"pill": {"$type": "dimension", "$value": 9999}}
    }));
    let mut a = run(&c);
    let used = match_tokens(&mut a, &t, "light", &Tolerances::default());
    assert_eq!(a.styles[&vec![0]].radius, Some(Dim::Px(9999.0)));
    assert!(used.matched.iter().all(|u| u.slot != Slot::Radius));
    assert!(used.unmatched.iter().all(|u| u.slot != Slot::Radius));

    let mut mixed = capture(
        vec![
            el("pill", [20.0, 20.0, 200.0, 40.0]),
            el("card", [20.0, 80.0, 200.0, 40.0]),
        ],
        "#FFFFFF",
    );
    mixed.elements[0].children[0].style.radius = Some(9999.0);
    mixed.elements[0].children[1].style.radius = Some(12.0);
    let inferred = infer_one(&mixed);
    let radii: Vec<_> = inferred
        .tokens
        .iter()
        .filter(|t| t.path.starts_with("radius."))
        .collect();
    assert_eq!(radii.len(), 1);
    assert_eq!(radii[0].value, json!(12));
}

#[test]
fn primary_comes_from_buttons_not_fields() {
    let c = capture(
        vec![
            field("f1", [20.0, 20.0, 360.0, 40.0], "#FFFFFF"),
            field("f2", [20.0, 80.0, 360.0, 40.0], "#FFFFFF"),
            button("go", [20.0, 140.0, 360.0, 48.0], "#2563EB", "Go", "#FEFEFE"),
        ],
        "#F3F4F6",
    );
    let t = infer_one(&c);
    assert_eq!(json_of(&t, "color.primary"), &json!("#2563EB"));
    assert_eq!(json_of(&t, "color.on-primary"), &json!("#FFFFFF"));

    let only_fields = capture(
        vec![field("f1", [20.0, 20.0, 360.0, 40.0], "#FFFFFF")],
        "#F3F4F6",
    );
    let t = infer_one(&only_fields);
    assert!(!has(&t, "color.primary"));
    assert!(!has(&t, "color.on-primary"));

    let none = capture(
        vec![text(
            "t",
            [20.0, 20.0, 360.0, 24.0],
            "Hi",
            "#111827",
            16.0,
            400,
        )],
        "#FFFFFF",
    );
    let t = infer_one(&none);
    assert!(!has(&t, "color.primary"));
    assert!(!has(&t, "color.on-primary"));
    assert!(has(&t, "color.text"));

    let mut switch = el("sw", [20.0, 20.0, 60.0, 30.0]);
    switch.role = "switch".to_string();
    switch.style.background = Some(hex("#10B981"));
    let t = infer_one(&capture(vec![switch], "#FFFFFF"));
    assert_eq!(json_of(&t, "color.primary"), &json!("#10B981"));
}

#[test]
fn on_primary_is_text_inside_primary_suppliers() {
    let mut b = button("go", [20.0, 140.0, 360.0, 48.0], "#2563EB", "Go", "#FEFEFE");
    let mut link = el("lk", [20.0, 200.0, 100.0, 20.0]);
    link.role = "link".to_string();
    link.children.push(text(
        "lk-t",
        [20.0, 200.0, 100.0, 20.0],
        "More",
        "#00AA00",
        16.0,
        400,
    ));
    let t = text(
        "plain",
        [20.0, 240.0, 100.0, 20.0],
        "x",
        "#111111",
        16.0,
        400,
    );
    b.children[0].style.color = Some(hex("#FEFEFE"));
    let t = infer_one(&capture(vec![b, link, t], "#FFFFFF"));
    assert_eq!(json_of(&t, "color.on-primary"), &json!("#FEFEFE"));
}

#[test]
fn same_colour_can_be_text_and_primary() {
    let c = capture(
        vec![
            text("t", [20.0, 20.0, 360.0, 24.0], "Hi", "#2563EB", 16.0, 400),
            button("go", [20.0, 80.0, 360.0, 48.0], "#2563EB", "Go", "#FFFFFF"),
        ],
        "#FFFFFF",
    );
    let t = infer_one(&c);
    assert_eq!(json_of(&t, "color.text"), &json!("#2563EB"));
    assert_eq!(json_of(&t, "color.primary"), &json!("#2563EB"));
}

fn derived(font: f64, h: f64) -> (f64, bool) {
    let mut t = text("t", [20.0, 20.0, 200.0, h], "Hi", "#111111", font, 400);
    t.style.line_height = None;
    let a = run(&capture(vec![t], "#FFFFFF"));
    let style = &a.styles[&vec![0]];
    let lh = match &style.typography {
        Some(TextStyleValue::Inline(t)) => t.line_height.unwrap(),
        _ => panic!("inline"),
    };
    (lh, style.line_height_estimated)
}

#[test]
fn derived_line_height_targets_1_4() {
    assert_eq!(derived(16.0, 72.0), (24.0, true));
    assert_eq!(derived(16.0, 48.0), (24.0, true));
    assert_eq!(derived(16.0, 19.0), (19.0, true));
    assert_eq!(derived(16.0, 100.0).0, 20.0);
    assert_eq!(derived(16.0, 10.0).0, 10.0);
    let captured = text("t", [20.0, 20.0, 200.0, 48.0], "Hi", "#111111", 16.0, 400);
    let a = run(&capture(vec![captured], "#FFFFFF"));
    assert!(!a.styles[&vec![0]].line_height_estimated);
}

fn width_for(stack: &str) -> Option<SizeValue> {
    width_at(stack, 120.0)
}

fn width_at(stack: &str, width: f64) -> Option<SizeValue> {
    let mut t = text("t", [20.0, 20.0, width, 24.0], "Hi", "#111111", 16.0, 400);
    t.style.font_family = Some(stack.to_string());
    let mut c = capture(vec![t], "#FFFFFF");
    c.elements[0].style.padding = Some([20.0, 20.0, 20.0, 20.0]);
    text_w(&run(&c))
}

#[test]
fn font_stack_resolution() {
    assert_eq!(
        width_for("system-ui, Inter, sans-serif"),
        Some(SizeValue::Px(120.0))
    );
    assert_eq!(width_at("Inter, sans-serif", 16.0), Some(SizeValue::Hug));
    assert_eq!(width_at("'Inter', sans-serif", 16.0), Some(SizeValue::Hug));
    assert_eq!(
        width_at("\"Custom\", \"inter\", serif", 16.0),
        Some(SizeValue::Hug)
    );
    assert_eq!(width_for("Custom, sans-serif"), Some(SizeValue::Px(120.0)));
    assert_eq!(width_for("Custom"), Some(SizeValue::Px(120.0)));
    assert_eq!(
        width_for("-apple-system, Inter"),
        Some(SizeValue::Px(120.0))
    );
    let mut t = text("t", [20.0, 20.0, 120.0, 24.0], "Hi", "#111111", 16.0, 400);
    t.style.font_family = None;
    let mut c = capture(vec![t], "#FFFFFF");
    c.elements[0].style.padding = Some([20.0, 20.0, 20.0, 20.0]);
    assert_eq!(text_w(&run(&c)), Some(SizeValue::Px(120.0)));
}

fn deep_reverse(e: &mut Element) {
    e.children.reverse();
    for c in &mut e.children {
        deep_reverse(c);
    }
}

#[test]
fn infer_is_deterministic_structural() {
    let base = screen_fixture();
    let other = capture(
        vec![
            text(
                "t",
                [20.0, 20.0, 360.0, 24.0],
                "Hello",
                "#111827",
                16.0,
                400,
            ),
            button("b", [20.0, 80.0, 360.0, 48.0], "#10B981", "Go", "#FFFFFF"),
        ],
        "#F9FAFB",
    );
    let mut flipped = base.clone();
    for e in &mut flipped.elements {
        deep_reverse(e);
    }
    let mut flipped_other = other.clone();
    for e in &mut flipped_other.elements {
        deep_reverse(e);
    }
    assert_ne!(flipped, base);
    assert_ne!(flipped_other, other);
    let tol = Tolerances::default();
    let none = Tokens::default();
    let (a1, a2) = (run(&base), run(&other));
    let (b1, b2) = (run(&flipped), run(&flipped_other));
    let reference = infer_tokens(&[&a1, &a2], &none, &tol);
    assert!(reference.tokens.len() > 8);
    assert_eq!(reference, infer_tokens(&[&a2, &a1], &none, &tol));
    assert_eq!(reference, infer_tokens(&[&b1, &b2], &none, &tol));
    assert_eq!(reference, infer_tokens(&[&b2, &b1], &none, &tol));
    assert_eq!(reference, infer_tokens(&[&a2, &b1], &none, &tol));
    assert_ne!(reference, infer_tokens(&[&a1], &none, &tol));
}

#[test]
fn match_resolves_aliases() {
    let t = tokens_from(json!({
        "$modes": ["light"],
        "color": {
            "alias": {"$type": "color", "$value": "{color.brand}"},
            "brand": {"$type": "color", "$value": "#2563EB"}
        }
    }));
    let mut a = run(&capture(vec![], "#2563EB"));
    match_tokens(&mut a, &t, "light", &Tolerances::default());
    assert_eq!(fill_of(&a, &[]), Some(color_ref("color.alias")));
}

#[test]
fn typography_family_mismatch_does_not_match() {
    let c = capture(
        vec![text(
            "t",
            [20.0, 20.0, 200.0, 24.0],
            "Hi",
            "#111111",
            16.0,
            400,
        )],
        "#FFFFFF",
    );
    let make = |family: &str| {
        tokens_from(json!({
            "$modes": ["light"],
            "type": {"body": {"$type": "typography", "$value": {"fontFamily": family, "fontSize": 16, "fontWeight": 400, "lineHeight": 24}}}
        }))
    };
    let mut a = run(&c);
    let used = match_tokens(&mut a, &make("Georgia"), "light", &Tolerances::default());
    assert!(matches!(
        a.styles[&vec![0]].typography,
        Some(TextStyleValue::Inline(_))
    ));
    assert!(used.unmatched.iter().any(|u| u.slot == Slot::Typography));
    let mut a = run(&c);
    match_tokens(&mut a, &make("Inter"), "light", &Tolerances::default());
    assert!(matches!(
        a.styles[&vec![0]].typography,
        Some(TextStyleValue::Token(_))
    ));
}

#[test]
fn role_and_numbered_cluster_ties_are_stable() {
    let c = capture(
        vec![
            text("a", [20.0, 20.0, 360.0, 24.0], "A", "#6B7280", 16.0, 400),
            text("b", [20.0, 60.0, 360.0, 24.0], "B", "#111111", 16.0, 400),
            el("deco", [20.0, 100.0, 40.0, 40.0]),
        ],
        "#FFFFFF",
    );
    let mut c = c;
    c.elements[0].children[2].style.background = Some(hex("#FF0000"));
    let mut flipped = c.clone();
    for e in &mut flipped.elements {
        deep_reverse(e);
    }
    let t1 = infer_one(&c);
    let t2 = infer_one(&flipped);
    assert_eq!(t1, t2);
    assert_eq!(json_of(&t1, "color.text"), &json!("#111111"));
    assert_eq!(json_of(&t1, "color.text-muted"), &json!("#6B7280"));
    assert_eq!(json_of(&t1, "color.c1"), &json!("#FF0000"));
}

#[test]
fn label_is_not_duplicated_when_it_equals_body() {
    let c = capture(
        vec![
            text("t", [20.0, 20.0, 360.0, 24.0], "Hi", "#111111", 16.0, 400),
            text("u", [20.0, 60.0, 360.0, 24.0], "Hi", "#111111", 16.0, 400),
            {
                let mut b = button("go", [20.0, 100.0, 360.0, 48.0], "#2563EB", "Go", "#FFFFFF");
                b.children[0].style.font_weight = Some(400);
                b
            },
        ],
        "#FFFFFF",
    );
    let a = run(&c);
    let t = infer_tokens(&[&a], &Tokens::default(), &Tolerances::default());
    assert!(has(&t, "type.body"));
    assert!(!has(&t, "type.label"));
    let mut a = a;
    apply_inferred(&mut a, &t);
    let label = &a.tree.root.children[2].children[0];
    assert!(matches!(
        a.styles[&label.path].typography,
        Some(TextStyleValue::Token(ref r)) if r.path() == "type.body"
    ));
}
