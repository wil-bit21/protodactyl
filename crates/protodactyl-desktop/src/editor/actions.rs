use super::{Editor, Look, Place, Remedy, Tool, Typing};
use crate::logic::axis::pin_note;
use crate::logic::drop::{DropAnchor, EDIT_THE_COMPONENT, is_container};
use crate::logic::geometry::{Axis, LayoutNode, Pt};
use crate::logic::plans::{
    self, AUTO_LAYOUT_PLACES_THIS, MoveRequest, NewNode, Seen, bound_prop, instance_child,
    plan_add, plan_delete, plan_duplicate, plan_move, plan_nudge, plan_prop_text, plan_snippet,
    plan_text,
};
use crate::logic::references::Notice;
use crate::logic::screens;
use crate::logic::target::{Action, EditTarget, NOT_AVAILABLE_HERE, Refused, View};
use crate::logic::tokens::TokenTable;
use crate::logic::tree::{Zone, drop_for_row};
use crate::logic::value::{find, id_of, number_at, parent_of, text_at, type_of};
use crate::project::store::Failure;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

impl Editor {
    /// The component behind a layer, so a refusal can offer to open it.
    pub fn component_of(&self, id: &str) -> Option<String> {
        let tree = self.tree()?;
        let node = match instance_child(&tree, id) {
            Some((owner, _)) => owner,
            None => find(&tree, id).filter(|node| type_of(node) == "instance")?,
        };
        text_at(node, "component").map(str::to_owned)
    }

    pub(crate) fn refuse_at(&mut self, reason: &str, node: &str) {
        let component = reason
            .contains(EDIT_THE_COMPONENT)
            .then(|| self.component_of(node))
            .flatten();
        self.refuse(reason, component.map(Remedy::OpenComponent));
    }

    fn fail_at(&mut self, failure: Failure, node: &str) {
        self.refuse_at(&failure.text(), node);
    }

    pub fn remove_node(&mut self, id: &str, cascade: bool) {
        let Some(target) = self.target(id).filter(|_| self.component.is_none()) else {
            return;
        };
        match self.perform(|view| plan_delete(view, &target, cascade)) {
            Ok(()) => {
                if self.node.as_deref() == Some(id) {
                    self.node = None;
                }
            }
            Err(failure) if !failure.references.is_empty() => {
                let message = format!("{}: {}", failure.message, failure.references.join(", "));
                self.refuse(message, Some(Remedy::RemoveNode(id.into())));
            }
            Err(failure) => self.fail_at(failure, id),
        }
    }

    fn parent_box(&self, id: &str) -> Option<([f64; 2], LayoutNode)> {
        let layout = self.root()?;
        let parent = layout.root.parent_of(id)?;
        Some(([parent.rect[2], parent.rect[3]], parent.clone()))
    }

    pub fn duplicate_node(&mut self, id: &str) {
        let Some(target) = self.target(id).filter(|_| self.component.is_none()) else {
            return;
        };
        if !target.allows(Action::Duplicate) {
            return self.refuse(NOT_AVAILABLE_HERE, None);
        }
        let size = self.parent_box(id).map(|(size, _)| size);
        match self.perform_with(|view| plan_duplicate(view, &target, size)) {
            Ok(copy) => self.select(Some(&copy)),
            Err(failure) => self.fail_at(failure, id),
        }
    }

    pub fn nudge(&mut self, dx: f64, dy: f64) {
        let Some(id) = self.node.clone().filter(|_| self.component.is_none()) else {
            return;
        };
        if id.contains('.') {
            let reason = format!("This node is inside an instance: {EDIT_THE_COMPONENT}");
            return self.refuse_at(&reason, &id);
        }
        let (Some(target), Some(shown)) = (self.target(&id), self.request()) else {
            return;
        };
        let seen = || {
            let (parent, node) = self.parent_box(&id)?;
            let rect = node.relative(node.find(&id)?.rect);
            Some(Seen {
                rect,
                parent,
                shown: shown.clone(),
            })
        };
        let planned = plan_nudge(&self.store, &target, dx, dy, seen());
        let edit = match planned {
            Ok(edit) => edit,
            Err(Refused(reason)) if reason == AUTO_LAYOUT_PLACES_THIS => return self.note(reason),
            Err(Refused(reason)) => return self.refuse(reason, None),
        };
        let stuck = self
            .store
            .node(&target)
            .and_then(|node| super::gesture::stuck_axis(&node, true, dx != 0.0, dy != 0.0));
        let empty = edit.batch.is_empty();
        let done = empty || self.apply(|_| Ok(edit.clone()));
        if let Some((axis, pin)) = stuck.filter(|_| done) {
            self.note(pin_note(axis, pin));
        }
    }

    /// Where a new layer goes: the selected frame, or the one around the selection.
    pub fn insert_parent(&self) -> Result<EditTarget, String> {
        let tree = self
            .tree()
            .filter(|_| self.component.is_none())
            .ok_or("Select a screen first")?;
        let root = id_of(&tree).to_owned();
        let parent = match self.node.as_deref() {
            None => root,
            Some(id) => match find(&tree, id) {
                Some(node) if is_container(node) => id.to_owned(),
                Some(_) => parent_of(&tree, id).map_or(root, |parent| id_of(parent).to_owned()),
                None if id.contains('.') => {
                    return Err(format!(
                        "This node is inside an instance: {EDIT_THE_COMPONENT}"
                    ));
                }
                None => root,
            },
        };
        self.target(&parent).ok_or("Select a screen first".into())
    }

    fn placed(&mut self, done: Result<String, Failure>) {
        match done {
            Ok(id) => self.select(Some(&id)),
            Err(failure) => self.refuse(failure.text(), None),
        }
        self.tool = Tool::Select;
    }

    pub(super) fn add(&mut self, target: &EditTarget, at: Option<Pt>, new: impl Fn() -> NewNode) {
        let done = self.perform_with(|view| plan_add(view, target, at, new()));
        self.placed(done);
    }

    pub fn insert(&mut self, new: impl Fn() -> NewNode) {
        match self.insert_parent() {
            Ok(target) => self.add(&target, None, new),
            Err(reason) => self.refuse(reason, None),
        }
    }

    pub fn insert_snippet(&mut self, name: &str, params: &BTreeMap<String, Value>) {
        let target = match self.insert_parent() {
            Ok(target) => target,
            Err(reason) => return self.refuse(reason, None),
        };
        let paths = |table: &TokenTable| -> BTreeSet<String> {
            table.rows.iter().map(|row| row.path.clone()).collect()
        };
        let known = paths(&self.store.tokens);
        let done = self.perform_with(|view| plan_snippet(view, &target, name, params));
        self.placed(done);
        let now = paths(&self.store.tokens);
        let added: Vec<String> = now.difference(&known).cloned().collect();
        if !added.is_empty() {
            self.note(format!("Added tokens: {}", added.join(", ")));
        }
    }

    pub fn pick_component(&mut self, id: &str) {
        self.pending_component = Some(id.into());
        self.tool = Tool::Component;
    }

    pub fn begin_text_edit(&mut self, point: Pt) {
        let Some(layout) = self.root().filter(|_| self.component.is_none()) else {
            return;
        };
        let Some(hit) = layout.root.hit(point).filter(|hit| hit.kind == "text") else {
            return;
        };
        let Some(tree) = self.tree() else { return };
        self.alert = None;
        let prop = hit.id.contains('.');
        if prop && bound_prop(&self.store, &tree, &hit.id).is_none() {
            let reason = format!("This text is inside an instance: {EDIT_THE_COMPONENT}");
            return self.refuse_at(&reason, &hit.id);
        }
        let own = find(&tree, &hit.id);
        let text = own
            .and_then(|own| text_at(own, "text"))
            .or(hit.text.as_deref())
            .unwrap_or_default()
            .to_owned();
        let style = |key: &str| number_at(&hit.resolved, &format!("textStyle.{key}"));
        let line = style("lineHeight").unwrap_or(19.2);
        let [left, _, width, height] = hit.rect;
        let hugs = |axis: &str| text_at(&hit.size, axis) == Some("hug");
        // A text of one line that hugs its letters may grow as far as its parent lets it.
        let grows = hugs("w") && hugs("h") && height < line * 1.5;
        let edge = layout.root.parent_of(&hit.id).map(|parent| {
            let padding = parent.resolved.pointer("/layout/padding/1");
            parent.rect[0] + parent.rect[2] - padding.and_then(Value::as_f64).unwrap_or(0.0)
        });
        let family = text_at(&hit.resolved, "textStyle.fontFamily");
        self.typing = Some(Typing::Existing {
            id: hit.id.clone(),
            rect: hit.rect,
            text,
            prop,
            look: Look {
                family: family.unwrap_or("Inter").to_owned(),
                size: style("fontSize").unwrap_or(16.0),
                line,
                weight: style("fontWeight").unwrap_or(400.0),
                align: own.and_then(|own| text_at(own, "align")).map(str::to_owned),
                max_width: match edge.filter(|_| grows) {
                    Some(edge) => width.max(edge - left),
                    None => width,
                },
            },
        });
    }

    /// The text was left as it was.
    pub fn stop_typing(&mut self) {
        if let Some(Typing::New { .. }) = self.typing.take() {
            self.tool = Tool::Select;
        }
    }

    pub fn finish_typing(&mut self, text: &str) {
        match self.typing.take() {
            Some(Typing::New { parent, at, .. }) => {
                let text = text.trim();
                match self.target(&parent).filter(|_| !text.is_empty()) {
                    Some(target) => self.add(&target, Some(at), || plans::text_node(text)),
                    None => self.tool = Tool::Select,
                }
            }
            Some(Typing::Existing {
                id,
                text: before,
                prop,
                ..
            }) if text != before => {
                let Some(target) = self.target(&id) else {
                    return;
                };
                let done = self.perform(|view| {
                    if prop {
                        plan_prop_text(view, &target, text)
                    } else {
                        plan_text(view, &target, text)
                    }
                });
                if let Err(failure) = done {
                    self.fail_at(failure, &id);
                }
            }
            _ => {}
        }
    }

    pub fn move_row(&mut self, dragged: &str, onto: &str, zone: Zone) {
        let (Some(tree), Some(target)) = (self.tree(), self.target(dragged)) else {
            return;
        };
        if !target.allows(Action::Move) {
            return self.refuse(NOT_AVAILABLE_HERE, None);
        }
        let (parent, anchor) = match drop_for_row(&tree, dragged, onto, zone) {
            Ok(Some(place)) => place,
            Ok(None) => return,
            Err(reason) => return self.refuse_at(&reason, onto),
        };
        self.reorder(dragged, &target, parent, anchor);
    }

    pub(super) fn reorder(
        &mut self,
        id: &str,
        target: &EditTarget,
        parent: String,
        anchor: DropAnchor,
    ) {
        let request = MoveRequest {
            id: id.into(),
            parent,
            anchor: Some(anchor),
            shown: self.request(),
            ..MoveRequest::default()
        };
        if let Err(failure) = self.perform(|view| plan_move(view, target, &request)) {
            self.fail_at(failure, id);
        }
    }

    /// Moves a layer one place among its siblings.
    pub fn step_order(&mut self, id: &str, later: bool) {
        let Some(tree) = self.tree() else { return };
        let Some(parent) = parent_of(&tree, id) else {
            return;
        };
        let ids: Vec<&str> = crate::logic::value::children(parent)
            .iter()
            .map(id_of)
            .collect();
        let at = ids.iter().position(|known| *known == id).unwrap_or(0);
        let beside = if later {
            ids.get(at + 1)
        } else {
            at.checked_sub(1).and_then(|at| ids.get(at))
        };
        if let Some(beside) = beside.map(|id| id.to_string()) {
            let zone = if later { Zone::After } else { Zone::Before };
            self.move_row(id, &beside, zone);
        }
    }

    fn refuse_screen(&mut self, failure: &Failure) {
        self.refuse_in(Place::Screens, failure.notice(), None);
    }

    pub fn add_screen(&mut self) {
        match self.perform_with(|view| Ok(screens::plan_add(view))) {
            Ok(id) => self.choose_screen(&id, None),
            Err(failure) => self.refuse_screen(&failure),
        }
    }

    /// Adds a state under a typed name, or the next free one; says whether it is there now.
    pub fn add_state(&mut self, screen: &str, named: &str) -> bool {
        match self.perform_with(|view| screens::plan_add_state(view, screen, named)) {
            Ok(state) => {
                self.choose_screen(screen, Some(&state));
                true
            }
            Err(failure) => {
                self.refuse_screen(&failure);
                false
            }
        }
    }

    pub fn rename_screen(&mut self, id: &str, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || to == id {
            return true;
        }
        let open = self.screen.as_deref() == Some(id);
        let (state, node) = (self.state.clone(), self.node.clone());
        if let Err(failure) = self.perform(|view| screens::plan_rename(view, id, to)) {
            self.refuse_screen(&failure);
            return false;
        }
        if open {
            self.choose_screen(to, state.as_deref());
            self.node = node;
        }
        true
    }

    pub fn start_at(&mut self, screen: &str, state: Option<&str>) {
        if let Err(failure) = self.perform(|_| Ok(screens::plan_start(screen, state))) {
            self.refuse_screen(&failure);
        }
    }

    pub fn remove_screen(&mut self, id: &str, cascade: bool) {
        let all = self.store.screens();
        let at = all.iter().position(|known| known == id).unwrap_or(0);
        let beside = all.get(at + 1).or_else(|| all.get(at.checked_sub(1)?));
        let beside = beside.cloned();
        let open = self.screen.as_deref() == Some(id);
        let done = self.perform(|_| Ok(screens::plan_remove(id, cascade)));
        if done.is_ok()
            && open
            && let Some(beside) = beside
        {
            self.choose_screen(&beside, None);
        }
        self.after_removal(done, "screen", id, || Remedy::RemoveScreen(id.into()));
    }

    pub fn remove_state(&mut self, screen: &str, state: &str, cascade: bool) {
        let done = self.perform(|_| Ok(screens::plan_remove_state(screen, state, cascade)));
        if done.is_ok() {
            self.gone = None;
        }
        self.after_removal(done, "state", state, || {
            Remedy::RemoveState(screen.into(), state.into())
        });
    }

    fn after_removal(
        &mut self,
        done: Result<(), Failure>,
        kind: &str,
        name: &str,
        remedy: impl Fn() -> Remedy,
    ) {
        let Err(failure) = done else { return };
        if failure.references.is_empty() {
            return self.refuse_screen(&failure);
        }
        let flows = self
            .store
            .file("flows.json")
            .cloned()
            .unwrap_or(Value::Null);
        let (message, hint) = screens::referenced_text(kind, name, &failure.references, &flows);
        self.refuse_in(
            Place::Screens,
            Notice::hinting(message, hint),
            Some(remedy()),
        );
    }

    pub fn take_remedy(&mut self) {
        match self.alert.take().and_then(|alert| alert.remedy) {
            Some(Remedy::RemoveNode(id)) => self.remove_node(&id, true),
            Some(Remedy::RemoveScreen(id)) => self.remove_screen(&id, true),
            Some(Remedy::RemoveState(screen, state)) => self.remove_state(&screen, &state, true),
            Some(Remedy::OpenComponent(id)) => self.focus_component(&id, None, 0),
            None => {}
        }
    }

    pub fn add_component(&mut self) {
        match self.perform_with(|view| Ok(screens::plan_new_component(view))) {
            Ok(id) => self.focus_component(&id, None, 0),
            Err(failure) => self.refuse_in(Place::Components, failure.notice(), None),
        }
    }

    pub fn make_component(&mut self, node: &str) {
        let Some(screen) = self.screen.clone().filter(|_| self.state.is_none()) else {
            return self.refuse(NOT_AVAILABLE_HERE, None);
        };
        match self.perform_with(|view| screens::plan_make_component(view, &screen, node)) {
            Ok(_) => self.select(Some(node)),
            Err(failure) => self.refuse(failure.text(), None),
        }
    }

    pub fn remove_component(&mut self, id: &str) -> Result<(), Notice> {
        self.perform(|_| Ok(screens::plan_remove_component(id)))
            .map_err(|failure| failure.notice())?;
        self.gone = None;
        Ok(())
    }

    pub fn axis_is_free(&self, axis: Axis) -> bool {
        let node = self.selected().and_then(|target| self.store.node(&target));
        node.is_some_and(|node| crate::logic::axis::pin_of(&node, axis).is_none())
    }
}
