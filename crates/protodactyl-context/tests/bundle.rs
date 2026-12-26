use std::collections::BTreeSet;
use std::path::PathBuf;

use protodactyl_context::{
    ContextBundle, ContextNode, ExportTarget, build_component_context, build_context,
};
use protodactyl_model::{DiskAssets, Project, ScreenRef};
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

fn sref(s: &str) -> ScreenRef {
    ScreenRef::parse(s).unwrap()
}

fn find<'a>(node: &'a ContextNode, id: &str) -> &'a ContextNode {
    find_opt(node, id).unwrap_or_else(|| panic!("node {id} not found"))
}

fn find_opt<'a>(node: &'a ContextNode, id: &str) -> Option<&'a ContextNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|c| find_opt(c, id))
}

fn login(target: ExportTarget) -> ContextBundle {
    build_context(&load_basic(), &sref("login"), target, None, &assets()).unwrap()
}

#[test]
fn login_bundle_has_every_section() {
    let b = login(ExportTarget::Flutter);
    assert_eq!(
        serde_json::to_value(&b).unwrap()["header"]["modes"],
        json!(["light", "dark"])
    );
    assert_eq!(b.header.states, vec!["error", "loading"]);
    assert_eq!(b.flows.outgoing[0].node, "submit");
    assert_eq!(b.flows.outgoing[0].to.as_deref(), Some("home"));
    assert!(
        b.tokens
            .iter()
            .any(|t| t.path == "color.primary" && t.export == "AppColors.primary")
    );
    assert_eq!(b.annotations[0].target, "submit");
    assert_eq!(b.tagging.pattern, "key: const ValueKey('<id>')");
    assert_eq!(
        b.tagging.alternative.as_deref(),
        Some("Semantics(identifier: '<id>')")
    );
}

#[test]
fn instance_children_tag_by_dot_path() {
    let b = login(ExportTarget::Rn);
    assert!(b.tagging.nodes.contains(&"submit".to_string()));
    assert!(b.tagging.nodes.contains(&"submit.label".to_string()));
    assert!(!b.tagging.nodes.contains(&"spacer".to_string()));
    assert!(!b.tagging.nodes.contains(&"submit.input".to_string()));
    assert!(b.tagging.nodes.contains(&"root".to_string()));
    assert_eq!(b.tagging.pattern, "testID=\"<id>\"");
    assert!(b.tagging.alternative.is_none());
}

#[test]
fn state_changes_are_diffs() {
    let b = login(ExportTarget::Web);
    let error = b.states.iter().find(|s| s.name == "error").unwrap();
    assert!(error.changes.iter().any(|c| c.node == "email.helper"
        && c.field == "text"
        && c.to == json!("Enter a valid email")));
    assert!(error.changes.iter().all(|c| c.from != c.to));
}

#[test]
fn sizes_carry_spec_and_px() {
    let b = login(ExportTarget::Compose);
    let submit = find(&b.tree, "submit");
    assert_eq!(submit.size.w.spec, "fill");
    assert_eq!(submit.size.w.px, 364.0);
    assert_eq!(submit.size.h.spec, "fixed");
    assert_eq!(submit.style["fill"].token.as_deref(), Some("color.primary"));
    assert_eq!(submit.style["fill"].value, json!("#2563EB"));
    assert_eq!(submit.component.as_deref(), Some("button"));
    assert_eq!(submit.props["label"], json!("Sign in"));
    assert!(submit.tag);
}

#[test]
fn incoming_flows_listed_on_target_screen() {
    let b = build_context(
        &load_basic(),
        &sref("home"),
        ExportTarget::Flutter,
        None,
        &assets(),
    )
    .unwrap();
    assert_eq!(b.flows.incoming[0].from, "login/submit");
}

#[test]
fn tokens_list_values_for_every_mode_sorted_by_path() {
    let b = build_context(
        &load_basic(),
        &sref("login"),
        ExportTarget::Flutter,
        Some("dark"),
        &assets(),
    )
    .unwrap();
    assert_eq!(b.header.mode.as_deref(), Some("dark"));
    let paths: Vec<&str> = b.tokens.iter().map(|t| t.path.as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted);
    let primary = b.tokens.iter().find(|t| t.path == "color.primary").unwrap();
    assert_eq!(primary.values.len(), 2);
    assert!(primary.values.contains_key("light"));
    assert!(primary.values.contains_key("dark"));
    assert_eq!(primary.kind, "color");
    assert!(paths.contains(&"color.on-primary"));
}

#[test]
fn bundle_serializes_camel_case_without_enum_tagging() {
    let b = login(ExportTarget::Flutter);
    let value = serde_json::to_value(&b).unwrap();
    let submit = &value["tree"]["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "submit")
        .unwrap()
        .clone();
    assert_eq!(submit["size"]["w"], json!({"spec": "fill", "px": 364}));
    assert_eq!(submit["style"]["fill"]["value"], json!("#2563EB"));
    assert!(submit["box"].is_array());
    assert_eq!(value["header"]["device"]["id"], json!("pixel-8"));
    assert!(value["components"][0]["contextCommand"].is_string());
    assert!(value["header"]["render"].is_null());
}

#[test]
fn components_section_lists_used_components() {
    let b = login(ExportTarget::Web);
    let button = b.components.iter().find(|c| c.id == "button").unwrap();
    assert_eq!(button.nodes, vec!["submit"]);
    assert_eq!(
        button.context_command,
        "protodactyl context --component button --target web"
    );
    let field = b.components.iter().find(|c| c.id == "text-field").unwrap();
    assert_eq!(field.nodes, vec!["email", "password"]);
}

#[test]
fn component_bundle_has_default_and_rule_variants() {
    let b = build_component_context(
        &load_basic(),
        "button",
        ExportTarget::Compose,
        None,
        &assets(),
    )
    .unwrap();
    assert_eq!(b.header.screen, "button");
    let names: Vec<&str> = b.states.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"disabled=false, kind=secondary, loading=true"));
    assert!(names.contains(&"disabled=true, kind=ghost, loading=false"));
    assert!(!names.contains(&"disabled=false, kind=primary, loading=false"));
    assert!(!names.contains(&"disabled=false, kind=primary, loading=true"));
    assert_eq!(b.states.len(), 8);
    let secondary = b
        .states
        .iter()
        .find(|s| s.name == "disabled=false, kind=secondary, loading=false")
        .unwrap();
    assert!(secondary.changes.iter().any(|c| c.field == "fill"));
    assert_eq!(b.components[0].id, "button");
    assert_eq!(b.components[0].variants.len(), 9);
}

fn project_with_screen(screen: serde_json::Value) -> Project {
    let mut project = load_basic();
    let screen: protodactyl_model::Screen = serde_json::from_value(screen).unwrap();
    project.screens.insert("lab".to_string(), screen);
    project
}

fn lab(project: &Project, target: ExportTarget) -> ContextBundle {
    build_context(project, &sref("lab"), target, None, &assets()).unwrap()
}

fn lab_screen(root_children: serde_json::Value, states: serde_json::Value) -> serde_json::Value {
    json!({
        "schema": "protodactyl/1",
        "id": "lab",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": {"mode": "column", "gap": "{space.md}", "padding": ["{space.md}", 16, "{space.sm}", 16]},
            "size": {"w": "fill", "h": "fill"},
            "children": root_children,
        },
        "states": states,
    })
}

#[test]
fn partial_rule_lists_every_matching_combination() {
    let b = build_component_context(&load_basic(), "button", ExportTarget::Web, None, &assets())
        .unwrap();
    let names: BTreeSet<&str> = b.states.iter().map(|s| s.name.as_str()).collect();
    for disabled in ["false", "true"] {
        for loading in ["false", "true"] {
            let label = format!("disabled={disabled}, kind=secondary, loading={loading}");
            assert!(names.contains(label.as_str()), "{label}");
        }
    }
    let combos: Vec<_> = b.components[0]
        .variants
        .iter()
        .map(|v| v.variant["kind"].clone())
        .collect();
    assert_eq!(
        combos.iter().filter(|k| **k == json!("secondary")).count(),
        4
    );
}

#[test]
fn state_reflow_appears_in_diff_with_box_and_px() {
    let project = project_with_screen(lab_screen(
        json!([
            {"id": "a", "type": "frame", "size": {"w": "fill", "h": 50}},
            {"id": "b", "type": "frame", "size": {"w": "fill", "h": 50}}
        ]),
        json!({"tall": {"overrides": [{"target": "a", "set": {"size.h": 80}}]}}),
    ));
    let b = lab(&project, ExportTarget::Web);
    let tall = b.states.iter().find(|s| s.name == "tall").unwrap();
    let boxed = tall
        .changes
        .iter()
        .find(|c| c.node == "b" && c.field == "box")
        .expect("b moves");
    assert_ne!(boxed.from, boxed.to);
    assert!(
        tall.changes
            .iter()
            .any(|c| c.node == "a" && c.field == "size.h")
    );
    assert!(tall.changes.iter().all(|c| c.from != c.to));
}

#[test]
fn fixed_size_px_equals_measured_box() {
    let project = project_with_screen(lab_screen(
        json!([
            {"id": "clamped", "type": "frame", "size": {"w": 300, "h": 40, "maxW": 100}}
        ]),
        json!({}),
    ));
    let b = lab(&project, ExportTarget::Web);
    let node = find(&b.tree, "clamped");
    assert_eq!(node.size.w.spec, "fixed");
    assert_eq!(node.size.w.px, node.bounds[2]);
    assert_eq!(node.size.w.px, 100.0);
}

#[test]
fn hidden_in_base_and_shown_in_state() {
    let project = project_with_screen(lab_screen(
        json!([
            {"id": "panel", "type": "frame", "visible": false, "size": {"w": "fill", "h": 40}, "children": [
                {"id": "inner", "type": "frame", "size": {"w": 10, "h": 10}}
            ]},
            {"id": "other", "type": "frame", "size": {"w": "fill", "h": 40}}
        ]),
        json!({"open": {"overrides": [{"target": "panel", "set": {"visible": true}}]}}),
    ));
    let b = lab(&project, ExportTarget::Web);
    assert!(find(&b.tree, "panel").hidden);
    assert!(find(&b.tree, "inner").hidden);
    assert!(!find(&b.tree, "other").hidden);
    assert_eq!(find(&b.tree, "panel").bounds, [0.0, 0.0, 0.0, 0.0]);
    let value = serde_json::to_value(&b).unwrap();
    let children = value["tree"]["children"].as_array().unwrap();
    assert_eq!(children[0]["hidden"], json!(true));
    assert!(children[1].get("hidden").is_none());
    let open = b.states.iter().find(|s| s.name == "open").unwrap();
    let change = open
        .changes
        .iter()
        .find(|c| c.node == "panel" && c.field == "hidden")
        .unwrap();
    assert_eq!(change.from, json!(true));
    assert_eq!(change.to, json!(false));
}

#[test]
fn diff_covers_component_notes_and_type() {
    let project = project_with_screen(lab_screen(
        json!([
            {"id": "n", "type": "frame", "size": {"w": 10, "h": 10}}
        ]),
        json!({"noted": {"overrides": [{"target": "n", "set": {"notes": "hello", "name": "Card"}}]}}),
    ));
    let b = lab(&project, ExportTarget::Web);
    let noted = b.states.iter().find(|s| s.name == "noted").unwrap();
    assert!(
        noted
            .changes
            .iter()
            .any(|c| c.node == "n" && c.field == "notes" && c.to == json!("hello"))
    );
    assert!(
        noted
            .changes
            .iter()
            .any(|c| c.node == "n" && c.field == "name")
    );
    assert!(
        noted
            .changes
            .iter()
            .any(|c| c.node == "n" && c.field == "tag")
    );
}

#[test]
fn layout_carries_gap_and_padding_tokens() {
    let project = project_with_screen(lab_screen(json!([]), json!({})));
    let b = lab(&project, ExportTarget::Web);
    let layout = b.tree.layout.as_ref().unwrap();
    assert_eq!(layout.gap_token.as_deref(), Some("space.md"));
    assert_eq!(
        layout.padding_tokens,
        Some([
            Some("space.md".to_string()),
            None,
            Some("space.sm".to_string()),
            None
        ])
    );
    let value = serde_json::to_value(&b).unwrap();
    assert_eq!(value["tree"]["layout"]["gapToken"], json!("space.md"));
    assert_eq!(
        value["tree"]["layout"]["paddingTokens"],
        json!(["space.md", null, "space.sm", null])
    );
    let plain = find(&login(ExportTarget::Web).tree, "submit").clone();
    let plain_value = serde_json::to_value(&plain).unwrap();
    assert!(plain_value["layout"].get("paddingTokens").is_none());
}

fn json_node<'a>(node: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    if node["id"] == id {
        return node;
    }
    node["children"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|child| {
            let found = json_node(child, id);
            (!found.is_null()).then_some(found)
        })
        .unwrap_or(&serde_json::Value::Null)
}

#[test]
fn src_and_clip_are_in_the_bundle_and_state_diffs() {
    let project = project_with_screen(lab_screen(
        json!([
            {"id": "star", "type": "icon", "src": "icons/star.svg", "size": {"w": 24, "h": 24}},
            {"id": "plain", "type": "frame", "size": {"w": 10, "h": 10}},
            {"id": "box", "type": "frame", "clip": true, "size": {"w": 10, "h": 10}}
        ]),
        json!({"swap": {"overrides": [{"target": "star", "set": {"src": "icons/heart.svg"}}]}}),
    ));
    let b = lab(&project, ExportTarget::Web);
    let value = serde_json::to_value(&b).unwrap();
    assert_eq!(json_node(&value["tree"], "star")["src"], "icons/star.svg");
    assert_eq!(json_node(&value["tree"], "box")["clip"], true);
    assert!(json_node(&value["tree"], "plain").get("clip").is_none());
    assert!(json_node(&value["tree"], "plain").get("src").is_none());
    let swap = b.states.iter().find(|s| s.name == "swap").unwrap();
    let change = swap
        .changes
        .iter()
        .find(|c| c.node == "star" && c.field == "src")
        .expect("src change");
    assert_eq!(change.from, json!("icons/star.svg"));
    assert_eq!(change.to, json!("icons/heart.svg"));
}

#[test]
fn tagging_patterns_include_the_id_tag_prefix() {
    let mut project = load_basic();
    project.manifest.id_tag_prefix = "mock-".to_string();
    let expected = [
        (
            ExportTarget::Flutter,
            "key: const ValueKey('mock-<id>')",
            Some("Semantics(identifier: 'mock-<id>')"),
        ),
        (
            ExportTarget::Compose,
            "Modifier.testTag(\"mock-<id>\")",
            None,
        ),
        (ExportTarget::Rn, "testID=\"mock-<id>\"", None),
        (ExportTarget::Web, "data-mock-id=\"mock-<id>\"", None),
    ];
    for (target, pattern, alternative) in expected {
        let b = build_context(&project, &sref("login"), target, None, &assets()).unwrap();
        assert_eq!(b.tagging.pattern, pattern);
        assert_eq!(b.tagging.alternative.as_deref(), alternative);
        assert!(b.tagging.nodes.contains(&"submit".to_string()));
        let c = build_component_context(&project, "button", target, None, &assets()).unwrap();
        assert_eq!(c.tagging.pattern, pattern);
    }
}

fn scroll_bundle(target: ExportTarget) -> ContextBundle {
    scroll_bundle_at("m10-scroll@scrolled", target)
}

fn scroll_bundle_at(screen: &str, target: ExportTarget) -> ContextBundle {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    let project = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    build_context(&project, &sref(screen), target, None, &assets).unwrap()
}

#[test]
fn context_describes_scroll_and_safe_area() {
    let flutter = scroll_bundle(ExportTarget::Flutter);
    let feed = find(&flutter.tree, "feed");
    let scroll = feed.scroll.unwrap();
    assert_eq!((scroll.y, scroll.x), (120.0, 0.0));
    assert_eq!(feed.scroll_content, Some([393.0, 1076.0]));
    assert_eq!(
        find(&flutter.tree, "header").safe_area,
        vec![protodactyl_model::Edge::Top]
    );
    assert_eq!(find(&flutter.tree, "header").insets, [59.0, 0.0, 34.0, 0.0]);
    assert!(find(&flutter.tree, "card-1").scroll.is_none());

    let md = protodactyl_context::to_markdown(&flutter);
    assert!(
        md.contains("scroll y, offset 120 of 426 (content 1076)"),
        "{md}"
    );
    assert!(
        md.contains("ScrollController(initialScrollOffset: 120)"),
        "{md}"
    );
    assert!(md.contains("safe area top (+59 on iphone-15)"), "{md}");
    assert!(md.contains("SafeArea"), "{md}");

    let compose = protodactyl_context::to_markdown(&scroll_bundle(ExportTarget::Compose));
    assert!(compose.contains("rememberScrollState"), "{compose}");
    assert!(compose.contains("rememberLazyListState"), "{compose}");
    assert!(compose.contains("WindowInsets.safeDrawing"), "{compose}");
    let rn = protodactyl_context::to_markdown(&scroll_bundle(ExportTarget::Rn));
    assert!(rn.contains("contentOffset={{ x: 0, y: 120 }}"), "{rn}");
    assert!(rn.contains("SafeAreaView"), "{rn}");
    let web = protodactyl_context::to_markdown(&scroll_bundle(ExportTarget::Web));
    assert!(web.contains("scrollTop = 120"), "{web}");
    assert!(web.contains("env(safe-area-inset-top)"), "{web}");

    let base = build_context(
        &Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render"))
            .unwrap(),
        &sref("m10-scroll"),
        ExportTarget::Flutter,
        None,
        &DiskAssets::new(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render/design"),
        ),
    )
    .unwrap();
    let md = protodactyl_context::to_markdown(&base);
    assert!(
        md.contains("scroll y, offset 0 of 426 (content 1076)"),
        "{md}"
    );
    assert!(md.contains("starts at the top"), "{md}");
    let scrolled = flutter
        .states
        .iter()
        .find(|s| s.name == "scrolled")
        .unwrap();
    assert!(
        scrolled
            .changes
            .iter()
            .any(|c| c.node == "feed" && c.field == "scroll.y"),
        "{:#?}",
        scrolled.changes
    );
}

fn scroll_lab(strip_x: f64, grid: (f64, f64), target: ExportTarget) -> ContextBundle {
    let chips: Vec<_> = (1..=6)
        .map(|n| json!({"id": format!("c{n}"), "type": "frame", "size": {"w": 100, "h": 100}}))
        .collect();
    let screen = json!({
        "schema": "protodactyl/1",
        "id": "lab",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": {"mode": "column"},
            "size": {"w": "fill", "h": "fill"},
            "children": [
                {
                    "id": "strip",
                    "type": "frame",
                    "layout": {"mode": "row", "gap": 8},
                    "size": {"w": "fill", "h": 100},
                    "scroll": {"axis": "x", "x": strip_x},
                    "children": chips
                },
                {
                    "id": "grid",
                    "type": "frame",
                    "layout": {"mode": "column"},
                    "size": {"w": 200, "h": 200},
                    "scroll": {"axis": "both", "x": grid.0, "y": grid.1},
                    "children": [{"id": "big", "type": "frame", "size": {"w": 600, "h": 600}}]
                }
            ]
        }
    });
    lab(&project_with_screen(screen), target)
}

#[test]
fn horizontal_and_two_axis_scrolls_are_described_per_axis() {
    let flutter =
        protodactyl_context::to_markdown(&scroll_lab(50.0, (10.0, 30.0), ExportTarget::Flutter));
    assert!(flutter.contains("scroll x, offset 50 of 228"), "{flutter}");
    assert!(
        flutter.contains("scrollDirection: Axis.horizontal"),
        "{flutter}"
    );
    assert!(
        flutter.contains("scroll both, offset x 10 of 400, y 30 of 400"),
        "{flutter}"
    );
    assert!(flutter.contains("two nested scroll views"), "{flutter}");
    assert!(
        flutter.contains("ScrollController(initialScrollOffset: 30)"),
        "{flutter}"
    );
    assert!(
        flutter.contains("ScrollController(initialScrollOffset: 10)"),
        "{flutter}"
    );

    let at_start =
        protodactyl_context::to_markdown(&scroll_lab(0.0, (0.0, 0.0), ExportTarget::Flutter));
    assert!(at_start.contains("it starts at the left"), "{at_start}");
    assert!(at_start.contains("it starts at the top left"), "{at_start}");
    assert!(!at_start.contains("it starts at the top,"), "{at_start}");
}

#[test]
fn compose_notes_name_the_scroll_modifier_for_each_axis() {
    let md =
        protodactyl_context::to_markdown(&scroll_lab(50.0, (10.0, 30.0), ExportTarget::Compose));
    assert!(md.contains("for a `Row` use `rememberScrollState(initial = with(LocalDensity.current) { 50.dp.roundToPx() })` with `Modifier.horizontalScroll(state)`"), "{md}");
    assert!(md.contains("`Modifier.verticalScroll(vertical)`"), "{md}");
    assert!(
        md.contains("`Modifier.horizontalScroll(horizontal)`"),
        "{md}"
    );
}

#[test]
fn context_lists_the_nodes_that_are_off_screen_at_the_offset() {
    let bundle = scroll_bundle(ExportTarget::Flutter);
    assert!(find(&bundle.tree, "card-7").offscreen);
    assert!(find(&bundle.tree, "card-8").offscreen);
    assert!(!find(&bundle.tree, "card-6").offscreen);
    let value = serde_json::to_value(&bundle).unwrap();
    let feed = &value["tree"]["children"][1]["children"];
    assert_eq!(feed[6]["id"], "card-7");
    assert_eq!(feed[6]["offscreen"], true);
    assert!(feed[5].get("offscreen").is_none());
    let md = protodactyl_context::to_markdown(&bundle);
    assert!(
        md.contains("Off-screen at this offset on iphone-15, the device as designed with its safe-area insets: `card-7`, `card-8`."),
        "{md}"
    );
}

#[test]
fn off_screen_rows_are_listed_for_the_device_insets_and_for_zero_insets() {
    let bundle = scroll_bundle_at("m10-scroll", ExportTarget::Web);
    assert!(find(&bundle.tree, "card-6").offscreen);
    assert_eq!(
        bundle.offscreen_at_zero_insets,
        Some(vec!["card-7".to_string(), "card-8".to_string()])
    );
    let value = serde_json::to_value(&bundle).unwrap();
    assert_eq!(value["offscreenAtZeroInsets"], json!(["card-7", "card-8"]));
    let md = protodactyl_context::to_markdown(&bundle);
    assert!(
        md.contains("Off-screen at this offset on iphone-15, the device as designed with its safe-area insets: `card-6`, `card-7`, `card-8`."),
        "{md}"
    );
    assert!(
        md.contains("In a host capture, which has zero safe-area insets, only these are off-screen: `card-7`, `card-8`; `protodactyl compare` does not expect those and still expects every other node"),
        "{md}"
    );

    let plain = scroll_lab(50.0, (10.0, 30.0), ExportTarget::Flutter);
    assert_eq!(plain.offscreen_at_zero_insets, None);
    let md = protodactyl_context::to_markdown(&plain);
    assert!(md.contains("Off-screen at this offset: `c6`."), "{md}");
    assert!(!md.contains("only these are off-screen"), "{md}");
}

fn basic_with_states(states: serde_json::Value) -> Project {
    let mut project = load_basic();
    for (name, state) in states.as_object().unwrap() {
        project
            .screens
            .get_mut("login")
            .unwrap()
            .states
            .insert(name.clone(), serde_json::from_value(state.clone()).unwrap());
    }
    project
}

fn structural_states() -> serde_json::Value {
    json!({
        "promo": {"overrides": [{
            "op": "add", "target": "root", "index": 1,
            "node": {
                "id": "banner", "type": "frame", "name": "Promo banner",
                "size": {"w": "fill", "h": 40}, "fill": "{color.primary}", "radius": 8,
                "children": [{"id": "banner-label", "type": "text", "text": "20% off"}]
            }
        }]},
        "slim": {"overrides": [
            {"op": "remove", "target": "spacer"},
            {"op": "remove", "target": "submit"}
        ]},
        "retitled": {"overrides": [
            {"op": "replace", "target": "title",
             "node": {"id": "title-2", "type": "text", "text": "Hello"}},
            {"op": "replace", "target": "password",
             "node": {"id": "password", "type": "rect", "size": {"w": "fill", "h": 12}}}
        ]}
    })
}

#[test]
fn context_state_diff_lists_structural_changes() {
    let project = basic_with_states(structural_states());
    let b = build_context(
        &project,
        &sref("login"),
        ExportTarget::Flutter,
        None,
        &assets(),
    )
    .unwrap();
    let promo = b.states.iter().find(|s| s.name == "promo").unwrap();
    let added = promo
        .changes
        .iter()
        .find(|c| c.node == "banner" && c.field == "added")
        .unwrap_or_else(|| panic!("{:?}", promo.changes));
    assert_eq!(added.parent.as_deref(), Some("root"));
    assert_eq!(added.index, Some(1));
    let detail = added.detail.as_ref().unwrap();
    assert_eq!(detail.r#type, protodactyl_model::NodeKind::Frame);
    assert_eq!(detail.bounds[3], 40.0);
    assert!(detail.style.contains_key("fill"));
    assert_eq!(detail.children[0].id, "banner-label");
    let child = promo
        .changes
        .iter()
        .find(|c| c.node == "banner-label" && c.field == "added")
        .unwrap();
    assert_eq!(child.parent.as_deref(), Some("banner"));
    assert!(child.detail.is_none());

    let slim = b.states.iter().find(|s| s.name == "slim").unwrap();
    assert!(
        slim.changes
            .iter()
            .any(|c| c.node == "spacer" && c.field == "removed")
    );
    assert!(
        slim.changes
            .iter()
            .any(|c| c.node == "submit" && c.field == "removed")
    );

    let retitled = b.states.iter().find(|s| s.name == "retitled").unwrap();
    let renamed = retitled
        .changes
        .iter()
        .find(|c| c.node == "title" && c.field == "replaced")
        .unwrap();
    assert_eq!(renamed.to, json!("title-2"));
    assert_eq!(renamed.parent.as_deref(), Some("root"));
    assert_eq!(renamed.index, Some(0));
    assert_eq!(renamed.detail.as_ref().unwrap().id, "title-2");
    assert!(
        !retitled
            .changes
            .iter()
            .any(|c| c.node == "title-2" && c.field == "added")
    );
    assert!(
        !retitled
            .changes
            .iter()
            .any(|c| c.node == "title" && c.field == "removed")
    );
    let same = retitled
        .changes
        .iter()
        .find(|c| c.node == "password" && c.field == "replaced")
        .unwrap();
    assert_eq!(same.to, json!("password"));
    assert_eq!(
        same.detail.as_ref().unwrap().r#type,
        protodactyl_model::NodeKind::Rect
    );
}

#[test]
fn state_markdown_tells_the_agent_how_to_build_each_change() {
    let project = basic_with_states(structural_states());
    let b = build_context(
        &project,
        &sref("login"),
        ExportTarget::Flutter,
        None,
        &assets(),
    )
    .unwrap();
    let markdown = protodactyl_context::to_markdown(&b);
    let states = markdown.split("## States").nth(1).unwrap();
    assert!(
        states.contains("- `banner` added to `root` at index 1"),
        "{states}"
    );
    assert!(states.contains("`banner`  frame"), "{states}");
    assert!(states.contains("20% off"), "{states}");
    assert!(states.contains("- `spacer` removed"), "{states}");
    assert!(
        states.contains("- `title` replaced by `title-2` at index 0 of `root`"),
        "{states}"
    );
    assert!(states.contains("- `password` replaced"), "{states}");
}

#[test]
fn tag_list_of_a_state_includes_added_nodes_and_excludes_removed_ones() {
    let project = basic_with_states(structural_states());
    let base = build_context(&project, &sref("login"), ExportTarget::Web, None, &assets()).unwrap();
    assert!(base.tagging.nodes.contains(&"submit".to_string()));
    assert!(!base.tagging.nodes.contains(&"banner".to_string()));
    let promo = build_context(
        &project,
        &sref("login@promo"),
        ExportTarget::Web,
        None,
        &assets(),
    )
    .unwrap();
    assert!(promo.tagging.nodes.contains(&"banner".to_string()));
    assert!(find_opt(&promo.tree, "banner").is_some());
    let slim = build_context(
        &project,
        &sref("login@slim"),
        ExportTarget::Web,
        None,
        &assets(),
    )
    .unwrap();
    assert!(!slim.tagging.nodes.contains(&"submit".to_string()));
    assert!(find_opt(&slim.tree, "submit").is_none());
}

fn platform_flows_project() -> Project {
    let mut project = load_basic();
    let node = |value: serde_json::Value| serde_json::from_value(value).unwrap();
    let chip = json!({
        "schema": "protodactyl/1", "id": "chip", "slots": ["dot"],
        "variants": { "kind": ["a", "b"] },
        "base": { "id": "chip", "type": "frame", "children": [
            { "id": "dot", "type": "frame" },
            { "id": "ripple", "type": "frame", "platform": "android" },
            { "id": "sheen", "type": "frame" }
        ] },
        "variantRules": [
            { "when": { "kind": "b" }, "target": "sheen", "set": { "platform": "android" } }
        ]
    });
    let card = json!({
        "schema": "protodactyl/1", "id": "card",
        "base": { "id": "card", "type": "frame", "children": [
            { "id": "in", "type": "instance", "component": "chip" }
        ] }
    });
    for component in [chip, card] {
        let component: protodactyl_model::Component = serde_json::from_value(component).unwrap();
        project
            .components
            .insert(component.id.as_str().to_string(), component);
    }
    let login = project.screens.get_mut("login").unwrap();
    login.root.children.extend([
        node(
            json!({ "id": "c", "type": "instance", "component": "chip", "children": [
            { "id": "extra", "type": "frame", "platform": "android" }
        ] }),
        ),
        node(json!({
            "id": "cb", "type": "instance", "component": "chip", "variant": { "kind": "b" }
        })),
        node(json!({ "id": "k", "type": "instance", "component": "card" })),
        node(json!({ "id": "t", "type": "frame" })),
    ]);
    login.states.insert(
        "swap".to_string(),
        serde_json::from_value(json!({ "overrides": [ {
            "op": "replace", "target": "t",
            "node": { "id": "t", "type": "frame", "platform": "ios" }
        } ] }))
        .unwrap(),
    );
    let links = [
        "c.dot", "c.ripple", "c.sheen", "cb.sheen", "k.in.dot", "k.in.ripple", "extra", "t",
    ]
    .map(|path| {
        json!({ "from": format!("login/{path}"), "on": "tap", "action": "navigate", "to": "home" })
    });
    project.flows.links = serde_json::from_value(json!(links)).unwrap();
    project
}

#[test]
fn flows_of_absent_nodes_are_left_out_at_any_depth() {
    let mut project = platform_flows_project();
    let everything = [
        "c.dot",
        "c.ripple",
        "c.sheen",
        "cb.sheen",
        "k.in.dot",
        "k.in.ripple",
        "extra",
        "t",
    ];
    let on_ios = ["c.dot", "c.sheen", "k.in.dot", "t"];
    for (device, expected) in [("iphone-15", &on_ios[..]), ("pixel-8", &everything[..])] {
        for name in ["login", "home"] {
            project.screens.get_mut(name).unwrap().device = Some(device.to_string());
        }
        let bundle = |screen: &str| {
            build_context(&project, &sref(screen), ExportTarget::Web, None, &assets()).unwrap()
        };
        let login = bundle("login");
        let outgoing: Vec<&str> = login.flows.outgoing.iter().map(|f| &*f.node).collect();
        assert_eq!(outgoing, expected, "{device}");
        let home = bundle("home");
        let incoming: Vec<String> = home.flows.incoming.iter().map(|f| f.from.clone()).collect();
        let expected: Vec<String> = expected.iter().map(|p| format!("login/{p}")).collect();
        assert_eq!(incoming, expected, "{device}");
    }
}

#[test]
fn state_context_of_an_added_node_has_its_detail() {
    let project = basic_with_states(structural_states());
    let promo = build_context(
        &project,
        &sref("login@promo"),
        ExportTarget::Compose,
        None,
        &assets(),
    )
    .unwrap();
    let banner = find(&promo.tree, "banner");
    assert_eq!(banner.bounds[3], 40.0);
    let markdown = protodactyl_context::to_markdown(&promo);
    assert!(markdown.contains("`banner`  frame"), "{markdown}");
    assert!(markdown.contains("[tag]"));
}
