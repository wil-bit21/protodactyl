use protodactyl_model::{Capture, CapturedStyle, Element, Tolerances};

use crate::layout::{Dir, direction};

#[derive(Debug, Clone, PartialEq)]
pub struct CleanNode {
    pub path: Vec<usize>,
    pub element: Element,
    pub children: Vec<CleanNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanTree {
    pub root: CleanNode,
}

pub fn clean(capture: &Capture, tol: &Tolerances) -> CleanTree {
    let vw = capture.viewport.width;
    let vh = capture.viewport.height;
    let covering: Vec<usize> = capture
        .elements
        .iter()
        .enumerate()
        .filter(|(_, e)| e.visible && covers(e, vw, vh, tol.position))
        .map(|(i, _)| i)
        .collect();
    let mut root = if covering.len() == 1 {
        let index = covering[0];
        let mut node = build_root(&capture.elements[index], tol.position);
        for (i, e) in capture.elements.iter().enumerate() {
            if i != index {
                node.children.extend(build(e, tol.position));
            }
        }
        node
    } else {
        CleanNode {
            path: Vec::new(),
            element: synthetic_root(vw, vh),
            children: capture
                .elements
                .iter()
                .flat_map(|e| build(e, tol.position))
                .collect(),
        }
    };
    assign_paths(&mut root, Vec::new());
    CleanTree { root }
}

fn covers(e: &Element, vw: f64, vh: f64, tol: f64) -> bool {
    match e.bounds {
        Some([x, y, w, h]) => {
            x.abs() <= tol && y.abs() <= tol && (w - vw).abs() <= tol && (h - vh).abs() <= tol
        }
        None => false,
    }
}

fn synthetic_root(vw: f64, vh: f64) -> Element {
    Element {
        id: None,
        native_type: "frame".to_string(),
        role: "none".to_string(),
        bounds: Some([0.0, 0.0, vw, vh]),
        text: None,
        style: CapturedStyle::default(),
        style_source: protodactyl_model::StyleSource::None,
        visible: true,
        window: None,
        children: Vec::new(),
    }
}

fn zero_size(e: &Element) -> bool {
    match e.bounds {
        Some([_, _, w, h]) => w <= 0.0 || h <= 0.0,
        None => true,
    }
}

fn has_visual_style(s: &CapturedStyle) -> bool {
    s.background.is_some()
        || s.border_color.is_some()
        || s.border_width.is_some_and(|w| w > 0.0)
        || s.radius.is_some_and(|r| r > 0.0)
        || s.shadow == Some(true)
        || s.opacity.is_some_and(|o| o != 1.0)
}

fn content_box(e: &Element) -> [f64; 4] {
    let [x, y, w, h] = e.bounds.unwrap_or([0.0; 4]);
    let [t, r, b, l] = e.style.padding.unwrap_or([0.0; 4]);
    [x + l, y + t, w - l - r, h - t - b]
}

fn text_band(e: &Element, children: &[CleanNode], tol: f64) -> Option<([f64; 4], bool)> {
    let bounds: Vec<[f64; 4]> = children
        .iter()
        .map(|c| c.element.bounds.unwrap_or([0.0; 4]))
        .collect();
    let (dir, _) = direction(&bounds, tol)?;
    let [cx, cy, cw, ch] = content_box(e);
    let (start, len) = match dir {
        Dir::Column => (cy, ch),
        Dir::Row => (cx, cw),
    };
    let first = bounds
        .iter()
        .map(|r| dir.main(*r).0)
        .fold(f64::MAX, f64::min);
    let last = bounds
        .iter()
        .map(|r| {
            let (s, l) = dir.main(*r);
            s + l
        })
        .fold(f64::MIN, f64::max);
    let before = first - start;
    let after = start + len - last;
    let pick = |from: f64, size: f64| match dir {
        Dir::Column => [cx, from, cw, size],
        Dir::Row => [from, cy, size, ch],
    };
    if before >= 1.0 {
        Some((pick(start, before), true))
    } else if after >= 1.0 {
        Some((pick(last, after), false))
    } else {
        None
    }
}

fn text_child(e: &Element, bounds: [f64; 4], text: String) -> Element {
    let style = CapturedStyle {
        color: e.style.color,
        font_size: e.style.font_size,
        line_height: e.style.line_height,
        font_weight: e.style.font_weight,
        font_family: e.style.font_family.clone(),
        ..CapturedStyle::default()
    };
    Element {
        id: None,
        native_type: "text".to_string(),
        role: "none".to_string(),
        bounds: Some(bounds),
        text: Some(text),
        style,
        style_source: e.style_source,
        visible: true,
        window: None,
        children: Vec::new(),
    }
}

fn build_root(e: &Element, tol: f64) -> CleanNode {
    let (element, children) = split(e, tol);
    CleanNode {
        path: Vec::new(),
        element,
        children,
    }
}

fn split(e: &Element, tol: f64) -> (Element, Vec<CleanNode>) {
    let mut element = e.clone();
    element.children = Vec::new();
    let mut children: Vec<CleanNode> = e.children.iter().flat_map(|c| build(c, tol)).collect();
    if !children.is_empty()
        && let Some(text) = element.text.clone()
        && let Some((bounds, before)) = text_band(e, &children, tol)
    {
        element.text = None;
        let node = CleanNode {
            path: Vec::new(),
            element: text_child(e, bounds, text),
            children: Vec::new(),
        };
        if before {
            children.insert(0, node);
        } else {
            children.push(node);
        }
    }
    (element, children)
}

fn build(e: &Element, tol: f64) -> Vec<CleanNode> {
    if !e.visible {
        return Vec::new();
    }
    let tagged = e.id.is_some();
    if zero_size(e) {
        if e.children.is_empty() {
            if tagged {
                return vec![CleanNode {
                    path: Vec::new(),
                    element: e.clone(),
                    children: Vec::new(),
                }];
            }
            return Vec::new();
        }
        let (element, children) = split(e, tol);
        if tagged {
            return vec![CleanNode {
                path: Vec::new(),
                element,
                children,
            }];
        }
        return children;
    }
    let (element, mut children) = split(e, tol);
    if !tagged
        && element.text.is_none()
        && children.len() == 1
        && !e.children.is_empty()
        && !has_visual_style(&element.style)
    {
        return vec![children.remove(0)];
    }
    vec![CleanNode {
        path: Vec::new(),
        element,
        children,
    }]
}

fn assign_paths(node: &mut CleanNode, path: Vec<usize>) {
    for (i, child) in node.children.iter_mut().enumerate() {
        let mut p = path.clone();
        p.push(i);
        assign_paths(child, p);
    }
    node.path = path;
}
