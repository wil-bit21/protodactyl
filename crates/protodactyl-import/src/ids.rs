use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::NodeId;
use protodactyl_render::Image;

use crate::analyse::Analysis;
use crate::assets::croppable;
use crate::clean::CleanNode;
use crate::plan::{is_text_wrapper, node_visual};

pub const MAX_ID: usize = 40;

#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub id: String,
    pub generated: bool,
    pub tag: Option<String>,
    pub inner: Option<String>,
    pub spacers: Vec<String>,
}

pub fn normalise_tag(tag: &str, prefix: &str) -> String {
    let stripped = if prefix.is_empty() {
        tag
    } else {
        tag.strip_prefix(prefix).unwrap_or(tag)
    };
    let mut out = String::new();
    let mut pending = false;
    for c in stripped.to_ascii_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if pending && !out.is_empty() {
                out.push('-');
            }
            pending = false;
            out.push(c);
        } else {
            pending = true;
        }
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'n');
    }
    out
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut pending = false;
    for c in text.to_ascii_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if pending && !out.is_empty() {
                out.push('-');
            }
            pending = false;
            out.push(c);
        } else {
            pending = true;
        }
    }
    out
}

fn text_slug(text: &str) -> String {
    let words: Vec<String> = text
        .split_whitespace()
        .take(3)
        .map(|w| {
            w.chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .map(|w| w.to_ascii_lowercase())
        .collect();
    words.join("-")
}

fn role_suffix(role: &str) -> Option<&'static str> {
    match role {
        "button" => Some("button"),
        "link" => Some("link"),
        "textfield" => Some("field"),
        "switch" => Some("switch"),
        "checkbox" => Some("checkbox"),
        "tab" => Some("tab"),
        _ => None,
    }
}

fn clip(base: &str, room: usize) -> String {
    let cut: String = base.chars().take(room).collect();
    cut.trim_end_matches('-').to_string()
}

fn start_with_letter(mut s: String) -> String {
    if s.is_empty() {
        return s;
    }
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, 'n');
    }
    s
}

fn join(words: &str, suffix: Option<&str>) -> String {
    match suffix {
        Some(s) => {
            let room = MAX_ID.saturating_sub(s.len() + 1);
            let head = clip(words, room);
            if head.is_empty() {
                s.to_string()
            } else {
                format!("{head}-{s}")
            }
        }
        None => clip(words, MAX_ID),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Text,
    Frame,
    Image,
}

fn base_for(node: &CleanNode, shape: Shape, inner: bool) -> String {
    let el = &node.element;
    let words = start_with_letter(el.text.as_deref().map(text_slug).unwrap_or_default());
    let suffix = if inner { None } else { role_suffix(&el.role) };
    let text_present = !words.is_empty();
    let base = if text_present {
        join(&words, suffix)
    } else if inner {
        "text".to_string()
    } else {
        match shape {
            Shape::Text => "text".to_string(),
            Shape::Image => "image".to_string(),
            Shape::Frame => {
                if el.role != "none" && !el.role.is_empty() {
                    clip(&slug(&el.role), MAX_ID)
                } else {
                    let native = clip(&start_with_letter(slug(&el.native_type)), MAX_ID);
                    if native.is_empty() {
                        "frame".to_string()
                    } else {
                        native
                    }
                }
            }
        }
    };
    let base = if base.is_empty() {
        "frame".to_string()
    } else {
        base
    };
    start_with_letter(base)
}

fn allocate(base: &str, taken: &mut BTreeSet<String>) -> String {
    let mut candidate = base.to_string();
    let mut n = 2;
    while taken.contains(&candidate) {
        let suffix = format!("-{n}");
        let head = clip(base, MAX_ID.saturating_sub(suffix.len()));
        candidate = format!("{head}{suffix}");
        n += 1;
    }
    taken.insert(candidate.clone());
    candidate
}

pub fn shape_of(analysis: &Analysis, node: &CleanNode, image: Option<&Image>) -> Shape {
    if croppable(node, image, analysis.density).is_some() && !node.path.is_empty() {
        return Shape::Image;
    }
    let style = analysis.styles.get(&node.path);
    let visual = style.is_some_and(node_visual);
    if node.element.text.is_some() && node.children.is_empty() && !visual {
        Shape::Text
    } else {
        Shape::Frame
    }
}

pub fn leaf_image(analysis: &Analysis, node: &CleanNode, image: Option<&Image>) -> bool {
    shape_of(analysis, node, image) == Shape::Image
}

fn preorder<'a>(
    analysis: &Analysis,
    node: &'a CleanNode,
    image: Option<&Image>,
    out: &mut Vec<&'a CleanNode>,
) {
    out.push(node);
    if leaf_image(analysis, node, image) {
        return;
    }
    for child in &node.children {
        preorder(analysis, child, image, out);
    }
}

pub fn assign(
    analysis: &Analysis,
    image: Option<&Image>,
    prefix: &str,
) -> BTreeMap<Vec<usize>, Entry> {
    let mut nodes = Vec::new();
    preorder(analysis, &analysis.tree.root, image, &mut nodes);
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut claimed: BTreeSet<String> = BTreeSet::new();
    let mut entries: BTreeMap<Vec<usize>, Entry> = BTreeMap::new();
    let mut dropped: BTreeMap<Vec<usize>, String> = BTreeMap::new();

    let usable = |node: &CleanNode| -> Option<(String, String)> {
        let tag = node.element.id.as_deref()?;
        let normalised = normalise_tag(tag, prefix);
        NodeId::new(&normalised)
            .is_ok()
            .then(|| (tag.to_string(), normalised))
    };

    let root = &analysis.tree.root;
    if usable(root).is_none() {
        taken.insert("root".to_string());
        claimed.insert("root".to_string());
        entries.insert(
            root.path.clone(),
            Entry {
                id: "root".to_string(),
                tag: root.element.id.clone(),
                ..Entry::default()
            },
        );
    }
    for node in &nodes {
        if let Some((tag, normalised)) = usable(node)
            && tag == normalised
        {
            taken.insert(tag);
        }
    }
    for node in &nodes {
        if entries.contains_key(&node.path) {
            continue;
        }
        let Some((tag, normalised)) = usable(node) else {
            if let Some(tag) = &node.element.id {
                dropped.insert(node.path.clone(), tag.clone());
            }
            continue;
        };
        let verbatim = tag == normalised;
        let id = if verbatim && !claimed.contains(&tag) {
            claimed.insert(tag.clone());
            tag.clone()
        } else {
            let id = allocate(&normalised, &mut taken);
            claimed.insert(id.clone());
            id
        };
        let alias = (id != tag).then_some(tag);
        entries.insert(
            node.path.clone(),
            Entry {
                id,
                generated: false,
                tag: alias,
                ..Entry::default()
            },
        );
    }
    for node in &nodes {
        let shape = shape_of(analysis, node, image);
        let wrapper = is_text_wrapper(analysis, node, image);
        let existing = entries.contains_key(&node.path);
        let mut entry = entries.remove(&node.path).unwrap_or_default();
        if !existing {
            entry.id = allocate(&base_for(node, shape, false), &mut taken);
            entry.tag = dropped.get(&node.path).cloned();
            entry.generated = true;
        }
        if wrapper {
            entry.inner = Some(allocate(&base_for(node, Shape::Text, true), &mut taken));
        }
        if let Some(container) = analysis.containers.iter().find(|c| c.path == node.path) {
            for _ in &container.spacers {
                entry.spacers.push(allocate("spacer", &mut taken));
            }
        }
        entries.insert(node.path.clone(), entry);
    }
    entries
}
