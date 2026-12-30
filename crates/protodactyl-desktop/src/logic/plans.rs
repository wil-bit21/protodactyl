use super::axis::{
    Anchor, Pin, anchor_of, anchor_value, js_round, limits_of, percent_of, pin_of, round_for,
    share_of, stretch_inset,
};
use super::drop::{
    DropAnchor, EDIT_THE_COMPONENT, instance_refusal, is_container, mode_of, refuse_target,
};
use super::geometry::{AXES, Axis, Box4, LayoutNode, Pt, pt};
use super::ids::{copy_id, ids_of_screen, next_free_id};
use super::states::{drop_field, overrides, state_tree};
use super::target::{
    CHANGED_BY_ANOTHER, Edit, EditTarget, FieldChange, LayoutRequest, NOT_AVAILABLE_HERE,
    NodeAction, Op, Outcome, View, plan_action, plan_changes, plan_of, refuse, set, unset,
};
use super::value::{at, children, find, id_of, num, number_at, parent_of, text_at, type_of};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const AUTO_LAYOUT_PLACES_THIS: &str =
    "Auto layout places this node. Hold Ctrl to move it freely, or drag it to reorder.";
pub const RENAME_IN_BASE: &str =
    "An id is the same in every state. Select the base screen to change it.";
const COPY_OFFSET: f64 = 8.0;
const HALF_PIXEL: f64 = 0.5;
const LAYOUT_STEP: f64 = 0.02;
const WIDE_OPEN: f64 = -10000.0;

type Pair = [f64; 2];

fn taken_ids(view: &dyn View, target: &EditTarget) -> BTreeSet<String> {
    view.screen(&target.screen)
        .map(ids_of_screen)
        .unwrap_or_default()
}

fn placed_at(node: &Value, axis: Axis) -> f64 {
    number_at(node, axis.position_key()).unwrap_or(0.0)
}

type Sizes = [Option<f64>; 2];
type Positions = [Option<f64>; 2];

fn size_changes(node: &Value, sizes: Sizes) -> Vec<FieldChange> {
    if sizes == [None, None] {
        return Vec::new();
    }
    if !at(node, "size").is_some_and(Value::is_object) {
        let mut size = Map::new();
        for (key, value) in ["w", "h"].into_iter().zip(sizes) {
            if let Some(value) = value {
                size.insert(key.into(), num(value));
            }
        }
        return vec![set("size", Value::Object(size))];
    }
    AXES.into_iter()
        .filter_map(|axis| Some(set(axis.size_key(), num(sizes[axis.index()]?))))
        .collect()
}

fn position_changes(node: &Value, values: Positions) -> Vec<FieldChange> {
    if values == [None, None] {
        return Vec::new();
    }
    if !at(node, "position").is_some_and(Value::is_object) {
        let [x, y] = values.map(|value| num(value.unwrap_or(0.0)));
        return vec![set("position", json!({"x": x, "y": y}))];
    }
    AXES.into_iter()
        .filter_map(|axis| Some(set(axis.position_key(), num(values[axis.index()]?))))
        .collect()
}

fn place_changes(node: &Value, x: f64, y: f64) -> Vec<FieldChange> {
    if !at(node, "position").is_some_and(Value::is_object) {
        return vec![set(
            "position",
            json!({"x": num(x), "y": num(y), "absolute": true}),
        )];
    }
    let mut changes = Vec::new();
    for (axis, value) in AXES.into_iter().zip([x, y]) {
        if number_at(node, axis.position_key()) != Some(value) {
            changes.push(set(axis.position_key(), num(value)));
        }
    }
    if at(node, "position.absolute") != Some(&Value::Bool(true)) {
        changes.push(set("position.absolute", true));
    }
    changes
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub from: Box4,
    pub to: Pt,
    pub parent: Pair,
    pub from_parent: Pair,
}

/// The size a moved layer had, and how much of it has to be written to keep it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Kept {
    own: Pair,
    left: Option<Pair>,
    room: Pair,
    write: [bool; 2],
    extra: f64,
    reflows: bool,
    closed: bool,
}

/// What the layout trials of one drag already found.
#[derive(Debug, Default)]
pub struct Memo {
    kept: RefCell<HashMap<String, Option<Kept>>>,
    rooms: RefCell<HashMap<String, Option<Pair>>>,
}

fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > HALF_PIXEL
}

fn holds_words(node: &Value) -> bool {
    matches!(type_of(node), "text" | "instance") || children(node).iter().any(holds_words)
}

fn holds_wrap(node: &Value) -> bool {
    text_at(node, "layout.mode") == Some("wrap") || children(node).iter().any(holds_wrap)
}

fn holds_lines(node: &Value) -> bool {
    holds_words(node) || holds_wrap(node)
}

fn size_to_write(node: &Value, axis: Axis, kept: &Kept) -> f64 {
    if axis == Axis::Y {
        return js_round(kept.own[1]).max(1.0);
    }
    let width = kept.own[0];
    if type_of(node) == "text" {
        return width.ceil().max(1.0) + kept.extra;
    }
    if holds_lines(node) && js_round(width) < width {
        return (width * 100.0 + 1.0).ceil() / 100.0 + kept.extra;
    }
    js_round(width).max(1.0) + kept.extra
}

fn follows_pointer(node: &Value, axis: Axis) -> bool {
    pin_of(node, axis) == Some(Pin::Fill)
}

fn is_hug(size: Option<&Value>) -> bool {
    size.is_none_or(|size| size.is_null() || size == "hug")
}

fn hugs_its_width(node: &Value) -> bool {
    is_hug(at(node, "size.w"))
        && anchor_of(node, Axis::X) != Anchor::Stretch
        && (holds_words(node) || !children(node).is_empty())
}

fn room_at(node: &Value, x: f64, span: f64) -> f64 {
    match anchor_of(node, Axis::X) {
        Anchor::Center => span,
        Anchor::Scale => span * (1.0 - x / 100.0),
        _ => span - x,
    }
}

fn hugs_anew(node: &Value, kept: &Kept, x: f64) -> bool {
    let room = room_at(node, x, kept.room[0]);
    if let Some(left) = kept.left
        && (room - room_at(node, placed_at(node, Axis::X), left[0])).abs() < LAYOUT_STEP
    {
        return false;
    }
    kept.write[0] || holds_wrap(node) || room < kept.own[0] - LAYOUT_STEP
}

fn moved_to(changes: &[FieldChange]) -> Option<f64> {
    changes.iter().find_map(|change| match change {
        FieldChange::Set { field, value, .. } if field == "position.x" => value.as_f64(),
        FieldChange::Set { field, value, .. } if field == "position" => number_at(value, "x"),
        _ => None,
    })
}

fn slide_changes(node: &Value, kept: &Kept, place: &Placement) -> Vec<FieldChange> {
    let mut moved = delta_changes(node, place);
    let x = moved_to(&moved).unwrap_or_else(|| placed_at(node, Axis::X));
    if !hugs_anew(node, kept, x) {
        return moved;
    }
    let width = size_to_write(node, Axis::X, kept);
    let w = if anchor_of(node, Axis::X) == Anchor::Scale {
        share_of(width, kept.room[0], true)
    } else {
        width
    };
    let h = kept.reflows.then(|| {
        if anchor_of(node, Axis::Y) == Anchor::Scale {
            share_of(kept.own[1], kept.room[1], false)
        } else {
            size_to_write(node, Axis::Y, kept)
        }
    });
    moved.extend(size_changes(node, [Some(w), h]));
    moved
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Landing {
    At(Pt),
    Open,
    Flow,
}

fn kept_changes(node: &Value, kept: &Kept, placed: bool, landing: Landing) -> Vec<FieldChange> {
    let open = landing == Landing::Open;
    let to = match landing {
        Landing::At(to) => Some(to),
        Landing::Open => Some(Pt::default()),
        Landing::Flow => None,
    };
    let hugging = to.is_some() && hugs_its_width(node);
    let mut positions: Positions = [None, None];
    let mut sizes: Sizes = [None, None];
    for axis in AXES {
        let anchor = anchor_of(node, axis);
        let at_index = axis.index();
        let span = kept.room[at_index];
        let size = size_to_write(node, axis, kept);
        let wordy = axis == Axis::X && holds_lines(node);
        let landed = to.map(|to| {
            round_for(
                anchor,
                anchor_value(anchor, to.on(axis), kept.own[at_index], span),
            )
        });
        let spot = if open && hugging && axis == Axis::X {
            Some(WIDE_OPEN)
        } else {
            landed
        };
        let slack = if wordy { LAYOUT_STEP } else { HALF_PIXEL };
        let reaches = spot.is_some_and(|spot| {
            follows_pointer(node, axis) && (span - spot - kept.own[at_index]).abs() <= slack
        });
        let reflowed = kept.reflows && positions[0].is_some_and(|x| hugs_anew(node, kept, x));
        let write = match spot {
            Some(spot) if hugging && !open && axis == Axis::X => hugs_anew(node, kept, spot),
            _ => (kept.write[at_index] || reflowed) && (open || !reaches),
        };
        let exact = if wordy { size } else { kept.own[at_index] };
        if placed && anchor == Anchor::Stretch {
            if write {
                positions[at_index] = Some(((span - exact) * 50.0).floor() / 100.0);
            } else if to.is_some() {
                positions[at_index] = Some(placed_at(node, axis));
            }
            continue;
        }
        if spot.is_some() {
            positions[at_index] = spot;
        }
        let next = if placed && anchor == Anchor::Scale {
            share_of(exact, span, wordy)
        } else {
            size
        };
        if write && number_at(node, axis.size_key()) != Some(next) {
            sizes[at_index] = Some(next);
        }
    }
    let mut changes = if to.is_some() {
        place_changes(
            node,
            positions[0].unwrap_or(0.0),
            positions[1].unwrap_or(0.0),
        )
    } else {
        position_changes(node, positions)
    };
    changes.extend(size_changes(node, sizes));
    changes
}

fn delta_changes(node: &Value, place: &Placement) -> Vec<FieldChange> {
    let mut values: Positions = [None, None];
    for axis in AXES {
        if pin_of(node, axis).is_some() {
            continue;
        }
        let anchor = anchor_of(node, axis);
        let index = axis.index();
        let size = place.from[index + 2];
        let delta = anchor_value(anchor, place.to.on(axis), size, place.parent[index])
            - anchor_value(anchor, place.from[index], size, place.from_parent[index]);
        let was = placed_at(node, axis);
        let next = round_for(anchor, was + delta);
        if next != was {
            values[index] = Some(next);
        }
    }
    position_changes(node, values)
}

pub fn is_placed(holder: &Value, node: &Value) -> bool {
    mode_of(holder) == "none" || at(node, "position.absolute") == Some(&Value::Bool(true))
}

#[derive(Debug, Default)]
pub struct MoveRequest<'a> {
    pub id: String,
    pub parent: String,
    pub anchor: Option<DropAnchor>,
    pub place: Option<Placement>,
    pub shown: Option<LayoutRequest>,
    pub memo: Option<&'a Memo>,
}

fn frame_too_small(id: &str) -> String {
    format!(
        "The frame \"{id}\" has no room for this layer, so it would disappear. Make the frame larger first."
    )
}

fn not_on_screen(id: &str) -> String {
    format!(
        "The size of \"{id}\" on screen could not be measured, so it was not moved. Check that it is shown, then try again."
    )
}

fn hidden_on_path(root: &Value, id: &str) -> Vec<String> {
    if find(root, id).is_none() {
        return Vec::new();
    }
    let mut hidden = Vec::new();
    if at(root, "visible") == Some(&Value::Bool(false)) {
        hidden.push(id_of(root).to_owned());
    }
    if id_of(root) != id {
        for child in children(root) {
            hidden.extend(hidden_on_path(child, id));
        }
    }
    hidden
}

fn size_in(layout: Option<&LayoutNode>, id: &str) -> Option<Pair> {
    let rect = layout?.find(id)?.rect;
    Some([rect[2], rect[3]])
}

fn hugs_along(root: &Value, holder: &Value, axis: Axis) -> bool {
    let mode = mode_of(holder);
    if mode == "grid" || (mode == "column") != (axis == Axis::Y) {
        return false;
    }
    if !is_hug(at(holder, axis.size_key())) {
        return false;
    }
    let Some(outer) = parent_of(root, id_of(holder)) else {
        return false;
    };
    if is_placed(outer, holder) {
        return anchor_of(holder, axis) != Anchor::Stretch;
    }
    let across = (mode_of(outer) == "column") == (axis == Axis::X);
    !(across && text_at(outer, "layout.align") == Some("stretch"))
}

fn takes_its_lines(node: &Value) -> bool {
    let height = at(node, "size.h");
    !height.is_some_and(|height| height.is_number() || height == "fill") && holds_lines(node)
}

struct Trial<'a> {
    view: &'a dyn View,
    shown: &'a LayoutRequest,
    root: &'a Value,
    node: &'a Value,
    request: &'a MoveRequest<'a>,
    placed: bool,
}

impl Trial<'_> {
    fn reveal(&self, id: &str) -> Vec<Op> {
        hidden_on_path(self.root, id)
            .into_iter()
            .map(|hidden| json!({"op": "node.set", "screen": self.shown.screen, "id": hidden, "set": {"visible": true}}))
            .collect()
    }

    /// Lays the move out for real until the layer keeps its size, writing one more size each time.
    fn run(&self, batch_for: &dyn Fn(&Kept) -> Vec<Op>) -> Option<Kept> {
        let request = self.request;
        let node = self.node;
        let shown_first = self.reveal(&request.id);
        let before = self.view.lay(self.shown, &shown_first)?;
        let own = size_in(Some(&before), &request.id)?;
        let from = parent_of(self.root, &request.id)?;
        let holder = find(self.root, &request.parent)?;
        let flows = !self.placed && !is_placed(from, node);
        let refills = AXES.map(|axis| {
            flows
                && text_at(node, axis.size_key()) == Some("fill")
                && !hugs_along(self.root, holder, axis)
        });
        let left = is_placed(from, node)
            .then(|| size_in(Some(&before), id_of(from)))
            .flatten();
        let pointed = |axis| request.place.is_some() && follows_pointer(node, axis);
        let mut kept = Kept {
            own,
            left,
            room: request.place.map_or(own, |place| place.parent),
            write: AXES.map(pointed),
            extra: 0.0,
            reflows: false,
            closed: false,
        };
        let ops = |kept: &Kept| {
            let mut ops = shown_first.clone();
            ops.extend(self.reveal(&request.parent));
            ops.extend(batch_for(kept));
            ops
        };
        let mut widened = false;
        let mut tree = self.view.lay(self.shown, &ops(&kept))?;
        loop {
            let arrived = size_in(Some(&tree), &request.id)?;
            let room = size_in(Some(&tree), &request.parent)?;
            kept.room = room;
            let write = kept.write;
            let free = |at: usize| {
                !write[at]
                    && (refills[at]
                        || (at == 1 && refills[0] && !write[0] && takes_its_lines(node)))
            };
            let lost = |at: usize| {
                own[at] > 0.0
                    && (arrived[at] <= 0.0 || (!free(at) && differs(arrived[at], own[at])))
            };
            if lost(0) && !write[0] {
                kept.write[0] = true;
            } else if lost(1)
                && write[0]
                && !widened
                && arrived[1] > own[1]
                && holds_words(node)
                && !write[1]
            {
                widened = true;
                kept.extra = 1.0;
            } else if lost(1) && !write[1] {
                kept.extra = 0.0;
                kept.write[1] = true;
            } else {
                kept.closed = AXES.into_iter().any(|axis| {
                    let at = axis.index();
                    let share = self.placed
                        && write[at]
                        && anchor_of(node, axis) == Anchor::Scale
                        && room[at] < 1.0;
                    own[at] > 0.0 && (arrived[at] <= 0.0 || (lost(at) && share))
                });
                if request.place.is_some()
                    && write == [false; 2]
                    && hugs_its_width(node)
                    && holds_wrap(node)
                {
                    let fixed = Kept {
                        write: [true, false],
                        ..kept
                    };
                    let laid = self.view.lay(self.shown, &ops(&fixed));
                    kept.reflows = size_in(laid.as_ref(), &request.id)
                        .is_some_and(|fixed| differs(fixed[1], own[1]));
                }
                return Some(kept);
            }
            tree = self.view.lay(self.shown, &ops(&kept))?;
        }
    }
}

fn expect_sizes(node: &Value, place: &Placement) -> Kept {
    let own = [place.from[2], place.from[3]];
    let write = AXES.map(|axis| {
        let index = axis.index();
        let anchor = anchor_of(node, axis);
        let current = at(node, axis.size_key());
        let span = place.parent[index];
        if anchor == Anchor::Stretch {
            return differs(span - 2.0 * placed_at(node, axis), own[index]);
        }
        if current.is_some_and(|size| size == "fill") {
            return follows_pointer(node, axis) || differs(span, own[index]);
        }
        anchor == Anchor::Scale
            && !is_hug(current)
            && current
                .and_then(Value::as_f64)
                .is_none_or(|share| differs(share * span / 100.0, own[index]))
    });
    Kept {
        own,
        left: None,
        room: place.parent,
        write,
        extra: 0.0,
        reflows: false,
        closed: false,
    }
}

fn needs_its_parent(node: &Value) -> bool {
    let has_content =
        matches!(type_of(node), "text" | "instance" | "icon") || !children(node).is_empty();
    AXES.into_iter().any(|axis| {
        let size = at(node, axis.size_key());
        size.is_some_and(|size| size == "fill")
            || (!size.is_some_and(Value::is_number) && !has_content)
    })
}

pub fn plan_move(view: &dyn View, target: &EditTarget, request: &MoveRequest) -> Outcome {
    let own = target.with_node(&request.id);
    let Some(root) = view.tree(target) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let found = (
        find(&root, &request.id),
        find(&root, &request.parent),
        parent_of(&root, &request.id),
    );
    let (Some(node), Some(holder), Some(from)) = found else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    if let Some(reason) = refuse_target(&root, &request.id, &request.parent) {
        return refuse(reason);
    }
    let reparent = id_of(from) != request.parent;
    let label = if reparent {
        format!("move {} into {}", request.id, request.parent)
    } else {
        format!("move {}", request.id)
    };
    let kids: Vec<&str> = children(holder)
        .iter()
        .map(id_of)
        .filter(|id| *id != request.id)
        .collect();
    let mut index = None;
    let mut moves = reparent;
    if let Some(anchor) = &request.anchor {
        if let DropAnchor::Before(before) = anchor {
            index = kids.iter().position(|kid| kid == before);
            if index.is_none() {
                return refuse(CHANGED_BY_ANOTHER);
            }
        }
        let current = children(from)
            .iter()
            .position(|child| id_of(child) == request.id);
        moves = reparent || Some(index.unwrap_or(kids.len())) != current;
    }
    let mut parts: Vec<Op> = Vec::new();
    if moves {
        let action = NodeAction::Move {
            parent: request.parent.clone(),
            index,
        };
        parts = plan_action(view, &own, action, &label)?.batch;
    }
    let place = request.place;
    let was_placed = is_placed(from, node);
    let will_be_placed = place.is_some() || is_placed(holder, node);
    let slides = !moves && was_placed == will_be_placed;
    let slide =
        |place: &Placement| plan_changes(view, &own, delta_changes(node, place), Some(&label));
    if slides {
        match place {
            None => {
                return Ok(Edit {
                    batch: parts,
                    label,
                });
            }
            Some(place) if request.shown.is_none() || !hugs_its_width(node) => {
                return slide(&place);
            }
            _ => {}
        }
    }
    let with_sizes = |kept: &Kept, landing: Landing| -> Outcome {
        let changes = kept_changes(node, kept, will_be_placed, landing);
        let mut batch = parts.clone();
        batch.extend(plan_changes(view, &own, changes, Some(&label))?.batch);
        Ok(Edit {
            batch,
            label: label.clone(),
        })
    };
    let landing = place.map_or(Landing::Flow, |place| Landing::At(place.to));
    let measured = request.shown.as_ref().and_then(|shown| {
        let spot = matches!(mode_of(holder), "grid" | "wrap").then_some(index);
        let key = format!(
            "{}|{}|{spot:?}|{}",
            request.id,
            request.parent,
            place.is_some()
        );
        if let Some(known) = request
            .memo
            .and_then(|memo| memo.kept.borrow().get(&key).copied())
        {
            return known;
        }
        let trying = if place.is_some() {
            Landing::Open
        } else {
            Landing::Flow
        };
        let trial = Trial {
            view,
            shown,
            root: &root,
            node,
            request,
            placed: will_be_placed,
        };
        let kept = trial.run(&|kept| {
            with_sizes(kept, trying).map_or_else(|_| parts.clone(), |edit| edit.batch)
        });
        if let Some(memo) = request.memo {
            memo.kept.borrow_mut().insert(key, kept);
        }
        kept
    });
    if let Some(place) = place.filter(|_| slides) {
        return match measured {
            Some(kept) => {
                plan_changes(view, &own, slide_changes(node, &kept, &place), Some(&label))
            }
            None => slide(&place),
        };
    }
    if let Some(kept) = measured {
        if kept.closed {
            return refuse(frame_too_small(&request.parent));
        }
        return with_sizes(&kept, landing);
    }
    if let Some(place) = place {
        return with_sizes(&expect_sizes(node, &place), landing);
    }
    let held = AXES
        .into_iter()
        .any(|axis| anchor_of(node, axis) != Anchor::Start);
    if request.shown.is_some() && (needs_its_parent(node) || (was_placed != will_be_placed && held))
    {
        return refuse(not_on_screen(&request.id));
    }
    Ok(Edit {
        batch: parts,
        label,
    })
}

/// A plan that adds a layer, with the id the layer will have.
pub type Created = (Edit, String);

pub struct NewNode {
    pub base: String,
    pub verb: &'static str,
    pub node: Value,
}

pub fn plan_add(
    view: &dyn View,
    target: &EditTarget,
    at: Option<Pt>,
    new: NewNode,
) -> Result<Created, super::target::Refused> {
    let holder = holder_of(view, target)?;
    let id = next_free_id(&taken_ids(view, target), &new.base);
    let mut node = new.node;
    node["id"] = json!(id);
    if type_of(&node) == "image" && node.get("src").is_none() {
        node["src"] = json!(format!("placeholder:{id}"));
    }
    if let Some(at) = at.filter(|_| mode_of(&holder) == "none") {
        node["position"] =
            json!({"x": num(js_round(at.x)), "y": num(js_round(at.y)), "absolute": true});
    }
    let action = NodeAction::Add {
        parent: target.node.clone(),
        node,
    };
    let edit = plan_action(view, target, action, &format!("{} {id}", new.verb))?;
    Ok((edit, id))
}

fn holder_of(view: &dyn View, target: &EditTarget) -> Result<Value, super::target::Refused> {
    let parent = &target.node;
    let root = view.tree(target);
    let Some(holder) = root.as_ref().and_then(|root| find(root, parent)) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    if type_of(holder) == "instance" {
        return refuse(instance_refusal(parent));
    }
    if !is_container(holder) {
        return refuse(format!("node \"{parent}\" cannot hold children"));
    }
    Ok(holder.clone())
}

pub fn drawn(kind: &str, w: f64, h: f64) -> NewNode {
    let fill = if kind == "frame" {
        "#FFFFFF"
    } else {
        "#D9D9D9"
    };
    NewNode {
        base: kind.into(),
        verb: "draw",
        node: json!({"type": kind, "size": {"w": num(js_round(w)), "h": num(js_round(h))}, "fill": fill}),
    }
}

pub fn text_node(text: &str) -> NewNode {
    NewNode {
        base: "text".into(),
        verb: "add",
        node: json!({"type": "text", "text": text}),
    }
}

pub fn instance_node(component: &str) -> NewNode {
    NewNode {
        base: component.into(),
        verb: "place",
        node: json!({"type": "instance", "component": component}),
    }
}

pub fn icon_node(name: &str) -> NewNode {
    NewNode {
        base: "icon".into(),
        verb: "add",
        node: json!({"type": "icon", "src": name, "size": {"w": 24, "h": 24}}),
    }
}

pub fn image_node() -> NewNode {
    NewNode {
        base: "image".into(),
        verb: "add",
        node: json!({"type": "image", "size": {"w": "fill", "h": 200}}),
    }
}

/// One of the photos that come with the app.
pub fn photo_node(src: &str) -> NewNode {
    NewNode {
        base: "image".into(),
        verb: "insert photo",
        node: json!({"type": "image", "src": src, "size": {"w": 160, "h": 120}, "radius": 12}),
    }
}

pub fn plan_snippet(
    view: &dyn View,
    target: &EditTarget,
    snippet: &str,
    params: &BTreeMap<String, Value>,
) -> Result<Created, super::target::Refused> {
    if !target.is_plain() {
        return refuse(NOT_AVAILABLE_HERE);
    }
    holder_of(view, target)?;
    let id = next_free_id(&taken_ids(view, target), snippet);
    let mut op = json!({"op": "snippet.insert", "screen": target.screen, "parent": target.node, "snippet": snippet, "id": id});
    if !params.is_empty() {
        op["params"] = json!(params);
    }
    let edit = Edit {
        batch: vec![op],
        label: format!("insert {id}"),
    };
    Ok((edit, id))
}

fn missing(id: &str) -> &'static str {
    if id.contains('.') {
        EDIT_THE_COMPONENT
    } else {
        CHANGED_BY_ANOTHER
    }
}

pub fn plan_delete(view: &dyn View, target: &EditTarget, cascade: bool) -> Outcome {
    let id = &target.node;
    let root = view.tree(target);
    let Some(root) = root.filter(|root| find(root, id).is_some()) else {
        return refuse(missing(id));
    };
    if id_of(&root) == id {
        return refuse("the root node cannot be removed");
    }
    plan_action(
        view,
        target,
        NodeAction::Remove { cascade },
        &format!("delete {id}"),
    )
}

fn beside_original(root: &Value, id: &str, parent_size: Option<Pair>) -> Vec<FieldChange> {
    let (Some(node), Some(parent)) = (find(root, id), parent_of(root, id)) else {
        return Vec::new();
    };
    if !is_placed(parent, node) {
        return Vec::new();
    }
    let places: Vec<Pair> = children(parent)
        .iter()
        .map(|child| AXES.map(|axis| placed_at(child, axis)))
        .collect();
    for step in 1..=places.len() {
        let offset = step as f64 * COPY_OFFSET;
        let changes = nudge_changes(node, offset, offset, parent_size);
        if changes.is_empty() {
            break;
        }
        let landed = AXES.map(|axis| {
            changes
                .iter()
                .find_map(|change| match change {
                    FieldChange::Set { field, value, .. } if field == axis.position_key() => {
                        value.as_f64()
                    }
                    FieldChange::Set { field, value, .. } if field == "position" => {
                        number_at(value, ["x", "y"][axis.index()])
                    }
                    _ => None,
                })
                .unwrap_or_else(|| placed_at(node, axis))
        });
        if !places.contains(&landed) {
            return changes;
        }
    }
    Vec::new()
}

pub fn plan_duplicate(
    view: &dyn View,
    target: &EditTarget,
    parent_size: Option<Pair>,
) -> Result<Created, super::target::Refused> {
    let id = &target.node;
    let root = view.tree(target);
    let Some(root) = root.filter(|root| find(root, id).is_some()) else {
        return refuse(missing(id));
    };
    if id_of(&root) == id {
        return refuse("the root node cannot be duplicated");
    }
    let new_id = copy_id(&taken_ids(view, target), id);
    let action = NodeAction::Duplicate {
        new_id: new_id.clone(),
    };
    let mut edit = plan_action(view, target, action, &format!("duplicate {id}"))?;
    let mut sets = Map::new();
    for change in beside_original(&root, id, parent_size) {
        if let FieldChange::Set { field, value, .. } = change {
            sets.insert(field, value);
        }
    }
    if !sets.is_empty() {
        edit.batch
            .push(json!({"op": "node.set", "screen": target.screen, "id": new_id, "set": sets}));
    }
    Ok((edit, new_id))
}

pub fn plan_rename(view: &dyn View, target: &EditTarget, name: &str) -> Outcome {
    plan_of(
        view,
        target,
        Some(&format!("rename {}", target.node)),
        |node| match (name.trim(), text_at(node, "name")) {
            ("", None) => Vec::new(),
            ("", Some(_)) => vec![unset("name")],
            (name, known) if known == Some(name) => Vec::new(),
            (name, _) => vec![set("name", name)],
        },
    )
}

pub fn plan_text(view: &dyn View, target: &EditTarget, text: &str) -> Outcome {
    plan_of(
        view,
        target,
        Some(&format!("edit text of {}", target.node)),
        |node| {
            if text_at(node, "text") == Some(text) {
                Vec::new()
            } else {
                vec![set("text", text)]
            }
        },
    )
}

pub fn plan_set_id(view: &dyn View, target: &EditTarget, id: &str) -> Outcome {
    if target.state.is_some() {
        return refuse(RENAME_IN_BASE);
    }
    let changes = if id == target.node {
        Vec::new()
    } else {
        vec![set("id", id)]
    };
    plan_changes(
        view,
        target,
        changes,
        Some(&format!("change id of {}", target.node)),
    )
}

fn hidden_below_state(view: &dyn View, target: &EditTarget) -> bool {
    let Some(state) = target
        .state
        .as_deref()
        .filter(|_| target.component.is_none())
    else {
        return false;
    };
    let Some(file) = view.screen(&target.screen) else {
        return false;
    };
    let base = view.base_node(&target.screen, &target.node);
    let next = drop_field(
        overrides(file, state).unwrap_or_default(),
        &target.node,
        "visible",
        base,
    )
    .next;
    let mut without = file.clone();
    without["states"] = json!({state: {"overrides": next}});
    state_tree(&without, state).is_some_and(|tree| {
        find(&tree, &target.node).and_then(|node| at(node, "visible")) == Some(&Value::Bool(false))
    })
}

pub fn plan_visible(view: &dyn View, target: &EditTarget, visible: bool) -> Outcome {
    let verb = if visible { "show" } else { "hide" };
    plan_of(
        view,
        target,
        Some(&format!("{verb} {}", target.node)),
        |node| {
            let current = at(node, "visible");
            match (visible, current) {
                (false, Some(Value::Bool(false))) | (true, None) => Vec::new(),
                (false, _) => vec![set("visible", false)],
                (true, Some(Value::Bool(false))) if hidden_below_state(view, target) => {
                    vec![set("visible", true)]
                }
                _ => vec![unset("visible")],
            }
        },
    )
}

#[derive(Debug)]
pub struct ResizeRequest<'a> {
    pub from: Box4,
    pub to: Box4,
    pub parent: Pair,
    pub shown: Option<LayoutRequest>,
    pub memo: Option<&'a Memo>,
}

fn resize_changes(
    node: &Value,
    from: &Box4,
    to: &Box4,
    parent: Pair,
    free: bool,
) -> Vec<FieldChange> {
    let mut sizes: Sizes = [None, None];
    let mut positions: Positions = [None, None];
    let limits = limits_of(node);
    for axis in AXES {
        let index = axis.index();
        let anchor = if free {
            anchor_of(node, axis)
        } else {
            Anchor::Start
        };
        let grown = to[index + 2] - from[index + 2];
        let was = placed_at(node, axis);
        if anchor == Anchor::Stretch {
            if grown != 0.0 {
                let next = stretch_inset(axis, was, grown, parent[index], &limits);
                positions[index] = (next != was).then_some(next);
            }
            continue;
        }
        let mut trimmed = 0.0;
        if grown != 0.0 {
            let current = number_at(node, axis.size_key());
            let stored = current.map(|current| {
                if anchor == Anchor::Scale {
                    current * parent[index] / 100.0
                } else {
                    current
                }
            });
            let before = stored.map_or(from[index + 2], |stored| limits.fit(axis, stored));
            let value = limits.fit(axis, before + grown);
            trimmed = grown - (value - before);
            let next = if anchor == Anchor::Scale {
                share_of(value, parent[index], false)
            } else {
                js_round(value)
            };
            sizes[index] = (Some(next) != current).then_some(next);
        }
        if free {
            let start = if to[index] == from[index] {
                to[index]
            } else {
                to[index] + trimmed
            };
            let delta = anchor_value(anchor, start, to[index + 2] - trimmed, parent[index])
                - anchor_value(anchor, from[index], from[index + 2], parent[index]);
            let next = round_for(anchor, was + delta);
            positions[index] = (next != was).then_some(next);
        }
    }
    let mut changes = size_changes(node, sizes);
    if positions != [None, None] && !at(node, "position").is_some_and(Value::is_object) {
        let [x, y] = positions.map(|value| num(value.unwrap_or(0.0)));
        changes.push(set("position", json!({"x": x, "y": y, "absolute": true})));
    } else {
        changes.extend(position_changes(node, positions));
    }
    changes
}

pub fn plan_resize(view: &dyn View, target: &EditTarget, request: &ResizeRequest) -> Outcome {
    let label = format!("resize {}", target.node);
    let Some(root) = view.tree(target) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let Some(node) = find(&root, &target.node) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let parent = parent_of(&root, &target.node);
    let free = parent.is_some_and(|parent| is_placed(parent, node));
    let mut room = request.parent;
    let by_frame = |axis: Axis| matches!(anchor_of(node, axis), Anchor::Stretch | Anchor::Scale);
    if let (true, Some(parent), Some(shown)) = (free, parent, &request.shown)
        && AXES.into_iter().any(by_frame)
    {
        let id = id_of(parent);
        let known = request
            .memo
            .and_then(|memo| memo.rooms.borrow().get(id).copied());
        let measured = known.unwrap_or_else(|| size_in(view.lay(shown, &[]).as_ref(), id));
        if let Some(memo) = request.memo {
            memo.rooms.borrow_mut().insert(id.to_owned(), measured);
        }
        if let Some(measured) = measured {
            room = measured;
            let closed = AXES.into_iter().any(|axis| {
                let index = axis.index();
                by_frame(axis)
                    && request.to[index + 2] != request.from[index + 2]
                    && room[index] < 1.0
            });
            if closed {
                return refuse(frame_too_small(id));
            }
        }
    }
    let changes = resize_changes(node, &request.from, &request.to, room, free);
    plan_changes(view, target, changes, Some(&label))
}

fn nudge_changes(node: &Value, dx: f64, dy: f64, parent: Option<Pair>) -> Vec<FieldChange> {
    let mut values: Positions = [None, None];
    for (axis, step) in AXES.into_iter().zip([dx, dy]) {
        if step == 0.0 || pin_of(node, axis).is_some() {
            continue;
        }
        let anchor = anchor_of(node, axis);
        let index = axis.index();
        let moved = match anchor {
            Anchor::End => -step,
            Anchor::Scale => percent_of(step, parent.map_or(100.0, |parent| parent[index])),
            _ => step,
        };
        values[index] = Some(round_for(anchor, placed_at(node, axis) + moved));
    }
    position_changes(node, values)
}

pub struct Seen {
    pub rect: Box4,
    pub parent: Pair,
    pub shown: LayoutRequest,
}

pub fn plan_nudge(
    view: &dyn View,
    target: &EditTarget,
    dx: f64,
    dy: f64,
    seen: Option<Seen>,
) -> Outcome {
    let label = format!("nudge {}", target.node);
    let Some(root) = view.tree(target) else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    let (Some(node), Some(parent)) = (find(&root, &target.node), parent_of(&root, &target.node))
    else {
        return refuse(CHANGED_BY_ANOTHER);
    };
    if !is_placed(parent, node) {
        return refuse(AUTO_LAYOUT_PLACES_THIS);
    }
    let size = seen.as_ref().map(|seen| seen.parent);
    if let Some(seen) = seen.filter(|_| dx != 0.0 && hugs_its_width(node)) {
        let request = MoveRequest {
            id: target.node.clone(),
            parent: id_of(parent).into(),
            place: Some(Placement {
                from: seen.rect,
                to: pt(seen.rect[0] + dx, seen.rect[1] + dy),
                parent: seen.parent,
                from_parent: seen.parent,
            }),
            shown: Some(seen.shown),
            ..MoveRequest::default()
        };
        return plan_move(view, target, &request).map(|edit| Edit { label, ..edit });
    }
    plan_changes(
        view,
        target,
        nudge_changes(node, dx, dy, size),
        Some(&label),
    )
}

/// The instance a dotted id belongs to, and the path to the layer inside its component.
pub fn instance_child<'a>(root: &'a Value, id: &'a str) -> Option<(&'a Value, Vec<&'a str>)> {
    id.match_indices('.').find_map(|(at, _)| {
        let owner = find(root, &id[..at]).filter(|owner| type_of(owner) == "instance")?;
        Some((owner, id[at + 1..].split('.').collect()))
    })
}

pub struct BoundText {
    pub owner: String,
    pub prop: String,
    pub child: String,
}

/// The prop that supplies a text inside an instance, when one does.
pub fn bound_prop(view: &dyn View, root: &Value, id: &str) -> Option<BoundText> {
    let (owner, path) = instance_child(root, id)?;
    let component = view.file(&component_of(owner)?)?;
    let mut node = component.get("base")?;
    for segment in &path {
        node = children(node)
            .iter()
            .find(|child| id_of(child) == *segment)?;
    }
    let prop = text_at(node, "text")
        .filter(|_| type_of(node) == "text")?
        .strip_prefix("{props.")?
        .strip_suffix('}')?;
    Some(BoundText {
        owner: id_of(owner).into(),
        prop: prop.into(),
        child: path.last()?.to_string(),
    })
}

fn component_of(owner: &Value) -> Option<String> {
    text_at(owner, "component").map(super::target::component_path)
}

pub fn plan_prop_text(view: &dyn View, target: &EditTarget, text: &str) -> Outcome {
    let root = view.tree(target).unwrap_or_default();
    let Some(bound) = bound_prop(view, &root, &target.node) else {
        return refuse(EDIT_THE_COMPONENT);
    };
    plan_changes(
        view,
        &target.with_node(&bound.owner),
        vec![set(&format!("props.{}", bound.prop), text)],
        Some(&format!("edit {} of {}", bound.child, bound.owner)),
    )
}

/// Points an instance at another component, dropping the values the new one does not take.
pub fn plan_swap(view: &dyn View, target: &EditTarget, id: &str) -> Outcome {
    let path = super::target::component_path(id);
    let Some(next) = view.file(&path) else {
        return refuse(format!(
            "The component \"{id}\" is no longer in this project."
        ));
    };
    plan_of(view, target, None, |node| {
        if text_at(node, "component") == Some(id) {
            return Vec::new();
        }
        let mut changes = vec![set("component", id)];
        let entries = |key: &str| {
            node.get(key)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        };
        for (axis, value) in entries("variant") {
            let offered = at(next, "variants")
                .and_then(|variants| variants.get(&axis)?.as_array())
                .is_some_and(|options| options.contains(&value));
            if !offered {
                changes.push(super::target::remove(&format!("variant.{axis}")));
            }
        }
        for (name, value) in entries("props") {
            let declared = next.get("props").and_then(|props| props.get(&name));
            let fits = declared.is_some_and(|declared| match text_at(declared, "type") {
                Some("boolean") => value.is_boolean(),
                Some("number") => value.is_number(),
                _ => value.is_string(),
            });
            if !fits {
                changes.push(super::target::remove(&format!("props.{name}")));
            }
        }
        changes
    })
}

#[cfg(test)]
mod tests {
    use super::super::target::Refused;
    use super::super::target::testing::Files;
    use super::*;

    fn free_frame() -> Files {
        Files::screen(
            json!({"id": "root", "type": "frame", "layout": {"mode": "none"}, "children": [
                {"id": "a", "type": "rect", "size": {"w": 40, "h": 40}, "position": {"x": 10, "y": 10}},
                {"id": "b", "type": "rect", "size": {"w": 40, "h": 40}, "position": {"x": 5, "y": 5},
                 "constraints": {"h": "right", "v": "bottom"}},
                {"id": "list", "type": "frame", "layout": {"mode": "column"}, "children": [
                    {"id": "one", "type": "rect", "size": {"w": 10, "h": 10}},
                    {"id": "two", "type": "rect", "size": {"w": 10, "h": 10}}
                ]}
            ]}),
        )
    }

    fn target(node: &str) -> EditTarget {
        EditTarget::on("home", node, None)
    }

    fn sets(edit: &Edit) -> &Value {
        &edit.batch.last().unwrap()["set"]
    }

    #[test]
    fn a_free_move_writes_the_new_position() {
        let place = Placement {
            from: [10.0, 10.0, 40.0, 40.0],
            to: pt(30.4, 10.0),
            parent: [200.0, 200.0],
            from_parent: [200.0, 200.0],
        };
        let request = MoveRequest {
            id: "a".into(),
            parent: "root".into(),
            place: Some(place),
            ..MoveRequest::default()
        };
        let edit = plan_move(&free_frame(), &target("a"), &request).unwrap();
        assert_eq!(edit.label, "move a");
        assert_eq!(sets(&edit), &json!({"position.x": 30}));
    }

    #[test]
    fn a_move_counts_from_the_anchored_edges() {
        let edit = plan_nudge(&free_frame(), &target("b"), 1.0, 8.0, None).unwrap();
        assert_eq!(sets(&edit), &json!({"position.x": 4, "position.y": -3}));
    }

    #[test]
    fn a_reorder_only_moves_when_the_place_changes() {
        let move_before = |anchor| {
            let request = MoveRequest {
                id: "one".into(),
                parent: "list".into(),
                anchor: Some(anchor),
                ..MoveRequest::default()
            };
            plan_move(&free_frame(), &target("one"), &request).unwrap()
        };
        assert!(
            move_before(DropAnchor::Before("two".into()))
                .batch
                .is_empty()
        );
        assert_eq!(
            move_before(DropAnchor::End).batch,
            [json!({"op": "node.mv", "screen": "home", "id": "one", "parent": "list"})]
        );
    }

    #[test]
    fn auto_layout_children_do_not_nudge() {
        assert_eq!(
            plan_nudge(&free_frame(), &target("one"), 1.0, 0.0, None),
            Err(Refused(AUTO_LAYOUT_PLACES_THIS.into()))
        );
    }

    #[test]
    fn a_resize_from_the_left_moves_the_layer_too() {
        let request = ResizeRequest {
            from: [10.0, 10.0, 40.0, 40.0],
            to: [0.0, 10.0, 50.0, 40.0],
            parent: [200.0, 200.0],
            shown: None,
            memo: None,
        };
        let edit = plan_resize(&free_frame(), &target("a"), &request).unwrap();
        assert_eq!(sets(&edit), &json!({"size.w": 50, "position.x": 0}));
    }

    #[test]
    fn drawing_takes_the_next_free_id_and_a_place() {
        let new = drawn("rect", 20.2, 30.0);
        let (edit, id) = plan_add(&free_frame(), &target("root"), Some(pt(3.6, 4.0)), new).unwrap();
        assert_eq!(id, "rect-1");
        assert_eq!(edit.label, "draw rect-1");
        assert_eq!(
            edit.batch[0]["node"],
            json!({"id": "rect-1", "type": "rect", "size": {"w": 20, "h": 30}, "fill": "#D9D9D9",
                "position": {"x": 4, "y": 4, "absolute": true}})
        );
        let (edit, _) = plan_add(
            &free_frame(),
            &target("list"),
            Some(pt(3.0, 4.0)),
            text_node("Hi"),
        )
        .unwrap();
        assert!(edit.batch[0]["node"].get("position").is_none());
        assert!(plan_add(&free_frame(), &target("a"), None, text_node("Hi")).is_err());
    }

    #[test]
    fn a_duplicate_lands_beside_the_original() {
        let (edit, id) = plan_duplicate(&free_frame(), &target("a"), None).unwrap();
        assert_eq!(id, "a-copy");
        assert_eq!(sets(&edit), &json!({"position.x": 18, "position.y": 18}));
        assert!(plan_duplicate(&free_frame(), &target("root"), None).is_err());
    }

    #[test]
    fn showing_a_layer_the_base_hides_writes_an_override() {
        let files = Files::default().with(
            "screens/home.json",
            json!({
                "root": {"id": "root", "children": [{"id": "a", "type": "rect", "visible": false}]},
                "states": {"full": {"overrides": []}}
            }),
        );
        let state = EditTarget::on("home", "a", Some("full"));
        let edit = plan_visible(&files, &state, true).unwrap();
        assert_eq!(edit.batch[0]["override"]["set"], json!({"visible": true}));
        let edit = plan_visible(&files, &target("a"), true).unwrap();
        assert_eq!(edit.batch[0]["keys"], json!(["visible"]));
    }

    #[test]
    fn text_in_an_instance_edits_the_prop_behind_it() {
        let files = Files::screen(json!({"id": "root", "type": "frame", "children": [
            {"id": "buy", "type": "instance", "component": "button"}
        ]}))
        .with(
            "components/button.json",
            json!({"id": "button", "base": {"id": "button", "type": "frame", "children": [
                {"id": "label", "type": "text", "text": "{props.label}"},
                {"id": "fixed", "type": "text", "text": "Go"}
            ]}}),
        );
        let edit = plan_prop_text(&files, &target("buy.label"), "Buy now").unwrap();
        assert_eq!(edit.label, "edit label of buy");
        assert_eq!(sets(&edit), &json!({"props.label": "Buy now"}));
        assert!(plan_prop_text(&files, &target("buy.fixed"), "x").is_err());
    }

    #[test]
    fn swapping_a_component_drops_what_the_new_one_lacks() {
        let files = Files::screen(json!({"id": "buy", "type": "instance", "component": "button",
            "variant": {"size": "lg", "tone": "loud"}, "props": {"label": "Buy", "count": 2}}))
        .with(
            "components/chip.json",
            json!({"variants": {"size": ["sm", "lg"]}, "props": {"label": {"type": "string"}, "count": {"type": "boolean"}}}),
        );
        let edit = plan_swap(&files, &target("buy"), "chip").unwrap();
        assert_eq!(edit.batch[0]["set"], json!({"component": "chip"}));
        assert_eq!(
            edit.batch[1]["keys"],
            json!(["variant.tone", "props.count"])
        );
    }
}
