use std::collections::{BTreeMap, BTreeSet};

use protodactyl_layout::LayoutBox;
use protodactyl_model::{Assets, NodeKind, ResolvedNode, Result, StrokeAlign, TextAlign};
use protodactyl_text::FontSet;

use crate::ops::{Clip, IDENTITY, Ink, Op, Rect, fit, group, lerp, lerp4, translate};
use crate::scene::{
    Builder, Clock, Item, Offsets, Scene, clip_of, draw, inherited, radii_of, rect_of, solid,
    whole_only,
};

const MAX_ATOMS: usize = 160;

#[derive(Clone, Copy)]
struct ClipPair {
    a: Option<Clip>,
    b: Option<Clip>,
}

struct Shape {
    clip: Clip,
    fill: Ink,
    stroke: Option<(Ink, f64)>,
}

struct Seat {
    parent: Clip,
    start: Option<crate::scene::Enter>,
}

enum Body {
    Still(Vec<Item>),
    Shape(Box<(Shape, Shape)>),
    Stretch(Vec<Item>, Vec<Item>),
    Text(Vec<Item>, Vec<Item>, TextAlign),
    Appear { items: Vec<Item>, fade: bool },
    Vanish(Vec<Item>),
}

struct Atom {
    a: Rect,
    b: Rect,
    opacity: (f64, f64),
    clips: Vec<ClipPair>,
    order: Option<usize>,
    body: Body,
}

pub struct Smart {
    atoms: Vec<Atom>,
}

struct Tree<'a> {
    boxes: BTreeMap<String, (usize, LayoutBox)>,
    nodes: BTreeMap<&'a str, &'a ResolvedNode>,
}

fn scrolled(layout: &LayoutBox, offsets: Option<&Offsets>, dx: f64, dy: f64) -> LayoutBox {
    let mut moved = layout.clone();
    moved.x += dx;
    moved.y += dy;
    let (mut inner_x, mut inner_y) = (dx, dy);
    if let (Some(extent), Some(offset)) =
        (layout.scroll, offsets.and_then(|all| all.get(&layout.id)))
    {
        inner_x += extent.x - offset.x;
        inner_y += extent.y - offset.y;
    }
    moved.children = layout
        .children
        .iter()
        .map(|child| scrolled(child, offsets, inner_x, inner_y))
        .collect();
    moved
}

fn index(layout: &LayoutBox, into: &mut BTreeMap<String, (usize, LayoutBox)>) {
    into.insert(layout.id.clone(), (into.len(), layout.clone()));
    for child in &layout.children {
        index(child, into);
    }
}

fn seen(node: &ResolvedNode) -> bool {
    node.visible && node.opacity > 0.0
}

fn same_shape(a: &LayoutBox, b: &LayoutBox, dx: f64, dy: f64) -> bool {
    let close = |x: f64, y: f64| (x - y).abs() < 0.05;
    close(a.w, b.w)
        && close(a.h, b.h)
        && close(a.x + dx, b.x)
        && close(a.y + dy, b.y)
        && a.children.len() == b.children.len()
        && a.children
            .iter()
            .zip(&b.children)
            .all(|(a, b)| same_shape(a, b, dx, dy))
}

fn same_look(a: &ResolvedNode, b: &ResolvedNode) -> bool {
    a.id == b.id
        && a.kind == b.kind
        && a.visible == b.visible
        && a.opacity == b.opacity
        && same_own(a, b)
        && a.children.len() == b.children.len()
        && a.children
            .iter()
            .zip(&b.children)
            .all(|(a, b)| same_look(a, b))
}

fn same_own(a: &ResolvedNode, b: &ResolvedNode) -> bool {
    a.kind == b.kind
        && a.text == b.text
        && a.text_style == b.text_style
        && a.text_align == b.text_align
        && a.text_decoration == b.text_decoration
        && a.fill == b.fill
        && a.stroke == b.stroke
        && a.radius == b.radius
        && a.effects == b.effects
        && a.src == b.src
        && a.fit == b.fit
        && a.clip == b.clip
}

fn shape(node: &ResolvedNode, layout: &LayoutBox) -> Option<Shape> {
    if !matches!(
        node.kind,
        NodeKind::Frame | NodeKind::Rect | NodeKind::Ellipse | NodeKind::Instance
    ) || !node.effects.is_empty()
        || (node.fill.is_some() && solid(node).is_none())
    {
        return None;
    }
    let stroke = match &node.stroke {
        Some(stroke) if !stroke.dash.is_empty() || stroke.align != StrokeAlign::Inside => {
            return None;
        }
        Some(stroke) => Some((Ink::from(stroke.color), stroke.width)),
        None => None,
    };
    Some(Shape {
        clip: Clip {
            rect: rect_of(layout),
            radii: radii_of(node, layout),
        },
        fill: solid(node).unwrap_or(Ink::CLEAR),
        stroke,
    })
}

fn painted(node: &ResolvedNode) -> bool {
    node.fill.is_some()
        || node.stroke.is_some()
        || !node.effects.is_empty()
        || !matches!(
            node.kind,
            NodeKind::Frame
                | NodeKind::Rect
                | NodeKind::Ellipse
                | NodeKind::Instance
                | NodeKind::Group
        )
}

struct Weaver<'a> {
    from: Builder<'a>,
    old: Tree<'a>,
    used: BTreeSet<String>,
    atoms: Vec<Atom>,
}

type Opacity = (f64, f64);

impl Weaver<'_> {
    fn meets(&self, layout: &LayoutBox) -> bool {
        layout
            .children
            .iter()
            .any(|child| self.old_box(&child.id).is_some() || self.meets(child))
    }

    fn old_box(&self, id: &str) -> Option<(usize, LayoutBox)> {
        let node = self.old.nodes.get(id)?;
        if !seen(node) || self.used.contains(id) {
            return None;
        }
        self.old.boxes.get(id).cloned()
    }

    fn use_all(&mut self, layout: &LayoutBox) {
        self.used.insert(layout.id.clone());
        for child in &layout.children {
            self.use_all(child);
        }
    }

    fn enter(
        &mut self,
        to: &Builder<'_>,
        fonts: &mut FontSet,
        layout: &LayoutBox,
        Seat { parent, start }: Seat,
        clips: &[ClipPair],
        (oa, ob): Opacity,
    ) -> Result<()> {
        let Some(node) = to.nodes.get(layout.id.as_str()).copied() else {
            return Ok(());
        };
        if !seen(node) {
            return Ok(());
        }
        let here = clip_of(node, layout);
        let clipping = node.clip || node.scroll.is_some();
        let b = rect_of(layout);
        let Some((order, before)) = self.old_box(&layout.id) else {
            if whole_only(node) || !self.meets(layout) {
                let items = to.subtree(layout, parent, start, fonts)?;
                let enters = start.is_some() || node.motion.is_some_and(|m| m.enter.is_some());
                self.atoms.push(Atom {
                    a: b,
                    b,
                    opacity: (ob, ob),
                    clips: clips.to_vec(),
                    order: None,
                    body: Body::Appear {
                        items,
                        fade: !enters,
                    },
                });
                return Ok(());
            }
            if painted(node) {
                let items = to.own(layout, fonts)?;
                self.atoms.push(Atom {
                    a: b,
                    b,
                    opacity: (ob * node.opacity, ob * node.opacity),
                    clips: clips.to_vec(),
                    order: None,
                    body: Body::Appear { items, fade: true },
                });
            }
            let mut inner = clips.to_vec();
            if clipping {
                inner.push(ClipPair {
                    a: None,
                    b: Some(here),
                });
            }
            for (at, child) in layout.children.iter().enumerate() {
                self.enter(
                    to,
                    fonts,
                    child,
                    Seat {
                        parent: here,
                        start: inherited(node, at),
                    },
                    &inner,
                    (oa, ob * node.opacity),
                )?;
            }
            return Ok(());
        };
        let old = self.old.nodes[layout.id.as_str()];
        let a = rect_of(&before);
        if same_look(old, node) && same_shape(&before, layout, b[0] - a[0], b[1] - a[1]) {
            self.use_all(&before);
            let items = to.subtree(layout, parent, None, fonts)?;
            self.atoms.push(Atom {
                a,
                b,
                opacity: (oa, ob),
                clips: clips.to_vec(),
                order: Some(order),
                body: Body::Still(items),
            });
            return Ok(());
        }
        let stage = |rect: Rect| Clip {
            rect,
            radii: [0.0; 4],
        };
        if whole_only(old) || whole_only(node) {
            self.use_all(&before);
            let first = self.from.subtree(&before, stage(a), None, fonts)?;
            let second = to.subtree(layout, parent, None, fonts)?;
            self.atoms.push(Atom {
                a,
                b,
                opacity: (oa, ob),
                clips: clips.to_vec(),
                order: Some(order),
                body: Body::Stretch(first, second),
            });
            return Ok(());
        }
        self.used.insert(layout.id.clone());
        let opacity = (oa * old.opacity, ob * node.opacity);
        if painted(old) || painted(node) {
            let same_size = (a[2] - b[2]).abs() < 0.05 && (a[3] - b[3]).abs() < 0.05;
            let body = match (shape(old, &before), shape(node, layout)) {
                (Some(first), Some(second)) => Body::Shape(Box::new((first, second))),
                _ if same_own(old, node) && same_size => Body::Still(to.own(layout, fonts)?),
                _ => {
                    let first = self.from.own(&before, fonts)?;
                    let second = to.own(layout, fonts)?;
                    if node.kind == NodeKind::Text && old.kind == NodeKind::Text {
                        Body::Text(first, second, node.text_align)
                    } else {
                        Body::Stretch(first, second)
                    }
                }
            };
            self.atoms.push(Atom {
                a,
                b,
                opacity,
                clips: clips.to_vec(),
                order: Some(order),
                body,
            });
        }
        let mut inner = clips.to_vec();
        let old_clips = old.clip || old.scroll.is_some();
        if clipping || old_clips {
            inner.push(ClipPair {
                a: old_clips.then(|| clip_of(old, &before)),
                b: clipping.then_some(here),
            });
        }
        for (at, child) in layout.children.iter().enumerate() {
            let start =
                inherited(node, at).filter(|_| !self.old.nodes.contains_key(child.id.as_str()));
            self.enter(
                to,
                fonts,
                child,
                Seat {
                    parent: here,
                    start,
                },
                &inner,
                opacity,
            )?;
        }
        Ok(())
    }

    fn leave(
        &mut self,
        layout: &LayoutBox,
        clips: &[ClipPair],
        opacity: f64,
        fonts: &mut FontSet,
    ) -> Result<()> {
        let Some(node) = self.old.nodes.get(layout.id.as_str()).copied() else {
            return Ok(());
        };
        if !seen(node) {
            return Ok(());
        }
        let used = self.used.contains(&layout.id);
        let rect = rect_of(layout);
        let order = self.old.boxes.get(&layout.id).map(|(order, _)| *order);
        let mut inner = clips.to_vec();
        if node.clip || node.scroll.is_some() {
            inner.push(ClipPair {
                a: Some(clip_of(node, layout)),
                b: None,
            });
        }
        let kept = |id: &str| self.used.contains(id);
        fn any_kept(layout: &LayoutBox, kept: &dyn Fn(&str) -> bool) -> bool {
            layout
                .children
                .iter()
                .any(|child| kept(&child.id) || any_kept(child, kept))
        }
        if !used {
            let split = !whole_only(node) && any_kept(layout, &kept);
            let items = if split {
                self.from.own(layout, fonts)?
            } else {
                self.from.subtree(
                    layout,
                    Clip {
                        rect,
                        radii: [0.0; 4],
                    },
                    None,
                    fonts,
                )?
            };
            let seen = if split { node.opacity } else { 1.0 };
            let atom = Atom {
                a: rect,
                b: rect,
                opacity: (opacity * seen, opacity * seen),
                clips: clips.to_vec(),
                order,
                body: Body::Vanish(items),
            };
            let place = self
                .atoms
                .iter()
                .enumerate()
                .filter(|(_, other)| other.order.is_some() && other.order < order)
                .max_by_key(|(_, other)| other.order)
                .map_or(0, |(at, _)| at + 1);
            self.atoms.insert(place, atom);
            if !split {
                return Ok(());
            }
        }
        for child in &layout.children {
            self.leave(child, &inner, opacity * node.opacity, fonts)?;
        }
        Ok(())
    }
}

impl Smart {
    pub fn new(
        from: &Scene,
        from_offsets: Option<&Offsets>,
        to: &Scene,
        to_offsets: Option<&Offsets>,
        fonts: &mut FontSet,
        assets: &dyn Assets,
    ) -> Result<Option<Smart>> {
        let none = BTreeSet::new();
        let old_root = scrolled(&from.layout.root, from_offsets, 0.0, 0.0);
        let new_root = scrolled(&to.layout.root, to_offsets, 0.0, 0.0);
        let mut boxes = BTreeMap::new();
        index(&old_root, &mut boxes);
        if boxes.len() > 4000 {
            return Ok(None);
        }
        let from_builder = Builder::new(&from.resolved, from.scale, &none, assets);
        let old = Tree {
            boxes,
            nodes: from_builder.nodes.clone(),
        };
        let mut weaver = Weaver {
            from: from_builder,
            old,
            used: BTreeSet::new(),
            atoms: Vec::new(),
        };
        let builder = Builder::new(&to.resolved, to.scale, &none, assets);
        let page = Clip {
            rect: to.bounds(),
            radii: [0.0; 4],
        };
        weaver.enter(
            &builder,
            fonts,
            &new_root,
            Seat {
                parent: page,
                start: None,
            },
            &[],
            (1.0, 1.0),
        )?;
        weaver.leave(&old_root, &[], 1.0, fonts)?;
        let atoms = weaver.atoms;
        Ok((atoms.len() <= MAX_ATOMS).then_some(Smart { atoms }))
    }

    pub fn draw(
        &self,
        from: &Clock<'_>,
        to: &Clock<'_>,
        scene: &Scene,
        k: f64,
        t: f64,
        out: &mut Vec<Op>,
    ) {
        let style = scene.style();
        let still = |clock: &Clock<'_>, items: &[Item], out: &mut Vec<Op>| {
            draw(
                items,
                &Clock {
                    offsets: None,
                    ..*clock
                },
                style,
                out,
            );
        };
        for atom in &self.atoms {
            let rect = lerp4(atom.a, atom.b, k);
            let opacity = lerp(atom.opacity.0, atom.opacity.1, t);
            let mut ops = Vec::new();
            let mut put = |items: &[Item], clock: &Clock<'_>, matrix, opacity: f64| {
                let mut inner = Vec::new();
                still(clock, items, &mut inner);
                group(matrix, opacity, None, inner, &mut ops);
            };
            match &atom.body {
                Body::Still(items) => put(
                    items,
                    to,
                    translate(rect[0] - atom.b[0], rect[1] - atom.b[1]),
                    opacity,
                ),
                Body::Appear { items, fade } => {
                    let seen = if *fade { t } else { 1.0 };
                    put(items, to, IDENTITY, opacity * seen);
                }
                Body::Vanish(items) => put(items, from, IDENTITY, opacity * (1.0 - t)),
                Body::Stretch(first, second) => {
                    put(
                        first,
                        from,
                        fit(atom.a, rect),
                        opacity * (2.0 * (1.0 - t)).min(1.0),
                    );
                    put(second, to, fit(atom.b, rect), opacity * (2.0 * t).min(1.0));
                }
                Body::Text(first, second, align) => {
                    let shift = |own: Rect| {
                        let x = match align {
                            TextAlign::Center => rect[0] + (rect[2] - own[2]) / 2.0 - own[0],
                            TextAlign::Right => rect[0] + rect[2] - own[2] - own[0],
                            _ => rect[0] - own[0],
                        };
                        translate(x, rect[1] + (rect[3] - own[3]) / 2.0 - own[1])
                    };
                    put(first, from, shift(atom.a), opacity * (1.0 - t));
                    put(second, to, shift(atom.b), opacity * t);
                }
                Body::Shape(pair) => {
                    let (first, second) = pair.as_ref();
                    let limit = (rect[2].min(rect[3]) / 2.0).max(0.0);
                    let clear = |ink: Ink| Ink { a: 0.0, ..ink };
                    let stroke = match (first.stroke, second.stroke) {
                        (Some((a, x)), Some((b, y))) => Some((a.mix(b, t), lerp(x, y, t))),
                        (Some((a, x)), None) => Some((a.mix(clear(a), t), x)),
                        (None, Some((b, y))) => Some((clear(b).mix(b, t), y)),
                        (None, None) => None,
                    };
                    let shape = Op::Fill {
                        rect: [rect[0], rect[1], rect[2].max(0.0), rect[3].max(0.0)],
                        radii: lerp4(first.clip.radii, second.clip.radii, t)
                            .map(|radius| radius.clamp(0.0, limit)),
                        fill: first.fill.mix(second.fill, t),
                        stroke,
                    };
                    group(IDENTITY, opacity, None, vec![shape], &mut ops);
                }
            }
            for pair in atom.clips.iter().rev() {
                let clip = match (pair.a, pair.b) {
                    (Some(a), Some(b)) => Some(Clip {
                        rect: lerp4(a.rect, b.rect, k),
                        radii: lerp4(a.radii, b.radii, t),
                    }),
                    (a, b) => match (a, b, &atom.body) {
                        (Some(a), None, Body::Vanish(_)) => Some(a),
                        (None, Some(b), Body::Appear { .. }) => Some(b),
                        _ => None,
                    },
                };
                if clip.is_some() {
                    let mut clipped = Vec::new();
                    group(IDENTITY, 1.0, clip, std::mem::take(&mut ops), &mut clipped);
                    ops = clipped;
                }
            }
            out.extend(ops);
        }
    }
}
