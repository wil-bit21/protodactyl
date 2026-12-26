mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{copy_fixture, json_out, protodactyl};
use protodactyl_model::{Project, ResolvedNode, ScreenRef, resolve_screen};
use serde_json::Value;

const TARGETS: [&str; 4] = ["flutter", "compose", "rn", "web"];
const INTERACTIVE: [&str; 7] = [
    "button",
    "textfield",
    "switch",
    "checkbox",
    "tab",
    "link",
    "listitem",
];

fn block<'a>(text: &'a str, header: &str) -> Option<&'a str> {
    let start = text.find(header)?;
    let open = start + text[start..].find('{')?;
    let mut depth = 0usize;
    for (offset, character) in text[open..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[open..open + offset + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

fn has_line(body: &str, prefix: &str) -> bool {
    body.lines()
        .any(|line| line.trim_start().starts_with(prefix))
}

fn flutter_exported(name: &str, export: &str) -> bool {
    let Some((holder, member)) = name.split_once('.') else {
        return false;
    };
    match holder {
        "AppColors" => block(export, "class AppColors ")
            .is_some_and(|body| has_line(body, &format!("final Color {member};"))),
        "AppSpacing" | "AppRadius" | "AppDimens" => {
            block(export, &format!("abstract final class {holder} "))
                .is_some_and(|body| has_line(body, &format!("static const double {member} =")))
        }
        "AppTypography" => block(export, "abstract final class AppTypography ")
            .is_some_and(|body| has_line(body, &format!("static const TextStyle {member} ="))),
        _ => false,
    }
}

fn compose_exported(name: &str, export: &str) -> bool {
    let Some((holder, member)) = name.split_once('.') else {
        return false;
    };
    match holder {
        "AppColors" => has_line(export, &format!("val AppColors.{member}: Color")),
        "AppSpacing" | "AppRadius" | "AppDimens" | "AppTypography" => {
            block(export, &format!("object {holder} "))
                .is_some_and(|body| has_line(body, &format!("val {member} =")))
        }
        _ => false,
    }
}

fn rn_exported(name: &str, export: &str) -> bool {
    let Some((holder, member)) = name.split_once('.') else {
        return false;
    };
    let header = match holder {
        "colors" => "export const lightColors = ",
        "spacing" | "radius" | "dimens" | "typography" => {
            return block(export, &format!("export const {holder} = "))
                .is_some_and(|body| has_line(body, &format!("{member}:")));
        }
        _ => return false,
    };
    block(export, header)
        .or_else(|| block(export, "export const colors = "))
        .is_some_and(|body| has_line(body, &format!("{member}:")))
}

fn web_exported(name: &str, export: &str) -> bool {
    let root = block(export, ":root {").unwrap_or_default();
    if let Some(variable) = name
        .strip_prefix("var(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return has_line(root, &format!("{variable}:"));
    }
    if let Some(class) = name.strip_prefix('.') {
        return export.contains(&format!("\n.{class} {{"))
            && has_line(root, &format!("--{class}-font-size:"));
    }
    false
}

fn exported(target: &str, name: &str, export: &str) -> bool {
    match target {
        "flutter" => flutter_exported(name, export),
        "compose" => compose_exported(name, export),
        "rn" => rn_exported(name, export),
        _ => web_exported(name, export),
    }
}

fn run(dir: &std::path::Path, args: &[&str]) -> Value {
    let o = protodactyl(dir).args(args).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{args:?}");
    json_out(&o)["data"].clone()
}

fn tree_walk(
    node: &Value,
    ids: &mut BTreeSet<String>,
    tagged: &mut BTreeSet<String>,
    tokens: &mut BTreeSet<String>,
) {
    ids.insert(node["id"].as_str().unwrap().to_string());
    if node["tag"] == Value::Bool(true) {
        tagged.insert(node["id"].as_str().unwrap().to_string());
    }
    if let Some(style) = node["style"].as_object() {
        for entry in style.values() {
            if let Some(token) = entry["token"].as_str() {
                tokens.insert(token.to_string());
            }
        }
    }
    if let Some(layout) = node["layout"].as_object() {
        if let Some(token) = layout.get("gapToken").and_then(Value::as_str) {
            tokens.insert(token.to_string());
        }
        if let Some(items) = layout.get("paddingTokens").and_then(Value::as_array) {
            tokens.extend(items.iter().filter_map(Value::as_str).map(str::to_string));
        }
    }
    for child in node["children"].as_array().unwrap() {
        tree_walk(child, ids, tagged, tokens);
    }
}

fn inspect_walk(node: &Value, ids: &mut BTreeSet<String>, tokens: &mut BTreeSet<String>) {
    ids.insert(node["id"].as_str().unwrap().to_string());
    if let Some(map) = node["tokens"].as_object() {
        tokens.extend(map.values().filter_map(Value::as_str).map(str::to_string));
    }
    for child in node["children"].as_array().into_iter().flatten() {
        inspect_walk(child, ids, tokens);
    }
}

fn text_of<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value).unwrap() {
        Value::String(text) => text,
        _ => String::new(),
    }
}

fn expected_tags(
    node: &ResolvedNode,
    is_root: bool,
    inside_instance: bool,
    out: &mut BTreeSet<String>,
) {
    let interactive = node
        .role
        .map(|role| INTERACTIVE.contains(&text_of(&role).as_str()))
        .unwrap_or(false);
    let is_text = text_of(&node.kind) == "text";
    let is_instance = node.component.is_some();
    let text_or_interactive = is_text || interactive;
    let named_frame = text_of(&node.kind) == "frame" && node.name.is_some();
    let tagged = if is_root || is_instance {
        true
    } else if inside_instance {
        text_or_interactive
    } else {
        text_or_interactive || named_frame
    };
    if tagged {
        out.insert(node.id.clone());
    }
    for child in &node.children {
        expected_tags(child, false, inside_instance || is_instance, out);
    }
}

#[test]
fn export_checks_are_anchored_to_the_right_holder() {
    let flutter = "class AppColors extends ThemeExtension<AppColors> {\n  final Color primary;\n}\n\nabstract final class AppSpacing {\n  static const double md = 16;\n}\n\nabstract final class AppTypography {\n  static const TextStyle body = TextStyle();\n}\n";
    assert!(flutter_exported("AppColors.primary", flutter));
    assert!(flutter_exported("AppSpacing.md", flutter));
    assert!(flutter_exported("AppTypography.body", flutter));
    assert!(!flutter_exported("AppSpacing.primary", flutter));
    assert!(!flutter_exported("AppColors.md", flutter));
    assert!(!flutter_exported("AppRadius.md", flutter));
    let compose = "object AppSpacing {\n    val md = 16.dp\n}\n\nval AppColors.primary: Color @Composable get() = x\n";
    assert!(compose_exported("AppSpacing.md", compose));
    assert!(compose_exported("AppColors.primary", compose));
    assert!(!compose_exported("AppColors.md", compose));
    assert!(!compose_exported("AppRadius.md", compose));
    let rn = "export const lightColors = {\n  primary: '#fff',\n} as const;\nexport const spacing = {\n  md: 16,\n} as const;\n";
    assert!(rn_exported("colors.primary", rn));
    assert!(rn_exported("spacing.md", rn));
    assert!(!rn_exported("spacing.primary", rn));
    assert!(!rn_exported("radius.md", rn));
    let web = ":root {\n  --color-primary: #fff;\n  --type-body-font-size: 16px;\n}\n\n.type-body {\n  font-size: var(--type-body-font-size);\n}\n";
    assert!(web_exported("var(--color-primary)", web));
    assert!(web_exported(".type-body", web));
    assert!(!web_exported("var(--color-md)", web));
    assert!(!web_exported(".type-headline", web));
}

#[test]
fn context_is_complete_for_every_target() {
    let d = copy_fixture("basic");
    let screens = run(d.path(), &["screen", "list", "--json"]);
    let project = Project::load(d.path()).unwrap();
    let flows: Value =
        serde_json::from_slice(&std::fs::read(d.path().join("design/flows.json")).unwrap())
            .unwrap();
    let links = flows["links"].as_array().unwrap();
    let mut refs = Vec::new();
    for screen in screens.as_array().unwrap() {
        let id = screen["id"].as_str().unwrap();
        refs.push(id.to_string());
        for state in screen["states"].as_array().into_iter().flatten() {
            let name = state.as_str().or(state["id"].as_str()).unwrap();
            refs.push(format!("{id}@{name}"));
        }
    }
    let mut expectations = BTreeMap::new();
    for sref in &refs {
        let inspected = run(d.path(), &["inspect", sref, "--json"]);
        let mut ids = BTreeSet::new();
        let mut tokens = BTreeSet::new();
        inspect_walk(&inspected["root"], &mut ids, &mut tokens);
        let resolved =
            resolve_screen(&project, &ScreenRef::parse(sref).unwrap(), None, None).unwrap();
        let mut tags = BTreeSet::new();
        expected_tags(&resolved.root, true, false, &mut tags);
        assert!(!tokens.is_empty(), "{sref}: no tokens in inspect");
        expectations.insert(sref.clone(), (ids, tokens, tags));
    }
    let mut checked = 0;
    for target in TARGETS {
        let export = run(
            d.path(),
            &[
                "token",
                "export",
                "--target",
                target,
                "--out",
                "t.out",
                "--dry-run",
                "--json",
            ],
        );
        let export = export["content"].as_str().unwrap().to_string();
        for sref in &refs {
            let (want_ids, want_tokens, want_tags) = &expectations[sref];
            let bundle = run(
                d.path(),
                &[
                    "context", sref, "--target", target, "--format", "json", "--json",
                ],
            );
            let mut ids = BTreeSet::new();
            let mut tree_tagged = BTreeSet::new();
            let mut tree_tokens = BTreeSet::new();
            tree_walk(
                &bundle["tree"],
                &mut ids,
                &mut tree_tagged,
                &mut tree_tokens,
            );
            assert!(
                want_ids.is_subset(&ids),
                "{target} {sref}: ids {:?}",
                want_ids.difference(&ids)
            );
            assert!(
                tree_tokens.is_subset(want_tokens),
                "{target} {sref}: tree tokens {:?} not in inspect",
                tree_tokens.difference(want_tokens)
            );
            let listed: BTreeMap<String, String> = bundle["tokens"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| {
                    (
                        t["path"].as_str().unwrap().to_string(),
                        t["export"].as_str().unwrap().to_string(),
                    )
                })
                .collect();
            for token in want_tokens {
                let name = listed
                    .get(token)
                    .unwrap_or_else(|| panic!("{target} {sref}: token {token} missing"));
                assert!(
                    exported(target, name, &export),
                    "{target} {sref}: {name} not exported"
                );
            }
            let id = sref.split('@').next().unwrap();
            let outgoing = bundle["flows"]["outgoing"].as_array().unwrap();
            for link in links {
                let (screen_id, node) = link["from"].as_str().unwrap().split_once('/').unwrap();
                if screen_id != id {
                    continue;
                }
                assert!(
                    outgoing
                        .iter()
                        .any(|o| o["node"] == node && o["on"] == link["on"]),
                    "{target} {sref}: flow {} missing",
                    link["from"]
                );
            }
            let tagging: BTreeSet<String> = bundle["tagging"]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            assert_eq!(&tagging, want_tags, "{target} {sref}: tagging");
            assert!(tree_tagged.is_subset(&tagging));
            let render = bundle["header"]["render"].as_str().unwrap();
            let bytes = std::fs::read(d.path().join("design").join(render)).unwrap();
            assert!(
                bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
                "{target} {sref}: render"
            );
            checked += 1;
        }
    }
    assert!(checked >= 12);
}

fn layout_lines(markdown: &str) -> BTreeMap<String, String> {
    let (_, after) = markdown
        .split_once(
            "## Layout

",
        )
        .unwrap();
    let fence: String = after.chars().take_while(|c| *c == '`').collect();
    assert!(fence.len() >= 3, "{markdown}");
    let body = &after[fence.len()..];
    let end = body
        .find(&format!(
            "
{fence}
"
        ))
        .unwrap();
    body[..end]
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim_start();
            let id = trimmed.strip_prefix('`')?.split('`').next()?;
            Some((id.to_string(), trimmed.to_string()))
        })
        .collect()
}

fn check_node(target: &str, sref: &str, node: &Value, lines: &BTreeMap<String, String>) {
    let id = node["id"].as_str().unwrap();
    let line = lines
        .get(id)
        .unwrap_or_else(|| panic!("{target} {sref}: no md line for {id}"));
    if node["layout"].is_object() {
        assert!(line.contains("  layout "), "{target} {sref}: {line}");
        for (key, default) in [("align", "start"), ("justify", "start")] {
            let value = node["layout"][key].as_str().unwrap_or(default);
            assert_eq!(
                line.contains(&format!(" {key} {value}")),
                value != default,
                "{target} {sref}: {line}"
            );
        }
    }
    if let Some(component) = node["component"].as_str() {
        assert!(
            line.contains(&format!("  component {component}")),
            "{target} {sref}: {line}"
        );
        if node["variant"].as_object().is_some_and(|v| !v.is_empty()) {
            assert!(line.contains("  variant "), "{target} {sref}: {line}");
        }
    }
    if node["type"] == "icon"
        && let Some(src) = node["src"].as_str()
    {
        assert!(
            line.contains(&format!("  src {src}")),
            "{target} {sref}: {line}"
        );
    }
    if node["type"] == "text" {
        assert!(line.contains("  text "), "{target} {sref}: {line}");
    }
    for child in node["children"].as_array().unwrap() {
        check_node(target, sref, child, lines);
    }
}

fn count_kind(node: &Value, check: &dyn Fn(&Value) -> bool) -> usize {
    usize::from(check(node))
        + node["children"]
            .as_array()
            .unwrap()
            .iter()
            .map(|child| count_kind(child, check))
            .sum::<usize>()
}

fn check_markdown(dir: &std::path::Path, srefs: &[&str]) -> (usize, usize, usize) {
    let mut layouts = 0;
    let mut instances = 0;
    let mut icons = 0;
    for target in TARGETS {
        for sref in srefs {
            let bundle = run(
                dir,
                &[
                    "context", sref, "--target", target, "--format", "json", "--json",
                ],
            );
            let markdown = run(
                dir,
                &[
                    "context", sref, "--target", target, "--format", "md", "--json",
                ],
            );
            let markdown = markdown["markdown"].as_str().unwrap();
            assert!(
                markdown.contains(
                    "

Access: "
                ),
                "{target} {sref}"
            );
            let lines = layout_lines(markdown);
            check_node(target, sref, &bundle["tree"], &lines);
            layouts += count_kind(&bundle["tree"], &|n| n["layout"].is_object());
            instances += count_kind(&bundle["tree"], &|n| {
                n["variant"].as_object().is_some_and(|v| !v.is_empty())
            });
            icons += count_kind(&bundle["tree"], &|n| {
                n["type"] == "icon" && n["src"].is_string()
            });
        }
    }
    (layouts, instances, icons)
}

fn kit_demo_screen() -> Value {
    serde_json::json!({
        "schema": "protodactyl/1",
        "id": "kitdemo",
        "name": "Kit demo",
        "root": {
            "id": "root",
            "type": "frame",
            "layout": {"mode": "column", "gap": "{space.md}", "padding": 16, "align": "stretch"},
            "size": {"w": "fill", "h": "fill"},
            "children": [
                {
                    "id": "bar", "type": "instance", "component": "app-bar",
                    "props": {"title": "Demo"},
                    "children": [
                        {"id": "back", "type": "icon", "slot": "leading",
                         "src": "icons/arrow-back.svg", "size": {"w": 24, "h": 24}}
                    ]
                },
                {
                    "id": "field", "type": "instance", "component": "text-field",
                    "variant": {"kind": "outlined"}, "props": {"label": "Name"}
                },
                {
                    "id": "go", "type": "instance", "component": "button",
                    "variant": {"kind": "tonal"},
                    "props": {"label": "Go", "icon": "icons/add.svg"}
                },
                {
                    "id": "item", "type": "instance", "component": "list-item",
                    "props": {"headline": "Row"},
                    "children": [
                        {"id": "lead", "type": "icon", "slot": "leading",
                         "src": "icons/star.svg", "size": {"w": 24, "h": 24}}
                    ]
                },
                {"id": "toggle", "type": "instance", "component": "switch", "variant": {"checked": true}},
                {"id": "nav", "type": "instance", "component": "nav-bar", "variant": {"selected": 2}}
            ]
        }
    })
}

#[test]
fn markdown_carries_layout_variant_and_icon_facts_for_every_target() {
    let basic = copy_fixture("basic");
    let (layouts, instances, _) = check_markdown(basic.path(), &["login", "home"]);
    assert!(layouts > 0 && instances > 0);

    let kit = tempfile::tempdir().unwrap();
    let init = protodactyl(kit.path())
        .args(["init", "--kit", "material3", "--json"])
        .output()
        .unwrap();
    assert_eq!(init.status.code(), Some(0));
    std::fs::write(
        kit.path().join("design/screens/kitdemo.json"),
        serde_json::to_vec_pretty(&kit_demo_screen()).unwrap(),
    )
    .unwrap();
    let valid = run(kit.path(), &["validate", "--json"]);
    assert_eq!(valid["diagnostics"], serde_json::json!([]));
    let (layouts, instances, icons) = check_markdown(kit.path(), &["kitdemo"]);
    assert!(layouts >= 4 * 6, "{layouts}");
    assert!(instances >= 4 * 5, "{instances}");
    assert!(icons >= 4 * 8, "{icons}");
}
