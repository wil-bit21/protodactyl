use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub type Box4 = [f64; 4];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

pub fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

impl Pt {
    pub fn distance(self, other: Pt) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    pub fn on(self, axis: Axis) -> f64 {
        match axis {
            Axis::X => self.x,
            Axis::Y => self.y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

pub const AXES: [Axis; 2] = [Axis::X, Axis::Y];

impl Axis {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn position_key(self) -> &'static str {
        ["position.x", "position.y"][self.index()]
    }

    pub fn size_key(self) -> &'static str {
        ["size.w", "size.h"][self.index()]
    }
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Scrolled {
    pub axis: String,
    pub x: f64,
    pub y: f64,
    #[serde(rename = "contentW")]
    pub content_w: Option<f64>,
    #[serde(rename = "contentH")]
    pub content_h: Option<f64>,
    /// The offsets that were asked for, when the content ends before them.
    pub requested_x: Option<f64>,
    pub requested_y: Option<f64>,
}

/// The bundled photo a picture resolved to.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct ShownPhoto {
    pub id: String,
    pub request: String,
    pub category: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutNode {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(rename = "box")]
    pub rect: Box4,
    pub size: Value,
    pub resolved: Value,
    pub tokens: BTreeMap<String, String>,
    pub text: Option<String>,
    pub src: Option<String>,
    pub scroll: Option<Scrolled>,
    pub role: Option<String>,
    pub fit: Option<String>,
    pub placeholder: Option<Value>,
    pub photo: Option<ShownPhoto>,
    pub text_decoration: Option<String>,
    pub safe_area: Vec<String>,
    pub offscreen: bool,
    pub hidden: bool,
    pub platform: Option<String>,
    pub children: Vec<LayoutNode>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutResult {
    pub screen: String,
    pub state: Option<String>,
    pub mode: String,
    pub device: String,
    pub width: f64,
    pub height: f64,
    pub insets: Vec<f64>,
    pub status_bar: Option<String>,
    /// How many variants a component has, though only some may be drawn.
    pub total: usize,
    pub root: LayoutNode,
}

impl LayoutNode {
    pub fn find(&self, id: &str) -> Option<&LayoutNode> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }

    pub fn parent_of(&self, id: &str) -> Option<&LayoutNode> {
        self.children.iter().find_map(|child| {
            if child.id == id {
                Some(self)
            } else {
                child.parent_of(id)
            }
        })
    }

    pub fn hit(&self, point: Pt) -> Option<&LayoutNode> {
        if !contains(&self.rect, point) {
            return None;
        }
        Some(
            self.children
                .iter()
                .rev()
                .find_map(|child| child.hit(point))
                .unwrap_or(self),
        )
    }

    pub fn scrolled(&self) -> Pt {
        self.scroll
            .as_ref()
            .map(|scroll| pt(scroll.x, scroll.y))
            .unwrap_or_default()
    }

    /// `rect` as the node's own children state their positions.
    pub fn relative(&self, rect: Box4) -> Box4 {
        let scroll = self.scrolled();
        [
            rect[0] - self.rect[0] + scroll.x,
            rect[1] - self.rect[1] + scroll.y,
            rect[2],
            rect[3],
        ]
    }
}

pub fn contains(rect: &Box4, point: Pt) -> bool {
    point.x >= rect[0]
        && point.x < rect[0] + rect[2]
        && point.y >= rect[1]
        && point.y < rect[1] + rect[3]
}

pub fn centre(rect: &Box4) -> Pt {
    pt(rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)
}

pub fn between(a: Pt, b: Pt) -> Box4 {
    [
        a.x.min(b.x),
        a.y.min(b.y),
        (b.x - a.x).abs(),
        (b.y - a.y).abs(),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub from: Pt,
    pub to: Pt,
}

fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> Line {
    Line {
        from: pt(x1, y1),
        to: pt(x2, y2),
    }
}

impl Line {
    pub fn length(&self) -> f64 {
        (self.to.x - self.from.x).abs() + (self.to.y - self.from.y).abs()
    }
}

fn holds(outer: &Box4, inner: &Box4) -> bool {
    inner[0] >= outer[0]
        && inner[1] >= outer[1]
        && inner[0] + inner[2] <= outer[0] + outer[2]
        && inner[1] + inner[3] <= outer[1] + outer[3]
}

/// The distances shown between the selected layer and the one under the pointer.
pub fn spacing_lines(a: &Box4, b: &Box4) -> Vec<Line> {
    let mut lines = Vec::new();
    let nested = if holds(a, b) {
        Some((a, b))
    } else if holds(b, a) {
        Some((b, a))
    } else {
        None
    };
    if let Some((outer, inner)) = nested {
        let mid = centre(inner);
        lines.push(line(outer[0], mid.y, inner[0], mid.y));
        lines.push(line(inner[0] + inner[2], mid.y, outer[0] + outer[2], mid.y));
        lines.push(line(mid.x, outer[1], mid.x, inner[1]));
        lines.push(line(mid.x, inner[1] + inner[3], mid.x, outer[1] + outer[3]));
    } else {
        let (a_right, a_bottom) = (a[0] + a[2], a[1] + a[3]);
        let (b_right, b_bottom) = (b[0] + b[2], b[1] + b[3]);
        let over_x = (a[0].max(b[0]), a_right.min(b_right));
        let over_y = (a[1].max(b[1]), a_bottom.min(b_bottom));
        let (has_x, has_y) = (over_x.1 > over_x.0, over_y.1 > over_y.0);
        if !has_y {
            let below = b[1] >= a_bottom;
            let (from, to) = if below {
                (a_bottom, b[1])
            } else {
                (b_bottom, a[1])
            };
            let x = if has_x {
                (over_x.0 + over_x.1) / 2.0
            } else if b[0] >= a_right {
                b[0]
            } else {
                b_right
            };
            lines.push(line(x, from, x, to));
        }
        if !has_x {
            let right = b[0] >= a_right;
            let (from, to) = if right {
                (a_right, b[0])
            } else {
                (b_right, a[0])
            };
            let y = if has_y {
                (over_y.0 + over_y.1) / 2.0
            } else if b[1] >= a_bottom {
                a_bottom
            } else {
                a[1]
            };
            lines.push(line(from, y, to, y));
        }
    }
    lines.retain(|line| line.length() > 0.0);
    lines
}

pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 8.0;
pub const ZOOM_STEP: f64 = 1.25;
pub const FIT_MARGIN: f64 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub zoom: f64,
    pub pan: Pt,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            zoom: 1.0,
            pan: Pt::default(),
        }
    }
}

pub fn clamp_zoom(zoom: f64) -> f64 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

impl Camera {
    pub fn fit(content: (f64, f64), view: (f64, f64)) -> Camera {
        Camera::fit_within(content, view, FIT_MARGIN)
    }

    pub fn fit_within(content: (f64, f64), view: (f64, f64), margin: f64) -> Camera {
        if content.0 <= 0.0 || content.1 <= 0.0 || view.0 <= 0.0 || view.1 <= 0.0 {
            return Camera::default();
        }
        let zoom = clamp_zoom(
            ((view.0 - margin * 2.0) / content.0).min((view.1 - margin * 2.0) / content.1),
        );
        Camera::centred(content, view, zoom)
    }

    pub fn centred(content: (f64, f64), view: (f64, f64), zoom: f64) -> Camera {
        Camera {
            zoom,
            pan: pt(
                (view.0 - content.0 * zoom) / 2.0,
                (view.1 - content.1 * zoom) / 2.0,
            ),
        }
    }

    pub fn zoomed(self, zoom: f64, about: Pt) -> Camera {
        let zoom = clamp_zoom(zoom);
        let content = self.to_content(about);
        Camera {
            zoom,
            pan: pt(about.x - content.x * zoom, about.y - content.y * zoom),
        }
    }

    pub fn stepped(self, closer: bool, about: Pt) -> Camera {
        let zoom = if closer {
            self.zoom * ZOOM_STEP
        } else {
            self.zoom / ZOOM_STEP
        };
        self.zoomed(zoom, about)
    }

    pub fn to_content(self, point: Pt) -> Pt {
        pt(
            (point.x - self.pan.x) / self.zoom,
            (point.y - self.pan.y) / self.zoom,
        )
    }

    pub fn to_view(self, point: Pt) -> Pt {
        pt(
            self.pan.x + point.x * self.zoom,
            self.pan.y + point.y * self.zoom,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle {
    pub x: i8,
    pub y: i8,
}

pub const HANDLES: [Handle; 8] = [
    Handle { x: -1, y: -1 },
    Handle { x: 0, y: -1 },
    Handle { x: 1, y: -1 },
    Handle { x: 1, y: 0 },
    Handle { x: 1, y: 1 },
    Handle { x: 0, y: 1 },
    Handle { x: -1, y: 1 },
    Handle { x: -1, y: 0 },
];

pub fn resize_box(handle: Handle, rect: &Box4, dx: f64, dy: f64, keep_ratio: bool) -> Box4 {
    let [left, top, width, height] = *rect;
    let mut w = width + dx * f64::from(handle.x);
    let mut h = height + dy * f64::from(handle.y);
    if keep_ratio && width > 0.0 && height > 0.0 {
        if handle.x != 0 && handle.y != 0 {
            let scale = (w / width).abs().max((h / height).abs());
            w = width * scale;
            h = height * scale;
        } else if handle.x != 0 {
            h = (w / width) * height;
        } else {
            w = (h / height) * width;
        }
    }
    let (w, h) = (w.max(1.0), h.max(1.0));
    let x = if handle.x < 0 { left + width - w } else { left };
    let y = if handle.y < 0 { top + height - h } else { top };
    [x, y, w, h]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, rect: Box4, children: Vec<LayoutNode>) -> LayoutNode {
        LayoutNode {
            id: id.into(),
            rect,
            children,
            ..LayoutNode::default()
        }
    }

    #[test]
    fn the_topmost_child_is_hit() {
        let root = node(
            "root",
            [0.0, 0.0, 100.0, 100.0],
            vec![
                node("a", [10.0, 10.0, 50.0, 50.0], vec![]),
                node("b", [30.0, 30.0, 50.0, 50.0], vec![]),
            ],
        );
        assert_eq!(root.hit(pt(35.0, 35.0)).unwrap().id, "b");
        assert_eq!(root.hit(pt(15.0, 15.0)).unwrap().id, "a");
        assert_eq!(root.hit(pt(5.0, 5.0)).unwrap().id, "root");
        assert!(root.hit(pt(200.0, 5.0)).is_none());
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let camera = Camera {
            zoom: 1.0,
            pan: pt(20.0, 30.0),
        };
        let about = pt(120.0, 80.0);
        let before = camera.to_content(about);
        let after = camera.zoomed(2.0, about).to_content(about);
        assert!(before.distance(after) < 1e-9);
        assert_eq!(camera.zoomed(100.0, about).zoom, MAX_ZOOM);
    }

    #[test]
    fn resize_keeps_the_opposite_edge_and_the_ratio() {
        let west = Handle { x: -1, y: 0 };
        assert_eq!(
            resize_box(west, &[10.0, 10.0, 100.0, 50.0], 20.0, 0.0, false),
            [30.0, 10.0, 80.0, 50.0]
        );
        let corner = Handle { x: 1, y: 1 };
        assert_eq!(
            resize_box(corner, &[0.0, 0.0, 100.0, 50.0], 100.0, 0.0, true),
            [0.0, 0.0, 200.0, 100.0]
        );
    }

    #[test]
    fn spacing_between_neighbours_and_inside_a_parent() {
        let side = spacing_lines(&[0.0, 0.0, 10.0, 10.0], &[30.0, 0.0, 10.0, 10.0]);
        assert_eq!(side.len(), 1);
        assert_eq!(side[0].length(), 20.0);
        let nested = spacing_lines(&[0.0, 0.0, 100.0, 100.0], &[10.0, 20.0, 50.0, 50.0]);
        assert_eq!(
            nested.iter().map(Line::length).collect::<Vec<_>>(),
            [10.0, 40.0, 20.0, 30.0]
        );
    }
}
