use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::{Node, NodeKind};

use crate::report::Candidate;

const MIN_NODES: usize = 3;
const MIN_COUNT: usize = 3;

fn kind_name(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Frame => "frame",
        NodeKind::Text => "text",
        NodeKind::Rect => "rect",
        NodeKind::Ellipse => "ellipse",
        NodeKind::Line => "line",
        NodeKind::Vector => "vector",
        NodeKind::Image => "image",
        NodeKind::Icon => "icon",
        NodeKind::Instance => "instance",
        NodeKind::Group => "group",
    }
}

fn signature(node: &Node) -> String {
    let layout = node
        .layout
        .as_ref()
        .map(|l| serde_json::to_string(l).unwrap_or_default())
        .unwrap_or_default();
    let children: Vec<String> = node.children.iter().map(signature).collect();
    format!(
        "{}{}[{}]({})",
        kind_name(node.r#type),
        layout,
        node.children.len(),
        children.join(",")
    )
}

fn size(node: &Node) -> usize {
    1 + node.children.iter().map(size).sum::<usize>()
}

struct Occurrence<'a> {
    node: &'a Node,
    order: usize,
}

fn collect<'a>(node: &'a Node, counter: &mut usize, out: &mut Vec<(String, Occurrence<'a>)>) {
    let order = *counter;
    *counter += 1;
    out.push((signature(node), Occurrence { node, order }));
    for child in &node.children {
        collect(child, counter, out);
    }
}

pub fn find_candidates(root: &Node) -> Vec<Candidate> {
    let mut all = Vec::new();
    collect(root, &mut 0, &mut all);
    let mut groups: BTreeMap<String, Vec<Occurrence>> = BTreeMap::new();
    for (sig, occ) in all {
        if size(occ.node) >= MIN_NODES {
            groups.entry(sig).or_default().push(occ);
        }
    }
    let mut groups: Vec<(String, Vec<Occurrence>)> = groups
        .into_iter()
        .filter(|(_, occ)| occ.len() >= MIN_COUNT)
        .collect();
    groups.sort_by(|a, b| {
        size(b.1[0].node)
            .cmp(&size(a.1[0].node))
            .then(a.1[0].order.cmp(&b.1[0].order))
    });
    let mut inside: BTreeSet<String> = BTreeSet::new();
    let mut kept: Vec<(usize, Candidate)> = Vec::new();
    for (sig, occ) in groups {
        let ids: Vec<String> = occ.iter().map(|o| o.node.id.to_string()).collect();
        if ids.iter().all(|id| inside.contains(id)) {
            continue;
        }
        for o in &occ {
            for d in o.node.walk().skip(1) {
                inside.insert(d.id.to_string());
            }
        }
        kept.push((
            occ[0].order,
            Candidate {
                signature: sig,
                count: occ.len(),
                nodes: ids,
            },
        ));
    }
    kept.sort_by_key(|(order, _)| *order);
    kept.into_iter().map(|(_, c)| c).collect()
}
