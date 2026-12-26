use std::path::{Path, PathBuf};

use std::collections::{BTreeMap, BTreeSet};

use protodactyl_layout::{
    LayoutBox, LayoutTree, json_number, layout_screen, layout_screen_legacy, layout_warnings,
};
use protodactyl_model::{
    DiskAssets, ErrorCode, LayoutMode, Node, NodeKind, Project, ProtodactylError, ResolvedNode,
    ResolvedScreen, Result, ScreenRef, SizeSpec, resolve_screen,
};
use protodactyl_text::FontSet;
use serde_json::{Value, json};

use crate::commands::common::{Reply, finish};
use crate::context::project_root;

const CURRENT: &str = "protodactyl/1";
const NOTES_PER_KIND: usize = 10;

fn io_error(path: &Path, error: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(
        ErrorCode::Io,
        format!("cannot read {}: {error}", path.display()),
    )
}

fn project_files(design: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    for name in ["protodactyl.json", "tokens.json", "flows.json"] {
        let path = design.join(name);
        if path.is_file() {
            files.push((name.to_string(), path));
        }
    }
    for folder in ["screens", "components"] {
        let dir = design.join(folder);
        if !dir.is_dir() {
            continue;
        }
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).map_err(|error| io_error(&dir, error))? {
            let path = entry.map_err(|error| io_error(&dir, error))?.path();
            let is_json =
                path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("json");
            let name = path.file_name().and_then(|n| n.to_str());
            if let (true, Some(name)) = (is_json, name) {
                found.push((format!("{folder}/{name}"), path.clone()));
            }
        }
        found.sort();
        files.extend(found);
    }
    Ok(files)
}

fn check_file(label: &str, path: &Path) -> Result<()> {
    let bytes = std::fs::read(path).map_err(|error| io_error(path, error))?;
    let doc: Value = serde_json::from_slice(&bytes).map_err(|error| {
        ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("{label}: invalid JSON: {error}"),
        )
    })?;
    let Some(schema) = doc.get("schema") else {
        if label == "tokens.json" {
            return Ok(());
        }
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("{label}: missing schema field; this protodactyl supports {CURRENT}"),
        ));
    };
    match schema.as_str() {
        Some(CURRENT) => Ok(()),
        other => {
            let shown = other
                .map(str::to_string)
                .unwrap_or_else(|| schema.to_string());
            Err(ProtodactylError::new(
                ErrorCode::InvalidValue,
                format!(
                    "{label}: unknown schema version \"{shown}\"; this protodactyl supports {CURRENT}"
                ),
            ))
        }
    }
}

struct Note {
    file: String,
    node: String,
    change: &'static str,
    detail: String,
}

fn push_note(
    notes: &mut Vec<Note>,
    seen: &mut BTreeSet<(String, String, &'static str)>,
    note: Note,
) {
    if seen.insert((note.file.clone(), note.node.clone(), note.change)) {
        notes.push(note);
    }
}

fn size_fields(size: &protodactyl_model::Size) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if size.w.is_some() {
        fields.push("w");
    }
    if size.h.is_some() {
        fields.push("h");
    }
    if size.min_w.is_some() {
        fields.push("minW");
    }
    if size.max_w.is_some() {
        fields.push("maxW");
    }
    if size.min_h.is_some() {
        fields.push("minH");
    }
    if size.max_h.is_some() {
        fields.push("maxH");
    }
    fields
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn node_box(
    project: &Project,
    screen_id: &str,
    node_id: &str,
    fonts: &mut FontSet,
) -> Option<(f64, f64)> {
    let sref = ScreenRef::parse(screen_id).ok()?;
    let resolved = resolve_screen(project, &sref, None, None).ok()?;
    let layout = layout_screen(&resolved, fonts).ok()?;
    let found = layout.find(node_id)?;
    Some((found.w, found.h))
}

fn find_node_mut<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    if node.id.as_str() == id {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| find_node_mut(child, id))
}

fn old_instance_box(
    project: &Project,
    screen_id: &str,
    node: &Node,
    kept: &[&str],
    fonts: &mut FontSet,
) -> Option<(f64, f64)> {
    let mut value = serde_json::to_value(node.size.as_ref()?).ok()?;
    let object = value.as_object_mut()?;
    for field in kept {
        let reset = match *field {
            "w" | "h" => json!("hug"),
            "minW" | "minH" => json!(0),
            _ => json!(100000),
        };
        object.insert((*field).to_string(), reset);
    }
    let size: protodactyl_model::Size = serde_json::from_value(value).ok()?;
    let mut old = project.clone();
    let target = find_node_mut(&mut old.screens.get_mut(screen_id)?.root, node.id.as_str())?;
    target.size = Some(size);
    node_box(&old, screen_id, node.id.as_str(), fonts)
}

fn instance_notes(
    project: &Project,
    screen_id: &str,
    file: &str,
    node: &Node,
    fonts: &mut FontSet,
    notes: &mut Vec<Note>,
    seen: &mut BTreeSet<(String, String, &'static str)>,
) {
    if node.r#type == NodeKind::Instance
        && let (Some(over), Some(component)) = (
            node.size.as_ref(),
            node.component
                .as_deref()
                .and_then(|id| project.components.get(id)),
        )
        && let Some(base) = component.base.size.as_ref()
    {
        let set = size_fields(over);
        let kept: Vec<&str> = size_fields(base)
            .into_iter()
            .filter(|field| !set.contains(field))
            .collect();
        if !set.is_empty() && !kept.is_empty() {
            let new = node_box(project, screen_id, node.id.as_str(), fonts);
            let old = old_instance_box(project, screen_id, node, &kept, fonts);
            if let (Some(old), Some(new)) = (old, new)
                && (old.0 - new.0).abs() <= 0.05
                && (old.1 - new.1).abs() <= 0.05
            {
                for child in &node.children {
                    instance_notes(project, screen_id, file, child, fonts, notes, seen);
                }
                return;
            }
            let numbers = match (old, new) {
                (Some(old), Some(new)) => format!(
                    "instance box was {}x{} px, now {}x{} px; ",
                    json_number(round1(old.0)),
                    json_number(round1(old.1)),
                    json_number(round1(new.0)),
                    json_number(round1(new.1))
                ),
                _ => String::new(),
            };
            push_note(
                notes,
                seen,
                Note {
                    file: file.to_string(),
                    node: node.id.to_string(),
                    change: "instance-size-merge",
                    detail: format!(
                        "size now merges per field: the instance keeps the component's {} (before, the instance size replaced the whole component size and those fields became hug); {numbers}{}",
                        kept.join(", "),
                        kept.iter()
                            .map(|field| match *field {
                                "w" | "h" =>
                                    format!("write \"{field}\": \"hug\" to size it by content"),
                                other => format!("set \"{other}\" on the instance to change it"),
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                },
            );
        }
    }
    for child in &node.children {
        instance_notes(project, screen_id, file, child, fonts, notes, seen);
    }
}

fn is_flow_child(node: &ResolvedNode) -> bool {
    node.visible
        && !node
            .position
            .as_ref()
            .is_some_and(|position| position.absolute)
}

fn auto_layout_mode(node: &ResolvedNode) -> Option<LayoutMode> {
    node.layout
        .as_ref()
        .map(|layout| layout.mode)
        .filter(|mode| matches!(mode, LayoutMode::Row | LayoutMode::Column))
}

fn overflow_px(node: &ResolvedNode, layout: &LayoutBox) -> Option<f64> {
    if node.scroll.is_some() {
        return None;
    }
    let mode = auto_layout_mode(node)?;
    let value = node.layout.as_ref()?;
    let column = mode == LayoutMode::Column;
    let fixed = |child: &ResolvedNode| {
        matches!(
            if column { &child.size.h } else { &child.size.w },
            SizeSpec::Px(_)
        )
    };
    let flow: Vec<&ResolvedNode> = node.children.iter().filter(|c| is_flow_child(c)).collect();
    if !flow.iter().any(|child| fixed(child)) {
        return None;
    }
    let mut total = value.gap * flow.len().saturating_sub(1) as f64;
    for child in &flow {
        let found = layout.children.iter().find(|item| item.id == child.id)?;
        total += if column { found.h } else { found.w };
    }
    let (start, end, extent) = if column {
        (value.padding[0], value.padding[2], layout.h)
    } else {
        (value.padding[3], value.padding[1], layout.w)
    };
    let overflow = total - (extent - start - end);
    (overflow > 0.5).then_some(overflow)
}

fn squeeze_px(fonts: &mut FontSet, node: &ResolvedNode, layout: &LayoutBox) -> Option<f64> {
    if node.scroll.is_some() {
        return None;
    }
    let mode = auto_layout_mode(node)?;
    let column = mode == LayoutMode::Column;
    let flow: Vec<&ResolvedNode> = node.children.iter().filter(|c| is_flow_child(c)).collect();
    let has_fixed = flow.iter().any(|child| {
        matches!(
            if column { &child.size.h } else { &child.size.w },
            SizeSpec::Px(_)
        )
    });
    if !has_fixed || column {
        return None;
    }
    let mut squeeze = 0.0;
    for child in flow {
        if child.kind != NodeKind::Text || child.size.w != SizeSpec::Hug {
            continue;
        }
        let (Some(text), Some(style)) = (child.text.as_deref(), child.text_style.as_ref()) else {
            continue;
        };
        let found = layout.children.iter().find(|item| item.id == child.id)?;
        let natural = fonts
            .shape(
                text,
                style,
                None,
                child.max_lines,
                child.overflow,
                child.text_align,
            )
            .width;
        squeeze += (natural - found.w).max(0.0);
    }
    (squeeze > 0.5).then_some(squeeze)
}

struct Walk<'a> {
    file: &'a str,
    screen: &'a ResolvedScreen,
    old: Option<&'a LayoutTree>,
    fonts: &'a mut FontSet,
    notes: &'a mut Vec<Note>,
    seen: &'a mut BTreeSet<(String, String, &'static str)>,
}

fn main_axis_overflows(node: &ResolvedNode, layout: &LayoutBox) -> bool {
    let (Some(mode), Some(value)) = (auto_layout_mode(node), node.layout.as_ref()) else {
        return false;
    };
    let column = mode == LayoutMode::Column;
    let limit = if column {
        layout.y + layout.h - value.padding[2]
    } else {
        layout.x + layout.w - value.padding[1]
    } + 0.5;
    node.children
        .iter()
        .filter(|c| is_flow_child(c))
        .any(|child| {
            layout
                .children
                .iter()
                .find(|item| item.id == child.id)
                .is_some_and(|found| {
                    if column {
                        found.y + found.h > limit
                    } else {
                        found.x + found.w > limit
                    }
                })
        })
}

fn lines_text(height: f64, line_height: f64) -> String {
    let lines = if line_height > 0.0 {
        (height / line_height).round().max(1.0) as u64
    } else {
        1
    };
    format!(
        "{lines} line{} ({} px high)",
        if lines == 1 { "" } else { "s" },
        json_number(round1(height))
    )
}

fn fixed_changes(
    node: &ResolvedNode,
    layout: &LayoutBox,
    old_node: Option<&LayoutBox>,
) -> (String, usize) {
    let (Some(old_node), Some(mode)) = (old_node, auto_layout_mode(node)) else {
        return (String::new(), 0);
    };
    let column = mode == LayoutMode::Column;
    let mut changes = Vec::new();
    let mut moved = 0;
    for child in node.children.iter().filter(|c| is_flow_child(c)) {
        let fixed = matches!(
            if column { &child.size.h } else { &child.size.w },
            SizeSpec::Px(_)
        );
        let (Some(new), Some(old)) = (
            layout.children.iter().find(|item| item.id == child.id),
            old_node.children.iter().find(|item| item.id == child.id),
        ) else {
            continue;
        };
        let (new_size, old_size) = if column {
            (new.h, old.h)
        } else {
            (new.w, old.w)
        };
        if fixed && (new_size - old_size).abs() > 0.05 {
            moved += 1;
            if changes.len() < 2 {
                changes.push(format!(
                    "{} was {} px {}, now {} px",
                    child.id,
                    json_number(round1(old_size)),
                    if column { "high" } else { "wide" },
                    json_number(round1(new_size))
                ));
            }
        }
    }
    if moved == 0 {
        return (String::new(), 0);
    }
    let more = if moved > changes.len() {
        format!(", and {} more", moved - changes.len())
    } else {
        String::new()
    };
    (format!(" ({}{more})", changes.join(", ")), moved)
}

fn find_mut<'a>(node: &'a mut ResolvedNode, id: &str) -> Option<&'a mut ResolvedNode> {
    if node.id == id {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| find_mut(child, id))
}

fn old_fill_size(
    walker: &mut Walk<'_>,
    id: &str,
    h_fill: bool,
    v_fill: bool,
) -> Option<(f64, f64)> {
    let mut screen = walker.screen.clone();
    let node = find_mut(&mut screen.root, id)?;
    if h_fill {
        node.size.w = SizeSpec::Hug;
    }
    if v_fill {
        node.size.h = SizeSpec::Hug;
    }
    let layout = layout_screen(&screen, walker.fonts).ok()?;
    let found = layout.find(id)?;
    Some((found.w, found.h))
}

fn walk(
    walker: &mut Walk<'_>,
    node: &ResolvedNode,
    layout: &LayoutBox,
    limiter: Option<(&ResolvedNode, &LayoutBox)>,
) {
    let parent_is_none = node
        .layout
        .as_ref()
        .is_some_and(|value| value.mode == LayoutMode::None);
    let squeeze = squeeze_px(walker.fonts, node, layout);
    let old_node = walker.old.and_then(|tree| tree.find(&node.id));
    let (changes, moved) = fixed_changes(node, layout, old_node);
    let overflow = overflow_px(node, layout).filter(|_| moved > 0);
    let squeeze = squeeze.filter(|_| moved > 0);
    if let Some(overflow) = overflow {
        push_note(
            walker.notes,
            walker.seen,
            Note {
                file: walker.file.to_string(),
                node: node.id.clone(),
                change: "fixed-no-shrink",
                detail: format!(
                    "children now keep their size and overflow by {} px{changes}; add scroll or clip",
                    json_number(round1(overflow))
                ),
            },
        );
    } else if let Some(squeeze) = squeeze {
        push_note(
            walker.notes,
            walker.seen,
            Note {
                file: walker.file.to_string(),
                node: node.id.clone(),
                change: "fixed-no-shrink",
                detail: format!(
                    "fixed children now keep their size and hug text siblings are squeezed by {} px{changes}; add scroll or clip",
                    json_number(round1(squeeze))
                ),
            },
        );
    }
    let limiter = if node.scroll.is_some() {
        None
    } else if node.size.w == SizeSpec::Hug {
        limiter
    } else {
        Some((node, layout))
    };
    for child in node.children.iter().filter(|child| child.visible) {
        let Some(child_layout) = layout.children.iter().find(|item| item.id == child.id) else {
            continue;
        };
        let absolute = parent_is_none
            || child
                .position
                .as_ref()
                .is_some_and(|position| position.absolute);
        if absolute {
            let h_fill = child.size.w == SizeSpec::Fill
                && child
                    .constraints
                    .as_ref()
                    .is_none_or(|c| c.h != protodactyl_model::HConstraint::LeftRight);
            let v_fill = child.size.h == SizeSpec::Fill
                && child
                    .constraints
                    .as_ref()
                    .is_none_or(|c| c.v != protodactyl_model::VConstraint::TopBottom);
            let old = (h_fill || v_fill)
                .then(|| old_fill_size(walker, &child.id, h_fill, v_fill))
                .flatten();
            let h_fill = h_fill && old.is_none_or(|size| (size.0 - child_layout.w).abs() > 0.05);
            let v_fill = v_fill && old.is_none_or(|size| (size.1 - child_layout.h).abs() > 0.05);
            if h_fill || v_fill {
                let mut parts = Vec::new();
                if h_fill {
                    parts.push(format!(
                        "width {} px (was {} px)",
                        json_number(child_layout.w),
                        old.map_or("content-sized".to_string(), |size| json_number(size.0)
                            .to_string())
                    ));
                }
                if v_fill {
                    parts.push(format!(
                        "height {} px (was {} px)",
                        json_number(child_layout.h),
                        old.map_or("content-sized".to_string(), |size| json_number(size.1)
                            .to_string())
                    ));
                }
                let axes = match (h_fill, v_fill) {
                    (true, true) => "w and h",
                    (true, false) => "w",
                    _ => "h",
                };
                push_note(
                    walker.notes,
                    walker.seen,
                    Note {
                        file: walker.file.to_string(),
                        node: child.id.clone(),
                        change: "absolute-fill",
                        detail: format!(
                            "fill now stretches to the parent's far edge: {}; set an explicit {axes} to keep a fixed size, or leave it to fill",
                            parts.join(", ")
                        ),
                    },
                );
            }
        }
        if child.kind == NodeKind::Text
            && child.size.w == SizeSpec::Hug
            && let (Some(text), Some(style), Some((limit_node, limit_layout))) =
                (child.text.as_deref(), child.text_style.as_ref(), limiter)
            && main_axis_overflows(limit_node, limit_layout)
        {
            let word = walker.fonts.min_content_width(text, style);
            let previous = walker.old.and_then(|tree| tree.find(&child.id));
            let moved = previous.is_some_and(|found| {
                (found.w - child_layout.w).abs() > 0.05 || (found.h - child_layout.h).abs() > 0.05
            });
            if word > 0.0 && (child_layout.w - word).abs() <= 0.05 && moved {
                let before = previous
                    .map(|found| {
                        format!(
                            " (was {} px wide, {}, now {} px wide, {})",
                            json_number(round1(found.w)),
                            lines_text(found.h, style.line_height),
                            json_number(round1(child_layout.w)),
                            lines_text(child_layout.h, style.line_height)
                        )
                    })
                    .unwrap_or_default();
                push_note(
                    walker.notes,
                    walker.seen,
                    Note {
                        file: walker.file.to_string(),
                        node: child.id.clone(),
                        change: "text-min-content",
                        detail: format!(
                            "text keeps its longest word ({} px) and overflows{before}; set a width or let the parent wrap",
                            json_number(round1(word))
                        ),
                    },
                );
            }
        }
        walk(walker, child, child_layout, limiter);
    }
}

fn layout_notes(project: &Project) -> Result<Vec<Note>> {
    let mut notes = Vec::new();
    let mut seen = BTreeSet::new();
    let assets = DiskAssets::new(project.design_dir());
    let mut fonts = FontSet::from_project(&project.manifest, &assets)?;
    for (id, screen) in &project.screens {
        let file = format!("screens/{id}.json");
        instance_notes(
            project,
            id,
            &file,
            &screen.root,
            &mut fonts,
            &mut notes,
            &mut seen,
        );
        let mut refs = vec![id.clone()];
        refs.extend(screen.states.keys().map(|state| format!("{id}@{state}")));
        for raw in refs {
            let Ok(sref) = ScreenRef::parse(&raw) else {
                continue;
            };
            let Ok(resolved): Result<ResolvedScreen> = resolve_screen(project, &sref, None, None)
            else {
                continue;
            };
            let Ok(layout): Result<LayoutTree> = layout_screen(&resolved, &mut fonts) else {
                continue;
            };
            let old = layout_screen_legacy(&resolved, &mut fonts).ok();
            let mut walker = Walk {
                file: &file,
                screen: &resolved,
                old: old.as_ref(),
                fonts: &mut fonts,
                notes: &mut notes,
                seen: &mut seen,
            };
            walk(&mut walker, &resolved.root, &layout.root, None);
            for message in layout_warnings(&resolved, &layout) {
                let (node, detail) = message
                    .split_once(": ")
                    .map(|(node, rest)| (node.to_string(), rest.to_string()))
                    .unwrap_or_else(|| (String::new(), message.clone()));
                push_note(
                    &mut notes,
                    &mut seen,
                    Note {
                        file: file.clone(),
                        node,
                        change: "anchor-offset",
                        detail,
                    },
                );
            }
        }
    }
    Ok(notes)
}

fn execute(project: Option<PathBuf>, dry_run: bool) -> Result<Reply> {
    let root = project_root(project)?;
    for (label, path) in project_files(&root.join("design"))? {
        check_file(&label, &path)?;
    }
    let loaded = Project::load(&root)?;
    let notes = layout_notes(&loaded)?;
    let prefix = if dry_run { "dry run: " } else { "" };
    let mut text = format!("{prefix}all files are at {CURRENT}; nothing to migrate");
    if notes.is_empty() {
        text.push_str("\nno M10 layout changes");
    }
    let mut shown: BTreeMap<&str, usize> = BTreeMap::new();
    let mut total: BTreeMap<&str, usize> = BTreeMap::new();
    for note in &notes {
        *total.entry(note.change).or_default() += 1;
    }
    for note in &notes {
        let count = shown.entry(note.change).or_default();
        *count += 1;
        if *count <= NOTES_PER_KIND {
            text.push_str(&format!(
                "\n{}: {}: {}: {}",
                note.file, note.node, note.change, note.detail
            ));
        }
    }
    for (kind, count) in &total {
        if *count > NOTES_PER_KIND {
            text.push_str(&format!(
                "\n... and {} more {kind} notes; use --json to list all",
                count - NOTES_PER_KIND
            ));
        }
    }
    let listed: Vec<Value> = notes
        .iter()
        .map(|note| {
            json!({"file": note.file, "node": note.node, "change": note.change, "detail": note.detail})
        })
        .collect();
    Ok(Reply::new(json!({"migrated": [], "notes": listed}), text))
}

pub fn run(json: bool, project: Option<PathBuf>, dry_run: bool) -> i32 {
    finish(json, execute(project, dry_run))
}
