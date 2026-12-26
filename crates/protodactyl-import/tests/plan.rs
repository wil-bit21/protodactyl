use std::collections::BTreeSet;
use std::path::Path;

use protodactyl_import::{
    AnalyseCtx, Analysis, ImportOpts, ImportPlan, TokenUse, analyse, apply_inferred, import_screen,
    infer_tokens, match_tokens, render_import_report, token_ops,
};
use protodactyl_model::validate::{Severity, validate};
use protodactyl_model::{
    Capture, CaptureSource, CapturedStyle, Color, DiskAssets, Element, ErrorCode, IdSource,
    ImportedMark, Node, NodeKind, Project, ScreenRef, StyleSource, SystemUi, Tokens, Tolerances,
    Viewport,
};
use protodactyl_ops::Op;
use protodactyl_ops::run::{WriteOpts, run_ops};
use protodactyl_render::{Image, RenderOptions, decode_png, render_screen};

fn hex(s: &str) -> Color {
    Color::parse_hex(s).unwrap()
}

fn el(id: Option<&str>, native: &str, bounds: [f64; 4]) -> Element {
    Element {
        id: id.map(str::to_string),
        native_type: native.to_string(),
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

fn txt(id: Option<&str>, bounds: [f64; 4], s: &str) -> Element {
    let mut e = el(id, "span", bounds);
    e.text = Some(s.to_string());
    e.style.color = Some(hex("#0F172A"));
    e.style.font_size = Some(16.0);
    e.style.font_weight = Some(400);
    e.style.font_family = Some("Inter".to_string());
    e.style.line_height = Some(24.0);
    e
}

fn button(id: Option<&str>, bounds: [f64; 4], label: &str) -> Element {
    let mut b = txt(id, bounds, label);
    b.native_type = "button".to_string();
    b.role = "button".to_string();
    b.style.background = Some(hex("#2563EB"));
    b.style.color = Some(hex("#FFFFFF"));
    b.style.radius = Some(12.0);
    b
}

fn capture_sized(children: Vec<Element>, w: f64, h: f64, density: f64) -> Capture {
    let mut root = el(Some("root"), "div", [0.0, 0.0, w, h]);
    root.style.background = Some(hex("#FFFFFF"));
    root.children = children;
    Capture {
        schema: "protodactyl.capture/1".to_string(),
        source: CaptureSource::Web,
        adapter: None,
        screen: "s".to_string(),
        state: "default".to_string(),
        device: "acme-tablet".to_string(),
        viewport: Viewport {
            width: w,
            height: h,
            density,
            safe_area: None,
        },
        image: None,
        system_ui: SystemUi::Excluded,
        elements: vec![root],
        device_info: None,
    }
}

fn capture(children: Vec<Element>) -> Capture {
    capture_sized(children, 400.0, 800.0, 1.0)
}

fn ctx(density: f64) -> AnalyseCtx {
    AnalyseCtx {
        tolerances: Tolerances::default(),
        known_families: vec!["Inter".to_string()],
        device: "acme-tablet".to_string(),
        density,
    }
}

fn opts() -> ImportOpts {
    ImportOpts {
        device: "acme-tablet".to_string(),
        created: "2026-12-11T00:00:00Z".to_string(),
        source: "web".to_string(),
        adapter: Some("protodactyl-web 1.0".to_string()),
        id_tag_prefix: String::new(),
        token_use: TokenUse::default(),
        inferred: None,
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn project_copy(keep_tokens: bool) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    copy_dir(&fixture, dir.path());
    if !keep_tokens {
        std::fs::remove_file(dir.path().join("design/tokens.json")).unwrap();
    }
    let project = Project::load(dir.path()).unwrap();
    (dir, project)
}

fn plan_for(project: &Project, c: &Capture, image: Option<&Image>, o: &ImportOpts) -> ImportPlan {
    let a = analyse(c, image, &ctx(c.viewport.density));
    import_screen(project, &a, image, "imported", o).unwrap()
}

fn root_of(plan: &ImportPlan) -> &Node {
    match &plan.ops[0] {
        Op::ScreenAdd { root: Some(r), .. } => r,
        other => panic!("unexpected op {other:?}"),
    }
}

fn apply(dir: &Path, ops: Vec<Op>, plan: &ImportPlan) -> protodactyl_model::Result<()> {
    run_ops(
        dir,
        ops,
        &WriteOpts {
            dry_run: false,
            restore: false,
            record: None,
            expect_rev: None,
            replace_assets_prefixes: Vec::new(),
        },
        &plan.assets,
    )
    .map(|_| ())
}

fn solid(w: u32, h: u32, rgba: [u8; 4]) -> Image {
    Image {
        width: w,
        height: h,
        rgba: (0..w * h).flat_map(|_| rgba).collect(),
    }
}

fn paint_rect(img: &mut Image, rect: [u32; 4], rgba: [u8; 4]) {
    for y in rect[1]..rect[1] + rect[3] {
        for x in rect[0]..rect[0] + rect[2] {
            let i = ((y * img.width + x) * 4) as usize;
            img.rgba[i..i + 4].copy_from_slice(&rgba);
        }
    }
}

fn screen_errors(project: &Project) -> Vec<String> {
    validate(project)
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

fn sample_children() -> Vec<Element> {
    let mut hero = el(Some("hero"), "img", [24.0, 100.0, 352.0, 120.0]);
    hero.role = "image".to_string();
    vec![
        txt(Some("title"), [24.0, 48.0, 352.0, 24.0], "Sign in"),
        hero,
        button(None, [24.0, 240.0, 352.0, 48.0], "Save"),
        button(None, [24.0, 304.0, 352.0, 48.0], "Save"),
        txt(None, [24.0, 368.0, 352.0, 24.0], "保存"),
    ]
}

fn sample_image() -> Image {
    let mut img = solid(400, 800, [255, 255, 255, 255]);
    paint_rect(&mut img, [24, 100, 352, 120], [200, 30, 40, 255]);
    img
}

#[test]
fn plan_validates_clean_with_matched_tokens() {
    let (dir, project) = project_copy(true);
    let c = capture(sample_children());
    let img = sample_image();
    let mut a = analyse(&c, Some(&img), &ctx(1.0));
    let used = match_tokens(&mut a, &project.tokens, "light", &Tolerances::default());
    assert!(!used.matched.is_empty());
    let mut o = opts();
    o.token_use = used;
    let plan = import_screen(&project, &a, Some(&img), "imported", &o).unwrap();
    assert_eq!(plan.assets.len(), 1);
    assert!(
        plan.assets
            .contains_key("assets/images/imported/imported/hero.png")
    );
    let json = serde_json::to_string(&serde_json::to_value(root_of(&plan)).unwrap()).unwrap();
    assert!(json.contains("{color.primary}"));
    assert!(json.contains("images/imported/imported/hero.png"));

    let before = screen_errors(&project);
    apply(dir.path(), plan.ops.clone(), &plan).unwrap();
    let after = Project::load(dir.path()).unwrap();
    assert!(after.screens.contains_key("imported"));
    assert_eq!(screen_errors(&after), before);
    assert!(screen_errors(&after).is_empty());

    let (dir2, _) = project_copy(true);
    let error = apply(
        dir2.path(),
        plan.ops.clone(),
        &ImportPlan {
            assets: Default::default(),
            ..plan.clone()
        },
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn plan_validates_clean_with_inferred_tokens() {
    let (dir, project) = project_copy(false);
    let before = screen_errors(&project);
    let c = capture(sample_children());
    let img = sample_image();
    let mut a = analyse(&c, Some(&img), &ctx(1.0));
    let inferred = infer_tokens(&[&a], &project.tokens, &Tolerances::default());
    assert!(!inferred.tokens.is_empty());
    apply_inferred(&mut a, &inferred);
    let mut o = opts();
    o.inferred = Some(inferred.clone());
    let plan = import_screen(&project, &a, Some(&img), "imported", &o).unwrap();
    let mut ops = token_ops(&inferred, &project.tokens).unwrap();
    assert_eq!(ops.len(), inferred.tokens.len());
    assert!(matches!(ops[0], Op::TokenSet { .. }));
    assert!(matches!(plan.ops[0], Op::ScreenAdd { .. }));
    assert_eq!(plan.ops.len(), 1);
    ops.extend(plan.ops.clone());
    apply(dir.path(), ops, &plan).unwrap();
    let after = Project::load(dir.path()).unwrap();
    assert!(after.tokens.get(&inferred.tokens[0].path).is_some());
    let new_errors: Vec<String> = screen_errors(&after)
        .into_iter()
        .filter(|e| !before.contains(e))
        .collect();
    assert!(new_errors.is_empty(), "{new_errors:?}");
    assert_eq!(plan.report.tokens.inferred.len(), inferred.tokens.len());

    let (dir3, _) = project_copy(false);
    let error = apply(dir3.path(), plan.ops.clone(), &plan).unwrap_err();
    assert_eq!(error.code, ErrorCode::ValidationFailed);
}

#[test]
fn token_ops_sorted_and_refuse_existing() {
    let (_dir, empty) = project_copy(false);
    let c = capture(sample_children());
    let a = analyse(&c, None, &ctx(1.0));
    let inferred = infer_tokens(&[&a], &empty.tokens, &Tolerances::default());
    let ops = token_ops(&inferred, &empty.tokens).unwrap();
    let paths: Vec<String> = ops
        .iter()
        .map(|op| match op {
            Op::TokenSet {
                path, mode, kind, ..
            } => {
                assert!(mode.is_none());
                assert!(kind.is_some());
                path.clone()
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(paths.len() >= 2);
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted);

    let mut taken = Tokens::default();
    let mut copy = Tokens::default();
    inferred.write_into(&mut copy).unwrap();
    taken
        .set(
            &inferred.tokens[0].path,
            copy.get(&inferred.tokens[0].path).unwrap().clone(),
        )
        .unwrap();
    let error = token_ops(&inferred, &taken).unwrap_err();
    assert_eq!(error.code, ErrorCode::DuplicateId);
}

#[test]
fn tags_are_kept() {
    let (_dir, project) = project_copy(true);
    let kids = vec![
        txt(Some("title"), [0.0, 0.0, 100.0, 20.0], "A"),
        txt(Some("email.input"), [0.0, 20.0, 100.0, 20.0], "B"),
        txt(Some("app-submit"), [0.0, 40.0, 100.0, 20.0], "C"),
        txt(Some("signInButton"), [0.0, 60.0, 100.0, 20.0], "D"),
        txt(Some("1st_item"), [0.0, 80.0, 100.0, 20.0], "E"),
        txt(Some("Email-Input"), [0.0, 100.0, 100.0, 20.0], "F"),
        txt(None, [0.0, 120.0, 100.0, 20.0], "email input"),
    ];
    let c = capture(kids);
    let mut o = opts();
    o.id_tag_prefix = "app-".to_string();
    let plan = plan_for(&project, &c, None, &o);
    let root = root_of(&plan);
    let ids: Vec<&str> = root.children.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "title",
            "email-input",
            "submit",
            "signinbutton",
            "n1st-item",
            "email-input-2",
            "email-input-3"
        ]
    );
    assert_eq!(root.id.as_str(), "root");
    assert!(root.id_source.is_none());
    assert!(root.children[..6].iter().all(|n| n.id_source.is_none()));
    assert_eq!(root.children[6].id_source, Some(IdSource::Generated));
    let aliases: Vec<(String, String)> = plan
        .report
        .tag_aliases
        .iter()
        .map(|a| (a.tag.clone(), a.id.clone()))
        .collect();
    assert_eq!(
        aliases,
        vec![
            ("email.input".to_string(), "email-input".to_string()),
            ("app-submit".to_string(), "submit".to_string()),
            ("signInButton".to_string(), "signinbutton".to_string()),
            ("1st_item".to_string(), "n1st-item".to_string()),
            ("Email-Input".to_string(), "email-input-2".to_string()),
        ]
    );
    assert!(!aliases.iter().any(|(t, _)| t == "title"));
}

#[test]
fn untagged_root_is_called_root_and_tagged_root_keeps_tag() {
    let (_dir, project) = project_copy(true);
    let mut c = capture(vec![txt(Some("root"), [0.0, 0.0, 100.0, 20.0], "A")]);
    c.elements[0].id = None;
    let plan = plan_for(&project, &c, None, &opts());
    let root = root_of(&plan);
    assert_eq!(root.id.as_str(), "root");
    assert_eq!(root.children[0].id.as_str(), "root-2");

    let mut c = capture(vec![txt(Some("a"), [0.0, 0.0, 100.0, 20.0], "A")]);
    c.elements[0].id = Some("Home.Screen".to_string());
    let plan = plan_for(&project, &c, None, &opts());
    assert_eq!(root_of(&plan).id.as_str(), "home-screen");
}

#[test]
fn generated_ids_are_unique_and_ascii() {
    let (_dir, project) = project_copy(true);
    let c = capture(sample_children());
    let img = sample_image();
    let plan = plan_for(&project, &c, Some(&img), &opts());
    let root = root_of(&plan);
    let all: Vec<&Node> = root.walk().collect();
    let ids: Vec<&str> = all.iter().map(|n| n.id.as_str()).collect();
    let unique: BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len());
    for id in &ids {
        assert!(id.len() <= 40);
        assert!(id.starts_with(|c: char| c.is_ascii_lowercase()));
        assert!(
            id.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
    }
    assert!(ids.contains(&"save-button"));
    assert!(ids.contains(&"save-button-2"));
    let text = all.iter().find(|n| n.id.as_str() == "text").unwrap();
    assert_eq!(text.text.as_deref(), Some("保存"));
    assert_eq!(text.id_source, Some(IdSource::Generated));
    assert_eq!(text.r#type, NodeKind::Text);
    let hero = all.iter().find(|n| n.id.as_str() == "hero").unwrap();
    assert_eq!(hero.id_source, None);
    let generated: BTreeSet<&str> = plan
        .report
        .generated_ids
        .iter()
        .map(|g| g.id.as_str())
        .collect();
    assert!(generated.contains("save-button"));
    assert!(generated.contains("text"));
    assert!(!generated.contains("hero"));
    let g = plan
        .report
        .generated_ids
        .iter()
        .find(|g| g.id == "text")
        .unwrap();
    assert_eq!(g.bounds, Some([24.0, 368.0, 352.0, 24.0]));
    assert_eq!(g.native_type, "span");
}

#[test]
fn text_less_fallbacks_count_per_base() {
    let (_dir, project) = project_copy(true);
    let kids = vec![
        el(None, "View", [0.0, 0.0, 100.0, 20.0]),
        el(None, "View", [0.0, 30.0, 100.0, 20.0]),
        txt(None, [0.0, 60.0, 100.0, 20.0], "漢字"),
        txt(None, [0.0, 90.0, 100.0, 20.0], "かな"),
        txt(
            None,
            [0.0, 120.0, 100.0, 20.0],
            "A very long label that keeps going and going on",
        ),
        txt(None, [0.0, 150.0, 100.0, 20.0], "2024 report"),
    ];
    let plan = plan_for(&project, &capture(kids), None, &opts());
    let ids: Vec<&str> = root_of(&plan)
        .children
        .iter()
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(
        ids,
        vec![
            "view",
            "view-2",
            "text",
            "text-2",
            "a-very-long",
            "n2024-report"
        ]
    );
}

#[test]
fn image_is_cropped() {
    let (_dir, project) = project_copy(true);
    let mut hero = el(Some("hero"), "img", [10.0, 20.0, 30.0, 40.0]);
    hero.role = "image".to_string();
    let mut icon = el(Some("icon"), "svg", [60.0, 20.0, 20.0, 20.0]);
    icon.role = "none".to_string();
    let plain = el(Some("plain"), "div", [10.0, 80.0, 30.0, 40.0]);
    let c = capture_sized(vec![hero, icon, plain], 100.0, 200.0, 2.0);
    let mut img = solid(200, 400, [0, 0, 255, 255]);
    paint_rect(&mut img, [20, 40, 60, 80], [255, 0, 0, 255]);
    paint_rect(&mut img, [120, 40, 40, 40], [0, 255, 0, 255]);
    let plan = plan_for(&project, &c, Some(&img), &opts());
    assert_eq!(
        plan.assets.keys().cloned().collect::<Vec<_>>(),
        vec![
            "assets/images/imported/imported/hero.png".to_string(),
            "assets/images/imported/imported/icon.png".to_string()
        ]
    );
    let hero_png = decode_png(&plan.assets["assets/images/imported/imported/hero.png"]).unwrap();
    assert_eq!((hero_png.width, hero_png.height), (60, 80));
    for px in hero_png.rgba.chunks(4) {
        assert_eq!(px, [255, 0, 0, 255]);
    }
    let icon_png = decode_png(&plan.assets["assets/images/imported/imported/icon.png"]).unwrap();
    assert_eq!((icon_png.width, icon_png.height), (40, 40));
    assert!(icon_png.rgba.chunks(4).all(|px| px == [0, 255, 0, 255]));
    let root = root_of(&plan);
    let hero_node = root.find("hero").unwrap();
    assert_eq!(hero_node.r#type, NodeKind::Image);
    assert_eq!(
        hero_node.src.as_deref(),
        Some("images/imported/imported/hero.png")
    );
    assert!(root.find("plain").unwrap().src.is_none());
    assert_eq!(plan.report.assets.len(), 2);
}

#[test]
fn image_without_screenshot_becomes_plain_frame() {
    let (dir, project) = project_copy(true);
    let mut hero = el(Some("hero"), "img", [10.0, 20.0, 30.0, 40.0]);
    hero.role = "image".to_string();
    let c = capture(vec![hero]);
    let plan = plan_for(&project, &c, None, &opts());
    assert!(plan.assets.is_empty());
    let node = root_of(&plan).find("hero").unwrap();
    assert_eq!(node.r#type, NodeKind::Frame);
    assert!(node.src.is_none());
    apply(dir.path(), plan.ops.clone(), &plan).unwrap();
}

fn rows(n: usize) -> Capture {
    let kids: Vec<Element> = (0..n)
        .map(|i| {
            let y = 10.0 + 60.0 * i as f64;
            let mut row = el(None, "li", [0.0, y, 400.0, 50.0]);
            row.style.background = Some(hex("#F1F5F9"));
            row.children = vec![
                txt(None, [10.0, y + 5.0, 200.0, 20.0], &format!("Item {i}")),
                txt(None, [10.0, y + 28.0, 200.0, 18.0], "Detail"),
            ];
            row
        })
        .collect();
    capture(kids)
}

#[test]
fn candidates_found_for_repeated_rows() {
    let (_dir, project) = project_copy(true);
    let plan = plan_for(&project, &rows(5), None, &opts());
    assert_eq!(plan.report.candidates.len(), 1);
    let cand = &plan.report.candidates[0];
    assert_eq!(cand.count, 5);
    assert_eq!(cand.nodes.len(), 5);
    let root = root_of(&plan);
    for id in &cand.nodes {
        let row = root.find(id).unwrap();
        assert_eq!(row.children.len(), 2);
    }
    let rows3 = plan_for(&project, &rows(3), None, &opts());
    assert_eq!(rows3.report.candidates.len(), 1);
    let negative = plan_for(&project, &rows(2), None, &opts());
    assert!(negative.report.candidates.is_empty());
    let leaves = capture(vec![
        txt(None, [0.0, 0.0, 100.0, 20.0], "a"),
        txt(None, [0.0, 30.0, 100.0, 20.0], "b"),
        txt(None, [0.0, 60.0, 100.0, 20.0], "c"),
        txt(None, [0.0, 90.0, 100.0, 20.0], "d"),
    ]);
    assert!(
        plan_for(&project, &leaves, None, &opts())
            .report
            .candidates
            .is_empty()
    );
}

#[test]
fn spacers_have_ids_and_compare_ignore() {
    let (_dir, project) = project_copy(true);
    let kids = vec![
        el(Some("a"), "div", [0.0, 0.0, 400.0, 20.0]),
        el(Some("b"), "div", [0.0, 36.0, 400.0, 20.0]),
        el(Some("c"), "div", [0.0, 92.0, 400.0, 20.0]),
        el(Some("d"), "div", [0.0, 128.0, 400.0, 20.0]),
    ];
    let plan = plan_for(&project, &capture(kids), None, &opts());
    let root = root_of(&plan);
    let ids: Vec<&str> = root.children.iter().map(|n| n.id.as_str()).collect();
    assert!(ids.contains(&"spacer"));
    let spacer_positions: Vec<usize> = ids
        .iter()
        .enumerate()
        .filter(|(_, id)| id.starts_with("spacer"))
        .map(|(i, _)| i)
        .collect();
    assert!(!spacer_positions.is_empty());
    for i in &spacer_positions {
        let s = &root.children[*i];
        assert!(s.compare.as_ref().unwrap().ignore);
        assert!(s.id_source.is_none());
        assert!(s.size.as_ref().unwrap().h.is_some());
    }
    let non_spacers: Vec<&str> = ids
        .iter()
        .copied()
        .filter(|i| !i.starts_with("spacer"))
        .collect();
    assert_eq!(non_spacers, vec!["a", "b", "c", "d"]);
    let first = spacer_positions[0];
    assert_eq!(ids[first + 1], "c");
    let unique: BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len());
}

#[test]
fn sampled_and_shadow_are_reported() {
    let (_dir, project) = project_copy(true);
    let mut card = el(Some("card"), "div", [20.0, 20.0, 200.0, 100.0]);
    card.style_source = StyleSource::None;
    card.style.shadow = Some(true);
    let mut plain = el(Some("plain"), "div", [20.0, 140.0, 200.0, 100.0]);
    plain.style.background = Some(hex("#FFFFFF"));
    let c = capture(vec![card, plain]);
    let mut img = solid(400, 800, [255, 255, 255, 255]);
    paint_rect(&mut img, [20, 20, 200, 100], [10, 120, 60, 255]);
    let plan = plan_for(&project, &c, Some(&img), &opts());
    let root = root_of(&plan);
    let card = root.find("card").unwrap();
    assert_eq!(card.imported, Some(ImportedMark::Sampled));
    assert_eq!(card.effects.len(), 1);
    assert_eq!(root.find("plain").unwrap().imported, None);
    assert!(plan.report.sampled.contains(&"card".to_string()));
    assert!(!plan.report.sampled.contains(&"plain".to_string()));
    assert_eq!(plan.report.shadows, vec!["card".to_string()]);
    assert!(
        plan.report
            .notes
            .iter()
            .any(|n| n == "background images are not imported")
    );
    let (_, md) = render_import_report(&plan.report);
    assert!(md.contains("card: shadow: parameters unknown"));
}

#[test]
fn text_with_visual_style_becomes_frame_with_text_child() {
    let (_dir, project) = project_copy(true);
    let c = capture(vec![button(
        Some("go"),
        [24.0, 24.0, 200.0, 48.0],
        "Go now",
    )]);
    let plan = plan_for(&project, &c, None, &opts());
    let go = root_of(&plan).find("go").unwrap();
    assert_eq!(go.r#type, NodeKind::Frame);
    assert_eq!(go.role, Some(protodactyl_model::Role::Button));
    assert!(go.fill.is_some());
    assert!(go.text.is_none());
    assert_eq!(go.children.len(), 1);
    let label = &go.children[0];
    assert_eq!(label.r#type, NodeKind::Text);
    assert_eq!(label.text.as_deref(), Some("Go now"));
    assert_eq!(label.id.as_str(), "go-now");
    assert_eq!(label.id_source, Some(IdSource::Generated));
    assert!(label.fill.is_some());
}

#[test]
fn report_markdown_lists_generated_ids_and_low_confidence() {
    let (_dir, project) = project_copy(true);
    let mut unknown = txt(None, [24.0, 100.0, 150.0, 20.0], "Fancy");
    unknown.style.font_family = Some("Zapfino".to_string());
    let c = capture(vec![
        txt(Some("title"), [24.0, 48.0, 352.0, 24.0], "Sign in"),
        unknown,
        button(None, [24.0, 240.0, 352.0, 48.0], "Save"),
    ]);
    let plan = plan_for(&project, &c, None, &opts());
    let (json, md) = render_import_report(&plan.report);
    assert!(md.starts_with("# Import report: imported"));
    assert!(md.contains("save-button"));
    assert!(md.contains("| fancy | span | Fancy |"));
    assert!(md.contains("(low confidence)"));
    assert!(md.contains("low confidence: font not available"));
    assert!(md.contains("background images are not imported"));
    let value: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(value["screen"], "imported");
    assert_eq!(value["created"], "2026-12-11T00:00:00Z");
    assert!(value["generatedIds"].as_array().unwrap().len() >= 2);
    assert!(value["tagAliases"].is_array());
    assert!(value["tokens"]["matched"].is_number());
    assert_eq!(value["adapter"], "protodactyl-web 1.0");

    let clean = plan_for(
        &project,
        &capture(vec![txt(
            Some("title"),
            [24.0, 48.0, 352.0, 24.0],
            "Sign in",
        )]),
        None,
        &opts(),
    );
    let (_, md_clean) = render_import_report(&clean.report);
    assert!(!md_clean.contains("(low confidence)"));
    assert!(md_clean.contains("## Low-confidence containers\n\nNone."));
}

#[test]
fn plan_is_deterministic() {
    let (_dir, project) = project_copy(true);
    let c = capture(sample_children());
    let img = sample_image();
    let build = || -> Analysis { analyse(&c, Some(&img), &ctx(1.0)) };
    let first = import_screen(&project, &build(), Some(&img), "imported", &opts()).unwrap();
    let second = import_screen(&project, &build(), Some(&img), "imported", &opts()).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.assets, second.assets);
    assert_eq!(
        render_import_report(&first.report),
        render_import_report(&second.report)
    );
    assert!(!first.assets.is_empty());
}

#[test]
fn import_screen_rejects_existing_screen_and_unknown_device() {
    let (_dir, project) = project_copy(true);
    let c = capture(sample_children());
    let a = analyse(&c, None, &ctx(1.0));
    let error = import_screen(&project, &a, None, "home", &opts()).unwrap_err();
    assert_eq!(error.code, ErrorCode::DuplicateId);
    let mut o = opts();
    o.device = "no-such-device".to_string();
    let error = import_screen(&project, &a, None, "imported", &o).unwrap_err();
    assert_eq!(error.code, ErrorCode::DeviceNotFound);
}

#[test]
fn round_trip_geometry_matches_capture() {
    let (dir, project) = project_copy(true);
    let mut hero = el(Some("hero"), "img", [40.0, 100.0, 300.0, 150.0]);
    hero.role = "image".to_string();
    let c = capture_sized(
        vec![
            txt(Some("title"), [40.0, 40.0, 300.0, 24.0], "Sign in"),
            hero,
            el(Some("footer"), "div", [40.0, 286.0, 300.0, 60.0]),
        ],
        800.0,
        1280.0,
        1.0,
    );
    let img = solid(800, 1280, [90, 90, 90, 255]);
    let plan = plan_for(&project, &c, Some(&img), &opts());
    apply(dir.path(), plan.ops.clone(), &plan).unwrap();
    let loaded = Project::load(dir.path()).unwrap();
    let assets = DiskAssets::new(loaded.design_dir());
    let rendered = render_screen(
        &loaded,
        &ScreenRef::parse("imported").unwrap(),
        None,
        None,
        &assets,
        &RenderOptions {
            system_ui: false,
            ..RenderOptions::default()
        },
    )
    .unwrap();
    for (id, expected) in [
        ("hero", [40.0, 100.0, 300.0, 150.0]),
        ("footer", [40.0, 286.0, 300.0, 60.0]),
    ] {
        let b = rendered.layout.find(id).unwrap();
        for (got, want) in [b.x, b.y, b.w, b.h].into_iter().zip(expected) {
            assert!((got - want).abs() <= 2.0, "{id}: {got} vs {want}");
        }
    }
    let wrong = rendered.layout.find("footer").unwrap();
    assert!((wrong.y - 100.0).abs() > 2.0);
}

fn ids_of(plan: &ImportPlan) -> Vec<String> {
    root_of(plan)
        .children
        .iter()
        .map(|n| n.id.to_string())
        .collect()
}

fn alias_pairs(plan: &ImportPlan) -> Vec<(String, String)> {
    plan.report
        .tag_aliases
        .iter()
        .map(|a| (a.tag.clone(), a.id.clone()))
        .collect()
}

#[test]
fn valid_tags_reserve_their_ids_before_normalised_ones() {
    let (_dir, project) = project_copy(true);
    let kids = vec![
        txt(Some("Save"), [0.0, 0.0, 100.0, 20.0], "A"),
        txt(Some("save"), [0.0, 30.0, 100.0, 20.0], "B"),
        txt(Some("save-2"), [0.0, 60.0, 100.0, 20.0], "C"),
    ];
    let plan = plan_for(&project, &capture(kids), None, &opts());
    assert_eq!(ids_of(&plan), vec!["save-3", "save", "save-2"]);
    assert_eq!(
        alias_pairs(&plan),
        vec![("Save".to_string(), "save-3".to_string())]
    );
    let dup = vec![
        txt(Some("a"), [0.0, 0.0, 100.0, 20.0], "A"),
        txt(Some("a"), [0.0, 30.0, 100.0, 20.0], "B"),
        txt(Some("a-2"), [0.0, 60.0, 100.0, 20.0], "C"),
    ];
    let plan = plan_for(&project, &capture(dup), None, &opts());
    assert_eq!(ids_of(&plan), vec!["a", "a-3", "a-2"]);
}

#[test]
fn unusable_tags_are_listed_with_their_generated_id() {
    let (_dir, project) = project_copy(true);
    let kids = vec![
        txt(Some("日本語"), [0.0, 0.0, 100.0, 20.0], "Hello"),
        txt(Some("---"), [0.0, 30.0, 100.0, 20.0], "World"),
    ];
    let plan = plan_for(&project, &capture(kids), None, &opts());
    assert_eq!(ids_of(&plan), vec!["hello", "world"]);
    assert_eq!(
        alias_pairs(&plan),
        vec![
            ("日本語".to_string(), "hello".to_string()),
            ("---".to_string(), "world".to_string())
        ]
    );
    assert!(
        root_of(&plan)
            .children
            .iter()
            .all(|n| n.id_source == Some(IdSource::Generated))
    );
}

#[test]
fn tag_wins_over_generated_save_button() {
    let (_dir, project) = project_copy(true);
    let kids = vec![
        button(None, [0.0, 0.0, 200.0, 40.0], "Save"),
        button(Some("save-button"), [0.0, 60.0, 200.0, 40.0], "Other"),
    ];
    let plan = plan_for(&project, &capture(kids), None, &opts());
    assert_eq!(ids_of(&plan), vec!["save-button-2", "save-button"]);
    assert_eq!(root_of(&plan).children[1].id_source, None);
    assert!(alias_pairs(&plan).is_empty());
}

#[test]
fn leading_digits_and_truncation_stay_within_40() {
    let (_dir, project) = project_copy(true);
    let digits = "1".repeat(45);
    let long_a = format!("{} {} tail", "a".repeat(20), "b".repeat(20));
    let long_b = format!("{} {} other", "a".repeat(20), "b".repeat(20));
    let kids = vec![
        txt(None, [0.0, 0.0, 100.0, 20.0], &digits),
        txt(None, [0.0, 30.0, 100.0, 20.0], &long_a),
        txt(None, [0.0, 60.0, 100.0, 20.0], &long_b),
        txt(None, [0.0, 90.0, 100.0, 20.0], "🙂🎉"),
        txt(None, [0.0, 120.0, 100.0, 20.0], "🚀"),
    ];
    let plan = plan_for(&project, &capture(kids), None, &opts());
    let ids = ids_of(&plan);
    assert_eq!(ids[0], format!("n{}", "1".repeat(39)));
    assert_eq!(ids[1].len(), 40);
    assert_eq!(ids[2].len(), 40);
    assert!(ids[2].ends_with("-3") || ids[2].ends_with("-2"));
    assert_ne!(ids[1], ids[2]);
    assert_eq!(&ids[3..], ["text", "text-2"]);
    for id in &ids {
        assert!(id.len() <= 40);
        assert!(protodactyl_model::NodeId::new(id).is_ok());
    }
}

#[test]
fn tagged_spacer_pushes_spacer_frames_to_spacer_2() {
    let (_dir, project) = project_copy(true);
    let kids = vec![
        el(Some("spacer"), "div", [0.0, 0.0, 400.0, 20.0]),
        el(Some("b"), "div", [0.0, 36.0, 400.0, 20.0]),
        el(Some("c"), "div", [0.0, 92.0, 400.0, 20.0]),
        el(Some("d"), "div", [0.0, 128.0, 400.0, 20.0]),
    ];
    let plan = plan_for(&project, &capture(kids), None, &opts());
    let ids = ids_of(&plan);
    assert_eq!(ids.iter().filter(|i| *i == "spacer").count(), 1);
    assert!(ids.contains(&"spacer-2".to_string()));
    let tagged = root_of(&plan).find("spacer").unwrap();
    assert!(tagged.compare.is_none());
    let frame = root_of(&plan).find("spacer-2").unwrap();
    assert!(frame.compare.as_ref().unwrap().ignore);
}

#[test]
fn asset_paths_are_per_screen() {
    let (_dir, project) = project_copy(true);
    let mut c1 = el(Some("c"), "img", [10.0, 20.0, 30.0, 40.0]);
    c1.role = "image".to_string();
    let mut c2 = el(Some("b-c"), "img", [10.0, 20.0, 30.0, 40.0]);
    c2.role = "image".to_string();
    let img = solid(100, 200, [1, 2, 3, 255]);
    let first = import_screen(
        &project,
        &analyse(
            &capture_sized(vec![c1], 100.0, 200.0, 1.0),
            Some(&img),
            &ctx(1.0),
        ),
        Some(&img),
        "a-b",
        &opts(),
    )
    .unwrap();
    let second = import_screen(
        &project,
        &analyse(
            &capture_sized(vec![c2], 100.0, 200.0, 1.0),
            Some(&img),
            &ctx(1.0),
        ),
        Some(&img),
        "a",
        &opts(),
    )
    .unwrap();
    let k1: Vec<&String> = first.assets.keys().collect();
    let k2: Vec<&String> = second.assets.keys().collect();
    assert_eq!(k1, vec!["assets/images/imported/a-b/c.png"]);
    assert_eq!(k2, vec!["assets/images/imported/a/b-c.png"]);
    assert_eq!(
        root_of(&first).find("c").unwrap().src.as_deref(),
        Some("images/imported/a-b/c.png")
    );
}

#[test]
fn crop_size_follows_pixels_when_clamped_and_rounds_consistently() {
    let (_dir, project) = project_copy(true);
    let mut edge = el(Some("edge"), "img", [90.0, 20.0, 20.0, 40.0]);
    edge.role = "image".to_string();
    let mut odd = el(Some("odd"), "img", [10.3, 80.0, 30.4, 20.0]);
    odd.role = "image".to_string();
    let c = capture_sized(vec![edge, odd], 100.0, 200.0, 2.0);
    let img = solid(200, 400, [5, 6, 7, 255]);
    let plan = plan_for(&project, &c, Some(&img), &opts());
    let root = root_of(&plan);
    let edge_png = decode_png(&plan.assets["assets/images/imported/imported/edge.png"]).unwrap();
    assert_eq!((edge_png.width, edge_png.height), (20, 80));
    let size = root.find("edge").unwrap().size.clone().unwrap();
    assert_eq!(size.w, Some(protodactyl_model::SizeValue::Px(10.0)));
    assert_eq!(size.h, Some(protodactyl_model::SizeValue::Px(40.0)));
    let odd_png = decode_png(&plan.assets["assets/images/imported/imported/odd.png"]).unwrap();
    assert_eq!((odd_png.width, odd_png.height), (61, 40));
    let odd_size = root.find("odd").unwrap().size.clone().unwrap();
    assert_ne!(odd_size.w, Some(protodactyl_model::SizeValue::Px(30.5)));
}

#[test]
fn image_with_tagged_children_is_not_cropped() {
    let (dir, project) = project_copy(true);
    let mut svg = el(Some("logo"), "svg", [10.0, 20.0, 60.0, 40.0]);
    svg.children = vec![el(Some("logo-mark"), "path", [12.0, 22.0, 20.0, 20.0])];
    let mut plain = el(Some("plain-img"), "img", [10.0, 80.0, 30.0, 30.0]);
    plain.children = vec![el(None, "path", [10.0, 80.0, 10.0, 10.0])];
    let c = capture_sized(vec![svg, plain], 100.0, 200.0, 1.0);
    let img = solid(100, 200, [9, 9, 9, 255]);
    let plan = plan_for(&project, &c, Some(&img), &opts());
    let root = root_of(&plan);
    let logo = root.find("logo").unwrap();
    assert_eq!(logo.r#type, NodeKind::Frame);
    assert!(logo.find("logo-mark").is_some());
    assert_eq!(root.find("plain-img").unwrap().r#type, NodeKind::Image);
    assert_eq!(
        plan.assets.keys().cloned().collect::<Vec<_>>(),
        vec!["assets/images/imported/imported/plain-img.png".to_string()]
    );
    assert!(
        plan.report
            .notes
            .iter()
            .any(|n| n == "image with tagged children not cropped")
    );
    apply(dir.path(), plan.ops.clone(), &plan).unwrap();

    let without = plan_for(
        &project,
        &capture(vec![el(Some("x"), "div", [0.0, 0.0, 10.0, 10.0])]),
        None,
        &opts(),
    );
    assert!(
        !without
            .report
            .notes
            .iter()
            .any(|n| n == "image with tagged children not cropped")
    );
}

#[test]
fn unmatched_uses_nearest_emitted_ancestor() {
    let (_dir, project) = project_copy(true);
    let mut svg = el(Some("logo"), "svg", [10.0, 20.0, 60.0, 40.0]);
    svg.children = vec![el(None, "path", [12.0, 22.0, 20.0, 20.0])];
    let c = capture_sized(vec![svg], 100.0, 200.0, 1.0);
    let img = solid(100, 200, [9, 9, 9, 255]);
    let a = analyse(&c, Some(&img), &ctx(1.0));
    let mut o = opts();
    o.token_use.unmatched.push(protodactyl_import::UseEntry {
        node: vec![0, 0],
        slot: protodactyl_import::Slot::Fill,
        value: "#123456".to_string(),
        token: None,
    });
    let plan = import_screen(&project, &a, Some(&img), "imported", &o).unwrap();
    assert_eq!(plan.report.tokens.unmatched.len(), 1);
    assert_eq!(plan.report.tokens.unmatched[0].node, "logo");
}

#[test]
fn markdown_escapes_every_captured_string() {
    use protodactyl_import::{
        Candidate, ContainerNote, GeneratedId, ImportReport, InferredUse, TagAlias, TokenReport,
        UnmatchedUse,
    };
    let evil = "a|b `x`\n# head\n* item";
    let report = ImportReport {
        screen: "s".to_string(),
        source: evil.to_string(),
        adapter: Some(evil.to_string()),
        created: evil.to_string(),
        containers: vec![ContainerNote {
            node: "n".to_string(),
            layout: serde_json::Value::Null,
            confidence: "low".to_string(),
            note: Some(evil.to_string()),
        }],
        generated_ids: vec![GeneratedId {
            id: "g".to_string(),
            native_type: evil.to_string(),
            text: Some(evil.to_string()),
            bounds: None,
        }],
        tag_aliases: vec![TagAlias {
            tag: evil.to_string(),
            id: "t".to_string(),
        }],
        tokens: TokenReport {
            matched: 0,
            unmatched: vec![UnmatchedUse {
                node: "n".to_string(),
                field: "fill".to_string(),
                value: evil.to_string(),
            }],
            inferred: vec![InferredUse {
                path: "p".to_string(),
                value: serde_json::json!(evil),
                uses: 1,
            }],
            collisions: vec![protodactyl_import::Collision {
                wanted: evil.to_string(),
                assigned: evil.to_string(),
            }],
        },
        sampled: vec![],
        shadows: vec![],
        candidates: vec![Candidate {
            signature: evil.to_string(),
            count: 3,
            nodes: vec![evil.to_string()],
        }],
        assets: vec![evil.to_string()],
        missing_fonts: vec![],
        notes: vec![evil.to_string()],
    };
    let (_, md) = render_import_report(&report);
    for line in md.lines() {
        if line.starts_with('#') {
            assert!(
                line.starts_with("# Import report:") || line.starts_with("## "),
                "{line}"
            );
        }
        assert!(!line.starts_with('*'), "{line}");
        assert!(!line.contains("a|b"), "{line}");
        assert!(!line.contains(" `x`"), "{line}");
    }
    assert!(md.contains("a\\|b \\`x\\`"));
    assert!(md.contains("\\`x\\` # head"));
    assert!(md.contains("\\* item"));
    let row = md.lines().find(|l| l.starts_with("| g |")).unwrap();
    assert_eq!(row.matches(" | ").count(), 3);
}

#[test]
fn token_ops_reject_group_and_path_clashes() {
    let (_dir, empty) = project_copy(false);
    let c = capture(sample_children());
    let a = analyse(&c, None, &ctx(1.0));
    let inferred = infer_tokens(&[&a], &empty.tokens, &Tolerances::default());
    let mut copy = Tokens::default();
    inferred.write_into(&mut copy).unwrap();
    let first = inferred.tokens[0].path.clone();
    let token = copy.get(&first).unwrap().clone();

    let mut deeper = Tokens::default();
    deeper
        .set(&format!("{first}.hover"), token.clone())
        .unwrap();
    assert!(token_ops(&inferred, &deeper).is_err());

    let mut parent = Tokens::default();
    let (head, _) = first.rsplit_once('.').unwrap();
    parent.set(head, token).unwrap();
    assert!(token_ops(&inferred, &parent).is_err());

    let mut unrelated = Tokens::default();
    unrelated
        .set("zzz.other", copy.get(&first).unwrap().clone())
        .unwrap();
    assert!(token_ops(&inferred, &unrelated).is_ok());
}

fn nested_groups() -> Capture {
    let groups: Vec<Element> = (0..3)
        .map(|g| {
            let y0 = 10.0 + 200.0 * g as f64;
            let mut group = el(None, "section", [0.0, y0, 400.0, 190.0]);
            group.style.background = Some(hex("#EEEEEE"));
            group.children = (0..3)
                .map(|r| {
                    let y = y0 + 5.0 + 60.0 * r as f64;
                    let mut row = el(None, "li", [0.0, y, 400.0, 50.0]);
                    row.style.background = Some(hex("#F1F5F9"));
                    row.children = vec![
                        txt(None, [10.0, y + 5.0, 200.0, 20.0], "Item"),
                        txt(None, [10.0, y + 28.0, 200.0, 18.0], "Detail"),
                    ];
                    row
                })
                .collect();
            group
        })
        .collect();
    capture_sized(groups, 400.0, 800.0, 1.0)
}

#[test]
fn nested_repeated_rows_report_the_outer_candidate_once() {
    let (_dir, project) = project_copy(true);
    let plan = plan_for(&project, &nested_groups(), None, &opts());
    assert_eq!(plan.report.candidates.len(), 1);
    let cand = &plan.report.candidates[0];
    assert_eq!(cand.count, 3);
    let root = root_of(&plan);
    for id in &cand.nodes {
        assert_eq!(root.find(id).unwrap().children.len(), 3);
    }
}

#[test]
fn off_screen_crop_subtracts_the_clipped_offset() {
    let (_dir, project) = project_copy(true);
    let mut left = el(Some("left"), "img", [-10.0, 20.0, 100.0, 40.0]);
    left.role = "image".to_string();
    let mut top = el(Some("top"), "img", [20.0, -5.0, 30.0, 20.0]);
    top.role = "image".to_string();
    let c = capture_sized(vec![left, top], 200.0, 200.0, 1.0);
    let img = solid(200, 200, [1, 2, 3, 255]);
    let plan = plan_for(&project, &c, Some(&img), &opts());
    let root = root_of(&plan);
    let left_png = decode_png(&plan.assets["assets/images/imported/imported/left.png"]).unwrap();
    assert_eq!((left_png.width, left_png.height), (90, 40));
    let size = root.find("left").unwrap().size.clone().unwrap();
    assert_eq!(size.w, Some(protodactyl_model::SizeValue::Px(90.0)));
    assert_eq!(size.h, Some(protodactyl_model::SizeValue::Px(40.0)));
    let top_png = decode_png(&plan.assets["assets/images/imported/imported/top.png"]).unwrap();
    assert_eq!((top_png.width, top_png.height), (30, 15));
    let size = root.find("top").unwrap().size.clone().unwrap();
    assert_eq!(size.w, Some(protodactyl_model::SizeValue::Px(30.0)));
    assert_eq!(size.h, Some(protodactyl_model::SizeValue::Px(15.0)));
}

fn logo_with_untagged_children() -> Capture {
    let mut logo = el(Some("logo"), "svg", [10.0, 20.0, 60.0, 40.0]);
    let mut a = el(None, "path", [12.0, 22.0, 20.0, 20.0]);
    a.style.background = Some(hex("#123456"));
    a.style.radius = Some(7.0);
    let mut b = el(None, "path", [40.0, 22.0, 20.0, 20.0]);
    b.style.background = Some(hex("#654321"));
    logo.children = vec![a, b];
    capture_sized(vec![logo], 100.0, 200.0, 1.0)
}

#[test]
fn cropped_image_descendants_contribute_nothing() {
    let (_dir, project) = project_copy(true);
    let c = logo_with_untagged_children();
    let img = solid(100, 200, [9, 9, 9, 255]);
    let mut a = analyse(&c, Some(&img), &ctx(1.0));
    assert!(
        a.containers.iter().all(|k| k.path.len() < 2),
        "{:?}",
        a.containers.iter().map(|k| &k.path).collect::<Vec<_>>()
    );
    assert!(a.styles.keys().all(|p| p.len() < 2));
    let used = match_tokens(&mut a, &project.tokens, "light", &Tolerances::default());
    assert!(
        used.unmatched.iter().all(|u| u.node.len() < 2),
        "{:?}",
        used.unmatched
    );
    let inferred = infer_tokens(&[&a], &Tokens::default(), &Tolerances::default());
    for t in &inferred.tokens {
        assert!(
            !t.sources.iter().any(|s| s.to_lowercase().contains("123456") || s.to_lowercase().contains("654321")),
            "{t:?}"
        );
    }
    let mut o = opts();
    o.token_use = used;
    let plan = import_screen(&project, &a, Some(&img), "imported", &o).unwrap();
    assert_eq!(
        plan.report
            .containers
            .iter()
            .filter(|k| k.node != "root")
            .count(),
        0
    );
    assert!(
        plan.report
            .tokens
            .unmatched
            .iter()
            .all(|u| u.field == "padding"),
        "{:?}",
        plan.report.tokens.unmatched
    );
    assert_eq!(root_of(&plan).find("logo").unwrap().r#type, NodeKind::Image);
}

#[test]
fn inferred_token_collisions_are_reported() {
    let (_dir, empty) = project_copy(false);
    let c = capture(sample_children());
    let a = analyse(&c, None, &ctx(1.0));
    let first = infer_tokens(&[&a], &empty.tokens, &Tolerances::default());
    let wanted = first.tokens[0].path.clone();
    let mut existing = Tokens::default();
    first.write_into(&mut existing).unwrap();
    let mut keep = Tokens::default();
    keep.set(&wanted, existing.get(&wanted).unwrap().clone())
        .unwrap();
    let inferred = infer_tokens(&[&a], &keep, &Tolerances::default());
    assert!(!inferred.collisions.is_empty());
    let mut analysis = a.clone();
    apply_inferred(&mut analysis, &inferred);
    let mut o = opts();
    o.inferred = Some(inferred.clone());
    let plan = import_screen(&empty, &analysis, None, "imported", &o).unwrap();
    let assigned = format!("{wanted}-2");
    assert_eq!(
        plan.report.tokens.collisions.len(),
        inferred.collisions.len()
    );
    assert!(
        plan.report
            .tokens
            .collisions
            .iter()
            .any(|k| k.wanted == wanted && k.assigned == assigned)
    );
    let (json, md) = render_import_report(&plan.report);
    let json: serde_json::Value = serde_json::from_slice(&json).unwrap();
    let listed = json["tokens"]["collisions"].as_array().unwrap();
    assert!(
        listed
            .iter()
            .any(|k| k["wanted"] == wanted && k["assigned"] == assigned)
    );
    assert!(md.contains("Collisions"), "{md}");
    assert!(md.contains(&assigned.replace('_', "\\_")), "{md}");
}

#[test]
fn estimated_line_heights_are_listed_in_the_notes() {
    let (_dir, project) = project_copy(true);
    let mut guess = txt(Some("guess"), [24.0, 48.0, 200.0, 24.0], "Guess");
    guess.style.line_height = None;
    let exact = txt(Some("exact"), [24.0, 100.0, 200.0, 24.0], "Exact");
    let plan = plan_for(&project, &capture(vec![guess, exact]), None, &opts());
    assert!(
        plan.report
            .notes
            .contains(&"line height estimated: guess".to_string()),
        "{:?}",
        plan.report.notes
    );
    assert!(
        !plan
            .report
            .notes
            .iter()
            .any(|n| n == "line height estimated: exact")
    );
    let (_, md) = render_import_report(&plan.report);
    assert!(md.contains("line height estimated: guess"), "{md}");
}

#[test]
fn shadow_lines_use_the_shared_note() {
    let (_dir, project) = project_copy(true);
    let mut card = el(Some("card"), "div", [24.0, 48.0, 200.0, 100.0]);
    card.style.background = Some(hex("#F1F5F9"));
    card.style.shadow = Some(true);
    let plan = plan_for(&project, &capture(vec![card]), None, &opts());
    let (_, md) = render_import_report(&plan.report);
    assert!(
        md.contains(&format!("card: {}", protodactyl_import::SHADOW_NOTE)),
        "{md}"
    );
}

#[test]
fn scroll_container_is_written_to_the_node_with_its_offset() {
    let mut feed = el(Some("feed"), "div", [0.0, 100.0, 400.0, 300.0]);
    feed.children = (0..4)
        .map(|k| {
            el(
                Some(&format!("row-{k}")),
                "div",
                [0.0, 60.0 + 100.0 * f64::from(k), 400.0, 90.0],
            )
        })
        .collect();
    let (_dir, project) = project_copy(true);
    let plan = plan_for(&project, &capture(vec![feed]), None, &opts());
    let root = root_of(&plan);
    let node = root
        .children
        .iter()
        .find(|c| c.id.as_str() == "feed")
        .unwrap();
    let scroll = node.scroll.unwrap();
    assert_eq!(scroll.axis, protodactyl_model::ScrollAxis::Y);
    assert_eq!(scroll.y, 40.0);
    assert!(root.scroll.is_none());
}
