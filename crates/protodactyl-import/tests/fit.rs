use std::path::Path;

use protodactyl_import::fit::refit;
use protodactyl_import::{
    AnalyseCtx, FitEnv, ImportOpts, TokenUse, analyse, analyse_inferred, analyse_with, clean,
    import_screen, infer_layout,
};
use protodactyl_model::{
    Align, Capture, CaptureSource, CapturedStyle, Color, Dim, DiskAssets, Element, FontDecl,
    MemoryAssets, Node, Project, ScreenRef, SizeValue, StyleSource, SystemUi, TextOverflow,
    Tolerances, Viewport,
};
use protodactyl_ops::Op;
use protodactyl_ops::run::{WriteOpts, run_ops};
use protodactyl_render::{RenderOptions, render_screen};

fn hex(s: &str) -> Color {
    Color::parse_hex(s).unwrap()
}

fn el(id: &str, native: &str, bounds: [f64; 4]) -> Element {
    Element {
        id: Some(id.to_string()),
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

fn txt(id: &str, bounds: [f64; 4], s: &str) -> Element {
    let mut e = el(id, "p", bounds);
    e.text = Some(s.to_string());
    e.style.color = Some(hex("#0F172A"));
    e.style.font_size = Some(14.0);
    e.style.font_weight = Some(400);
    e.style.font_family = Some("Inter".to_string());
    e.style.line_height = Some(20.0);
    e
}

fn frame(
    id: &str,
    bounds: [f64; 4],
    background: Option<&str>,
    padding: [f64; 4],
    children: Vec<Element>,
) -> Element {
    let mut e = el(id, "div", bounds);
    e.style.background = background.map(hex);
    e.style.padding = Some(padding);
    e.children = children;
    e
}

fn page(children: Vec<Element>) -> Capture {
    let mut root = el("root", "div", [0.0, 0.0, 800.0, 1280.0]);
    root.style.background = Some(hex("#F8FAFC"));
    root.style.padding = Some([0.0; 4]);
    root.children = children;
    Capture {
        schema: "protodactyl.capture/1".to_string(),
        source: CaptureSource::Web,
        adapter: None,
        screen: "s".to_string(),
        state: "default".to_string(),
        device: "acme-tablet".to_string(),
        viewport: Viewport {
            width: 800.0,
            height: 1280.0,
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
        device: "acme-tablet".to_string(),
        density: 1.0,
    }
}

fn opts() -> ImportOpts {
    ImportOpts {
        device: "acme-tablet".to_string(),
        created: "2026-12-25T00:00:00Z".to_string(),
        source: "web".to_string(),
        adapter: None,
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

struct Imported {
    _dir: tempfile::TempDir,
    root: Node,
    project: Project,
    notes: Vec<String>,
}

fn import(c: &Capture) -> Imported {
    let dir = tempfile::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    copy_dir(&fixture, dir.path());
    std::fs::remove_file(dir.path().join("design/tokens.json")).unwrap();
    let project = Project::load(dir.path()).unwrap();
    let analysis = analyse(c, None, &ctx());
    let plan = import_screen(&project, &analysis, None, "imported", &opts()).unwrap();
    run_ops(
        dir.path(),
        plan.ops.clone(),
        &WriteOpts {
            dry_run: false,
            restore: false,
            record: None,
            expect_rev: None,
            replace_assets_prefixes: Vec::new(),
        },
        &plan.assets,
    )
    .unwrap();
    let loaded = Project::load(dir.path()).unwrap();
    let root = match &plan.ops[0] {
        Op::ScreenAdd { root: Some(r), .. } => r.clone(),
        other => panic!("unexpected op {other:?}"),
    };
    Imported {
        _dir: dir,
        root,
        project: loaded,
        notes: plan.report.notes.clone(),
    }
}

fn find<'a>(node: &'a Node, id: &str) -> &'a Node {
    if node.id.as_str() == id {
        return node;
    }
    node.children
        .iter()
        .find_map(|c| find_opt(c, id))
        .unwrap_or_else(|| panic!("no node {id}"))
}

fn find_opt<'a>(node: &'a Node, id: &str) -> Option<&'a Node> {
    if node.id.as_str() == id {
        return Some(node);
    }
    node.children.iter().find_map(|c| find_opt(c, id))
}

fn width(root: &Node, id: &str) -> Option<SizeValue> {
    find(root, id).size.as_ref().and_then(|s| s.w.clone())
}

fn height(root: &Node, id: &str) -> Option<SizeValue> {
    find(root, id).size.as_ref().and_then(|s| s.h.clone())
}

fn px(v: f64) -> Option<SizeValue> {
    Some(SizeValue::Px(v))
}

fn dashboard_shell() -> Capture {
    page(vec![
        frame(
            "sidebar",
            [0.0, 0.0, 248.0, 1280.0],
            Some("#0F172A"),
            [24.0, 16.0, 24.0, 16.0],
            vec![
                txt("brand", [16.0, 24.0, 216.0, 20.0], "Acme"),
                txt("nav", [16.0, 48.0, 216.0, 20.0], "Orders"),
            ],
        ),
        frame(
            "main",
            [248.0, 0.0, 552.0, 1280.0],
            None,
            [32.0, 32.0, 32.0, 32.0],
            vec![txt("heading", [280.0, 32.0, 488.0, 20.0], "Overview")],
        ),
    ])
}

fn cards() -> Capture {
    let card = |id: &str, x: f64| {
        frame(
            id,
            [x, 32.0, 360.0, 88.0],
            Some("#FFFFFF"),
            [20.0, 20.0, 20.0, 20.0],
            vec![
                txt(
                    &format!("{id}-label"),
                    [x + 20.0, 52.0, 320.0, 20.0],
                    "Revenue",
                ),
                txt(
                    &format!("{id}-value"),
                    [x + 20.0, 80.0, 320.0, 20.0],
                    "$48,210",
                ),
            ],
        )
    };
    padded_page(vec![frame(
        "stats",
        [32.0, 32.0, 736.0, 88.0],
        None,
        [0.0; 4],
        vec![card("one", 32.0), card("two", 408.0)],
    )])
}

fn table_row() -> Capture {
    padded_page(vec![frame(
        "row",
        [32.0, 32.0, 736.0, 56.0],
        None,
        [18.0, 0.0, 18.0, 0.0],
        vec![
            txt("order", [32.0, 50.0, 140.0, 20.0], "#1048"),
            txt("who", [188.0, 50.0, 400.0, 20.0], "Priya Raman"),
            txt("total", [604.0, 50.0, 140.0, 20.0], "$129.00"),
        ],
    )])
}

fn field() -> Capture {
    let mut input = frame(
        "input",
        [32.0, 58.0, 358.0, 44.0],
        None,
        [0.0, 12.0, 0.0, 12.0],
        vec![txt(
            "value",
            [44.0, 70.0, 131.03125, 20.0],
            "you@company.com",
        )],
    );
    input.style.border_color = Some(hex("#CBD5E1"));
    input.style.border_width = Some(1.0);
    padded_page(vec![frame(
        "field",
        [32.0, 32.0, 358.0, 70.0],
        None,
        [0.0; 4],
        vec![txt("label", [32.0, 32.0, 358.0, 20.0], "Work email"), input],
    )])
}

fn padded_text() -> Capture {
    let mut brand = txt("brand", [32.0, 32.0, 216.0, 48.0], "Acme Store");
    brand.style.padding = Some([0.0, 12.0, 20.0, 12.0]);
    padded_page(vec![frame(
        "side",
        [32.0, 32.0, 216.0, 72.0],
        Some("#0F172A"),
        [0.0; 4],
        vec![brand, txt("nav", [32.0, 84.0, 216.0, 20.0], "Orders")],
    )])
}

fn hugging_card() -> Capture {
    padded_page(vec![frame(
        "card",
        [32.0, 32.0, 74.453125, 72.0],
        Some("#FFFFFF"),
        [16.0, 16.0, 16.0, 16.0],
        vec![
            {
                let mut a = txt("a", [48.0, 48.0, 42.453125, 20.0], "#1048");
                a.style.font_weight = Some(600);
                a
            },
            {
                let mut b = txt("b", [48.0, 68.0, 42.453125, 20.0], "#1048");
                b.style.font_weight = Some(600);
                b
            },
        ],
    )])
}

#[test]
fn fixed_width_flex_child_keeps_its_width() {
    let imported = import(&dashboard_shell());
    assert_eq!(width(&imported.root, "sidebar"), px(248.0));
}

#[test]
fn fixed_width_cards_keep_their_width() {
    let imported = import(&cards());
    assert_eq!(width(&imported.root, "one"), px(360.0));
    assert_eq!(width(&imported.root, "two"), px(360.0));
}

#[test]
fn fixed_width_table_cells_keep_their_width() {
    let imported = import(&table_row());
    assert_eq!(width(&imported.root, "order"), px(140.0));
    assert_eq!(width(&imported.root, "who"), px(400.0));
    assert_eq!(width(&imported.root, "total"), px(140.0));
}

#[test]
fn fixed_height_input_keeps_its_height() {
    let imported = import(&field());
    assert_eq!(height(&imported.root, "input"), px(44.0));
}

#[test]
fn padded_text_keeps_its_box_height() {
    let imported = import(&padded_text());
    assert_eq!(height(&imported.root, "brand"), px(48.0));
}

#[test]
fn true_hug_stays_hug() {
    let imported = import(&hugging_card());
    assert_eq!(width(&imported.root, "card"), Some(SizeValue::Hug));
    assert_eq!(height(&imported.root, "card"), Some(SizeValue::Hug));
    assert_eq!(width(&imported.root, "a"), Some(SizeValue::Fill));
}

#[test]
fn fill_width_children_of_a_fixed_parent_stay_fill() {
    let imported = import(&dashboard_shell());
    assert_eq!(width(&imported.root, "brand"), Some(SizeValue::Fill));
    assert_eq!(width(&imported.root, "heading"), Some(SizeValue::Fill));
}

fn match_viewport(project: &mut Project, c: &Capture) {
    for device in &mut project.manifest.devices {
        device.width = c.viewport.width;
        device.height = c.viewport.height;
    }
}

fn assert_round_trip(c: &Capture) {
    let mut imported = import(c);
    match_viewport(&mut imported.project, c);
    let rendered = render_screen(
        &imported.project,
        &ScreenRef::parse("imported").unwrap(),
        None,
        None,
        &DiskAssets::new(imported.project.design_dir()),
        &RenderOptions {
            system_ui: false,
            ..RenderOptions::default()
        },
    )
    .unwrap();
    let mut failures = Vec::new();
    fn visit(e: &Element, rendered: &protodactyl_render::Rendered, out: &mut Vec<String>) {
        let id = e.id.clone().unwrap();
        let b = e.bounds.unwrap();
        let got = rendered.layout.find(&id).unwrap();
        if (got.w - b[2]).abs() > 2.0 || (got.h - b[3]).abs() > 2.0 {
            out.push(format!("{id}: {}x{} vs {}x{}", got.w, got.h, b[2], b[3]));
        }
        if (got.x - b[0]).abs() > 2.0 || (got.y - b[1]).abs() > 2.0 {
            out.push(format!("{id}: at {},{} vs {},{}", got.x, got.y, b[0], b[1]));
        }
        for c in &e.children {
            visit(c, rendered, out);
        }
    }
    visit(&c.elements[0], &rendered, &mut failures);
    assert!(failures.is_empty(), "{failures:#?}");
    let gave_up: Vec<&String> = imported
        .notes
        .iter()
        .filter(|n| n.starts_with("fit gave up"))
        .collect();
    assert!(gave_up.is_empty(), "{gave_up:?}");
}

#[test]
fn tagged_capture_with_fixed_sizes_round_trips() {
    let mut elements = Vec::new();
    for capture in [
        dashboard_shell(),
        cards(),
        table_row(),
        field(),
        padded_text(),
        hugging_card(),
        avatar_item(),
        everything(),
    ] {
        elements.push(capture);
    }
    for c in &elements {
        assert_round_trip(c);
    }
}

fn import_with(c: &Capture, ctx: &AnalyseCtx, env: &FitEnv) -> Imported {
    let dir = tempfile::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    copy_dir(&fixture, dir.path());
    std::fs::remove_file(dir.path().join("design/tokens.json")).unwrap();
    let project = Project::load(dir.path()).unwrap();
    let analysis = analyse_with(c, None, ctx, env);
    let plan = import_screen(&project, &analysis, None, "imported", &opts()).unwrap();
    let root = match &plan.ops[0] {
        Op::ScreenAdd { root: Some(r), .. } => r.clone(),
        other => panic!("unexpected op {other:?}"),
    };
    Imported {
        _dir: dir,
        root,
        project,
        notes: plan.report.notes.clone(),
    }
}

fn mystery_text(width: f64, height: f64) -> Capture {
    let mut t = txt("t", [32.0, 32.0, width, height], "Hello there friend");
    t.style.font_family = Some("Mystery Sans".to_string());
    padded_page(vec![frame(
        "box",
        [32.0, 32.0, width, height],
        Some("#FFFFFF"),
        [0.0; 4],
        vec![t],
    )])
}

#[test]
fn missing_font_keeps_inferred_sizes_and_is_reported() {
    let imported = import(&mystery_text(120.0, 40.0));
    assert_ne!(height(&imported.root, "t"), px(40.0));
    assert_ne!(height(&imported.root, "box"), px(40.0));
    let t = find(&imported.root, "t");
    assert_eq!(t.max_lines, None);
    assert_eq!(t.overflow, None);
    let notes: Vec<&String> = imported
        .notes
        .iter()
        .filter(|n| n.contains("Mystery Sans"))
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", imported.notes);
    assert!(notes[0].contains("(1 text node: t)"), "{}", notes[0]);
    assert!(notes[0].contains("design/protodactyl.json"), "{}", notes[0]);
    assert!(notes[0].contains("assets/fonts"), "{}", notes[0]);
}

#[test]
fn declared_font_is_measured_in_that_font() {
    let bold = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../protodactyl-text/fonts/Inter-Bold.ttf"),
    )
    .unwrap();
    let mut files = std::collections::BTreeMap::new();
    files.insert("assets/fonts/mystery.ttf".to_string(), bold);
    let assets = MemoryAssets::new(files);
    let fonts = vec![FontDecl {
        family: "Mystery Sans".to_string(),
        files: vec!["assets/fonts/mystery.ttf".to_string()],
    }];
    let mut c = ctx();
    c.known_families.push("Mystery Sans".to_string());
    let mut cap = mystery_text(67.6, 34.0);
    let inner = &mut cap.elements[0].children[0].children[0];
    inner.text = Some("Hello".to_string());
    inner.style.font_size = Some(28.0);
    inner.style.line_height = Some(34.0);
    cap.elements[0].children[0].bounds = Some([32.0, 32.0, 300.0, 34.0]);
    let plain = import_with(&cap, &c, &FitEnv::none());
    assert_eq!(width(&plain.root, "t"), Some(SizeValue::Hug));
    let env = FitEnv {
        fonts: &fonts,
        assets: Some(&assets),
        device: None,
    };
    let declared = import_with(&cap, &c, &env);
    assert_eq!(width(&declared.root, "t"), px(67.6));
}

fn input_in_hug_field() -> Capture {
    let mut input = frame(
        "input",
        [32.0, 58.0, 200.0, 44.0],
        None,
        [0.0, 12.0, 0.0, 12.0],
        vec![txt("value", [44.0, 70.0, 131.0, 20.0], "you@company.com")],
    );
    input.style.border_color = Some(hex("#CBD5E1"));
    input.style.border_width = Some(1.0);
    padded_page(vec![frame(
        "field",
        [32.0, 32.0, 200.0, 70.0],
        None,
        [0.0; 4],
        vec![txt("label", [32.0, 32.0, 100.0, 20.0], "Work email"), input],
    )])
}

#[test]
fn circular_fill_is_not_inferred_for_a_hugging_parent() {
    let tol = Tolerances::default();
    let tree = clean(&input_in_hug_field(), &tol);
    let containers = infer_layout(&tree, &tol);
    let field = containers.iter().find(|c| c.path == vec![0usize]).unwrap();
    assert_eq!(field.child_sizes[1].h, px(44.0));
    let root = containers.iter().find(|c| c.path.is_empty()).unwrap();
    assert_eq!(root.child_sizes[0].h, Some(SizeValue::Hug));
}

fn padded_page(children: Vec<Element>) -> Capture {
    let mut c = page(children);
    c.elements[0].style.padding = Some([32.0; 4]);
    c
}

fn avatar_item() -> Capture {
    let mut avatar = el("avatar", "div", [32.0, 32.0, 40.0, 40.0]);
    avatar.style.background = Some(hex("#94A3B8"));
    let body = frame(
        "body",
        [84.0, 42.0, 684.0, 20.0],
        None,
        [0.0; 4],
        vec![txt("name", [84.0, 42.0, 684.0, 20.0], "Call Rosa")],
    );
    padded_page(vec![frame(
        "item",
        [32.0, 32.0, 736.0, 40.0],
        None,
        [0.0; 4],
        vec![avatar, body],
    )])
}

#[test]
fn circular_cross_fill_is_not_inferred_for_a_hugging_parent() {
    let tol = Tolerances::default();
    let tree = clean(&avatar_item(), &tol);
    let containers = infer_layout(&tree, &tol);
    let root = containers.iter().find(|c| c.path.is_empty()).unwrap();
    assert_eq!(root.child_sizes[0].h, Some(SizeValue::Hug));
    let item = containers.iter().find(|c| c.path == vec![0usize]).unwrap();
    assert_eq!(item.child_sizes[0].h, px(40.0));
}

#[test]
fn a_fill_child_is_fixed_before_its_hugging_parent() {
    let c = avatar_item();
    let mut a = analyse_inferred(&c, None, &ctx(), &FitEnv::none());
    let item = a
        .containers
        .iter_mut()
        .find(|c| c.path == vec![0usize])
        .unwrap();
    item.child_sizes[0].h = Some(SizeValue::Fill);
    refit(&mut a, &ctx(), &FitEnv::none());
    let item = a
        .containers
        .iter()
        .find(|c| c.path == vec![0usize])
        .unwrap();
    assert_eq!(item.child_sizes[0].h, px(40.0));
    let root = a.containers.iter().find(|c| c.path.is_empty()).unwrap();
    assert_eq!(root.child_sizes[0].h, Some(SizeValue::Hug));
}

const PARAGRAPH: &str =
    "The quarterly review covers the three regions that opened this year and the two that closed.";

fn split_row() -> Capture {
    let left = frame(
        "left",
        [32.0, 32.0, 480.0, 100.0],
        Some("#FFFFFF"),
        [16.0; 4],
        vec![
            txt("left-title", [48.0, 48.0, 448.0, 20.0], "Notes"),
            txt("left-text", [48.0, 76.0, 448.0, 40.0], PARAGRAPH),
        ],
    );
    let right = frame(
        "right",
        [528.0, 32.0, 240.0, 100.0],
        Some("#FFFFFF"),
        [16.0; 4],
        vec![
            txt("right-title", [544.0, 48.0, 208.0, 20.0], "Next"),
            txt("right-text", [544.0, 76.0, 208.0, 20.0], "Send the draft"),
        ],
    );
    padded_page(vec![frame(
        "split",
        [32.0, 32.0, 736.0, 100.0],
        None,
        [0.0; 4],
        vec![left, right],
    )])
}

#[test]
fn of_two_wrongly_hugging_columns_the_smaller_fills_and_text_keeps_its_hug() {
    let imported = import(&split_row());
    assert_eq!(width(&imported.root, "left"), px(480.0));
    assert_eq!(width(&imported.root, "right"), Some(SizeValue::Fill));
    assert_eq!(height(&imported.root, "left-text"), Some(SizeValue::Hug));
    assert_eq!(height(&imported.root, "left"), Some(SizeValue::Hug));
    assert_round_trip(&split_row());
}

fn squeezed_text() -> Capture {
    let aside = frame(
        "aside",
        [0.0, 0.0, 248.0, 1280.0],
        Some("#0F172A"),
        [16.0; 4],
        vec![txt("aside-text", [16.0, 16.0, 216.0, 60.0], PARAGRAPH)],
    );
    let main = frame(
        "main",
        [248.0, 0.0, 552.0, 1280.0],
        None,
        [32.0; 4],
        vec![
            txt(
                "tag",
                [280.0, 32.0, 149.84375, 20.0],
                "Quarterly review notes",
            ),
            txt("heading", [280.0, 52.0, 488.0, 20.0], "Overview"),
        ],
    );
    page(vec![aside, main])
}

#[test]
fn a_hug_is_not_judged_under_an_ancestor_that_is_still_wrong() {
    let imported = import(&squeezed_text());
    assert_eq!(width(&imported.root, "aside"), px(248.0));
    assert_eq!(width(&imported.root, "main"), Some(SizeValue::Fill));
    assert_eq!(width(&imported.root, "tag"), Some(SizeValue::Hug));
}

#[test]
fn a_pin_made_under_a_wrong_ancestor_is_released_when_it_was_not_needed() {
    let inner = squeezed_text();
    let mut kids = inner.elements.into_iter().next().unwrap().children;
    for k in &mut kids {
        k.bounds.as_mut().unwrap()[3] = 1200.0;
    }
    let c = page(vec![frame(
        "wrap",
        [0.0, 0.0, 800.0, 1200.0],
        None,
        [0.0; 4],
        kids,
    )]);
    let mut a = analyse_inferred(&c, None, &ctx(), &FitEnv::none());
    let at = |a: &protodactyl_import::Analysis, path: &[usize]| {
        a.containers.iter().position(|c| c.path == path).unwrap()
    };
    let (root, wrap, main) = (at(&a, &[]), at(&a, &[0]), at(&a, &[0, 1]));
    a.containers[root].child_sizes[0].w = Some(SizeValue::Hug);
    a.containers[root].layout.align = Some(Align::Start);
    a.containers[wrap].child_sizes[0].w = px(248.0);
    a.containers[wrap].child_sizes[1].w = Some(SizeValue::Fill);
    assert_eq!(a.containers[main].child_sizes[0].w, Some(SizeValue::Hug));
    refit(&mut a, &ctx(), &FitEnv::none());
    assert!(a.fit.gave_up.is_empty(), "{:?}", a.fit.gave_up);
    assert_eq!(a.containers[main].child_sizes[0].w, Some(SizeValue::Hug));
    assert_eq!(a.containers[wrap].child_sizes[1].w, px(552.0));
    assert_eq!(a.containers[root].child_sizes[0].w, Some(SizeValue::Hug));
    assert_eq!(a.fit.fitted.len(), 1, "{:?}", a.fit.fitted);
}

fn flexible_cell() -> Capture {
    padded_page(vec![frame(
        "row",
        [32.0, 32.0, 736.0, 44.0],
        Some("#FFFFFF"),
        [12.0, 20.0, 12.0, 20.0],
        vec![
            txt("id", [52.0, 44.0, 140.0, 20.0], "T-2000"),
            txt("who", [208.0, 44.0, 384.0, 20.0], "Mira Okafor"),
            txt("amt", [608.0, 44.0, 140.0, 20.0], "$40.00"),
        ],
    )])
}

#[test]
fn the_cell_between_fixed_cells_fills() {
    let imported = import(&flexible_cell());
    assert_eq!(width(&imported.root, "id"), px(140.0));
    assert_eq!(width(&imported.root, "who"), Some(SizeValue::Fill));
    assert_eq!(width(&imported.root, "amt"), px(140.0));
    assert_round_trip(&flexible_cell());
}

fn uneven_cells() -> Capture {
    padded_page(vec![frame(
        "row",
        [32.0, 32.0, 736.0, 44.0],
        Some("#FFFFFF"),
        [12.0, 20.0, 12.0, 20.0],
        vec![
            txt("id", [52.0, 44.0, 200.0, 20.0], "T-2000"),
            txt("who", [268.0, 44.0, 260.0, 20.0], "Mira Okafor"),
            txt("amt", [544.0, 44.0, 204.0, 20.0], "$40.00"),
        ],
    )])
}

#[test]
fn of_text_cells_of_similar_width_the_widest_fills() {
    let imported = import(&uneven_cells());
    assert_eq!(width(&imported.root, "id"), px(200.0));
    assert_eq!(width(&imported.root, "who"), Some(SizeValue::Fill));
    assert_eq!(width(&imported.root, "amt"), px(204.0));
    assert_round_trip(&uneven_cells());
}

fn capped_column() -> Capture {
    let block = |id: &str, y: f64, w: f64| {
        frame(
            id,
            [32.0, y, w, 52.0],
            Some("#E2E8F0"),
            [16.0; 4],
            vec![txt(
                &format!("{id}-text"),
                [48.0, y + 16.0, w - 32.0, 20.0],
                "A column",
            )],
        )
    };
    let mut badge = frame(
        "badge",
        [32.0, 168.0, 88.0, 24.0],
        Some("#DCFCE7"),
        [2.0, 8.0, 2.0, 8.0],
        vec![txt("badge-text", [40.0, 170.0, 72.0, 20.0], "Paid")],
    );
    badge.style.radius = Some(12.0);
    padded_page(vec![
        block("wide", 32.0, 736.0),
        block("narrow", 100.0, 640.0),
        badge,
    ])
}

#[test]
fn a_capped_box_fills_with_a_max_width_and_a_small_box_stays_fixed() {
    let imported = import(&capped_column());
    let narrow = find(&imported.root, "narrow").size.clone().unwrap();
    assert_eq!(narrow.w, Some(SizeValue::Fill));
    assert_eq!(narrow.max_w, Some(Dim::Px(640.0)));
    let badge = find(&imported.root, "badge").size.clone().unwrap();
    assert_eq!(badge.w, px(88.0));
    assert_eq!(badge.max_w, None);
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n == "fitted: narrow w was hug, now fill, max 640"),
        "{:?}",
        imported.notes
    );
    assert_round_trip(&capped_column());
}

fn everything() -> Capture {
    let mut all = Vec::new();
    let mut y = 32.0;
    for (i, c) in [split_row(), flexible_cell(), avatar_item(), capped_column()]
        .into_iter()
        .enumerate()
    {
        let mut kids = c.elements.into_iter().next().unwrap().children;
        let top = kids
            .iter()
            .map(|k| k.bounds.unwrap()[1])
            .fold(f64::MAX, f64::min);
        let bottom = kids
            .iter()
            .map(|k| k.bounds.unwrap()[1] + k.bounds.unwrap()[3])
            .fold(0.0, f64::max);
        fn shift(e: &mut Element, dy: f64) {
            if let Some(b) = e.bounds.as_mut() {
                b[1] += dy;
            }
            for c in &mut e.children {
                shift(c, dy);
            }
        }
        for k in &mut kids {
            shift(k, y - top);
        }
        all.push(frame(
            &format!("group-{i}"),
            [32.0, y, 736.0, bottom - top],
            None,
            [0.0; 4],
            kids,
        ));
        y += bottom - top + 16.0;
    }
    padded_page(all)
}

fn rename(e: &mut Element, f: &dyn Fn(&str) -> String) {
    if let Some(id) = e.id.as_mut() {
        *id = f(id);
    }
    for c in &mut e.children {
        rename(c, f);
    }
}

fn mirrored(id: &str) -> String {
    if id == "root" {
        return id.to_string();
    }
    let flipped: String = id
        .chars()
        .map(|ch| match ch {
            'a'..='z' => (b'z' - (ch as u8 - b'a')) as char,
            other => other,
        })
        .collect();
    format!("n-{flipped}")
}

#[test]
fn node_names_do_not_change_the_result() {
    let plain = everything();
    let mut renamed = everything();
    rename(&mut renamed.elements[0], &mirrored);
    let a = sizes_by_id(&plain);
    let b = sizes_by_id(&renamed);
    assert!(a.len() > 20);
    for (id, sizes) in &a {
        assert_eq!(Some(sizes), b.get(&mirrored(id)), "{id}");
    }
    assert!(a.values().any(|(w, _)| matches!(w, Some(SizeValue::Px(_)))));
}

#[test]
fn fitting_twice_gives_the_same_output_as_once() {
    let c = everything();
    let once = analyse(&c, None, &ctx());
    assert!(once.fit.fitted.len() >= 4, "{:?}", once.fit.fitted);
    assert!(once.fit.gave_up.is_empty(), "{:?}", once.fit.gave_up);
    let mut twice = once.clone();
    refit(&mut twice, &ctx(), &FitEnv::none());
    let sizes = |a: &protodactyl_import::Analysis| -> Vec<_> {
        a.containers.iter().map(|x| x.child_sizes.clone()).collect()
    };
    assert_eq!(sizes(&once), sizes(&twice));
    assert_eq!(once.fit.fitted, twice.fit.fitted);
    assert_eq!(once.fit.gave_up, twice.fit.gave_up);
    assert_eq!(once.fit.max_lines, twice.fit.max_lines);
}

fn bordered_rows(count: usize) -> Capture {
    let rows: Vec<Element> = (0..count)
        .map(|i| {
            let y = 32.0 + 45.0 * i as f64;
            frame(
                &format!("row-{i}"),
                [32.0, y, 736.0, 45.0],
                Some("#FFFFFF"),
                [12.0, 20.0, 12.0, 20.0],
                vec![
                    txt(
                        &format!("row-{i}-id"),
                        [52.0, y + 12.0, 140.0, 20.0],
                        "T-2000",
                    ),
                    txt(
                        &format!("row-{i}-who"),
                        [208.0, y + 12.0, 384.0, 20.0],
                        "Mira",
                    ),
                    txt(
                        &format!("row-{i}-amt"),
                        [608.0, y + 12.0, 140.0, 20.0],
                        "$40.00",
                    ),
                ],
            )
        })
        .collect();
    padded_page(vec![frame(
        "table",
        [32.0, 32.0, 736.0, 45.0 * count as f64],
        None,
        [0.0; 4],
        rows,
    )])
}

fn bordered_card() -> Capture {
    let mut card = frame(
        "card",
        [32.0, 32.0, 736.0, 62.0],
        Some("#FFFFFF"),
        [20.0; 4],
        vec![txt("card-text", [53.0, 53.0, 694.0, 20.0], "Revenue")],
    );
    card.style.border_color = Some(hex("#E2E8F0"));
    card.style.border_width = Some(1.0);
    padded_page(vec![
        card,
        frame(
            "below",
            [32.0, 110.0, 736.0, 52.0],
            Some("#E2E8F0"),
            [16.0; 4],
            vec![txt("below-text", [48.0, 126.0, 704.0, 20.0], "Orders")],
        ),
    ])
}

#[test]
fn a_hug_within_tolerance_stays_hug_when_nothing_drifts() {
    let imported = import(&bordered_card());
    assert_eq!(height(&imported.root, "card"), Some(SizeValue::Hug));
    assert_eq!(height(&imported.root, "below"), Some(SizeValue::Hug));
    assert_round_trip(&bordered_card());
}

#[test]
fn a_long_list_is_fitted_in_a_bounded_number_of_layouts() {
    let short = analyse(&bordered_rows(4), None, &ctx());
    let long = analyse(&bordered_rows(26), None, &ctx());
    assert!(long.fit.gave_up.is_empty(), "{:?}", long.fit.gave_up);
    assert!(long.fit.fitted.len() >= 26, "{}", long.fit.fitted.len());
    assert!(long.fit.layouts <= 12, "{} layouts", long.fit.layouts);
    assert_eq!(long.fit.layouts, short.fit.layouts);
    assert_round_trip(&bordered_rows(26));
}

#[test]
fn sizes_fixed_by_inference_are_not_reported_as_fitted() {
    let imported = import(&table_row());
    assert!(
        !imported.notes.iter().any(|n| n.starts_with("fitted: order")
            || n.starts_with("fitted: who")
            || n.starts_with("fitted: total")),
        "{:?}",
        imported.notes
    );
}

fn padded_mystery() -> Capture {
    let mut t = txt("t", [32.0, 32.0, 216.0, 48.0], "Acme Store");
    t.style.font_family = Some("Mystery Sans".to_string());
    t.style.padding = Some([0.0, 12.0, 28.0, 12.0]);
    padded_page(vec![frame(
        "side",
        [32.0, 32.0, 216.0, 76.0],
        Some("#0F172A"),
        [0.0; 4],
        vec![t, txt("nav", [32.0, 88.0, 216.0, 20.0], "Orders")],
    )])
}

#[test]
fn missing_font_text_in_a_padded_box_is_not_pinned_and_not_cut() {
    let imported = import(&padded_mystery());
    let t = find(&imported.root, "t");
    assert_eq!(t.max_lines, None);
    assert_eq!(t.overflow, None);
    assert_eq!(height(&imported.root, "t"), Some(SizeValue::Hug));
    assert_eq!(height(&imported.root, "side"), Some(SizeValue::Hug));
    assert!(
        !imported.notes.iter().any(|n| n.starts_with("fitted: t ")),
        "{:?}",
        imported.notes
    );
}

#[test]
fn missing_font_text_with_a_partial_line_is_not_pinned() {
    let imported = import(&mystery_text(120.0, 48.0));
    let t = find(&imported.root, "t");
    assert_eq!(t.max_lines, None);
    assert_eq!(height(&imported.root, "t"), Some(SizeValue::Hug));
    assert_eq!(height(&imported.root, "box"), Some(SizeValue::Hug));
}

fn mystery_controls() -> Capture {
    let control = |id: &str, bounds: [f64; 4], text: &str| {
        let mut e = txt(id, bounds, text);
        e.style.font_family = Some("Mystery Sans".to_string());
        e
    };
    let mut submit = control("submit", [32.0, 32.0, 200.0, 48.0], "Submit");
    submit.style.background = Some(hex("#2563EB"));
    submit.style.line_height = Some(20.02);
    let mut chip = control("chip", [32.0, 96.0, 64.0, 32.0], "Today");
    chip.style.background = Some(hex("#E2E8F0"));
    chip.style.padding = Some([6.0, 12.0, 6.0, 12.0]);
    let mut input = control("input", [32.0, 144.0, 736.0, 44.0], "Search");
    input.style.border_color = Some(hex("#CBD5E1"));
    input.style.border_width = Some(1.0);
    input.style.padding = Some([0.0, 12.0, 0.0, 12.0]);
    let mut bare = control("bare", [32.0, 204.0, 736.0, 48.0], "Acme Store");
    bare.style.padding = Some([0.0, 12.0, 28.0, 12.0]);
    padded_page(vec![submit, chip, input, bare])
}

#[test]
fn a_painted_control_in_a_missing_font_keeps_its_height_and_its_label() {
    let c = mystery_controls();
    let inferred = analyse_inferred(&c, None, &ctx(), &FitEnv::none());
    let root = inferred
        .containers
        .iter()
        .find(|c| c.path.is_empty())
        .unwrap();
    let heights: Vec<Option<SizeValue>> = root.child_sizes.iter().map(|s| s.h.clone()).collect();
    let hug = Some(SizeValue::Hug);
    assert_eq!(heights[..3], [hug.clone(), px(32.0), hug]);
    let imported = import(&c);
    assert_eq!(width(&imported.root, "submit"), px(200.0));
    assert_grows_from(&imported, "submit", 48.0);
    let chip = boxes_of(&imported.project)["chip"][2];
    assert!(chip > 60.0 && chip <= 64.0 * 1.15, "{chip}");
    assert_eq!(height(&imported.root, "chip"), px(32.0));
    assert_eq!(width(&imported.root, "input"), Some(SizeValue::Fill));
    assert_grows_from(&imported, "input", 44.0);
    assert_eq!(height(&imported.root, "bare"), Some(SizeValue::Hug));
    let boxes = boxes_of(&imported.project);
    for (id, tall) in [("submit", 48.0), ("chip", 32.0), ("input", 44.0)] {
        assert_eq!(boxes[id][3], tall, "{id}");
        let label = &find(&imported.root, id).children[0];
        assert_eq!(label.max_lines, None, "{id}");
        assert_eq!(label.overflow, None, "{id}");
        let size = label.size.clone().unwrap();
        assert_eq!(size.h, Some(SizeValue::Hug), "{id}");
    }
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.contains("Mystery Sans") && n.contains("submit") && n.contains("chip")),
        "{:?}",
        imported.notes
    );
}

#[test]
fn a_painted_control_in_a_row_does_not_fix_the_row() {
    let mut save = txt("save", [32.0, 32.0, 120.0, 44.0], "Save");
    save.style.font_family = Some("Mystery Sans".to_string());
    save.style.background = Some(hex("#2563EB"));
    let mut cancel = txt("cancel", [168.0, 32.0, 120.0, 44.0], "Cancel");
    cancel.style.font_family = Some("Mystery Sans".to_string());
    cancel.style.background = Some(hex("#E2E8F0"));
    let imported = import(&padded_page(vec![frame(
        "actions",
        [32.0, 32.0, 736.0, 44.0],
        None,
        [0.0; 4],
        vec![save, cancel],
    )]));
    assert_grows_from(&imported, "save", 44.0);
    assert_grows_from(&imported, "cancel", 44.0);
    assert_eq!(height(&imported.root, "actions"), Some(SizeValue::Hug));
    assert_eq!(boxes_of(&imported.project)["actions"][3], 44.0);
}

fn tight_heading(width: f64) -> Capture {
    padded_page(vec![frame(
        "row",
        [32.0, 32.0, 736.0, 40.0],
        Some("#FFFFFF"),
        [10.0; 4],
        vec![txt(
            "t",
            [42.0, 42.0, width, 20.0],
            "Quarterly review notes for the new regions",
        )],
    )])
}

#[test]
fn text_captured_narrower_than_it_is_drawn_is_reported_not_pinned() {
    let imported = import(&tight_heading(270.0));
    assert_eq!(width(&imported.root, "t"), px(270.0));
    assert_eq!(height(&imported.root, "t"), Some(SizeValue::Hug));
    assert_eq!(height(&imported.root, "row"), Some(SizeValue::Hug));
    let notes: Vec<&String> = imported
        .notes
        .iter()
        .filter(|n| n.starts_with("text wraps: t "))
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", imported.notes);
    assert!(notes[0].contains("letter-spacing"), "{}", notes[0]);
    let roomy = import(&tight_heading(300.0));
    assert!(
        !roomy.notes.iter().any(|n| n.starts_with("text wraps: ")),
        "{:?}",
        roomy.notes
    );
    let paragraph = import(&split_row());
    assert!(
        !paragraph
            .notes
            .iter()
            .any(|n| n.starts_with("text wraps: ")),
        "{:?}",
        paragraph.notes
    );
}

fn wide_page(children: Vec<Element>) -> Capture {
    let mut c = page(children);
    c.viewport.width = 1440.0;
    c.viewport.height = 900.0;
    c.elements[0].bounds = Some([0.0, 0.0, 1440.0, 900.0]);
    c
}

fn main_and_side(cells: Vec<Element>) -> Capture {
    let main = frame(
        "main",
        [0.0, 0.0, 1000.0, 900.0],
        Some("#FFFFFF"),
        [16.0; 4],
        vec![
            frame("row", [16.0, 16.0, 968.0, 20.0], None, [0.0; 4], cells),
            txt("body", [16.0, 52.0, 968.0, 20.0], "Body"),
        ],
    );
    let side = frame(
        "side",
        [1000.0, 0.0, 440.0, 900.0],
        Some("#E2E8F0"),
        [16.0; 4],
        vec![txt("side-text", [1016.0, 16.0, 408.0, 20.0], "Side")],
    );
    wide_page(vec![main, side])
}

fn root_child_widths(c: &Capture) -> Vec<Option<SizeValue>> {
    let a = analyse(c, None, &ctx());
    assert!(a.fit.gave_up.is_empty(), "{:?}", a.fit.gave_up);
    let root = a.containers.iter().find(|c| c.path.is_empty()).unwrap();
    root.child_sizes.iter().map(|s| s.w.clone()).collect()
}

#[test]
fn a_side_column_fills_whatever_an_unrelated_row_does() {
    let full = main_and_side(vec![txt("c1", [16.0, 16.0, 600.0, 20.0], "One")]);
    let slack = main_and_side(vec![
        txt("c1", [16.0, 16.0, 140.0, 20.0], "One"),
        txt("c2", [172.0, 16.0, 300.0, 20.0], "Two"),
    ]);
    let expected = vec![px(1000.0), Some(SizeValue::Fill)];
    assert_eq!(root_child_widths(&full), expected);
    assert_eq!(root_child_widths(&slack), expected);
}

#[test]
fn a_failed_restore_does_not_undo_the_ones_above_or_beside_it() {
    let row = |id: &str, y: f64, last: f64| {
        frame(
            id,
            [0.0, y, 1440.0, 20.0],
            None,
            [0.0; 4],
            vec![
                txt(&format!("{id}-a"), [0.0, y, 140.0, 20.0], "One"),
                txt(&format!("{id}-b"), [156.0, y, last, 20.0], "Two"),
            ],
        )
    };
    let mut split = main_and_side(vec![
        txt("c1", [16.0, 16.0, 140.0, 20.0], "One"),
        txt("c2", [172.0, 16.0, 300.0, 20.0], "Two"),
    ])
    .elements
    .remove(0);
    split.id = Some("split".to_string());
    split.style = CapturedStyle::default();
    split.style.padding = Some([0.0; 4]);
    split.bounds = Some([0.0, 0.0, 1440.0, 200.0]);
    for column in &mut split.children {
        column.bounds.as_mut().unwrap()[3] = 200.0;
    }
    let c = wide_page(vec![
        split,
        row("full", 216.0, 1284.0),
        row("slack", 252.0, 420.0),
    ]);
    let a = analyse(&c, None, &ctx());
    let sizes = |path: &[usize]| {
        let at = a.containers.iter().find(|c| c.path == path).unwrap();
        at.child_sizes
            .iter()
            .map(|s| s.w.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(sizes(&[0]), vec![px(1000.0), Some(SizeValue::Fill)]);
    assert_eq!(sizes(&[0, 0, 0]), vec![px(140.0), px(300.0)]);
    assert_eq!(sizes(&[1]), vec![px(140.0), Some(SizeValue::Fill)]);
    assert_eq!(sizes(&[2]), vec![px(140.0), px(420.0)]);
    assert!(a.fit.layouts <= 24, "{} layouts", a.fit.layouts);
}

#[test]
fn a_font_file_that_cannot_be_read_is_reported() {
    let fonts = vec![FontDecl {
        family: "Mystery Sans".to_string(),
        files: vec!["assets/fonts/absent.ttf".to_string()],
    }];
    let assets = MemoryAssets::new(std::collections::BTreeMap::new());
    let env = FitEnv {
        fonts: &fonts,
        assets: Some(&assets),
        device: None,
    };
    let a = analyse_with(&table_row(), None, &ctx(), &env);
    assert!(
        a.fit
            .gave_up
            .iter()
            .any(|g| g.reason.starts_with("text widths were not measured")),
        "{:?}",
        a.fit.gave_up
    );
}

#[test]
fn missing_font_text_without_a_line_height_gets_no_line_count() {
    let mut c = mystery_text(120.0, 40.0);
    c.elements[0].children[0].children[0].style.line_height = None;
    let imported = import(&c);
    let t = find(&imported.root, "t");
    assert_eq!(t.max_lines, None);
    assert_ne!(height(&imported.root, "t"), px(40.0));
}

const PHRASES: [&str; 8] = [
    "Quarterly review notes",
    "New regions list",
    "Team budget plan",
    "Open tasks today",
    "Annual sales goal",
    "Client call notes",
    "Second draft copy",
    "Final page check",
];

fn boxes_of(project: &Project) -> std::collections::BTreeMap<String, [f64; 4]> {
    render_screen(
        project,
        &ScreenRef::parse("imported").unwrap(),
        None,
        None,
        &DiskAssets::new(project.design_dir()),
        &RenderOptions {
            system_ui: false,
            ..RenderOptions::default()
        },
    )
    .unwrap()
    .layout
    .walk()
    .map(|b| (b.id.clone(), [b.x, b.y, b.w, b.h]))
    .collect()
}

fn drawn_widths() -> Vec<f64> {
    let texts = PHRASES
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let y = 32.0 + 40.0 * i as f64;
            txt(&format!("t{i}"), [32.0, y, 300.0, 20.0], s)
        })
        .collect();
    let mut project = import(&padded_page(texts)).project;
    let root = &mut project.screens.get_mut("imported").unwrap().root;
    for child in &mut root.children {
        child.size.as_mut().unwrap().w = Some(SizeValue::Hug);
    }
    let boxes = boxes_of(&project);
    (0..PHRASES.len())
        .map(|i| boxes[&format!("t{i}")][2])
        .collect()
}

fn wide_row(cells: Vec<Element>) -> Capture {
    let mut c = wide_page(vec![
        frame("row", [32.0, 32.0, 1376.0, 20.0], None, [0.0; 4], cells),
        txt("below", [32.0, 68.0, 1376.0, 20.0], "Below"),
    ]);
    c.elements[0].style.padding = Some([32.0; 4]);
    c
}

fn text_row(miss: f64, gap: f64, boxed: bool) -> Capture {
    let mut x = 32.0;
    let pad = if boxed { 8.0 } else { 0.0 };
    let mut cells = Vec::new();
    for (i, drawn) in drawn_widths().iter().enumerate() {
        let w = drawn - miss;
        let t = txt(&format!("t{i}"), [x + pad, 32.0, w, 20.0], PHRASES[i]);
        cells.push(if boxed {
            frame(
                &format!("box{i}"),
                [x, 32.0, w + 2.0 * pad, 20.0],
                Some("#E2E8F0"),
                [0.0, pad, 0.0, pad],
                vec![t],
            )
        } else {
            t
        });
        x += w + 2.0 * pad + gap;
    }
    wide_row(cells)
}

fn assert_no_text_is_squeezed(c: &Capture) -> Imported {
    let mut imported = import(c);
    match_viewport(&mut imported.project, c);
    let boxes = boxes_of(&imported.project);
    for (i, drawn) in drawn_widths().iter().enumerate() {
        let Some(got) = boxes.get(&format!("t{i}")) else {
            continue;
        };
        assert!(
            got[2] >= drawn - 0.01 && got[3] < 30.0,
            "t{i} needs {drawn}, got {got:?} {:?}",
            imported.notes
        );
    }
    imported
}

#[test]
fn a_row_of_texts_each_a_little_short_is_absorbed_by_the_gap() {
    for miss in [0.4, 0.6, 0.9] {
        for boxed in [false, true] {
            let c = text_row(miss, 16.0, boxed);
            let imported = assert_no_text_is_squeezed(&c);
            assert_eq!(height(&imported.root, "row"), Some(SizeValue::Hug));
            assert!(
                imported
                    .notes
                    .iter()
                    .any(|n| n.starts_with("fitted: row gap was 16, now 15.")),
                "{miss} {boxed} {:?}",
                imported.notes
            );
            assert_round_trip(&c);
        }
    }
}

#[test]
fn drift_that_no_gap_can_absorb_stays_visible() {
    let imported = assert_no_text_is_squeezed(&text_row(0.4, 0.0, false));
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.starts_with("fit gave up: ") && n.contains("still differ")),
        "{:?}",
        imported.notes
    );
}

#[test]
fn boxes_absorb_the_drift_beside_a_text_that_is_almost_too_wide() {
    let drawn = drawn_widths();
    for miss in [0.05, 0.3] {
        let mut x = 32.0;
        let mut cells = Vec::new();
        for i in 0..7 {
            cells.push(frame(
                &format!("b{i}"),
                [x, 32.0, 40.45, 20.0],
                None,
                [0.0; 4],
                vec![frame(
                    &format!("i{i}"),
                    [x, 32.0, 40.0, 20.0],
                    Some("#CBD5E1"),
                    [0.0; 4],
                    vec![],
                )],
            ));
            x += 40.45 + 16.0;
        }
        for (i, width) in drawn.iter().enumerate().take(2) {
            let w = width - miss;
            cells.push(txt(&format!("t{i}"), [x, 32.0, w, 20.0], PHRASES[i]));
            x += w + 16.0;
        }
        let c = wide_row(cells);
        let imported = assert_no_text_is_squeezed(&c);
        assert_eq!(width(&imported.root, "b0"), px(40.45));
        assert_eq!(width(&imported.root, "t0"), Some(SizeValue::Hug));
        assert_round_trip(&c);
    }
}

#[test]
fn a_text_that_wraps_by_less_than_a_pixel_is_reported() {
    let w = drawn_widths()[0] - 0.6;
    let pad = 736.0 - w;
    let imported = import(&padded_page(vec![frame(
        "col",
        [32.0, 32.0, 736.0, 20.0],
        Some("#E2E8F0"),
        [0.0, 0.0, 0.0, pad],
        vec![txt("t0", [32.0 + pad, 32.0, w, 20.0], PHRASES[0])],
    )]));
    assert_eq!(width(&imported.root, "t0"), Some(SizeValue::Fill));
    assert_eq!(height(&imported.root, "t0"), Some(SizeValue::Hug));
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.starts_with("text wraps: t0 ")),
        "{:?}",
        imported.notes
    );
}

fn button(width: f64, height: f64, pad: f64) -> Capture {
    let mut submit = txt("submit", [32.0, 32.0, width, height], PHRASES[0]);
    submit.style.background = Some(hex("#2563EB"));
    submit.style.padding = Some([pad, 16.0, pad, 16.0]);
    padded_page(vec![
        frame(
            "bar",
            [32.0, 32.0, 736.0, height],
            None,
            [0.0; 4],
            vec![submit],
        ),
        txt("below", [32.0, 200.0, 736.0, 20.0], "Below"),
    ])
}

fn wrap_notes(imported: &Imported) -> Vec<&String> {
    imported
        .notes
        .iter()
        .filter(|n| n.starts_with("text wraps: "))
        .collect()
}

fn label_box(imported: &Imported, id: &str) -> [f64; 4] {
    let label = find(&imported.root, id).children[0].id.to_string();
    boxes_of(&imported.project)[&label]
}

#[test]
fn a_one_line_button_that_is_a_little_short_keeps_its_height_and_its_label() {
    let drawn = drawn_widths()[0];
    for tall in [24.0, 30.0, 32.0, 36.0, 39.0] {
        for (short, pad) in [(1.5, 0.0), (3.0, 0.0), (3.0, (tall - 20.0) / 2.0)] {
            let imported = import(&button(drawn + 32.0 - short, tall, pad));
            let notes = wrap_notes(&imported);
            assert_eq!(notes.len(), 1, "{tall} {short} {:?}", imported.notes);
            assert!(notes[0].contains("submit"), "{}", notes[0]);
            assert!(notes[0].contains("letter-spacing"), "{}", notes[0]);
            assert_eq!(height(&imported.root, "submit"), px(tall));
            assert_eq!(width(&imported.root, "submit"), Some(SizeValue::Hug));
            assert_eq!(height(&imported.root, "bar"), Some(SizeValue::Hug));
            let label = label_box(&imported, "submit");
            assert!(
                label[2] >= drawn - 0.01 && label[3] < 30.0,
                "{tall} {short} {label:?}"
            );
        }
    }
}

#[test]
fn a_button_with_room_for_two_lines_is_not_reported() {
    let drawn = drawn_widths()[0];
    let almost = import(&button(drawn + 32.0 - 3.0, 40.0, 0.0));
    assert!(wrap_notes(&almost).is_empty(), "{:?}", almost.notes);
    assert_eq!(boxes_of(&almost.project)["submit"][3], 40.0);
    for (tall, pad) in [(40.0, 0.0), (56.0, 8.0)] {
        let c = button(142.0, tall, pad);
        let imported = import(&c);
        assert!(wrap_notes(&imported).is_empty(), "{:?}", imported.notes);
        assert_eq!(find(&imported.root, "submit").children[0].max_lines, None);
        assert_eq!(label_box(&imported, "submit")[3], 40.0);
        assert_round_trip(&c);
    }
}

#[test]
fn a_label_the_app_cuts_short_stays_inside_its_button() {
    let imported = import(&button(122.0, 36.0, 0.0));
    assert_eq!(wrap_notes(&imported).len(), 1, "{:?}", imported.notes);
    assert_eq!(width(&imported.root, "submit"), px(122.0));
    assert_eq!(height(&imported.root, "submit"), px(36.0));
    let label = &find(&imported.root, "submit").children[0];
    assert_eq!(label.max_lines, Some(1));
    assert_eq!(label.overflow, Some(TextOverflow::Ellipsis));
    assert_eq!(label_box(&imported, "submit")[3], 20.0);
}

fn beside_a_square(width: f64, height: f64) -> Imported {
    import(&padded_page(vec![frame(
        "bar",
        [32.0, 32.0, 736.0, 36.0],
        None,
        [0.0; 4],
        vec![
            txt("t0", [32.0, 32.0, width, height], PHRASES[0]),
            frame(
                "square",
                [300.0, 32.0, 36.0, 36.0],
                Some("#CBD5E1"),
                [0.0; 4],
                vec![],
            ),
        ],
    )]))
}

#[test]
fn a_stretched_text_that_wraps_in_less_than_two_lines_is_reported() {
    let imported = beside_a_square(drawn_widths()[0] - 3.0, 36.0);
    assert_eq!(wrap_notes(&imported).len(), 1, "{:?}", imported.notes);
    assert_ne!(height(&imported.root, "bar"), px(36.0));
}

#[test]
fn an_inline_text_of_two_lines_is_not_reported() {
    let imported = import(&padded_page(vec![txt(
        "t0",
        [32.0, 32.0, 110.0, 37.0],
        PHRASES[0],
    )]));
    assert!(wrap_notes(&imported).is_empty(), "{:?}", imported.notes);
}

#[test]
fn a_wrap_that_the_release_step_cures_is_not_reported() {
    let w = drawn_widths()[0] - 0.6;
    let c = wide_row(vec![
        txt("left", [32.0, 32.0, 40.0, 20.0], "Two"),
        txt("t0", [1408.0 - w, 32.0, w, 20.0], PHRASES[0]),
    ]);
    let imported = assert_no_text_is_squeezed(&c);
    assert!(wrap_notes(&imported).is_empty(), "{:?}", imported.notes);
    assert_round_trip(&c);
}

const DECLINED: &str = "Your card was declined. Check the number, the expiry date and the billing address, then try the payment again. If it fails twice, contact your bank before you retry, because more attempts may lock the card. We will keep your basket for two days. After that the seats go back on sale and you will need to start again from the event page.";

fn drawn_text(text: &str, size: f64, width: f64) -> [f64; 2] {
    let mut t = txt("t", [32.0, 32.0, 700.0, 20.0], text);
    t.style.font_size = Some(size);
    let mut project = import(&padded_page(vec![t])).project;
    let node = &mut project.screens.get_mut("imported").unwrap().root.children[0];
    let s = node.size.as_mut().unwrap();
    s.w = Some(SizeValue::Hug);
    s.h = Some(SizeValue::Hug);
    s.max_w = Some(Dim::Px(width));
    let b = boxes_of(&project)["t"];
    [b[2], b[3]]
}

fn words(lines: usize, size: f64, width: f64) -> String {
    let all: Vec<&str> = DECLINED.split(' ').collect();
    let count = |n: usize| {
        let [_, height] = drawn_text(&all[..n].join(" "), size, width);
        (height / 20.0).round() as usize
    };
    let (mut low, mut high) = (1, all.len());
    while low < high {
        let middle = (low + high).div_ceil(2);
        if count(middle) <= lines {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    assert_eq!(count(low), lines, "{size} {width}");
    all[..low].join(" ")
}

fn label_lines(imported: &Imported, id: &str) -> usize {
    let label = &find(&imported.root, id).children[0];
    assert_eq!(label.max_lines, None, "{:?}", imported.notes);
    let Some(protodactyl_model::TextStyleValue::Inline(style)) = &label.style else {
        panic!("{:?}", label.style);
    };
    let drawn = boxes_of(&imported.project)[&label.id.to_string()][3];
    (drawn / style.line_height.unwrap()).round() as usize
}

fn assert_block_keeps_every_line((id, inner, radius): (&str, f64, f64), size: f64, normal: f64) {
    for lines in 2..=8 {
        let text = words(lines, size, inner);
        for recorded in [None, Some(20.0), Some(24.0)] {
            let tall = lines as f64 * recorded.unwrap_or(normal) + 24.0;
            let mut block = txt(id, [32.0, 32.0, inner + 24.0, tall], &text);
            block.style.font_size = Some(size);
            block.style.radius = Some(radius);
            block.style.line_height = recorded;
            block.style.background = Some(hex("#FEE2E2"));
            block.style.padding = Some([12.0; 4]);
            let c = padded_page(vec![block]);
            let imported = import(&c);
            let case = format!("{id} {size} {lines} {recorded:?} {:?}", imported.notes);
            assert_eq!(label_lines(&imported, id), lines, "{case}");
            assert!(wrap_notes(&imported).is_empty(), "{case}");
            let taller: Vec<&String> = imported
                .notes
                .iter()
                .filter(|n| n.starts_with("text is taller: "))
                .collect();
            if recorded.is_some() {
                assert!(taller.is_empty(), "{case}");
                assert_round_trip(&c);
            }
            for note in taller {
                assert!(note.contains(id) && note.contains("line height"), "{note}");
                assert!(!note.contains("letter-spacing"), "{note}");
                assert!(!note.contains("cut"), "{note}");
            }
        }
    }
}

const CALLOUT: (&str, f64, f64) = ("callout", 220.0, 0.0);
const BUBBLE: (&str, f64, f64) = ("bubble", 180.0, 16.0);

#[test]
fn a_callout_at_12_px_keeps_every_line() {
    assert_block_keeps_every_line(CALLOUT, 12.0, 15.0);
}

#[test]
fn a_callout_at_14_px_keeps_every_line() {
    assert_block_keeps_every_line(CALLOUT, 14.0, 17.0);
}

#[test]
fn a_callout_at_16_px_keeps_every_line() {
    assert_block_keeps_every_line(CALLOUT, 16.0, 20.0);
}

#[test]
fn a_chat_bubble_at_12_px_keeps_every_line() {
    assert_block_keeps_every_line(BUBBLE, 12.0, 15.0);
}

#[test]
fn a_chat_bubble_at_14_px_keeps_every_line() {
    assert_block_keeps_every_line(BUBBLE, 14.0, 17.0);
}

#[test]
fn a_chat_bubble_at_16_px_keeps_every_line() {
    assert_block_keeps_every_line(BUBBLE, 16.0, 20.0);
}

#[test]
fn a_block_much_taller_than_captured_names_the_line_height() {
    let text = words(6, 14.0, 236.0);
    let mut block = txt("callout", [32.0, 32.0, 260.0, 126.0], &text);
    block.style.line_height = None;
    block.style.background = Some(hex("#FEE2E2"));
    block.style.padding = Some([12.0; 4]);
    let imported = import(&padded_page(vec![block]));
    assert_eq!(height(&imported.root, "callout"), Some(SizeValue::Hug));
    assert_eq!(
        imported
            .notes
            .iter()
            .filter(|n| n.starts_with("text is taller: callout "))
            .count(),
        1,
        "{:?}",
        imported.notes
    );
}

#[test]
fn a_plain_block_without_a_line_height_gets_no_false_wrap_note() {
    let text = words(4, 12.0, 236.0);
    let mut block = txt("t0", [32.0, 32.0, 236.0, 58.0], &text);
    block.style.font_size = Some(12.0);
    block.style.line_height = None;
    let imported = import(&padded_page(vec![block]));
    assert!(wrap_notes(&imported).is_empty(), "{:?}", imported.notes);
}

fn highlighted(native: &str, text: &str, bounds: [f64; 4], padding: [f64; 4]) -> Capture {
    let mut e = txt("mark", bounds, text);
    e.native_type = native.to_string();
    e.style.background = Some(hex("#FDE68A"));
    e.style.padding = Some(padding);
    padded_page(vec![e])
}

#[test]
fn a_highlighted_inline_text_of_two_lines_keeps_both() {
    let text = "Quarterly review notes for the new regions";
    let longest = drawn_text(text, 14.0, 180.0)[0];
    let short = "Quarterly review notes a";
    let nearly = drawn_text(short, 14.0, 150.0)[0];
    for (native, text, width, tall, padding) in [
        ("mark", text, longest, 37.0, [0.0; 4]),
        ("mark", text, longest + 4.0, 41.0, [2.0, 4.0, 2.0, 4.0]),
        ("a", text, 200.0, 37.0, [0.0; 4]),
        ("div", text, longest, 37.0, [0.0; 4]),
        ("a", short, nearly, 37.0, [0.0; 4]),
        ("a", short, nearly + 4.0, 41.0, [2.0, 4.0, 2.0, 4.0]),
    ] {
        let c = highlighted(native, text, [32.0, 32.0, width, tall], padding);
        let imported = import(&c);
        let case = format!("{native} {width} {tall} {:?}", imported.notes);
        assert_eq!(label_lines(&imported, "mark"), 2, "{case}");
        assert_eq!(width_of_box(&imported, "mark"), width, "{case}");
        assert!(wrap_notes(&imported).is_empty(), "{case}");
        assert_round_trip(&c);
    }
}

fn width_of_box(imported: &Imported, id: &str) -> f64 {
    boxes_of(&imported.project)[id][2]
}

#[test]
fn an_inline_text_that_ends_in_one_short_word_is_two_lines() {
    let text = "Quarterly review notes a";
    let w = drawn_text(text, 14.0, 150.0)[0];
    let mut t = txt("t0", [32.0, 32.0, w, 37.0], text);
    t.native_type = "span".to_string();
    let c = padded_page(vec![frame(
        "box",
        [32.0, 32.0, 150.0, 37.0],
        None,
        [0.0; 4],
        vec![t],
    )]);
    let imported = import(&c);
    assert!(wrap_notes(&imported).is_empty(), "{:?}", imported.notes);
    assert_eq!(height(&imported.root, "t0"), px(37.0));
    assert_round_trip(&c);
}

#[test]
fn a_link_shaped_like_a_button_still_keeps_its_label_on_one_line() {
    let drawn = drawn_widths()[0];
    for tall in [32.0, 36.0, 37.0] {
        let bounds = [32.0, 32.0, drawn + 32.0 - 3.0, tall];
        let c = highlighted("a", PHRASES[0], bounds, [0.0, 16.0, 0.0, 16.0]);
        let imported = import(&c);
        assert_eq!(wrap_notes(&imported).len(), 1, "{:?}", imported.notes);
        assert_eq!(height(&imported.root, "mark"), px(tall));
        assert_eq!(label_lines(&imported, "mark"), 1);
    }
}

fn min_height(root: &Node, id: &str) -> Option<Dim> {
    find(root, id).size.clone().unwrap().min_h
}

fn assert_grows_from(imported: &Imported, id: &str, captured: f64) {
    assert_eq!(
        height(&imported.root, id),
        Some(SizeValue::Hug),
        "{id}: {:?}",
        imported.notes
    );
    let min = min_height(&imported.root, id);
    assert_eq!(min, Some(Dim::Px(captured)), "{id}");
}

fn assert_whole_and_inside(imported: &Imported) {
    type Boxes = std::collections::BTreeMap<String, [f64; 4]>;
    fn walk(node: &Node, above: &[(String, [f64; 4])], boxes: &Boxes) {
        let id = node.id.to_string();
        let b = boxes[&id];
        if node.text.is_some() {
            assert_eq!(node.max_lines, None, "{id}");
            let h = node.size.clone().unwrap().h;
            assert!(!matches!(h, Some(SizeValue::Px(_))), "{id} {h:?}");
            for (outer, o) in above {
                assert!(b[1] >= o[1] - 0.5, "{id} starts above {outer}: {b:?} {o:?}");
                let (end, limit) = (b[1] + b[3], o[1] + o[3]);
                assert!(end <= limit + 0.5, "{id} leaves {outer}: {b:?} {o:?}");
            }
        }
        let mut inside = above.to_vec();
        inside.push((id, b));
        for c in &node.children {
            walk(c, &inside, boxes);
        }
    }
    let boxes = boxes_of(&imported.project);
    for c in &imported.root.children {
        walk(c, &[], &boxes);
    }
}

fn app_text(lines: usize, size: f64, width: f64) -> String {
    let room = lines as f64 * width / (size * 0.47);
    let mut out = String::new();
    for word in DECLINED.split(' ').cycle() {
        if (out.len() + word.len()) as f64 > room {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn missing_block(id: &str, family: &str, size: f64, lines: usize, y: f64) -> Element {
    let tall = lines as f64 * (size * 1.15).round();
    let text = app_text(lines, size, 236.0);
    let mut e = txt(id, [32.0, y, 236.0, tall], &text);
    e.style.font_family = Some(family.to_string());
    e.style.font_size = Some(size);
    e.style.line_height = None;
    e
}

fn colour(e: &mut Element) {
    e.style.background = Some(hex("#FEE2E2"));
    e.style.padding = Some([12.0; 4]);
    let b = e.bounds.as_mut().unwrap();
    b[2] += 24.0;
    b[3] += 24.0;
}

fn assert_missing_font_is_whole(family: &str) {
    for size in [12.0, 14.0, 16.0] {
        for coloured in [false, true] {
            let mut y = 32.0;
            let mut blocks = Vec::new();
            for lines in 2..=8 {
                for set in [None, Some(20.0)] {
                    let id = format!("b{lines}{}", if set.is_some() { "s" } else { "n" });
                    let mut e = missing_block(&id, family, size, lines, y);
                    if let Some(line) = set {
                        e.style.line_height = Some(line);
                        e.bounds.as_mut().unwrap()[3] = lines as f64 * line;
                    }
                    if coloured {
                        colour(&mut e);
                    }
                    y += e.bounds.unwrap()[3] + 16.0;
                    blocks.push(e);
                }
            }
            let mut c = padded_page(blocks);
            c.viewport.height = y + 32.0;
            c.elements[0].bounds.as_mut().unwrap()[3] = y + 32.0;
            let imported = import(&c);
            assert_whole_and_inside(&imported);
            let boxes = boxes_of(&imported.project);
            for e in &c.elements[0].children {
                let id = e.id.clone().unwrap();
                let b = e.bounds.unwrap();
                assert_eq!(boxes[&id][2], b[2], "{id}");
                if coloured {
                    assert_eq!(height(&imported.root, &id), Some(SizeValue::Hug), "{id}");
                    assert!(boxes[&id][3] >= b[3] - 0.01, "{id} {:?} {b:?}", boxes[&id]);
                }
            }
        }
    }
}

#[test]
fn text_in_arial_is_never_cut() {
    assert_missing_font_is_whole("Arial");
}

#[test]
fn text_in_georgia_is_never_cut() {
    assert_missing_font_is_whole("Georgia, serif");
}

#[test]
fn text_in_system_ui_is_never_cut() {
    assert_missing_font_is_whole("system-ui, sans-serif");
}

#[test]
fn a_two_line_inline_text_in_a_missing_font_is_not_a_control() {
    let text = "Quarterly review notes for the new regions";
    let mut c = highlighted("mark", text, [32.0, 32.0, 172.0, 36.0], [0.0; 4]);
    c.elements[0].children[0].style.font_family = Some("Arial".to_string());
    assert_whole_and_inside(&import(&c));
}

fn arial_button(id: &str, text: &str, x: f64, share: f64) -> Element {
    let needs = drawn_text(text, 14.0, 700.0)[0] + 32.0;
    let mut e = txt(id, [x, 32.0, needs * share, 36.0], text);
    e.native_type = "button".to_string();
    e.style.font_family = Some("Arial".to_string());
    e.style.background = Some(hex("#2563EB"));
    e.style.padding = Some([8.0, 16.0, 8.0, 16.0]);
    e
}

fn button_row(mut buttons: Vec<Element>, room: f64, colour: Option<&str>) -> Element {
    let mut x = 32.0;
    for e in &mut buttons {
        let b = e.bounds.as_mut().unwrap();
        b[0] = x;
        x += b[2] + 8.0;
    }
    let width = x - 8.0 - 32.0 + room;
    frame("row", [32.0, 32.0, width, 36.0], colour, [0.0; 4], buttons)
}

fn hemmed_in(row: Element) -> Capture {
    let b = row.bounds.unwrap();
    let end = b[0] + b[2];
    let mut beside = el("beside", "div", [end, b[1], 768.0 - end, b[3]]);
    beside.style.background = Some(hex("#16A34A"));
    let line = [32.0, b[1], 736.0, b[3]];
    padded_page(vec![frame("line", line, None, [0.0; 4], vec![row, beside])])
}

fn is_cut(imported: &Imported, id: &str) -> bool {
    find(&imported.root, id).children[0].max_lines.is_some()
}

fn cut_list(imported: &Imported) -> String {
    imported
        .notes
        .iter()
        .find(|n| n.starts_with("font not "))
        .and_then(|n| n.split("cut short").nth(1))
        .and_then(|n| n.split(". ").next())
        .unwrap_or_default()
        .to_string()
}

fn assert_whole_label(imported: &Imported, id: &str, text: &str) {
    assert!(!is_cut(imported, id), "{id} {:?}", imported.notes);
    let label = label_box(imported, id);
    let drawn = drawn_text(text, 14.0, 700.0)[0];
    assert!(label[2] >= drawn - 0.01, "{id} {label:?} {drawn}");
    assert!(label[3] < 30.0, "{id} {label:?}");
    assert_eq!(boxes_of(&imported.project)[id][3], 36.0, "{id}");
}

#[test]
fn a_missing_font_button_grows_to_fit_its_label() {
    for text in ["Save", "Sign in", "Paid", "Save changes", "Delete project"] {
        for share in [0.88, 0.94, 0.99] {
            let imported = import(&padded_page(vec![arial_button("b", text, 32.0, share)]));
            assert_whole_label(&imported, "b", text);
            assert_eq!(cut_list(&imported), "", "{text} {share}");
        }
    }
}

#[test]
fn a_missing_font_label_that_fits_is_not_marked_as_cut() {
    let wide = arial_button("b", "Save", 32.0, 1.5);
    let captured = wide.bounds.unwrap()[2];
    let imported = import(&padded_page(vec![wide]));
    assert_whole_label(&imported, "b", "Save");
    let drawn = boxes_of(&imported.project)["b"][2];
    assert!((drawn - captured).abs() < 0.02, "{drawn} {captured}");
    assert_eq!(cut_list(&imported), "");
}

#[test]
fn a_missing_font_label_far_too_wide_keeps_its_box_and_is_named_as_cut() {
    let button = arial_button("far", "Awaiting approval", 32.0, 0.8);
    let captured = button.bounds.unwrap()[2];
    let imported = import(&padded_page(vec![button]));
    assert!(is_cut(&imported, "far"));
    assert!(cut_list(&imported).contains("far"), "{:?}", imported.notes);
    let b = boxes_of(&imported.project)["far"];
    assert!((b[2] - captured).abs() < 0.01, "{b:?} {captured}");
    assert_eq!(b[3], 36.0);
}

#[test]
fn a_missing_font_button_stays_inside_its_parent() {
    let text = "Awaiting approval";
    for (spare, cut) in [(5.0, true), (40.0, false)] {
        let button = arial_button("b", text, 44.0, 0.94);
        let mut b = button.bounds.unwrap();
        b[1] = 44.0;
        let card = frame(
            "card",
            [32.0, 32.0, b[2] + spare + 24.0, 160.0],
            Some("#E2E8F0"),
            [12.0; 4],
            vec![Element {
                bounds: Some(b),
                ..button
            }],
        );
        let imported = import(&padded_page(vec![card]));
        let boxes = boxes_of(&imported.project);
        let (inner, outer) = (boxes["b"], boxes["card"]);
        assert!(
            inner[0] + inner[2] <= outer[0] + outer[2] - 12.0 + 0.01,
            "{spare} {inner:?} {outer:?}"
        );
        assert_eq!(is_cut(&imported, "b"), cut, "{spare} {:?}", imported.notes);
        assert_eq!(cut_list(&imported).contains('b'), cut, "{spare}");
    }
}

#[test]
fn a_wrapper_as_wide_as_its_missing_font_button_grows_with_it() {
    let button = arial_button("b", "Add to cart", 32.0, 0.94);
    let wrap = frame("wrap", button.bounds.unwrap(), None, [0.0; 4], vec![button]);
    let line = frame(
        "line",
        [32.0, 32.0, 736.0, 36.0],
        None,
        [0.0; 4],
        vec![wrap],
    );
    let imported = import(&padded_page(vec![line]));
    assert_whole_label(&imported, "b", "Add to cart");
    let boxes = boxes_of(&imported.project);
    assert!(boxes["wrap"][2] >= boxes["b"][2] - 0.01, "{boxes:?}");
}

#[test]
fn a_tight_row_of_missing_font_buttons_uses_only_the_room_that_is_left() {
    let texts = [
        ("one", "Save"),
        ("two", "Awaiting approval"),
        ("three", "Export CSV"),
    ];
    let extra = |t: &str| (drawn_text(t, 14.0, 700.0)[0] + 32.0) * 0.06;
    let all: f64 = texts.iter().map(|(_, t)| extra(t)).sum();
    let two = extra("Save") + extra("Export CSV");
    for (room, cut) in [
        (0.0, vec!["one", "two", "three"]),
        (two + 0.5, vec!["two"]),
        (all + 0.5, vec![]),
        (200.0, vec![]),
    ] {
        let buttons = texts
            .iter()
            .map(|(id, t)| arial_button(id, t, 32.0, 0.94))
            .collect();
        let row = button_row(buttons, room, Some("#E2E8F0"));
        let imported = import(&hemmed_in(row));
        let beside = boxes_of(&imported.project)["beside"];
        assert!(beside[0] + beside[2] <= 768.01, "{room} {beside:?}");
        let boxes = boxes_of(&imported.project);
        for pair in texts.windows(2) {
            let (a, b) = (boxes[pair[0].0], boxes[pair[1].0]);
            assert!(a[0] + a[2] + 7.9 <= b[0], "{room} {a:?} {b:?}");
        }
        let (last, row) = (boxes["three"], boxes["row"]);
        assert!(
            last[0] + last[2] <= row[0] + row[2] + 0.01,
            "{room} {last:?} {row:?}"
        );
        for (id, _) in texts {
            let expected = cut.contains(&id);
            assert_eq!(is_cut(&imported, id), expected, "{room} {id}");
            assert_eq!(cut_list(&imported).contains(id), expected, "{room} {id}");
        }
    }
}

#[test]
fn a_missing_font_button_never_squeezes_the_text_beside_it() {
    let needs = drawn_text(PHRASES[0], 14.0, 700.0)[0];
    for (tight, cut) in [(true, true), (false, false)] {
        let button = arial_button("b", "Add to cart", 32.0, 0.94);
        let full = 736.0 - 8.0 - button.bounds.unwrap()[2] - needs;
        let spare = if tight { 0.5 } else { full };
        let title = txt("title", [32.0, 40.0, needs + spare, 20.0], PHRASES[0]);
        let mut x = 32.0;
        let mut cells = vec![title, button];
        for e in &mut cells {
            let b = e.bounds.as_mut().unwrap();
            b[0] = x;
            x += b[2] + 8.0;
        }
        let bar = frame(
            "bar",
            [32.0, 32.0, x - 40.0, 36.0],
            Some("#E2E8F0"),
            [0.0; 4],
            cells,
        );
        let imported = import(&if tight {
            hemmed_in(bar)
        } else {
            padded_page(vec![bar])
        });
        let boxes = boxes_of(&imported.project);
        assert!(boxes["title"][3] < 30.0, "{spare} {:?}", boxes["title"]);
        assert!(boxes["title"][2] >= needs - 0.01, "{spare}");
        let (b, bar) = (boxes["b"], boxes["bar"]);
        assert!(b[0] + b[2] <= bar[0] + bar[2] + 0.01, "{spare} {b:?}");
        assert_eq!(is_cut(&imported, "b"), cut, "{spare}");
    }
}

fn card_with(cells: Vec<(Element, f64)>, gap: Option<f64>) -> Imported {
    let cells = cells
        .into_iter()
        .map(|(mut e, x)| {
            let b = e.bounds.as_mut().unwrap();
            b[0] = x;
            b[1] = 44.0;
            e
        })
        .collect();
    let mut card = frame(
        "card",
        [32.0, 32.0, 736.0, 60.0],
        Some("#E2E8F0"),
        [12.0; 4],
        cells,
    );
    card.style.gap = gap;
    import(&padded_page(vec![card]))
}

#[test]
fn right_aligned_missing_font_buttons_grow_into_the_free_space() {
    let cancel = arial_button("cancel", "Cancel", 0.0, 0.94);
    let remove = arial_button("remove", "Delete project", 0.0, 0.94);
    let widths = [&cancel, &remove].map(|e| e.bounds.unwrap()[2]);
    let last = 756.0 - widths[1];
    let first = last - 8.0 - widths[0];
    let imported = card_with(vec![(cancel, first), (remove, last)], Some(8.0));
    assert_whole_label(&imported, "cancel", "Cancel");
    assert_whole_label(&imported, "remove", "Delete project");
    let boxes = boxes_of(&imported.project);
    let (a, b) = (boxes["cancel"], boxes["remove"]);
    assert!((b[0] + b[2] - 756.0).abs() < 0.1, "{b:?}");
    assert!((b[0] - a[0] - a[2] - 8.0).abs() < 0.1, "{a:?} {b:?}");
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.starts_with("fitted: card left padding was ")),
        "{:?}",
        imported.notes
    );
}

#[test]
fn a_right_aligned_dialog_footer_with_room_keeps_every_label_whole() {
    let mut cut = Vec::new();
    let labels = [
        "Delete",
        "Delete...",
        "Delete project",
        "Save changes",
        "Save...",
        "Remove",
    ];
    for (step, text) in (0..12).zip(labels.iter().cycle()) {
        let share = 0.93 + 0.005 * f64::from(step);
        let mut x = 486.0;
        let mut buttons = Vec::new();
        for (id, text) in [("delete", *text), ("cancel", "Cancel")] {
            let mut button = arial_button(id, text, 0.0, share);
            button.style.font_weight = Some(600);
            let b = button.bounds.as_mut().unwrap();
            b[2] = (b[2] * 64.0).round() / 64.0;
            x -= b[2];
            b[0] = x;
            b[1] = 88.0;
            x -= 12.0;
            buttons.insert(0, button);
        }
        let mut footer = frame("footer", [56.0, 88.0, 430.0, 36.0], None, [0.0; 4], buttons);
        footer.style.gap = Some(12.0);
        let title = txt("title", [56.0, 52.0, 430.0, 20.0], "Delete this project?");
        let card = frame(
            "card",
            [32.0, 32.0, 478.0, 116.0],
            Some("#E2E8F0"),
            [20.0, 24.0, 24.0, 24.0],
            vec![title, footer],
        );
        let imported = import(&padded_page(vec![card]));
        for id in ["cancel", "delete"] {
            if is_cut(&imported, id) {
                cut.push(format!("{id} {text} {share:.4}"));
            }
        }
        let b = boxes_of(&imported.project)["delete"];
        assert!((b[0] + b[2] - 486.0).abs() < 0.6, "{share} {b:?}");
    }
    assert!(cut.is_empty(), "{cut:?}");
}

fn footer_with_auto_margin(between: f64, gap: f64) -> (Imported, f64) {
    let skip = arial_button("skip", "Skip for now", 0.0, 0.94);
    let back = arial_button("back", "Cancel", 0.0, 1.1);
    let next = arial_button("next", "Continue to payment", 0.0, 0.94);
    let widths = [&skip, &back, &next].map(|e| e.bounds.unwrap()[2]);
    let second = 44.0 + widths[0] + between;
    let third = second + widths[1] + gap;
    let end = third + widths[2];
    let mut cells = vec![(skip, 44.0), (back, second), (next, third)];
    for (e, x) in &mut cells {
        let b = e.bounds.as_mut().unwrap();
        b[0] = *x;
        b[1] = 44.0;
    }
    let mut card = frame(
        "card",
        [32.0, 32.0, end - 20.0, 60.0],
        Some("#E2E8F0"),
        [12.0; 4],
        cells.into_iter().map(|(e, _)| e).collect(),
    );
    card.style.gap = Some(gap);
    (import(&hemmed_in(card)), end)
}

#[test]
fn a_missing_font_button_grows_into_the_space_an_auto_margin_leaves() {
    let (imported, end) = footer_with_auto_margin(60.0, 8.0);
    let spacer = width(&imported.root, "spacer");
    assert!(
        matches!(spacer, Some(SizeValue::Px(v)) if v < 44.0),
        "{spacer:?}"
    );
    assert_whole_label(&imported, "skip", "Skip for now");
    assert_whole_label(&imported, "next", "Continue to payment");
    let boxes = boxes_of(&imported.project);
    let (skip, back, next) = (boxes["skip"], boxes["back"], boxes["next"]);
    assert!((skip[0] - 44.0).abs() < 0.1, "{skip:?}");
    assert!((next[0] + next[2] - end).abs() < 0.1, "{next:?} {end}");
    assert!((next[0] - back[0] - back[2] - 8.0).abs() < 0.1, "{next:?}");
    assert!(back[0] - skip[0] - skip[2] >= 16.0 - 0.1, "{back:?}");
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.starts_with("fitted: spacer width was 44, now ")),
        "{:?}",
        imported.notes
    );
}

#[test]
fn the_space_an_auto_margin_leaves_is_never_used_up() {
    for (between, gap) in [(20.0, 4.0), (44.0, 20.0)] {
        let (imported, end) = footer_with_auto_margin(between, gap);
        let boxes = boxes_of(&imported.project);
        let (skip, back, next) = (boxes["skip"], boxes["back"], boxes["next"]);
        let kept = back[0] - skip[0] - skip[2];
        assert!(kept >= gap.max(16.0) - 0.1, "{between} {gap} {kept}");
        assert!(next[0] + next[2] <= end + 0.1, "{between} {next:?} {end}");
        assert!(is_cut(&imported, "next"), "{between} {gap}");
    }
}

#[test]
fn missing_font_buttons_pushed_apart_grow_into_the_space_between() {
    let back = arial_button("back", "Learn more", 0.0, 0.94);
    let next = arial_button("next", "Continue to payment", 0.0, 0.94);
    let last = 756.0 - next.bounds.unwrap()[2];
    let imported = card_with(vec![(back, 44.0), (next, last)], None);
    assert_whole_label(&imported, "back", "Learn more");
    assert_whole_label(&imported, "next", "Continue to payment");
    let boxes = boxes_of(&imported.project);
    let (a, b) = (boxes["back"], boxes["next"]);
    assert!((a[0] - 44.0).abs() < 0.1, "{a:?}");
    assert!((b[0] + b[2] - 756.0).abs() < 0.1, "{b:?}");
}

#[test]
fn a_centred_missing_font_button_stays_centred() {
    let button = arial_button("b", "Get started for free", 0.0, 0.94);
    let x = 400.0 - button.bounds.unwrap()[2] / 2.0;
    let imported = card_with(vec![(button, x)], None);
    assert_whole_label(&imported, "b", "Get started for free");
    let b = boxes_of(&imported.project)["b"];
    assert!((b[0] + b[2] / 2.0 - 400.0).abs() < 0.1, "{b:?}");
}

#[test]
fn chips_in_a_row_that_scrolls_sideways_grow() {
    let texts = [
        "In progress",
        "Awaiting approval",
        "Notifications",
        "Get started for free",
        "Download invoice",
        "Forgot password?",
        "Continue to payment",
        "View all orders",
    ];
    let chips = texts
        .iter()
        .enumerate()
        .map(|(i, t)| arial_button(&format!("chip-{i}"), t, 32.0, 0.94))
        .collect();
    let mut row = button_row(chips, 0.0, None);
    row.bounds.as_mut().unwrap()[2] = 736.0;
    let imported = import(&padded_page(vec![row]));
    assert!(find(&imported.root, "row").scroll.is_some());
    for (i, t) in texts.iter().enumerate() {
        assert_whole_label(&imported, &format!("chip-{i}"), t);
    }
}

#[test]
fn a_free_positioned_missing_font_button_does_not_cover_its_neighbour() {
    for (gap, cut) in [(2.0, true), (60.0, false)] {
        let button = arial_button("b", "Awaiting approval", 52.0, 0.94);
        let b = button.bounds.unwrap();
        let mut beside = el("beside", "div", [b[0] + b[2] + gap, 40.0, 60.0, 60.0]);
        beside.style.background = Some(hex("#16A34A"));
        let mut under = el("under", "div", [40.0, 50.0, 90.0, 90.0]);
        under.style.background = Some(hex("#FACC15"));
        let scene = frame(
            "scene",
            [32.0, 32.0, 600.0, 160.0],
            Some("#E2E8F0"),
            [0.0; 4],
            vec![under, button, beside],
        );
        let imported = import(&padded_page(vec![scene]));
        let mode = find(&imported.root, "scene").layout.as_ref().unwrap().mode;
        assert_eq!(mode, protodactyl_model::LayoutMode::None);
        let boxes = boxes_of(&imported.project);
        let (b, beside) = (boxes["b"], boxes["beside"]);
        assert!(b[0] + b[2] <= beside[0] + 0.01, "{gap} {b:?} {beside:?}");
        assert_eq!(is_cut(&imported, "b"), cut, "{gap}");
    }
}

#[test]
fn a_two_line_button_without_a_line_height_is_not_a_one_line_control() {
    let text = "Quarterly review notes for the new regions";
    for (font_size, height, padding) in [
        (15.0, 59.0, [8.0, 12.0, 8.0, 12.0]),
        (11.0, 27.0, [0.0, 8.0, 0.0, 8.0]),
        (13.0, 35.0, [0.0, 8.0, 0.0, 8.0]),
    ] {
        let mut c = highlighted("button", text, [32.0, 32.0, 172.0, height], padding);
        let style = &mut c.elements[0].children[0].style;
        style.font_family = Some("Arial".to_string());
        style.font_size = Some(font_size);
        style.line_height = None;
        assert_whole_and_inside(&import(&c));
    }
}

#[test]
fn a_fixed_box_grows_with_the_missing_font_text_inside_it() {
    let mut text = missing_block("t", "Arial", 14.0, 6, 44.0);
    text.bounds.as_mut().unwrap()[0] = 44.0;
    let inner = frame(
        "inner",
        [32.0, 32.0, 260.0, 130.0],
        Some("#FEE2E2"),
        [12.0; 4],
        vec![text],
    );
    let beside = frame(
        "beside",
        [308.0, 32.0, 100.0, 130.0],
        Some("#CBD5E1"),
        [0.0; 4],
        vec![],
    );
    let row = frame(
        "row",
        [32.0, 32.0, 736.0, 130.0],
        Some("#FFFFFF"),
        [0.0; 4],
        vec![inner, beside],
    );
    let imported = import(&padded_page(vec![row]));
    let boxes = boxes_of(&imported.project);
    assert!(boxes["t"][3] > 110.0, "{:?}", boxes["t"]);
    assert_whole_and_inside(&imported);
}

#[test]
fn a_wrapper_lower_than_its_missing_font_text_does_not_hide_a_line() {
    let mut text = txt("t", [32.0, 29.0, 73.0, 27.0], "again. If");
    text.native_type = "span".to_string();
    text.style.font_family = Some("Arial".to_string());
    text.style.font_size = Some(20.0);
    text.style.line_height = Some(22.0);
    let line = frame(
        "line",
        [32.0, 32.0, 273.0, 23.0],
        None,
        [0.0; 4],
        vec![text],
    );
    let imported = import(&padded_page(vec![line]));
    let drawn = boxes_of(&imported.project)["t"][3];
    assert!(drawn > 40.0, "{drawn}");
    assert_whole_and_inside(&imported);
}

#[test]
fn a_free_positioned_box_grows_with_its_missing_font_text() {
    let text = missing_block("t", "Arial", 14.0, 6, 32.0);
    let mut block = missing_block("p", "Arial", 14.0, 6, 60.0);
    block.bounds.as_mut().unwrap()[0] = 200.0;
    colour(&mut block);
    let stack = frame(
        "stack",
        [32.0, 32.0, 500.0, 150.0],
        Some("#FFFFFF"),
        [0.0; 4],
        vec![text, block],
    );
    assert_whole_and_inside(&import(&padded_page(vec![stack])));
}

#[test]
fn one_note_names_every_text_in_a_missing_font() {
    let mut blocks = Vec::new();
    for i in 0..9 {
        let family = if i % 2 == 0 { "Arial" } else { "Georgia" };
        let y = 32.0 + 40.0 * f64::from(i);
        blocks.push(missing_block(&format!("node-{i}"), family, 14.0, 2, y));
    }
    let mut button = arial_button("save", "Awaiting approval", 32.0, 0.7);
    button.bounds.as_mut().unwrap()[1] = 400.0;
    blocks.push(button);
    let imported = import(&padded_page(blocks));
    let notes: Vec<&String> = imported
        .notes
        .iter()
        .filter(|n| n.starts_with("font not "))
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", imported.notes);
    for i in 0..9 {
        assert!(notes[0].contains(&format!("node-{i}")), "{}", notes[0]);
    }
    for part in [
        "Arial (6 text nodes: ",
        "Georgia (4 text nodes: ",
        "substitute font",
        "may differ in size",
        "design/protodactyl.json",
        "are cut short, which compare does not report: save. ",
    ] {
        assert!(notes[0].contains(part), "{part}: {}", notes[0]);
    }
    assert!(!notes[0].contains(" more"), "{}", notes[0]);
}

#[test]
fn text_without_a_recorded_font_is_not_told_to_declare_one() {
    let mut c = mystery_text(120.0, 40.0);
    c.elements[0].children[0].children[0].style.font_family = None;
    let imported = import(&c);
    let notes: Vec<&String> = imported
        .notes
        .iter()
        .filter(|n| n.starts_with("font not "))
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", imported.notes);
    let note = notes[0];
    assert!(note.contains("the capture has no font family"), "{note}");
    assert!(note.contains("(1 text node: t)"), "{note}");
    assert!(note.contains("capture again"), "{note}");
    assert!(note.contains("text style"), "{note}");
    assert!(!note.contains("`fonts`"), "{note}");
}

fn styled_mystery(change: &dyn Fn(&mut CapturedStyle)) -> Imported {
    styled_mystery_in(200.0, change)
}

fn styled_mystery_in(width: f64, change: &dyn Fn(&mut CapturedStyle)) -> Imported {
    let mut t = txt("t", [32.0, 32.0, width, 48.0], "Submit");
    t.style.font_family = Some("Mystery Sans".to_string());
    change(&mut t.style);
    import(&padded_page(vec![t]))
}

#[test]
fn only_visible_paint_makes_a_missing_font_text_a_control() {
    let clear = Some(hex("#2563EB00"));
    let bare: [&dyn Fn(&mut CapturedStyle); 3] = [
        &|s| s.background = clear,
        &|s| {
            s.border_width = Some(1.0);
            s.border_color = clear;
        },
        &|s| {
            s.border_width = Some(0.0);
            s.border_color = Some(hex("#2563EB"));
        },
    ];
    for (i, change) in bare.iter().enumerate() {
        let imported = styled_mystery(change);
        assert_ne!(height(&imported.root, "t"), px(48.0), "bare {i}");
        assert_eq!(min_height(&imported.root, "t"), None, "bare {i}");
    }
    let painted: [&dyn Fn(&mut CapturedStyle); 3] = [
        &|s| s.shadow = Some(true),
        &|s| s.background = Some(hex("#2563EB01")),
        &|s| {
            s.background = clear;
            s.border_width = Some(1.0);
            s.border_color = Some(hex("#2563EB"));
        },
    ];
    for (i, change) in painted.iter().enumerate() {
        let imported = styled_mystery(change);
        let min = min_height(&imported.root, "t");
        assert_eq!(min, Some(Dim::Px(48.0)), "painted {i}");
    }
}

#[test]
fn a_low_control_without_a_text_size_shows_one_line() {
    let unsized_text = |s: &mut CapturedStyle| {
        s.font_size = None;
        s.line_height = None;
    };
    let tall = styled_mystery(&|s| {
        unsized_text(s);
        s.background = Some(hex("#2563EB"));
    });
    assert_eq!(find(&tall.root, "t").children[0].max_lines, None);
    assert_grows_from(&tall, "t", 48.0);
    let control = styled_mystery(&|s| {
        unsized_text(s);
        s.background = Some(hex("#2563EB"));
        s.padding = Some([8.0, 0.0, 8.0, 0.0]);
    });
    assert_eq!(height(&control.root, "t"), px(48.0));
    let label = &find(&control.root, "t").children[0];
    assert_eq!(label.max_lines, None);
    let narrow = styled_mystery_in(40.0, &|s| {
        unsized_text(s);
        s.background = Some(hex("#2563EB"));
        s.padding = Some([8.0, 0.0, 8.0, 0.0]);
    });
    assert_eq!(height(&narrow.root, "t"), px(48.0));
    let label = &find(&narrow.root, "t").children[0];
    assert_eq!(label.max_lines, Some(1));
    assert_eq!(label.overflow, Some(TextOverflow::Ellipsis));
    let bare = styled_mystery(&unsized_text);
    assert_eq!(find(&bare.root, "t").max_lines, None);
    assert!(
        !bare.notes.iter().any(|n| n.contains("cannot spill")),
        "{:?}",
        bare.notes
    );
}

fn sibling_subtrees(order: &[usize]) -> Capture {
    let all = [
        frame(
            "sidebar",
            [0.0, 0.0, 248.0, 400.0],
            Some("#0F172A"),
            [24.0, 16.0, 24.0, 16.0],
            vec![txt("nav", [16.0, 24.0, 216.0, 20.0], "Orders")],
        ),
        frame(
            "panel",
            [248.0, 0.0, 300.0, 400.0],
            Some("#FFFFFF"),
            [20.0, 20.0, 20.0, 20.0],
            vec![txt("title", [268.0, 20.0, 260.0, 20.0], "Overview")],
        ),
        frame(
            "chip",
            [548.0, 0.0, 120.0, 40.0],
            Some("#E2E8F0"),
            [8.0, 8.0, 8.0, 8.0],
            vec![txt("chip-t", [556.0, 8.0, 104.0, 20.0], "Paid")],
        ),
    ];
    page(order.iter().map(|i| all[*i].clone()).collect())
}

fn sizes_by_id(
    c: &Capture,
) -> std::collections::BTreeMap<String, (Option<SizeValue>, Option<SizeValue>)> {
    let imported = import(c);
    let mut out = std::collections::BTreeMap::new();
    fn walk(
        n: &Node,
        out: &mut std::collections::BTreeMap<String, (Option<SizeValue>, Option<SizeValue>)>,
    ) {
        let s = n.size.clone().unwrap_or_default();
        out.insert(n.id.as_str().to_string(), (s.w.clone(), s.h.clone()));
        for c in &n.children {
            walk(c, out);
        }
    }
    walk(&imported.root, &mut out);
    out
}

#[test]
fn sibling_order_does_not_change_the_result() {
    let a = sizes_by_id(&sibling_subtrees(&[0, 1, 2]));
    let b = sizes_by_id(&sibling_subtrees(&[2, 0, 1]));
    assert_eq!(a, b);
    for id in ["sidebar", "panel", "chip"] {
        assert!(a.contains_key(id));
    }
}

#[test]
fn analysing_twice_gives_the_same_sizes() {
    let c = dashboard_shell();
    let first = analyse(&c, None, &ctx());
    let second = analyse(&c, None, &ctx());
    let sizes = |a: &protodactyl_import::Analysis| -> Vec<_> {
        a.containers.iter().map(|x| x.child_sizes.clone()).collect()
    };
    assert_eq!(sizes(&first), sizes(&second));
    assert_eq!(first.fit, second.fit);
}

#[test]
fn replaced_sizes_are_listed_in_the_report() {
    let imported = import(&dashboard_shell());
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.starts_with("fitted: sidebar w was hug, now 248")),
        "{:?}",
        imported.notes
    );
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.starts_with("fitted: 1 size was replaced"))
    );
}

fn nested_boxes(levels: usize) -> Capture {
    let mut inner = frame(
        "level-0",
        [0.0, 0.0, 300.0, 40.0],
        Some("#E2E8F0"),
        [0.0; 4],
        vec![],
    );
    for k in 1..levels {
        inner = frame(
            &format!("level-{k}"),
            [0.0, 0.0, 300.0 + 10.0 * k as f64, 40.0],
            None,
            [0.0; 4],
            vec![inner],
        );
    }
    page(vec![inner])
}

#[test]
fn reaching_the_round_limit_names_the_nodes_still_changing() {
    let mut a = analyse_inferred(&nested_boxes(40), None, &ctx(), &FitEnv::none());
    for c in &mut a.containers {
        c.layout.align = Some(Align::Start);
        for s in &mut c.child_sizes {
            s.w = Some(SizeValue::Hug);
        }
    }
    refit(&mut a, &ctx(), &FitEnv::none());
    let capped: Vec<&String> = a
        .fit
        .gave_up
        .iter()
        .map(|g| &g.reason)
        .filter(|r| r.contains("limit of"))
        .collect();
    assert!(!capped.is_empty(), "{:?}", a.fit.gave_up);
    for reason in &capped {
        assert!(reason.contains("level-"), "{reason}");
    }
}

#[test]
fn a_node_without_a_captured_box_is_named_in_the_report() {
    let mut c = bordered_card();
    let mut ghost = el("ghost", "div", [0.0; 4]);
    ghost.bounds = None;
    c.elements[0].children.push(ghost);
    let imported = import(&c);
    let named: Vec<&String> = imported
        .notes
        .iter()
        .filter(|n| n.starts_with("fit gave up at ghost: "))
        .collect();
    assert_eq!(named.len(), 1, "{:?}", imported.notes);
}
