use protodactyl_import::{CleanNode, CleanTree, Confidence, Spacer, clean, infer_layout};
use protodactyl_model::{
    Align, Capture, CaptureSource, CapturedStyle, Color, Dim, Element, Justify, Layout, LayoutMode,
    Padding, Scroll, ScrollAxis, Size, SizeValue, StyleSource, SystemUi, Tolerances, Viewport,
};

fn el(id: Option<&str>, bounds: [f64; 4]) -> Element {
    Element {
        id: id.map(str::to_string),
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

fn text_el(id: &str, bounds: [f64; 4], text: &str) -> Element {
    let mut e = el(Some(id), bounds);
    e.text = Some(text.to_string());
    e
}

fn bg() -> CapturedStyle {
    CapturedStyle {
        background: Some(Color::parse_hex("#112233").unwrap()),
        ..CapturedStyle::default()
    }
}

fn capture(elements: Vec<Element>) -> Capture {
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
        elements,
        device_info: None,
    }
}

fn rooted(children: Vec<Element>) -> Capture {
    let mut root = el(Some("root"), [0.0, 0.0, 400.0, 800.0]);
    root.children = children;
    capture(vec![root])
}

fn sz(w: SizeValue, h: SizeValue) -> Size {
    Size {
        w: Some(w),
        h: Some(h),
        ..Size::default()
    }
}

fn px(v: f64) -> SizeValue {
    SizeValue::Px(v)
}

fn find<'a>(tree: &'a CleanTree, path: &[usize]) -> &'a CleanNode {
    let mut n = &tree.root;
    for i in path {
        n = &n.children[*i];
    }
    n
}

fn ids(n: &CleanNode) -> Vec<Option<String>> {
    n.children.iter().map(|c| c.element.id.clone()).collect()
}

#[test]
fn stacked_children_become_column_with_gap() {
    let cap = rooted(vec![
        text_el("a", [16.0, 16.0, 100.0, 20.0], "A"),
        el(Some("b"), [16.0, 52.0, 368.0, 40.0]),
        el(Some("c"), [16.0, 108.0, 368.0, 40.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    let out = infer_layout(&tree, &Tolerances::default());
    let root = &out[0];
    assert_eq!(root.path, Vec::<usize>::new());
    assert_eq!(
        root.layout,
        Layout {
            mode: LayoutMode::Column,
            gap: Some(Dim::Px(16.0)),
            padding: Some(Padding::Sides([
                Dim::Px(16.0),
                Dim::Px(16.0),
                Dim::Px(652.0),
                Dim::Px(16.0)
            ])),
            align: Some(Align::Start),
            justify: None,
            columns: None,
            rows: None,
        }
    );
    assert_eq!(
        root.child_sizes,
        vec![
            sz(SizeValue::Hug, SizeValue::Hug),
            sz(SizeValue::Fill, px(40.0)),
            sz(SizeValue::Fill, px(40.0)),
        ]
    );
    assert_eq!(root.order, vec![0, 1, 2]);
    assert!(root.spacers.is_empty());
    assert_eq!(root.confidence, Confidence::High);
    assert_eq!(root.note, None);
}

#[test]
fn side_by_side_become_row() {
    let cap = rooted(vec![
        el(Some("a"), [10.0, 100.0, 80.0, 50.0]),
        el(Some("b"), [100.0, 100.0, 80.0, 50.0]),
        el(Some("c"), [190.0, 100.0, 80.0, 50.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    let out = infer_layout(&tree, &Tolerances::default());
    let root = &out[0];
    assert_eq!(
        root.layout,
        Layout {
            mode: LayoutMode::Row,
            gap: Some(Dim::Px(10.0)),
            padding: Some(Padding::Sides([
                Dim::Px(100.0),
                Dim::Px(130.0),
                Dim::Px(650.0),
                Dim::Px(10.0)
            ])),
            align: Some(Align::Start),
            justify: None,
            columns: None,
            rows: None,
        }
    );
    assert_eq!(root.child_sizes, vec![sz(px(80.0), px(50.0)); 3]);
    assert_eq!(root.confidence, Confidence::High);
}

#[test]
fn unequal_gaps_get_spacer() {
    let cap = rooted(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 50.0]),
        el(Some("b"), [0.0, 60.0, 400.0, 50.0]),
        el(Some("c"), [0.0, 120.0, 400.0, 50.0]),
        el(Some("d"), [0.0, 260.0, 400.0, 50.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    let out = infer_layout(&tree, &Tolerances::default());
    let root = &out[0];
    assert_eq!(root.layout.gap, Some(Dim::Px(10.0)));
    assert_eq!(root.layout.mode, LayoutMode::Column);
    assert_eq!(root.layout.align, Some(Align::Stretch));
    assert_eq!(
        root.spacers,
        vec![Spacer {
            before: 3,
            size: sz(SizeValue::Fill, SizeValue::Fill),
        }]
    );
    assert_eq!(root.child_sizes, vec![sz(SizeValue::Fill, px(50.0)); 4]);
    assert_eq!(root.confidence, Confidence::High);
}

#[test]
fn unequal_gaps_middle_spacer_is_fixed() {
    let cap = rooted(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 50.0]),
        el(Some("b"), [0.0, 60.0, 400.0, 50.0]),
        el(Some("c"), [0.0, 220.0, 400.0, 50.0]),
        el(Some("d"), [0.0, 280.0, 400.0, 50.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    let out = infer_layout(&tree, &Tolerances::default());
    let root = &out[0];
    assert_eq!(root.layout.gap, Some(Dim::Px(10.0)));
    assert_eq!(
        root.spacers,
        vec![Spacer {
            before: 2,
            size: sz(SizeValue::Fill, px(90.0)),
        }]
    );
}

#[test]
fn padding_from_edges() {
    let cap = rooted(vec![
        el(Some("a"), [20.0, 30.0, 300.0, 40.0]),
        el(Some("b"), [20.0, 80.0, 300.0, 40.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    let out = infer_layout(&tree, &Tolerances::default());
    let root = &out[0];
    assert_eq!(
        root.layout,
        Layout {
            mode: LayoutMode::Column,
            gap: Some(Dim::Px(10.0)),
            padding: Some(Padding::Sides([
                Dim::Px(30.0),
                Dim::Px(80.0),
                Dim::Px(680.0),
                Dim::Px(20.0)
            ])),
            align: Some(Align::Start),
            justify: None,
            columns: None,
            rows: None,
        }
    );
    assert_eq!(root.child_sizes, vec![sz(px(300.0), px(40.0)); 2]);
}

#[test]
fn full_width_child_is_fill() {
    let cap = rooted(vec![
        el(Some("a"), [16.0, 16.0, 368.0, 40.0]),
        text_el("t", [16.0, 72.0, 368.0, 20.0], "Hello"),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    let out = infer_layout(&tree, &Tolerances::default());
    let root = &out[0];
    assert_eq!(
        root.layout,
        Layout {
            mode: LayoutMode::Column,
            gap: Some(Dim::Px(16.0)),
            padding: Some(Padding::Sides([
                Dim::Px(16.0),
                Dim::Px(16.0),
                Dim::Px(708.0),
                Dim::Px(16.0)
            ])),
            align: Some(Align::Stretch),
            justify: None,
            columns: None,
            rows: None,
        }
    );
    assert_eq!(
        root.child_sizes,
        vec![
            sz(SizeValue::Fill, px(40.0)),
            sz(SizeValue::Fill, SizeValue::Hug)
        ]
    );
}

#[test]
fn cross_alignment_center_and_end() {
    let center = rooted(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 40.0]),
        el(Some("b"), [100.0, 50.0, 200.0, 40.0]),
    ]);
    let out = infer_layout(
        &clean(&center, &Tolerances::default()),
        &Tolerances::default(),
    );
    assert_eq!(out[0].layout.align, Some(Align::Center));
    assert_eq!(
        out[0].child_sizes,
        vec![sz(SizeValue::Fill, px(40.0)), sz(px(200.0), px(40.0))]
    );

    let end = rooted(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 40.0]),
        el(Some("b"), [200.0, 50.0, 200.0, 40.0]),
    ]);
    let out = infer_layout(&clean(&end, &Tolerances::default()), &Tolerances::default());
    assert_eq!(out[0].layout.align, Some(Align::End));
    assert_eq!(out[0].confidence, Confidence::High);

    let mixed = rooted(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 40.0]),
        el(Some("b"), [30.0, 50.0, 100.0, 40.0]),
        el(Some("c"), [200.0, 100.0, 120.0, 40.0]),
    ]);
    let out = infer_layout(
        &clean(&mixed, &Tolerances::default()),
        &Tolerances::default(),
    );
    assert_eq!(out[0].layout.align, Some(Align::Start));
    assert_eq!(out[0].confidence, Confidence::Low);
    assert_eq!(out[0].note.as_deref(), Some("mixed alignment"));
}

#[test]
fn wrapper_without_style_is_collapsed() {
    let mut wrapper = el(None, [16.0, 16.0, 368.0, 100.0]);
    wrapper.children = vec![el(Some("inner"), [16.0, 16.0, 368.0, 100.0])];
    let cap = rooted(vec![wrapper]);
    let tree = clean(&cap, &Tolerances::default());
    assert_eq!(ids(&tree.root), vec![Some("inner".to_string())]);
    assert_eq!(tree.root.children[0].path, vec![0]);
    assert!(tree.root.children[0].element.children.is_empty());

    let mut styled = el(None, [16.0, 16.0, 368.0, 100.0]);
    styled.style = bg();
    styled.children = vec![el(Some("inner"), [16.0, 16.0, 368.0, 100.0])];
    let tree = clean(&rooted(vec![styled]), &Tolerances::default());
    assert_eq!(tree.root.children.len(), 1);
    assert_eq!(tree.root.children[0].element.id, None);
    assert_eq!(ids(&tree.root.children[0]), vec![Some("inner".to_string())]);
}

#[test]
fn tagged_wrapper_is_kept() {
    let mut wrapper = el(Some("card"), [16.0, 16.0, 368.0, 100.0]);
    wrapper.children = vec![el(Some("inner"), [16.0, 16.0, 368.0, 100.0])];
    let tree = clean(&rooted(vec![wrapper]), &Tolerances::default());
    assert_eq!(ids(&tree.root), vec![Some("card".to_string())]);
    assert_eq!(ids(&tree.root.children[0]), vec![Some("inner".to_string())]);
}

#[test]
fn overlap_falls_back_to_absolute() {
    let cap = rooted(vec![
        el(Some("a"), [10.0, 10.0, 200.0, 200.0]),
        el(Some("b"), [100.0, 100.0, 200.0, 200.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    let out = infer_layout(&tree, &Tolerances::default());
    let root = &out[0];
    assert_eq!(
        root.layout,
        Layout {
            mode: LayoutMode::None,
            gap: None,
            padding: None,
            align: None,
            justify: None,
            columns: None,
            rows: None,
        }
    );
    assert_eq!(root.child_sizes, vec![sz(px(200.0), px(200.0)); 2]);
    assert_eq!(root.confidence, Confidence::Low);
    assert_eq!(root.note.as_deref(), Some("overlapping children"));
}

#[test]
fn overflowing_children_keep_fixed_sizes() {
    let cap = rooted(vec![el(Some("a"), [0.0, 0.0, 600.0, 100.0])]);
    let out = infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default());
    assert_eq!(out[0].layout.mode, LayoutMode::Column);
    assert_eq!(out[0].layout.align, Some(Align::Start));
    assert_eq!(out[0].child_sizes, vec![sz(px(600.0), px(100.0))]);
    assert_eq!(out[0].confidence, Confidence::Low);
    assert_eq!(out[0].note.as_deref(), Some("overflowing children"));
}

#[test]
fn zero_size_rules() {
    let mut zero_parent = el(None, [0.0, 0.0, 0.0, 0.0]);
    zero_parent.children = vec![
        el(Some("x"), [10.0, 10.0, 50.0, 50.0]),
        el(Some("y"), [10.0, 70.0, 50.0, 50.0]),
    ];
    let mut tagged_zero = el(Some("keep"), [0.0, 0.0, 0.0, 0.0]);
    tagged_zero.children = vec![el(Some("z"), [10.0, 130.0, 50.0, 50.0])];
    let cap = rooted(vec![
        el(None, [5.0, 5.0, 0.0, 10.0]),
        zero_parent,
        tagged_zero,
    ]);
    let tree = clean(&cap, &Tolerances::default());
    assert_eq!(
        ids(&tree.root),
        vec![
            Some("x".to_string()),
            Some("y".to_string()),
            Some("keep".to_string())
        ]
    );
    assert_eq!(ids(&tree.root.children[2]), vec![Some("z".to_string())]);
}

#[test]
fn invisible_dropped_and_text_with_children_is_split() {
    let mut hidden = el(Some("hidden"), [0.0, 0.0, 10.0, 10.0]);
    hidden.visible = false;
    let mut card = text_el("card", [10.0, 10.0, 300.0, 100.0], "Title");
    card.style.padding = Some([8.0, 12.0, 8.0, 12.0]);
    card.style.color = Some(Color::parse_hex("#ff0000").unwrap());
    card.children = vec![el(Some("icon"), [20.0, 50.0, 20.0, 20.0])];
    let tree = clean(&rooted(vec![hidden, card]), &Tolerances::default());
    assert_eq!(ids(&tree.root), vec![Some("card".to_string())]);
    let card = &tree.root.children[0];
    assert_eq!(card.element.text, None);
    assert_eq!(card.children.len(), 2);
    let t = &card.children[0];
    assert_eq!(t.element.text.as_deref(), Some("Title"));
    assert_eq!(t.element.bounds, Some([22.0, 18.0, 276.0, 32.0]));
    assert_eq!(
        t.element.style.color,
        Some(Color::parse_hex("#ff0000").unwrap())
    );
    assert_eq!(t.element.id, None);
    assert_eq!(t.path, vec![0, 0]);
    assert_eq!(card.children[1].path, vec![0, 1]);
}

#[test]
fn root_selection_and_synthetic_root() {
    let cap = capture(vec![
        el(Some("root"), [0.0, 0.0, 400.0, 800.0]),
        el(Some("extra"), [10.0, 10.0, 50.0, 50.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    assert_eq!(tree.root.element.id.as_deref(), Some("root"));
    assert_eq!(ids(&tree.root), vec![Some("extra".to_string())]);

    let cap = capture(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 400.0]),
        el(Some("b"), [0.0, 400.0, 400.0, 400.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    assert_eq!(tree.root.element.id, None);
    assert_eq!(tree.root.element.bounds, Some([0.0, 0.0, 400.0, 800.0]));
    assert_eq!(
        ids(&tree.root),
        vec![Some("a".to_string()), Some("b".to_string())]
    );
    let out = infer_layout(&tree, &Tolerances::default());
    assert_eq!(out[0].layout.mode, LayoutMode::Column);
    assert_eq!(out[0].layout.gap, Some(Dim::Px(0.0)));
    assert_eq!(out[0].layout.padding, None);
    assert_eq!(out[0].layout.align, Some(Align::Stretch));
}

#[test]
fn nested_containers_get_paths_and_hug() {
    let mut button = el(Some("btn"), [16.0, 16.0, 120.0, 48.0]);
    button.style = bg();
    button.style.padding = Some([12.0, 16.0, 12.0, 16.0]);
    button.children = vec![text_el("label", [32.0, 28.0, 88.0, 24.0], "Go")];
    let tree = clean(&rooted(vec![button]), &Tolerances::default());
    let out = infer_layout(&tree, &Tolerances::default());
    assert_eq!(out.len(), 2);
    assert_eq!(out[1].path, vec![0]);
    assert_eq!(out[0].child_sizes, vec![sz(SizeValue::Hug, SizeValue::Hug)]);
    assert_eq!(out[1].layout.mode, LayoutMode::Column);
    assert_eq!(
        out[1].layout.padding,
        Some(Padding::Sides([
            Dim::Px(12.0),
            Dim::Px(16.0),
            Dim::Px(12.0),
            Dim::Px(16.0)
        ]))
    );
    assert_eq!(out[1].layout.align, Some(Align::Stretch));
    assert_eq!(
        out[1].child_sizes,
        vec![sz(SizeValue::Fill, SizeValue::Hug)]
    );
    assert_eq!(find(&tree, &[0, 0]).element.id.as_deref(), Some("label"));
}

#[test]
fn deterministic() {
    let cap = rooted(vec![
        el(Some("a"), [16.0, 16.0, 368.0, 40.0]),
        el(Some("b"), [16.0, 70.0, 368.0, 40.0]),
        el(Some("c"), [16.0, 200.0, 368.0, 40.0]),
    ]);
    let t1 = clean(&cap, &Tolerances::default());
    let t2 = clean(&cap, &Tolerances::default());
    assert_eq!(t1, t2);
    let tol = Tolerances::default();
    let r1 = infer_layout(&t1, &tol);
    let r2 = infer_layout(&t2, &tol);
    assert_eq!(r1, r2);
    assert!(!r1.is_empty());
}

fn padded(bounds: [f64; 4], pad: [f64; 4], children: Vec<Element>) -> Capture {
    let mut root = el(Some("root"), [0.0, 0.0, 400.0, 800.0]);
    let mut inner = el(Some("box"), bounds);
    inner.style.padding = Some(pad);
    inner.children = children;
    root.children = vec![inner];
    capture(vec![root])
}

fn box_container(cap: &Capture) -> protodactyl_import::InferredContainer {
    let tree = clean(cap, &Tolerances::default());
    infer_layout(&tree, &Tolerances::default())
        .into_iter()
        .find(|c| c.path == vec![0])
        .unwrap()
}

#[test]
fn captured_padding_lone_child_start() {
    let cap = padded(
        [0.0, 0.0, 400.0, 100.0],
        [0.0; 4],
        vec![el(Some("c"), [0.0, 0.0, 100.0, 50.0])],
    );
    let c = box_container(&cap);
    assert_eq!(
        c.layout,
        Layout {
            mode: LayoutMode::Column,
            gap: None,
            padding: None,
            align: Some(Align::Start),
            justify: None,
            columns: None,
            rows: None,
        }
    );
    assert_eq!(c.child_sizes, vec![sz(px(100.0), px(50.0))]);
    assert_eq!(c.confidence, Confidence::High);
}

#[test]
fn captured_padding_lone_child_center_and_end() {
    let centre = padded(
        [0.0, 0.0, 400.0, 100.0],
        [0.0; 4],
        vec![el(Some("c"), [150.0, 0.0, 100.0, 50.0])],
    );
    let c = box_container(&centre);
    assert_eq!(c.layout.align, Some(Align::Center));
    assert_eq!(c.layout.padding, None);
    assert_eq!(c.child_sizes, vec![sz(px(100.0), px(50.0))]);

    let end = padded(
        [0.0, 0.0, 400.0, 100.0],
        [0.0; 4],
        vec![el(Some("c"), [300.0, 0.0, 100.0, 50.0])],
    );
    let c = box_container(&end);
    assert_eq!(c.layout.align, Some(Align::End));
    assert_eq!(c.child_sizes, vec![sz(px(100.0), px(50.0))]);
}

#[test]
fn captured_padding_main_lead_is_first_child_offset() {
    let cap = padded(
        [0.0, 0.0, 400.0, 200.0],
        [10.0, 16.0, 12.0, 16.0],
        vec![
            el(Some("a"), [16.0, 30.0, 368.0, 40.0]),
            el(Some("b"), [16.0, 80.0, 368.0, 40.0]),
        ],
    );
    let c = box_container(&cap);
    assert_eq!(
        c.layout,
        Layout {
            mode: LayoutMode::Column,
            gap: Some(Dim::Px(10.0)),
            padding: Some(Padding::Sides([
                Dim::Px(30.0),
                Dim::Px(16.0),
                Dim::Px(12.0),
                Dim::Px(16.0)
            ])),
            align: Some(Align::Stretch),
            justify: None,
            columns: None,
            rows: None,
        }
    );
    assert_eq!(c.child_sizes, vec![sz(SizeValue::Fill, px(40.0)); 2]);
}

fn simulate(c: &protodactyl_import::InferredContainer, sizes: &[f64], lead: f64) -> Vec<f64> {
    let gap = match c.layout.gap {
        Some(Dim::Px(g)) => g,
        _ => 0.0,
    };
    let mut pos = vec![0.0; sizes.len()];
    let mut y = lead;
    for (k, &i) in c.order.iter().enumerate() {
        if k > 0 {
            y += gap;
        }
        if let Some(sp) = c.spacers.iter().find(|s| s.before == i) {
            let Some(SizeValue::Px(h)) = sp.size.h else {
                panic!("fixed spacer expected")
            };
            y += h + gap;
        }
        pos[i] = y;
        y += sizes[i];
    }
    pos
}

#[test]
fn small_gap_becomes_gap_and_larger_get_spacers() {
    let ys = [0.0, 70.0, 140.0, 195.0];
    let cap = rooted(
        ys.iter()
            .enumerate()
            .map(|(i, y)| el(Some(&format!("n{i}")), [0.0, *y, 400.0, 50.0]))
            .collect(),
    );
    let out = infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default());
    let c = &out[0];
    assert_eq!(c.layout.gap, Some(Dim::Px(5.0)));
    assert_eq!(c.confidence, Confidence::High);
    assert_eq!(
        c.spacers,
        vec![
            Spacer {
                before: 1,
                size: sz(SizeValue::Fill, px(10.0))
            },
            Spacer {
                before: 2,
                size: sz(SizeValue::Fill, px(10.0))
            },
        ]
    );
    assert_eq!(c.child_sizes, vec![sz(SizeValue::Fill, px(50.0)); 4]);
    assert_eq!(simulate(c, &[50.0; 4], 0.0), vec![0.0, 70.0, 140.0, 195.0]);
}

#[test]
fn small_gap_first_and_reversed_inputs() {
    let ys = [0.0, 55.0, 125.0, 195.0];
    let cap = rooted(
        ys.iter()
            .enumerate()
            .map(|(i, y)| el(Some(&format!("n{i}")), [0.0, *y, 400.0, 50.0]))
            .collect(),
    );
    let out = infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default());
    let c = &out[0];
    assert_eq!(c.layout.gap, Some(Dim::Px(5.0)));
    assert_eq!(c.confidence, Confidence::High);
    assert_eq!(c.spacers.len(), 2);
    assert_eq!(simulate(c, &[50.0; 4], 0.0), ys.to_vec());
}

#[test]
fn reversed_dom_order_gives_same_result_through_order() {
    let make = |rev: bool| {
        let mut kids = vec![
            el(Some("a"), [10.0, 10.0, 80.0, 30.0]),
            el(Some("b"), [100.0, 10.0, 80.0, 30.0]),
            el(Some("c"), [190.0, 10.0, 120.0, 30.0]),
            el(Some("d"), [330.0, 10.0, 60.0, 30.0]),
        ];
        if rev {
            kids.reverse();
        }
        let tree = clean(&rooted(kids), &Tolerances::default());
        let out = infer_layout(&tree, &Tolerances::default());
        (tree, out)
    };
    let (t1, o1) = make(false);
    let (t2, o2) = make(true);
    let c1 = &o1[0];
    let c2 = &o2[0];
    assert_eq!(c1.layout, c2.layout);
    assert_eq!(c1.layout.mode, LayoutMode::Row);
    assert_eq!(c1.confidence, c2.confidence);
    let id = |t: &protodactyl_import::CleanTree, i: usize| t.root.children[i].element.id.clone();
    let seq1: Vec<_> = c1.order.iter().map(|&i| id(&t1, i)).collect();
    let seq2: Vec<_> = c2.order.iter().map(|&i| id(&t2, i)).collect();
    assert_eq!(seq1, seq2);
    let sizes1: Vec<_> = c1
        .order
        .iter()
        .map(|&i| c1.child_sizes[i].clone())
        .collect();
    let sizes2: Vec<_> = c2
        .order
        .iter()
        .map(|&i| c2.child_sizes[i].clone())
        .collect();
    assert_eq!(sizes1, sizes2);
    assert_eq!(c1.spacers.len(), c2.spacers.len());
}

#[test]
fn equal_position_ties_are_stable_in_dom_order() {
    let kids = vec![
        el(Some("p"), [0.0, 100.0, 0.0, 0.0]),
        el(Some("q"), [0.0, 100.0, 0.0, 0.0]),
        el(Some("r"), [0.0, 100.0, 0.0, 0.0]),
    ];
    let out = infer_layout(
        &clean(&rooted(kids), &Tolerances::default()),
        &Tolerances::default(),
    );
    assert_eq!(out[0].order, vec![0, 1, 2]);
}

#[test]
fn reverse_dom_with_spacer_is_consistent() {
    let mut kids = vec![
        el(Some("a"), [0.0, 0.0, 400.0, 50.0]),
        el(Some("b"), [0.0, 60.0, 400.0, 50.0]),
        el(Some("c"), [0.0, 220.0, 400.0, 50.0]),
        el(Some("d"), [0.0, 280.0, 400.0, 50.0]),
    ];
    kids.reverse();
    let tree = clean(&rooted(kids), &Tolerances::default());
    let c = &infer_layout(&tree, &Tolerances::default())[0];
    assert_eq!(c.order, vec![3, 2, 1, 0]);
    assert_eq!(c.spacers.len(), 1);
    let before = c.spacers[0].before;
    assert_eq!(before, 1);
    assert_eq!(tree.root.children[before].element.id.as_deref(), Some("c"));
    assert_eq!(c.spacers[0].size, sz(SizeValue::Fill, px(90.0)));
    let pos = simulate(c, &[50.0; 4], 0.0);
    assert_eq!(pos, vec![280.0, 220.0, 60.0, 0.0]);
}

#[test]
fn tall_column_overflow_keeps_direction() {
    let cap = rooted(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 600.0]),
        el(Some("b"), [0.0, 610.0, 400.0, 600.0]),
    ]);
    let out = infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default());
    let c = &out[0];
    assert_eq!(
        c.layout,
        Layout {
            mode: LayoutMode::Column,
            gap: Some(Dim::Px(10.0)),
            padding: None,
            align: Some(Align::Stretch),
            justify: None,
            columns: None,
            rows: None,
        }
    );
    assert_eq!(c.child_sizes, vec![sz(px(400.0), px(600.0)); 2]);
    assert_eq!(c.confidence, Confidence::Low);
    assert_eq!(c.note.as_deref(), Some("overflowing children"));
}

#[test]
fn cross_overflow_beyond_tolerance_keeps_direction_and_within_is_ignored() {
    let cap = rooted(vec![el(Some("a"), [10.0, 10.0, 393.0, 50.0])]);
    let c = &infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default())[0];
    assert_eq!(c.layout.mode, LayoutMode::Column);
    assert_eq!(c.note.as_deref(), Some("overflowing children"));
    assert_eq!(c.child_sizes, vec![sz(px(393.0), px(50.0))]);

    let cap = rooted(vec![el(Some("a"), [10.0, 10.0, 391.0, 50.0])]);
    let c = &infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default())[0];
    assert_eq!(c.note, None);
    assert_eq!(c.confidence, Confidence::High);
}

#[test]
fn text_with_children_band_before_is_inferable() {
    let mut card = text_el("card", [0.0, 0.0, 300.0, 100.0], "Title");
    card.children = vec![el(Some("icon"), [0.0, 40.0, 300.0, 60.0])];
    let cap = rooted(vec![card]);
    let tree = clean(&cap, &Tolerances::default());
    let card = &tree.root.children[0];
    assert_eq!(card.element.text, None);
    assert_eq!(
        card.children[0].element.bounds,
        Some([0.0, 0.0, 300.0, 40.0])
    );
    let out = infer_layout(&tree, &Tolerances::default());
    let c = out.iter().find(|c| c.path == vec![0]).unwrap();
    assert_eq!(c.layout.mode, LayoutMode::Column);
    assert_eq!(c.layout.gap, Some(Dim::Px(0.0)));
    assert_eq!(c.confidence, Confidence::High);
    assert_eq!(
        c.child_sizes,
        vec![
            sz(SizeValue::Fill, SizeValue::Hug),
            sz(SizeValue::Fill, px(60.0))
        ]
    );
}

#[test]
fn text_with_children_band_after_and_row_axis() {
    let mut card = text_el("card", [0.0, 0.0, 300.0, 100.0], "Title");
    card.children = vec![el(Some("icon"), [0.0, 0.0, 300.0, 60.0])];
    let tree = clean(&rooted(vec![card]), &Tolerances::default());
    let card = &tree.root.children[0];
    assert_eq!(
        card.children[1].element.bounds,
        Some([0.0, 60.0, 300.0, 40.0])
    );
    assert_eq!(card.children[1].element.text.as_deref(), Some("Title"));

    let mut row = text_el("row", [0.0, 0.0, 300.0, 40.0], "Label");
    row.children = vec![
        el(Some("i1"), [0.0, 0.0, 50.0, 40.0]),
        el(Some("i2"), [60.0, 0.0, 50.0, 40.0]),
    ];
    let tree = clean(&rooted(vec![row]), &Tolerances::default());
    let row = &tree.root.children[0];
    assert_eq!(
        row.children[2].element.bounds,
        Some([110.0, 0.0, 190.0, 40.0])
    );
    let out = infer_layout(&tree, &Tolerances::default());
    let c = out.iter().find(|c| c.path == vec![0]).unwrap();
    assert_eq!(c.layout.mode, LayoutMode::Row);
}

#[test]
fn text_with_children_without_band_is_not_split() {
    let mut card = text_el("card", [0.0, 0.0, 300.0, 100.0], "Title");
    card.children = vec![el(Some("full"), [0.0, 0.0, 300.0, 100.0])];
    let tree = clean(&rooted(vec![card]), &Tolerances::default());
    let card = &tree.root.children[0];
    assert_eq!(card.element.text.as_deref(), Some("Title"));
    assert_eq!(card.children.len(), 1);
    let out = infer_layout(&tree, &Tolerances::default());
    let c = out.iter().find(|c| c.path == vec![0]).unwrap();
    assert_eq!(c.confidence, Confidence::Low);
    assert_eq!(c.note.as_deref(), Some("text with children"));
    assert_eq!(c.layout.mode, LayoutMode::Column);
}

#[test]
fn tagged_zero_size_leaf_is_kept_and_untagged_dropped() {
    let cap = rooted(vec![
        el(Some("dot"), [10.0, 10.0, 0.0, 0.0]),
        el(None, [10.0, 20.0, 0.0, 0.0]),
        el(Some("real"), [10.0, 30.0, 50.0, 50.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    assert_eq!(
        ids(&tree.root),
        vec![Some("dot".to_string()), Some("real".to_string())]
    );
    let out = infer_layout(&tree, &Tolerances::default());
    assert_eq!(out[0].child_sizes[0], sz(px(0.0), px(0.0)));
}

#[test]
fn single_main_fill_and_fill_spacer_excludes_it() {
    let mut body = el(Some("body"), [0.0, 100.0, 400.0, 500.0]);
    body.children = vec![el(Some("x"), [0.0, 100.0, 400.0, 10.0])];
    let mut kids = vec![el(Some("top"), [0.0, 0.0, 400.0, 50.0]), body];
    let mut root = el(Some("root"), [0.0, 0.0, 400.0, 600.0]);
    root.style.padding = Some([0.0; 4]);
    root.children = std::mem::take(&mut kids);
    let mut cap = capture(vec![root]);
    cap.viewport.height = 600.0;
    let c = &infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default())[0];
    assert_eq!(
        c.child_sizes,
        vec![
            sz(SizeValue::Fill, px(50.0)),
            sz(SizeValue::Fill, SizeValue::Fill)
        ]
    );

    let mut tail = el(Some("tail"), [0.0, 500.0, 400.0, 100.0]);
    tail.children = vec![el(Some("y"), [0.0, 500.0, 400.0, 10.0])];
    let mut root = el(Some("root"), [0.0, 0.0, 400.0, 600.0]);
    root.style.padding = Some([0.0; 4]);
    root.children = vec![
        el(Some("top"), [0.0, 0.0, 400.0, 50.0]),
        el(Some("mid"), [0.0, 60.0, 400.0, 50.0]),
        tail,
    ];
    let mut cap = capture(vec![root]);
    cap.viewport.height = 600.0;
    let c = &infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default())[0];
    assert_eq!(c.spacers.len(), 1);
    assert_eq!(c.spacers[0].size, sz(SizeValue::Fill, SizeValue::Fill));
    assert_eq!(
        c.child_sizes,
        vec![
            sz(SizeValue::Fill, px(50.0)),
            sz(SizeValue::Fill, px(50.0)),
            sz(SizeValue::Fill, px(100.0))
        ]
    );
}

#[test]
fn tolerance_boundaries() {
    let cap = rooted(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 50.0]),
        el(Some("b"), [0.0, 49.0, 400.0, 50.0]),
    ]);
    let c = &infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default())[0];
    assert_eq!(c.layout.mode, LayoutMode::Column);
    assert_eq!(c.layout.gap, Some(Dim::Px(0.0)));

    let cap = rooted(vec![
        el(Some("a"), [0.0, 0.0, 400.0, 50.0]),
        el(Some("b"), [0.0, 50.0, 400.0, 50.0]),
    ]);
    let c = &infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default())[0];
    assert_eq!(c.layout.gap, Some(Dim::Px(0.0)));
    assert_eq!(
        c.layout.padding,
        Some(Padding::Sides([
            Dim::Px(0.0),
            Dim::Px(0.0),
            Dim::Px(700.0),
            Dim::Px(0.0)
        ]))
    );
    assert_eq!(c.child_sizes, vec![sz(SizeValue::Fill, px(50.0)); 2]);
}

#[test]
fn single_child_and_empty_container() {
    let cap = rooted(vec![el(Some("only"), [0.0, 0.0, 400.0, 800.0])]);
    let out = infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default());
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].layout.gap, None);
    assert_eq!(out[0].child_sizes, vec![sz(SizeValue::Fill, px(800.0))]);

    let out = infer_layout(
        &clean(&rooted(vec![]), &Tolerances::default()),
        &Tolerances::default(),
    );
    assert!(out.is_empty());
}

#[test]
fn each_visual_style_branch_keeps_wrapper() {
    let styles: Vec<CapturedStyle> = vec![
        CapturedStyle {
            radius: Some(4.0),
            ..CapturedStyle::default()
        },
        CapturedStyle {
            border_color: Some(Color::parse_hex("#000000").unwrap()),
            border_width: Some(1.0),
            ..CapturedStyle::default()
        },
        CapturedStyle {
            border_width: Some(1.0),
            ..CapturedStyle::default()
        },
        CapturedStyle {
            shadow: Some(true),
            ..CapturedStyle::default()
        },
        CapturedStyle {
            opacity: Some(0.5),
            ..CapturedStyle::default()
        },
    ];
    for style in styles {
        let mut w = el(None, [16.0, 16.0, 100.0, 100.0]);
        w.style = style.clone();
        w.children = vec![el(Some("inner"), [16.0, 16.0, 100.0, 100.0])];
        let tree = clean(&rooted(vec![w]), &Tolerances::default());
        assert_eq!(tree.root.children.len(), 1);
        assert_eq!(tree.root.children[0].element.id, None, "{style:?}");
    }
    let plain = [CapturedStyle {
        radius: Some(0.0),
        border_width: Some(0.0),
        shadow: Some(false),
        opacity: Some(1.0),
        ..CapturedStyle::default()
    }];
    for style in plain {
        let mut w = el(None, [16.0, 16.0, 100.0, 100.0]);
        w.style = style;
        w.children = vec![el(Some("inner"), [16.0, 16.0, 100.0, 100.0])];
        let tree = clean(&rooted(vec![w]), &Tolerances::default());
        assert_eq!(ids(&tree.root), vec![Some("inner".to_string())]);
    }
}

#[test]
fn two_child_wrapper_not_collapsed() {
    let mut w = el(None, [0.0, 0.0, 100.0, 100.0]);
    w.children = vec![
        el(Some("a"), [0.0, 0.0, 100.0, 50.0]),
        el(Some("b"), [0.0, 50.0, 100.0, 50.0]),
    ];
    let tree = clean(&rooted(vec![w]), &Tolerances::default());
    assert_eq!(tree.root.children.len(), 1);
    assert_eq!(tree.root.children[0].element.id, None);
    assert_eq!(tree.root.children[0].children.len(), 2);
}

#[test]
fn two_viewport_covering_elements_give_synthetic_root() {
    let cap = capture(vec![
        el(Some("one"), [0.0, 0.0, 400.0, 800.0]),
        el(Some("two"), [1.0, 1.0, 399.0, 799.0]),
    ]);
    let tree = clean(&cap, &Tolerances::default());
    assert_eq!(tree.root.element.id, None);
    assert_eq!(tree.root.element.native_type, "frame");
    assert_eq!(
        ids(&tree.root),
        vec![Some("one".to_string()), Some("two".to_string())]
    );
}

#[test]
fn spacer_is_fixed_when_container_overflows() {
    let cap = padded(
        [0.0, 0.0, 400.0, 100.0],
        [0.0; 4],
        vec![
            el(Some("a"), [0.0, 0.0, 400.0, 10.0]),
            el(Some("b"), [0.0, 10.0, 400.0, 10.0]),
            el(Some("c"), [0.0, 60.0, 400.0, 80.0]),
        ],
    );
    let c = box_container(&cap);
    assert_eq!(c.layout.gap, Some(Dim::Px(0.0)));
    assert_eq!(c.confidence, Confidence::Low);
    assert_eq!(c.note.as_deref(), Some("overflowing children"));
    assert_eq!(
        c.spacers,
        vec![Spacer {
            before: 2,
            size: sz(SizeValue::Fill, px(40.0))
        }]
    );
    assert_eq!(
        simulate(&c, &[10.0, 10.0, 80.0], 0.0),
        vec![0.0, 10.0, 60.0]
    );
}

#[test]
fn spacer_is_fixed_when_last_child_misses_content_end() {
    let cap = padded(
        [0.0, 0.0, 400.0, 600.0],
        [0.0; 4],
        vec![
            el(Some("a"), [0.0, 0.0, 400.0, 50.0]),
            el(Some("b"), [0.0, 60.0, 400.0, 50.0]),
            el(Some("c"), [0.0, 500.0, 400.0, 50.0]),
        ],
    );
    let c = box_container(&cap);
    assert_eq!(c.layout.gap, Some(Dim::Px(10.0)));
    assert_eq!(c.confidence, Confidence::High);
    assert_eq!(
        c.spacers,
        vec![Spacer {
            before: 2,
            size: sz(SizeValue::Fill, px(370.0))
        }]
    );
    assert_eq!(simulate(&c, &[50.0; 3], 0.0), vec![0.0, 60.0, 500.0]);
}

#[test]
fn spacer_is_fill_when_last_child_reaches_content_end() {
    let cap = padded(
        [0.0, 0.0, 400.0, 600.0],
        [0.0; 4],
        vec![
            el(Some("a"), [0.0, 0.0, 400.0, 50.0]),
            el(Some("b"), [0.0, 60.0, 400.0, 50.0]),
            el(Some("c"), [0.0, 550.0, 400.0, 50.0]),
        ],
    );
    let c = box_container(&cap);
    assert_eq!(
        c.spacers,
        vec![Spacer {
            before: 2,
            size: sz(SizeValue::Fill, SizeValue::Fill)
        }]
    );
    assert_eq!(c.confidence, Confidence::High);
}

#[test]
fn unrepresentable_gaps_become_fixed_spacers_with_zero_gap() {
    let ys = [0.0, 90.0, 200.0];
    let cap = rooted(
        ys.iter()
            .enumerate()
            .map(|(i, y)| el(Some(&format!("n{i}")), [0.0, *y, 400.0, 50.0]))
            .collect(),
    );
    let out = infer_layout(&clean(&cap, &Tolerances::default()), &Tolerances::default());
    let c = &out[0];
    assert_eq!(c.layout.gap, Some(Dim::Px(0.0)));
    assert_eq!(c.confidence, Confidence::High);
    assert_eq!(c.note, None);
    assert_eq!(
        c.spacers,
        vec![
            Spacer {
                before: 1,
                size: sz(SizeValue::Fill, px(40.0))
            },
            Spacer {
                before: 2,
                size: sz(SizeValue::Fill, px(60.0))
            },
        ]
    );
    assert_eq!(simulate(c, &[50.0; 3], 0.0), vec![0.0, 90.0, 200.0]);
}

fn list(top: f64, count: usize, pad: [f64; 4]) -> Capture {
    let children = (0..count)
        .map(|k| {
            el(
                Some(&format!("c{k}")),
                [0.0, top + 100.0 * k as f64, 393.0, 90.0],
            )
        })
        .collect();
    padded([0.0, 100.0, 393.0, 300.0], pad, children)
}

#[test]
fn overflowing_column_becomes_scroll() {
    let c = box_container(&list(100.0, 4, [0.0; 4]));
    assert_eq!(
        c.scroll,
        Some(Scroll {
            axis: ScrollAxis::Y,
            x: 0.0,
            y: 0.0
        })
    );
}

#[test]
fn scrolled_import_records_offset() {
    let c = box_container(&list(60.0, 4, [0.0; 4]));
    assert_eq!(
        c.scroll,
        Some(Scroll {
            axis: ScrollAxis::Y,
            x: 0.0,
            y: 40.0
        })
    );
}

#[test]
fn offset_accounts_for_captured_padding_and_keeps_it_in_the_layout() {
    let c = box_container(&list(60.0, 4, [16.0, 0.0, 16.0, 0.0]));
    assert_eq!(c.scroll.map(|s| s.y), Some(56.0));
    assert_eq!(
        c.layout.padding,
        Some(Padding::Sides([
            Dim::Px(16.0),
            Dim::Px(0.0),
            Dim::Px(16.0),
            Dim::Px(0.0)
        ]))
    );
}

#[test]
fn a_container_that_fits_does_not_scroll() {
    let c = box_container(&list(100.0, 3, [0.0; 4]));
    assert_eq!(c.scroll, None);
}

#[test]
fn a_row_that_overflows_scrolls_along_x() {
    let children = (0..4)
        .map(|k| {
            el(
                Some(&format!("c{k}")),
                [100.0 * f64::from(k), 100.0, 90.0, 50.0],
            )
        })
        .collect();
    let cap = padded([0.0, 100.0, 300.0, 50.0], [0.0; 4], children);
    let c = box_container(&cap);
    assert_eq!(c.layout.mode, LayoutMode::Row);
    assert_eq!(c.scroll.map(|s| s.axis), Some(ScrollAxis::X));
}

fn header(gap: Option<f64>, second_x: f64) -> protodactyl_import::InferredContainer {
    let mut row = el(Some("box"), [0.0, 0.0, 400.0, 40.0]);
    row.style = CapturedStyle {
        padding: Some([0.0; 4]),
        gap,
        ..bg()
    };
    row.children = vec![
        text_el("title", [0.0, 0.0, 90.4, 40.0], "Overview"),
        text_el("action", [second_x, 0.0, 60.0, 40.0], "New"),
    ];
    box_container(&rooted(vec![row]))
}

#[test]
fn a_row_spread_to_both_edges_keeps_its_gap_free() {
    let spread = header(None, 340.0);
    assert_eq!(spread.layout.justify, Some(Justify::SpaceBetween));
    assert_eq!(spread.layout.gap, Some(Dim::Px(0.0)));
    let styled = header(Some(8.0), 340.0);
    assert_eq!(styled.layout.justify, Some(Justify::SpaceBetween));
    assert_eq!(styled.layout.gap, Some(Dim::Px(8.0)));
}

#[test]
fn a_row_with_an_ordinary_gap_or_loose_end_keeps_its_gap() {
    let loose = header(None, 200.0);
    assert_eq!(loose.layout.justify, None);
    assert_eq!(loose.layout.gap, Some(Dim::Px(110.0)));
    let set = header(Some(250.0), 340.0);
    assert_eq!(set.layout.justify, None);
    assert_eq!(set.layout.gap, Some(Dim::Px(250.0)));
}
