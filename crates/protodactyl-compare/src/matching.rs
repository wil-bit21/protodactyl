use std::collections::HashMap;

use pathfinding::prelude::{Matrix, kuhn_munkres_min};
use protodactyl_model::{NodeKind, Role};

use crate::normalize::{NormElement, NormNode, Normalized};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchHow {
    Id,
    Heuristic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    pub node: String,
    pub element: usize,
    pub how: MatchHow,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Matching {
    pub pairs: Vec<Pair>,
    pub missing: Vec<String>,
    pub extra: Vec<usize>,
}

const SCALE: f64 = 10_000.0;
const CUTOFF: i64 = 5_000;
const DUMMY: i64 = 5_001;

pub(crate) const INTERACTIVE: [&str; 13] = [
    "button",
    "textfield",
    "link",
    "switch",
    "checkbox",
    "tab",
    "radio",
    "slider",
    "adjustable",
    "menuitem",
    "combobox",
    "spinbutton",
    "search",
];

fn iou(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    let x1 = a[0].max(b[0]);
    let y1 = a[1].max(b[1]);
    let x2 = (a[0] + a[2]).min(b[0] + b[2]);
    let y2 = (a[1] + a[3]).min(b[1] + b[3]);
    let inter = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let union = a[2] * a[3] + b[2] * b[3] - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

fn centre(b: &[f64; 4]) -> (f64, f64) {
    (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0)
}

fn text_mismatch(node: &NormNode, element: &NormElement) -> f64 {
    match (&node.text, &element.text) {
        (None, None) => 0.0,
        (Some(a), Some(b)) => {
            if a == b {
                0.0
            } else {
                1.0
            }
        }
        _ => 0.5,
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Button => "button",
        Role::Textfield => "textfield",
        Role::Heading => "heading",
        Role::Image => "image",
        Role::List => "list",
        Role::Listitem => "listitem",
        Role::Switch => "switch",
        Role::Checkbox => "checkbox",
        Role::Tab => "tab",
        Role::Link => "link",
        Role::None => "none",
    }
}

fn is_plain_role(role: &str) -> bool {
    matches!(role, "" | "none" | "generic" | "group" | "container")
}

fn role_compatible(node: &NormNode, element: &NormElement) -> bool {
    let element_role = element.role.to_lowercase();
    if let Some(role) = node.role
        && role != Role::None
        && role_name(role) == element_role
    {
        return true;
    }
    match node.kind {
        NodeKind::Text => element.text.is_some(),
        NodeKind::Frame | NodeKind::Group | NodeKind::Instance => {
            element.has_children || is_plain_role(&element_role)
        }
        NodeKind::Image => element_role == "image",
        _ => is_plain_role(&element_role),
    }
}

fn cost(node: &NormNode, element: &NormElement) -> i64 {
    let role = if role_compatible(node, element) {
        0.0
    } else {
        1.0
    };
    let total = match element.bounds {
        Some(bounds) => {
            let (nx, ny) = centre(&node.bounds);
            let (ex, ey) = centre(&bounds);
            let distance = ((nx - ex).powi(2) + (ny - ey).powi(2)).sqrt();
            0.4 * (1.0 - iou(&node.bounds, &bounds))
                + 0.3 * text_mismatch(node, element)
                + 0.2 * role
                + 0.1 * (distance / 100.0).min(1.0)
        }
        None => (0.3 * text_mismatch(node, element) + 0.2 * role) / 0.5,
    };
    (total * SCALE).round() as i64
}

fn inside(bounds: &[f64; 4], region: &[f64; 4]) -> bool {
    let (cx, cy) = centre(bounds);
    cx >= region[0] && cx <= region[0] + region[2] && cy >= region[1] && cy <= region[1] + region[3]
}

fn solve(n: &Normalized, rows: &[usize], candidates: &[usize]) -> Vec<(usize, usize)> {
    if rows.is_empty() || candidates.is_empty() {
        return Vec::new();
    }
    let columns = candidates.len() + rows.len();
    let mut data = Vec::with_capacity(rows.len() * columns);
    for &row in rows {
        for &candidate in candidates {
            data.push(cost(&n.nodes[row], &n.elements[candidate]));
        }
        data.extend(std::iter::repeat_n(DUMMY, rows.len()));
    }
    let matrix = Matrix::from_vec(rows.len(), columns, data).expect("cost matrix is rectangular");
    let (_, assignment) = kuhn_munkres_min(&matrix);
    assignment
        .into_iter()
        .enumerate()
        .filter(|(row, column)| *column < candidates.len() && matrix[(*row, *column)] <= CUTOFF)
        .map(|(row, column)| (rows[row], candidates[column]))
        .collect()
}

pub fn match_nodes(n: &Normalized) -> Matching {
    let mut node_match: Vec<Option<(usize, MatchHow)>> = vec![None; n.nodes.len()];
    let mut used = vec![false; n.elements.len()];

    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for (i, element) in n.elements.iter().enumerate() {
        if let Some(id) = element.id.as_deref() {
            by_id.entry(id).or_insert(i);
        }
    }
    for (i, node) in n.nodes.iter().enumerate() {
        if let Some(&e) = by_id.get(node.id.as_str())
            && !used[e]
        {
            used[e] = true;
            node_match[i] = Some((e, MatchHow::Id));
        }
    }

    let max_depth = n.nodes.iter().map(|node| node.depth).max().unwrap_or(0);
    for depth in 0..=max_depth {
        let mut groups: Vec<(Option<usize>, Vec<usize>)> = Vec::new();
        for (i, node) in n.nodes.iter().enumerate() {
            if node.depth != depth || node_match[i].is_some() || n.hidden.contains(&node.id) {
                continue;
            }
            let mut ancestor = node.parent;
            while let Some(a) = ancestor {
                if node_match[a].is_some() {
                    break;
                }
                ancestor = n.nodes[a].parent;
            }
            match groups.iter_mut().find(|(key, _)| *key == ancestor) {
                Some((_, rows)) => rows.push(i),
                None => groups.push((ancestor, vec![i])),
            }
        }
        groups.sort_by_key(|(key, _)| *key);
        for (context, rows) in groups {
            let region =
                context.and_then(|a| node_match[a].and_then(|(e, _)| n.elements[e].bounds));
            let candidates: Vec<usize> = (0..n.elements.len())
                .filter(|&e| !used[e])
                .filter(|&e| match (region, n.elements[e].bounds) {
                    (Some(r), Some(b)) => inside(&b, &r),
                    _ => true,
                })
                .collect();
            for (row, element) in solve(n, &rows, &candidates) {
                used[element] = true;
                node_match[row] = Some((element, MatchHow::Heuristic));
            }
        }
    }

    let mut pairs = Vec::new();
    let mut missing = Vec::new();
    for (i, node) in n.nodes.iter().enumerate() {
        match node_match[i] {
            Some((element, how)) => pairs.push(Pair {
                node: node.id.clone(),
                element,
                how,
            }),
            None => missing.push(node.id.clone()),
        }
    }
    let extra = n
        .elements
        .iter()
        .enumerate()
        .filter(|(i, element)| {
            !used[*i]
                && (element.text.is_some()
                    || INTERACTIVE.contains(&element.role.to_lowercase().as_str()))
        })
        .map(|(i, _)| i)
        .collect();

    Matching {
        pairs,
        missing,
        extra,
    }
}
