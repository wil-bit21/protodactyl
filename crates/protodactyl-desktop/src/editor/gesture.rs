use super::{Editor, Overlay, Tool, Typing};
use crate::logic::axis::{Limits, Pin, clamp_resize, limits_of, pin_note, pin_of};
use crate::logic::drop::{DropInput, DropResult, EDIT_THE_COMPONENT, container_at, drop_target};
use crate::logic::geometry::{
    AXES, Axis, Box4, Handle, LayoutNode, LayoutResult, Pt, between, pt, resize_box,
};
use crate::logic::plans::{
    Memo, MoveRequest, Placement, ResizeRequest, drawn, instance_node, is_placed, plan_move,
    plan_resize,
};
use crate::logic::snap::snap_move;
use crate::logic::target::{Action, Edit, EditTarget, LayoutRequest, NOT_AVAILABLE_HERE, Refused};
use crate::logic::value::{at, find, parent_of, type_of};
use serde_json::Value;
use std::rc::Rc;

pub const DRAG_THRESHOLD: f64 = 3.0;

/// One pointer position: on the window, for telling clicks from drags, and in the drawing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pointer {
    pub client: Pt,
    pub point: Pt,
    pub zoom: f64,
    pub shift: bool,
    /// Ctrl, or Cmd on a Mac: places freely instead of reordering.
    pub free: bool,
}

pub(crate) enum Gesture {
    Move(Box<Moving>),
    Resize(Box<Resizing>),
    Draw(Box<Drawing>),
}

pub(crate) struct Moving {
    id: String,
    layout: Rc<LayoutResult>,
    raw: Value,
    target: EditTarget,
    shown: LayoutRequest,
    memo: Memo,
    start: Pt,
    grab: Pt,
    size: [f64; 2],
    from: Box4,
    from_parent: [f64; 2],
    moved: bool,
    noted: Option<&'static str>,
    result: Option<DropResult>,
    free: Option<Pt>,
}

pub(crate) struct Resizing {
    handle: Handle,
    rect: Box4,
    parent: [f64; 2],
    limits: Limits,
    target: EditTarget,
    shown: LayoutRequest,
    memo: Memo,
    start: Pt,
    latest: Option<Result<Edit, Refused>>,
}

pub(crate) struct Drawing {
    tool: Tool,
    parent: String,
    holder: LayoutNode,
    start: Pt,
    client: Pt,
    moved: bool,
}

const DEFAULT_FRAME: f64 = 200.0;
const DEFAULT_SHAPE: f64 = 100.0;

pub(super) fn stuck_axis(node: &Value, fills: bool, x: bool, y: bool) -> Option<(Axis, Pin)> {
    AXES.into_iter()
        .zip([x, y])
        .filter(|(_, moved)| *moved)
        .find_map(|(axis, _)| {
            let pin = pin_of(node, axis)?;
            (pin == Pin::Stretch || fills).then_some((axis, pin))
        })
}

fn owner_of(raw: &Value, id: &str) -> Option<String> {
    id.match_indices('.')
        .map(|(at, _)| &id[..at])
        .find(|owner| find(raw, owner).is_some_and(|node| type_of(node) == "instance"))
        .map(str::to_owned)
}

impl Moving {
    fn placement(&self, parent: &Box4, at: Pt) -> Placement {
        Placement {
            from: self.from,
            to: self.free.unwrap_or(at),
            parent: [parent[2], parent[3]],
            from_parent: self.from_parent,
        }
    }

    fn request(&self, parent: &str, place: Placement) -> MoveRequest<'_> {
        MoveRequest {
            id: self.id.clone(),
            parent: parent.into(),
            anchor: None,
            place: Some(place),
            shown: Some(self.shown.clone()),
            memo: Some(&self.memo),
        }
    }
}

impl Editor {
    pub fn is_dragging(&self) -> bool {
        match &self.gesture {
            Some(Gesture::Move(moving)) => moving.moved,
            Some(Gesture::Draw(drawing)) => drawing.moved,
            Some(Gesture::Resize(_)) => true,
            None => false,
        }
    }

    pub fn has_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    /// Ends whatever the pointer is doing without writing it.
    pub fn cancel(&mut self) {
        self.gesture = None;
        self.typing = None;
        self.overlay = Overlay::default();
        self.store.cancel_preview();
    }

    pub fn press(&mut self, pointer: Pointer) {
        self.cancel();
        let Some(layout) = self.root() else { return };
        if self.component.is_some() || self.tool == Tool::Select {
            return self.press_to_select(layout, pointer);
        }
        let Some(raw) = self.tree() else { return };
        if self.tool == Tool::Component && self.pending_component.is_none() {
            return;
        }
        let Some(holder) = container_at(&raw, &layout.root, pointer.point) else {
            return;
        };
        self.alert = None;
        self.gesture = Some(Gesture::Draw(Box::new(Drawing {
            tool: self.tool,
            parent: holder.id.clone(),
            holder: holder.clone(),
            start: pointer.point,
            client: pointer.client,
            moved: false,
        })));
    }

    fn press_to_select(&mut self, layout: Rc<LayoutResult>, pointer: Pointer) {
        let hit = layout.root.hit(pointer.point);
        self.select(hit.map(|hit| hit.id.as_str()));
        let Some(hit) = hit.filter(|hit| hit.id != layout.root.id) else {
            return;
        };
        if self.component.is_some() {
            return;
        }
        let (Some(raw), Some(shown)) = (self.tree(), self.request()) else {
            return;
        };
        let owner = owner_of(&raw, &hit.id);
        let grabbed = owner
            .and_then(|owner| layout.root.find(&owner))
            .unwrap_or(hit);
        let parent = layout.root.parent_of(&grabbed.id).unwrap_or(&layout.root);
        let Some(target) = self.target(&grabbed.id) else {
            return;
        };
        self.gesture = Some(Gesture::Move(Box::new(Moving {
            id: grabbed.id.clone(),
            target,
            shown,
            memo: Memo::default(),
            start: pointer.client,
            grab: pt(
                pointer.point.x - grabbed.rect[0],
                pointer.point.y - grabbed.rect[1],
            ),
            size: [grabbed.rect[2], grabbed.rect[3]],
            from: parent.relative(grabbed.rect),
            from_parent: [parent.rect[2], parent.rect[3]],
            moved: false,
            noted: None,
            result: None,
            free: None,
            raw,
            layout: layout.clone(),
        })));
    }

    pub fn press_handle(&mut self, handle: Handle, point: Pt) {
        self.cancel();
        let (Some(layout), Some(id), Some(raw)) = (self.root(), self.node.clone(), self.tree())
        else {
            return;
        };
        let (Some(node), Some(own)) = (layout.root.find(&id), find(&raw, &id)) else {
            return;
        };
        let holder = layout.root.parent_of(&id).unwrap_or(&layout.root);
        let (Some(target), Some(shown)) = (self.target(&id), self.request()) else {
            return;
        };
        self.alert = None;
        self.gesture = Some(Gesture::Resize(Box::new(Resizing {
            handle,
            rect: node.rect,
            parent: [holder.rect[2], holder.rect[3]],
            limits: limits_of(own),
            target,
            shown,
            memo: Memo::default(),
            start: point,
            latest: None,
        })));
    }

    /// Follows the pointer; true when something on the canvas changed.
    pub fn drag(&mut self, pointer: Pointer) -> bool {
        match self.gesture.take() {
            Some(Gesture::Move(moving)) => self.drag_layer(moving, pointer),
            Some(Gesture::Resize(resizing)) => {
                self.drag_edge(resizing, pointer);
                true
            }
            Some(Gesture::Draw(mut drawing)) => {
                drawing.moved |= drawing.client.distance(pointer.client) >= DRAG_THRESHOLD;
                let shown = drawing.moved && drawing.tool.draws().is_some();
                if shown {
                    self.overlay = Overlay {
                        container: Some(drawing.holder.rect),
                        drawn: Some(between(drawing.start, pointer.point)),
                        ..Overlay::default()
                    };
                }
                self.gesture = Some(Gesture::Draw(drawing));
                shown
            }
            None => false,
        }
    }

    fn drag_layer(&mut self, mut moving: Box<Moving>, pointer: Pointer) -> bool {
        if !moving.moved {
            if moving.start.distance(pointer.client) < DRAG_THRESHOLD {
                self.gesture = Some(Gesture::Move(moving));
                return false;
            }
            moving.moved = true;
            self.alert = None;
            if self.node.as_deref() != Some(&moving.id) {
                self.select(Some(&moving.id.clone()));
            }
            if moving.id.contains('.') {
                let reason = format!("This node is inside an instance: {EDIT_THE_COMPONENT}");
                self.refuse_at(&reason, &moving.id);
                return true;
            }
            if !moving.target.allows(Action::Move) {
                self.refuse(NOT_AVAILABLE_HERE, None);
                return true;
            }
        }
        let node = find(&moving.raw, &moving.id);
        let absolute =
            node.and_then(|node| at(node, "position.absolute")) == Some(&Value::Bool(true));
        let result = drop_target(&DropInput {
            raw: &moving.raw,
            layout: &moving.layout.root,
            dragged: &moving.id,
            point: pointer.point,
            grab: moving.grab,
            free: pointer.free || absolute,
        });
        moving.free = None;
        self.overlay = Overlay::default();
        match &result {
            DropResult::Reorder {
                line, container, ..
            } => {
                self.store.cancel_preview();
                self.overlay.line = *line;
                self.overlay.container = Some(*container);
            }
            DropResult::Refused { .. } => self.store.cancel_preview(),
            DropResult::Free {
                parent,
                at,
                container,
            } => {
                if let (None, Some(node)) = (moving.noted, node) {
                    let stays = parent_of(&moving.raw, &moving.id).is_some_and(|holder| {
                        crate::logic::value::id_of(holder) == parent && is_placed(holder, node)
                    });
                    let went = |a: f64, b: f64| (a - b).abs() >= DRAG_THRESHOLD;
                    let stuck = stuck_axis(
                        node,
                        stays,
                        went(pointer.client.x, moving.start.x),
                        went(pointer.client.y, moving.start.y),
                    );
                    if let Some((axis, pin)) = stuck {
                        moving.noted = Some(pin_note(axis, pin));
                        self.note(pin_note(axis, pin));
                    }
                }
                let holder = moving.layout.root.find(parent);
                let siblings: Vec<Box4> = holder
                    .into_iter()
                    .flat_map(|holder| &holder.children)
                    .filter(|child| child.id != moving.id)
                    .map(|child| child.rect)
                    .collect();
                let rect = [
                    pointer.point.x - moving.grab.x,
                    pointer.point.y - moving.grab.y,
                    moving.size[0],
                    moving.size[1],
                ];
                let snapped = snap_move(&rect, container, &siblings, pointer.zoom);
                moving.free = Some(pt(at.x + snapped.dx, at.y + snapped.dy));
                self.overlay.guides = snapped.guides;
                self.overlay.container = Some(*container);
                let place = moving.placement(container, *at);
                let plan = plan_move(&self.store, &moving.target, &moving.request(parent, place));
                self.try_out(plan);
            }
        }
        moving.result = Some(result);
        self.gesture = Some(Gesture::Move(moving));
        true
    }

    fn drag_edge(&mut self, mut resizing: Box<Resizing>, pointer: Pointer) {
        let grown = resize_box(
            resizing.handle,
            &resizing.rect,
            pointer.point.x - resizing.start.x,
            pointer.point.y - resizing.start.y,
            pointer.shift,
        );
        let to = clamp_resize(resizing.handle, &resizing.rect, &grown, &resizing.limits);
        let request = ResizeRequest {
            from: resizing.rect,
            to,
            parent: resizing.parent,
            shown: Some(resizing.shown.clone()),
            memo: Some(&resizing.memo),
        };
        let plan = plan_resize(&self.store, &resizing.target, &request);
        self.try_out(plan.clone());
        resizing.latest = Some(plan);
        self.gesture = Some(Gesture::Resize(resizing));
    }

    pub fn release(&mut self, pointer: Pointer) {
        let gesture = self.gesture.take();
        self.overlay = Overlay::default();
        match gesture {
            Some(Gesture::Move(moving)) if moving.moved => self.drop_layer(&moving),
            Some(Gesture::Resize(resizing)) => match resizing.latest {
                Some(Ok(edit)) if !edit.batch.is_empty() => {
                    self.apply(|_| Ok(edit.clone()));
                }
                Some(Err(Refused(reason))) => {
                    self.store.cancel_preview();
                    self.refuse(reason, None);
                }
                _ => self.store.cancel_preview(),
            },
            Some(Gesture::Draw(drawing)) => self.finish_drawing(*drawing, pointer.point),
            _ => {}
        }
    }

    fn drop_layer(&mut self, moving: &Moving) {
        match &moving.result {
            Some(DropResult::Refused { reason, node }) => {
                self.store.cancel_preview();
                self.refuse_at(reason, node.as_deref().unwrap_or(&moving.id));
            }
            Some(DropResult::Reorder { parent, anchor, .. }) => {
                self.reorder(&moving.id, &moving.target, parent.clone(), anchor.clone());
            }
            Some(DropResult::Free {
                parent,
                at,
                container,
            }) => {
                let place = moving.placement(container, *at);
                let request = moving.request(parent, place);
                match plan_move(&self.store, &moving.target, &request) {
                    Ok(edit) if edit.batch.is_empty() => {}
                    Ok(edit) => {
                        let done = self.apply(|_| Ok(edit.clone()));
                        if let Some(note) = moving.noted.filter(|_| done) {
                            self.note(note);
                        }
                    }
                    Err(Refused(reason)) => self.refuse(reason, None),
                }
            }
            None => {}
        }
    }

    fn finish_drawing(&mut self, drawing: Drawing, end: Pt) {
        let Some(target) = self.target(&drawing.parent) else {
            return;
        };
        let place = |point: Pt| {
            let at = drawing.holder.relative([point.x, point.y, 0.0, 0.0]);
            pt(at[0], at[1])
        };
        match drawing.tool {
            Tool::Text => {
                self.typing = Some(Typing::New {
                    parent: drawing.parent,
                    at: place(drawing.start),
                    point: drawing.start,
                });
            }
            Tool::Component => {
                if let Some(component) = self.pending_component.clone() {
                    self.add(&target, Some(place(drawing.start)), || {
                        instance_node(&component)
                    });
                }
            }
            tool => {
                let Some(kind) = tool.draws() else { return };
                let rect = if drawing.moved {
                    between(drawing.start, end)
                } else {
                    let side = if kind == "frame" {
                        DEFAULT_FRAME
                    } else {
                        DEFAULT_SHAPE
                    };
                    [drawing.start.x, drawing.start.y, side, side]
                };
                let at = place(pt(rect[0], rect[1]));
                self.add(&target, Some(at), || {
                    drawn(kind, rect[2].max(1.0), rect[3].max(1.0))
                });
            }
        }
    }
}
