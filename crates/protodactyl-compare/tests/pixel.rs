use std::path::PathBuf;

use protodactyl_compare::{
    CompareInput, Finding, FindingKind, Matching, Normalized, PixelDiff, ReportImages, Severity,
    VisualOutcome, comparison_images, match_nodes, measure_visual, min_changed_pixels, normalize,
    pixel_diff,
};
use protodactyl_context::{ExportTarget, build_context};
use protodactyl_model::{
    Capture, DiskAssets, Project, ResolvedNode, ScreenRef, Target, Tolerances,
};
use protodactyl_render::{Image, RenderOptions, Rendered, decode_png, encode_png, render_screen};
use serde_json::{Value, json};

const DENSITY: f64 = 2.625;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pixel")
}

fn png_path(name: &str) -> PathBuf {
    root().join(format!("{name}.png"))
}

fn load_png(name: &str) -> Image {
    decode_png(&std::fs::read(png_path(name)).unwrap()).unwrap()
}

fn render(density: f64) -> (Project, Rendered) {
    let project = Project::load(&root()).unwrap();
    let assets = DiskAssets::new(root().join("design"));
    let opts = RenderOptions {
        scale: density,
        ..RenderOptions::default()
    };
    let rendered = render_screen(
        &project,
        &ScreenRef::parse("login").unwrap(),
        None,
        None,
        &assets,
        &opts,
    )
    .unwrap();
    (project, rendered)
}

fn text_of(node: &ResolvedNode, id: &str) -> Option<String> {
    if node.id == id {
        return node.text.clone();
    }
    node.children.iter().find_map(|c| text_of(c, id))
}

fn capture_json(rendered: &Rendered, density: f64) -> Value {
    let elements: Vec<Value> = rendered
        .layout
        .walk()
        .map(|b| {
            json!({
                "id": format!("mock-{}", b.id),
                "nativeType": "div",
                "role": "none",
                "bounds": [b.x, b.y, b.w, b.h],
                "text": text_of(&rendered.resolved.root, &b.id),
                "styleSource": "exact",
                "children": []
            })
        })
        .collect();
    json!({
        "schema": "protodactyl.capture/1",
        "source": "web",
        "screen": "login",
        "state": "default",
        "device": "pixel-8",
        "viewport": { "width": 412.0, "height": 915.0, "density": density },
        "systemUi": "excluded",
        "elements": elements
    })
}

struct Setup {
    project: Project,
    rendered: Rendered,
    normalized: Normalized,
    matching: Matching,
}

fn setup_at(density: f64) -> Setup {
    let (project, rendered) = render(density);
    let capture: Capture = serde_json::from_value(capture_json(&rendered, density)).unwrap();
    let assets = DiskAssets::new(root().join("design"));
    let sref = ScreenRef::parse("login").unwrap();
    let bundle = build_context(&project, &sref, ExportTarget::Web, None, &assets).unwrap();
    let input = CompareInput {
        project: &project,
        rendered: &rendered,
        capture: &capture,
        capture_image: None,
        target: Target::Web,
        tagging: &bundle.tagging,
    };
    let normalized = normalize(&input).unwrap();
    let matching = match_nodes(&normalized);
    Setup {
        project,
        rendered,
        normalized,
        matching,
    }
}

fn setup() -> Setup {
    setup_at(DENSITY)
}

fn visual(s: &Setup, capture: &Image, existing: &[Finding]) -> VisualOutcome {
    measure_visual(
        &s.normalized,
        &s.matching,
        &s.rendered.image,
        Some(capture),
        existing,
        &s.project.manifest.tolerances,
    )
}

fn visual_nodes(outcome: &VisualOutcome) -> Vec<String> {
    outcome
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Visual)
        .filter_map(|f| f.node.clone())
        .collect()
}

fn structural(node: &str) -> Finding {
    Finding {
        severity: Severity::Error,
        kind: FindingKind::Position,
        node: Some(node.to_string()),
        expected: json!({"x": 0, "y": 0}),
        actual: json!({"x": 6, "y": 0}),
        delta: None,
        token_expected: None,
        token_actual: None,
        hint: String::new(),
        element_index: None,
        slot: None,
        explained: [false; 2],
    }
}

fn device_box(s: &Setup, id: &str) -> [usize; 4] {
    let b = s
        .rendered
        .layout
        .walk()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("no box {id}"));
    [
        (b.x * DENSITY).round() as usize,
        (b.y * DENSITY).round() as usize,
        ((b.x + b.w) * DENSITY).round() as usize,
        ((b.y + b.h) * DENSITY).round() as usize,
    ]
}

fn px(image: &Image, x: usize, y: usize) -> [u8; 4] {
    let i = (y * image.width as usize + x) * 4;
    [
        image.rgba[i],
        image.rgba[i + 1],
        image.rgba[i + 2],
        image.rgba[i + 3],
    ]
}

fn put(image: &mut Image, x: usize, y: usize, value: [u8; 4]) {
    let i = (y * image.width as usize + x) * 4;
    image.rgba[i..i + 4].copy_from_slice(&value);
}

fn fill_box(image: &mut Image, b: [usize; 4], value: [u8; 4]) {
    for y in b[1]..b[3] {
        for x in b[0]..b[2] {
            put(image, x, y, value);
        }
    }
}

fn sample(image: &Image, x: f64, y: f64) -> [f64; 4] {
    let max_x = image.width as usize - 1;
    let max_y = image.height as usize - 1;
    let x0 = (x.floor().max(0.0) as usize).min(max_x);
    let y0 = (y.floor().max(0.0) as usize).min(max_y);
    let x1 = (x0 + 1).min(max_x);
    let y1 = (y0 + 1).min(max_y);
    let fx = x - x.floor();
    let fy = y - y.floor();
    let mut out = [0.0; 4];
    for (c, slot) in out.iter_mut().enumerate() {
        let top =
            f64::from(px(image, x0, y0)[c]) * (1.0 - fx) + f64::from(px(image, x1, y0)[c]) * fx;
        let bottom =
            f64::from(px(image, x0, y1)[c]) * (1.0 - fx) + f64::from(px(image, x1, y1)[c]) * fx;
        *slot = top * (1.0 - fy) + bottom * fy;
    }
    out
}

fn resample_text(s: &Setup, logical_shift: f64) -> Image {
    let source = &s.rendered.image;
    let mut out = source.clone();
    let shift = logical_shift * DENSITY;
    for id in ["title", "subtitle"] {
        let b = device_box(s, id);
        for y in b[1]..b[3] {
            for x in b[0]..b[2] {
                let v = sample(source, x as f64 - shift, y as f64 - shift);
                put(
                    &mut out,
                    x,
                    y,
                    [
                        v[0].round() as u8,
                        v[1].round() as u8,
                        v[2].round() as u8,
                        v[3].round() as u8,
                    ],
                );
            }
        }
    }
    out
}

fn moved_block(s: &Setup) -> Image {
    let mut out = s.rendered.image.clone();
    let b = device_box(s, "block");
    let ink = px(&s.rendered.image, (b[0] + b[2]) / 2, (b[1] + b[3]) / 2);
    let shift = (6.0 * DENSITY).round() as usize;
    fill_box(&mut out, b, [255, 255, 255, 255]);
    fill_box(&mut out, [b[0] + shift, b[1], b[2] + shift, b[3]], ink);
    out
}

fn decorated_card(s: &Setup) -> Image {
    let mut out = s.rendered.image.clone();
    fill_box(&mut out, device_box(s, "card"), [0xE1, 0x1D, 0x48, 255]);
    out
}

fn tinted_title(s: &Setup) -> Image {
    let mut out = s.rendered.image.clone();
    let b = device_box(s, "title");
    for y in b[1]..b[3] {
        for x in b[0]..b[2] {
            let p = px(&s.rendered.image, x, y);
            if p[0] > 250 && p[1] > 250 && p[2] > 250 {
                put(&mut out, x, y, [0xFB, 0xBF, 0x24, 255]);
            }
        }
    }
    out
}

fn write_png(name: &str, image: &Image) {
    std::fs::write(png_path(name), encode_png(image)).unwrap();
}

#[test]
fn bless_fixtures() {
    if std::env::var("BLESS").as_deref() != Ok("1") {
        return;
    }
    let s = setup();
    write_png("mockup", &s.rendered.image);
    write_png("capture-noise", &resample_text(&s, 0.5));
    write_png("capture-noise-wide", &resample_text(&s, 1.0));
    write_png("capture-moved", &moved_block(&s));
    write_png("capture-decoration", &decorated_card(&s));
    write_png("capture-text-defect", &tinted_title(&s));
}

fn threshold() -> f64 {
    Tolerances::default().pixel_threshold
}

#[test]
fn fixtures_match_a_fresh_render() {
    let s = setup();
    assert_eq!(load_png("mockup"), s.rendered.image);
}

#[test]
fn identical_images_no_diff() {
    let mockup = load_png("mockup");
    let same = pixel_diff(&mockup, &mockup, 0.1).unwrap();
    assert_eq!(same.count, 0);
    assert!(same.mask.iter().all(|m| !m));
    let changed = pixel_diff(&mockup, &load_png("capture-decoration"), 0.1).unwrap();
    assert!(changed.count > 20_000, "{}", changed.count);
    assert_eq!(changed.mask.iter().filter(|m| **m).count(), changed.count);
    let s = setup();
    assert!(visual(&s, &mockup, &[]).findings.is_empty());
}

#[test]
fn pixel_diff_sizes_must_match() {
    let a = Image {
        width: 2,
        height: 2,
        rgba: vec![0; 16],
    };
    let b = Image {
        width: 2,
        height: 3,
        rgba: vec![0; 24],
    };
    assert!(pixel_diff(&a, &b, 0.1).is_none());
    assert!(pixel_diff(&a, &a, 0.1).is_some());
}

#[test]
fn pixel_diff_threshold_and_antialiasing() {
    let flat = |v: u8| Image {
        width: 3,
        height: 3,
        rgba: [v, v, v, 255].repeat(9),
    };
    assert_eq!(pixel_diff(&flat(100), &flat(104), 0.1).unwrap().count, 0);
    assert_eq!(pixel_diff(&flat(100), &flat(200), 0.1).unwrap().count, 9);
    assert_eq!(pixel_diff(&flat(100), &flat(200), 0.9).unwrap().count, 0);
}

#[test]
fn moved_block_flags_region() {
    let s = setup();
    let capture = load_png("capture-moved");
    let diff = pixel_diff(&s.rendered.image, &capture, 0.1).unwrap();
    assert!(diff.count > 500, "{}", diff.count);
    let explained = visual(&s, &capture, &[structural("block")]);
    assert_eq!(visual_nodes(&explained), Vec::<String>::new());
    let control = visual(&s, &capture, &[]);
    assert_eq!(visual_nodes(&control), vec!["block".to_string()]);
}

#[test]
fn untagged_decoration_change_is_flagged_once() {
    let s = setup();
    let capture = load_png("capture-decoration");
    let outcome = visual(&s, &capture, &[]);
    assert_eq!(visual_nodes(&outcome), vec!["card".to_string()]);
    let f = &outcome.findings[0];
    assert_eq!(f.severity, Severity::Warn);
    assert!(f.hint.contains("`card`"), "{}", f.hint);
    let by_ancestor = visual(&s, &capture, &[structural("root")]);
    assert_eq!(visual_nodes(&by_ancestor), Vec::<String>::new());
    let by_other = visual(&s, &capture, &[structural("title")]);
    assert_eq!(visual_nodes(&by_other), vec!["card".to_string()]);
}

#[test]
fn a_visual_finding_on_a_token_shadow_names_the_token() {
    let mut s = setup();
    let capture = load_png("capture-decoration");
    let plain = visual(&s, &capture, &[]);
    assert_eq!(plain.findings[0].token_expected, None);
    assert!(!plain.findings[0].hint.contains("shadow comes from"));
    s.normalized
        .nodes
        .iter_mut()
        .find(|node| node.id == "card")
        .unwrap()
        .tokens
        .insert("effects[1]".to_string(), "elevation.md".to_string());
    let outcome = visual(&s, &capture, &[]);
    let finding = &outcome.findings[0];
    assert_eq!(finding.token_expected.as_deref(), Some("elevation.md"));
    assert!(
        finding
            .hint
            .contains("its shadow comes from the token `elevation.md`"),
        "{}",
        finding.hint
    );
}

#[test]
fn text_raster_noise_is_not_a_finding() {
    let s = setup();
    let mut margin = Vec::new();
    for name in ["capture-noise", "capture-noise-wide"] {
        let capture = load_png(name);
        let diff = pixel_diff(&s.rendered.image, &capture, 0.1).unwrap();
        assert!(
            diff.count > 200,
            "{name} must really differ: {}",
            diff.count
        );
        let outcome = visual(&s, &capture, &[]);
        assert_eq!(visual_nodes(&outcome), Vec::<String>::new(), "{name}");
        for id in ["title", "subtitle"] {
            let score = outcome.scores.iter().find(|r| r.node == id).unwrap();
            assert!(score.text);
            assert!(score.changed > 0, "{name} {id}");
            margin.push((name, id, score.score, score.non_text_changed));
        }
    }
    for (name, id, score, non_text) in &margin {
        println!("noise {name} {id} score={score:.4} nonText={non_text}");
    }
    let defect = visual(&s, &load_png("capture-text-defect"), &[]);
    assert_eq!(visual_nodes(&defect), vec!["title".to_string()]);
    let d = defect.scores.iter().find(|r| r.node == "title").unwrap();
    println!(
        "defect text score={:.4} nonText={}",
        d.score, d.non_text_changed
    );
    let worst = margin.iter().map(|m| m.2).fold(0.0, f64::max);
    assert!(worst < 0.05, "worst noise {worst}");
    assert!(d.score > 0.1, "defect {}", d.score);
    let c = visual(&s, &load_png("capture-decoration"), &[]);
    let card = c.scores.iter().find(|r| r.node == "card").unwrap();
    assert!(card.score > 0.1, "card {}", card.score);
    println!("defect decoration score={:.4}", card.score);
}

#[test]
fn text_weight_alone_does_not_bound_the_score() {
    let s = setup();
    let capture = load_png("capture-noise-wide");
    let outcome = visual(&s, &capture, &[]);
    assert!(outcome.scores.iter().all(|r| !r.flagged));
    let mut dense = s.rendered.image.clone();
    let b = device_box(&s, "subtitle");
    for y in b[1]..b[3] {
        for x in b[0]..b[2] {
            let v = (x + y * 3) % 100;
            if v < 48 {
                let shade = if v < 20 {
                    0
                } else if v < 34 {
                    40
                } else {
                    80
                };
                put(&mut dense, x, y, [shade, shade, shade, 255]);
            }
        }
    }
    let heavy = visual(&s, &dense, &[]);
    let sub = heavy.scores.iter().find(|r| r.node == "subtitle").unwrap();
    assert!(sub.score > threshold(), "ungated {}", sub.score);
    assert_eq!(sub.non_text_changed, 0);
    assert!(!sub.flagged);
    assert!(visual_nodes(&heavy).is_empty());
}

#[test]
fn ignored_regions_are_excluded() {
    let mut s = setup();
    let capture = load_png("capture-decoration");
    let card = s.rendered.layout.walk().find(|b| b.id == "card").unwrap();
    let before = visual(&s, &capture, &[]);
    assert_eq!(visual_nodes(&before), vec!["card".to_string()]);
    s.normalized
        .ignored_regions
        .push([card.x, card.y, card.w, card.h]);
    let after = visual(&s, &capture, &[]);
    assert!(visual_nodes(&after).is_empty());
    assert!(after.diff.as_ref().unwrap().count < before.diff.as_ref().unwrap().count);
    assert_eq!(after.diff.as_ref().unwrap().count, 0);
}

#[test]
fn size_mismatch_skips_with_note() {
    let s = setup();
    let small = Image {
        width: 10,
        height: 10,
        rgba: vec![255; 400],
    };
    let outcome = visual(&s, &small, &[]);
    assert!(outcome.diff.is_none());
    assert!(outcome.findings.is_empty());
    assert!(
        outcome.notes.iter().any(|n| n.contains("size")),
        "{:?}",
        outcome.notes
    );
}

#[test]
fn viewport_mismatch_skips_with_note() {
    let mut s = setup();
    s.normalized.viewport_mismatch = Some((360.0, 800.0));
    let outcome = visual(&s, &load_png("capture-decoration"), &[]);
    assert!(outcome.diff.is_none());
    assert!(outcome.findings.is_empty());
    assert!(
        outcome.notes.iter().any(|n| n.contains("viewport")),
        "{:?}",
        outcome.notes
    );
}

#[test]
fn structural_capture_has_no_pixel_diff() {
    let mut s = setup();
    s.normalized.structural = true;
    let outcome = measure_visual(
        &s.normalized,
        &s.matching,
        &s.rendered.image,
        None,
        &[],
        &s.project.manifest.tolerances,
    );
    assert!(outcome.diff.is_none());
    assert!(outcome.findings.is_empty());
    assert!(outcome.notes.is_empty());
}

#[test]
fn missing_capture_image_adds_a_note() {
    let s = setup();
    let outcome = measure_visual(
        &s.normalized,
        &s.matching,
        &s.rendered.image,
        None,
        &[],
        &s.project.manifest.tolerances,
    );
    assert!(outcome.diff.is_none());
    assert_eq!(outcome.notes.len(), 1);
}

#[test]
fn images_have_expected_sizes() {
    let mockup = Image {
        width: 10,
        height: 6,
        rgba: [10, 20, 30, 255].repeat(60),
    };
    let capture = Image {
        width: 10,
        height: 6,
        rgba: [200, 100, 50, 255].repeat(60),
    };
    let mut mask = vec![false; 60];
    mask[0] = true;
    mask[11] = true;
    let diff = PixelDiff {
        mask,
        count: 2,
        width: 10,
        height: 6,
    };
    let ReportImages {
        side_by_side: side,
        overlay,
        heatmap: heat,
    } = comparison_images(&mockup, &capture, &diff);
    assert_eq!((side.width, side.height), (36, 6));
    assert_eq!((overlay.width, overlay.height), (10, 6));
    assert_eq!((heat.width, heat.height), (10, 6));
    assert_eq!(px(&side, 0, 0), [10, 20, 30, 255]);
    assert_eq!(px(&side, 10, 0), [0x0A, 0x0A, 0x0A, 255]);
    assert_eq!(px(&side, 25, 0), [0x0A, 0x0A, 0x0A, 255]);
    assert_eq!(px(&side, 26, 0), [200, 100, 50, 255]);
    assert_eq!(px(&overlay, 3, 3), [105, 60, 40, 255]);
    assert_eq!(px(&heat, 0, 0), [0xF2, 0x6B, 0x6B, 255]);
    assert_eq!(px(&heat, 1, 1), [0xF2, 0x6B, 0x6B, 255]);
    assert_eq!(px(&heat, 5, 3), [3, 6, 9, 255]);
}

#[test]
fn comparison_images_are_deterministic() {
    let s = setup();
    let capture = load_png("capture-decoration");
    let diff = pixel_diff(&s.rendered.image, &capture, 0.1).unwrap();
    let a = comparison_images(&s.rendered.image, &capture, &diff);
    let b = comparison_images(&s.rendered.image, &capture, &diff);
    assert_eq!(a, b);
    assert_eq!(a.side_by_side.width, s.rendered.image.width * 2 + 16);
    assert_eq!(
        a.side_by_side.rgba.len(),
        (a.side_by_side.width * a.side_by_side.height * 4) as usize
    );
}

fn dot_outcome(density: f64, changed_logical: f64) -> VisualOutcome {
    let s = setup_at(density);
    let mut capture = s.rendered.image.clone();
    let b = s
        .rendered
        .layout
        .walk()
        .find(|b| b.id == "dot")
        .map(|b| [b.x, b.y, b.w, b.h])
        .unwrap();
    let x0 = (b[0] * density).round() as usize;
    let y0 = (b[1] * density).round() as usize;
    let x1 = ((b[0] + changed_logical) * density).round() as usize;
    let y1 = ((b[1] + changed_logical) * density).round() as usize;
    fill_box(&mut capture, [x0, y0, x1, y1], [0xE1, 0x1D, 0x48, 255]);
    visual(&s, &capture, &[])
}

#[test]
fn min_changed_gate_scales_with_density() {
    assert_eq!(min_changed_pixels(2.625), 12);
    assert_eq!(min_changed_pixels(1.0), 2);
    assert_eq!(min_changed_pixels(3.0), 16);
    assert_eq!(min_changed_pixels(0.01), 1);
}

#[test]
fn same_logical_glitch_is_flagged_at_density_1_and_3() {
    for density in [1.0, 3.0] {
        let outcome = dot_outcome(density, 2.0);
        assert_eq!(visual_nodes(&outcome), vec!["dot".to_string()], "{density}");
    }
}

#[test]
fn sub_gate_glitch_is_not_flagged_at_any_density() {
    for density in [2.625, 3.0] {
        let outcome = dot_outcome(density, 1.0);
        let dot = outcome.scores.iter().find(|r| r.node == "dot").unwrap();
        assert!(dot.score > threshold(), "{density}: {}", dot.score);
        assert_eq!(visual_nodes(&outcome), Vec::<String>::new(), "{density}");
    }
}

#[test]
#[ignore]
fn pixel_stage_timing() {
    let s = setup();
    let capture = load_png("capture-decoration");
    let runs = 5;
    let mut best = u128::MAX;
    for _ in 0..runs {
        let start = std::time::Instant::now();
        let outcome = visual(&s, &capture, &[]);
        assert!(outcome.diff.is_some());
        best = best.min(start.elapsed().as_millis());
    }
    println!("pixel stage best of {runs}: {best} ms");
    assert!(best < 500, "{best} ms");
}

#[test]
fn degenerate_text_box_does_not_panic() {
    let mut s = setup();
    let capture = s.rendered.image.clone();
    for node in s.normalized.nodes.iter_mut() {
        if node.text.is_some() {
            node.bounds = [
                node.bounds[0] + node.bounds[2],
                node.bounds[1],
                -40.0,
                node.bounds[3],
            ];
        }
    }
    let outcome = visual(&s, &capture, &[]);
    assert!(outcome.findings.is_empty());
    assert!(outcome.diff.is_some());
}
