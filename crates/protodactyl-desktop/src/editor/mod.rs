//! What is open, selected and being dragged, and what each action does to the project.
//! Nothing here knows about windows, so tests drive it directly.

mod actions;
pub mod gesture;
pub mod keys;
pub mod play;

use crate::logic::flows::{screen_part, start_ref, state_part};
use crate::logic::geometry::{Box4, LayoutNode, LayoutResult, Line, Pt};
use crate::logic::ids::collect_ids;
use crate::logic::references::{Notice, Reference};
use crate::logic::snap::Guide;
use crate::logic::target::{
    CHANGED_BY_ANOTHER, Edit, EditTarget, LayoutRequest, Outcome, Refused, View, component_path,
    screen_path,
};
use crate::logic::tree::merge_hidden;
use crate::logic::value::{at, id_of, text_at};
use crate::project::imports::{self, Import};
use crate::project::reports::{self, Listed, Report};
use crate::project::store::{Canvas, Failure, Noticed, Spot, Store};
use gesture::Gesture;
use protodactyl_model::validate::Diagnostic;
use protodactyl_model::{DeviceProfile, Platform, builtin_devices};
use protodactyl_ops::run::HistorySource;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Design,
    Flows,
    Compare,
    Import,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftTab {
    Layers,
    Components,
    Tokens,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Frame,
    Rect,
    Ellipse,
    Text,
    Component,
}

impl Tool {
    pub fn draws(self) -> Option<&'static str> {
        match self {
            Tool::Frame => Some("frame"),
            Tool::Rect => Some("rect"),
            Tool::Ellipse => Some("ellipse"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Ios,
    Android,
}

/// The component on the canvas instead of a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentFocus {
    pub id: String,
    /// The layer inside the component, by its id there.
    pub node: Option<String>,
    pub cell: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remedy {
    RemoveNode(String),
    RemoveScreen(String),
    RemoveState(String, String),
    OpenComponent(String),
}

impl Remedy {
    pub fn label(&self) -> &'static str {
        match self {
            Remedy::OpenComponent(_) => "Open component",
            _ => "Remove anyway",
        }
    }
}

/// Which part of the window a message belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    #[default]
    Canvas,
    Screens,
    Layers,
    Components,
    Tokens,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Alert {
    pub place: Place,
    pub message: String,
    pub hint: Option<String>,
    /// What stands in the way.
    pub references: Vec<Reference>,
    pub is_error: bool,
    pub remedy: Option<Remedy>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlay {
    pub guides: Vec<Guide>,
    pub line: Option<Line>,
    pub container: Option<Box4>,
    pub drawn: Option<Box4>,
}

/// Text being typed on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum Typing {
    New {
        parent: String,
        at: Pt,
        point: Pt,
    },
    Existing {
        id: String,
        rect: Box4,
        text: String,
        prop: bool,
        look: Look,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub family: String,
    pub size: f64,
    pub line: f64,
    pub weight: f64,
    pub align: Option<String>,
    pub max_width: f64,
}

pub struct Editor {
    pub store: Store,
    pub screen: Option<String>,
    pub state: Option<String>,
    pub node: Option<String>,
    pub mode: Option<String>,
    pub device: Option<String>,
    pub component: Option<ComponentFocus>,
    pub framed: bool,
    pub tab: Tab,
    pub left: LeftTab,
    pub tool: Tool,
    pub pending_component: Option<String>,
    pub alert: Option<Alert>,
    pub overlay: Overlay,
    pub typing: Option<Typing>,
    pub collapsed: BTreeSet<String>,
    pub imports: Vec<Listed<Import>>,
    pub reports: Vec<Listed<Report>>,
    pub report: usize,
    pub problems: Option<Vec<Diagnostic>>,
    /// What was open and no longer exists, in words for the panel.
    pub gone: Option<String>,
    /// The screen that was changed last, by anyone.
    pub latest: Option<String>,
    /// Layers that just changed, which light up for a moment.
    fresh: Vec<Fresh>,
    /// Changes nobody recorded, written straight to the files.
    pub on_disk: Vec<OnDisk>,
    /// What someone else just did, for the status bar.
    pub news: Option<String>,
    /// The token to show, chosen elsewhere.
    pub token: Option<String>,
    pub(crate) gesture: Option<Gesture>,
}

const FRESH: Duration = Duration::from_millis(1200);

struct Fresh {
    at: Instant,
    screen: String,
    ids: Vec<String>,
}

/// A change that was written straight to the files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnDisk {
    pub at_ms: u64,
    pub what: String,
    pub files: Vec<String>,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_millis() as u64)
}

/// Which child to take at each step to get to a layer.
fn path_to(node: &Value, id: &str) -> Option<Vec<usize>> {
    if id_of(node) == id {
        return Some(Vec::new());
    }
    let children = crate::logic::value::children(node).iter().enumerate();
    children.into_iter().find_map(|(index, child)| {
        let mut path = path_to(child, id)?;
        path.insert(0, index);
        Some(path)
    })
}

/// The start of the mockup, in the state it names when there is one.
fn first_shown(store: &Store) -> (Option<String>, Option<String>) {
    let Some(start) = start_ref(&store.screens(), &store.flows(), None) else {
        return (None, None);
    };
    let screen = screen_part(&start).to_owned();
    let state = state_part(&start)
        .map(str::to_owned)
        .filter(|state| store.states(&screen).contains(state));
    (Some(screen), state)
}

fn is_free(edit: &Edit) -> bool {
    edit.batch.is_empty()
}

impl Editor {
    pub fn open(root: &Path) -> Result<Editor, protodactyl_model::ProtodactylError> {
        let store = Store::open(root)?;
        let (screen, state) = first_shown(&store);
        let reports = reports::list(&store.design());
        let imports = imports::list(&store.design());
        Ok(Editor {
            imports,
            store,
            screen,
            state,
            node: None,
            mode: None,
            device: None,
            component: None,
            framed: true,
            tab: Tab::Design,
            left: LeftTab::Layers,
            tool: Tool::Select,
            pending_component: None,
            alert: None,
            overlay: Overlay::default(),
            typing: None,
            collapsed: BTreeSet::new(),
            reports,
            report: 0,
            problems: None,
            gone: None,
            latest: None,
            fresh: Vec::new(),
            on_disk: Vec::new(),
            news: None,
            token: None,
            gesture: None,
        })
    }

    pub fn request(&self) -> Option<LayoutRequest> {
        Some(LayoutRequest {
            screen: self.screen.clone()?,
            state: self.state.clone(),
            mode: self.mode.clone(),
            device: self.device.clone(),
        })
    }

    /// What the canvas shows.
    pub fn canvas(&self) -> Option<Canvas> {
        match &self.component {
            Some(focus) => Some(Canvas::Component {
                id: focus.id.clone(),
                mode: self.mode.clone(),
                all: true,
            }),
            None => self.request().map(Canvas::Screen),
        }
    }

    pub fn layout(&self) -> Option<Result<Rc<LayoutResult>, String>> {
        Some(self.store.layout(&self.canvas()?))
    }

    pub fn root(&self) -> Option<Rc<LayoutResult>> {
        self.layout()?.ok()
    }

    /// The layout of the open screen with the layers it hides put back.
    pub fn layers(&self) -> Option<LayoutNode> {
        let layout = self.store.layout(&Canvas::Screen(self.request()?)).ok()?;
        Some(merge_hidden(&layout.root, self.tree().as_ref()))
    }

    /// The open screen's own tree, as the open state changes it.
    pub fn tree(&self) -> Option<Value> {
        self.store.tree(&self.target("")?)
    }

    pub fn target(&self, node: &str) -> Option<EditTarget> {
        Some(EditTarget::on(
            self.screen.as_deref()?,
            node,
            self.state.as_deref(),
        ))
    }

    /// What the Properties panel edits.
    pub fn selected(&self) -> Option<EditTarget> {
        if let Some(focus) = &self.component {
            let base = self.component_root(&focus.id)?;
            return Some(EditTarget::inside(
                &focus.id,
                focus.node.as_deref().unwrap_or(&base),
            ));
        }
        self.target(self.node.as_deref()?)
    }

    fn component_root(&self, id: &str) -> Option<String> {
        let file = self.store.file(&component_path(id))?;
        text_at(file, "base.id").map(str::to_owned)
    }

    /// The layout id of the selected layer.
    pub fn selected_box_id(&self) -> Option<String> {
        let Some(focus) = &self.component else {
            return self.node.clone();
        };
        let root = self.component_root(&focus.id)?;
        Some(match &focus.node {
            Some(node) if *node != root => format!("v{}.{node}", focus.cell),
            _ => format!("v{}", focus.cell),
        })
    }

    /// Shows another screen without leaving the view, as the list of screens does.
    pub fn choose_screen(&mut self, screen: &str, state: Option<&str>) {
        let tab = self.tab;
        self.open_screen(screen, state);
        self.node = None;
        self.tab = tab;
        if self.left == LeftTab::Tokens {
            self.left = LeftTab::Layers;
        }
    }

    pub fn select(&mut self, node: Option<&str>) {
        self.gone = None;
        self.alert = None;
        if let Some(component) = self.component.clone() {
            let Some((cell, inner)) = node.and_then(cell_of) else {
                return self.focus_component(&component.id, None, 0);
            };
            let inner = inner.map(str::to_owned);
            return self.focus_component(&component.id, inner, cell);
        }
        self.node = node.map(str::to_owned);
        if let (Some(node), Some(layers)) = (node, self.layers()) {
            for id in crate::logic::tree::ancestors(&layers, node) {
                self.collapsed.remove(&id);
            }
        }
    }

    pub fn focus_component(&mut self, id: &str, node: Option<String>, cell: usize) {
        self.gone = None;
        self.component = Some(ComponentFocus {
            id: id.into(),
            node,
            cell,
        });
        self.tab = Tab::Design;
        self.left = LeftTab::Components;
    }

    pub fn open_screen(&mut self, screen: &str, state: Option<&str>) {
        self.cancel();
        self.component = None;
        if self.left == LeftTab::Components {
            self.left = LeftTab::Layers;
        }
        self.tab = Tab::Design;
        self.gone = None;
        let known = |state: &str| self.store.states(screen).iter().any(|known| known == state);
        let lost = state.filter(|state| !known(state)).map(|state| {
            format!("This screen has no state called @{state}; the base screen is shown.")
        });
        let state = state.filter(|_| lost.is_none());
        self.gone = lost;
        if self.screen.as_deref() != Some(screen) || self.state.as_deref() != state {
            self.alert = None;
            let kept = self.screen.as_deref() == Some(screen);
            self.screen = Some(screen.into());
            self.state = state.map(str::to_owned);
            if !kept {
                self.node = None;
            }
            self.keep_selection();
        }
    }

    pub fn show_tab(&mut self, tab: Tab) {
        self.cancel();
        self.tab = tab;
        if tab != Tab::Design {
            self.component = None;
            self.tool = Tool::Select;
            self.report = 0;
            self.follow_view();
        }
    }

    pub fn show_left(&mut self, left: LeftTab) {
        self.cancel();
        self.left = left;
        if left != LeftTab::Components {
            self.component = None;
        }
    }

    /// Whether the tokens stand where the canvas usually is.
    pub fn shows_tokens(&self) -> bool {
        self.tab == Tab::Design && self.left == LeftTab::Tokens && self.component.is_none()
    }

    /// Goes back to the canvas of the open screen, from wherever this is.
    pub fn show_canvas(&mut self) {
        if self.tab != Tab::Design {
            self.show_tab(Tab::Design);
        }
        if self.component.is_some() || self.left == LeftTab::Tokens {
            self.show_left(LeftTab::Layers);
        }
    }

    pub fn go_to(&mut self, spot: &Spot) {
        match spot {
            Spot::Screen { id, node } => {
                self.open_screen(id, None);
                self.select(node.as_deref());
            }
            Spot::Component(id) => self.focus_component(id, None, 0),
            Spot::Tokens(path) => {
                self.token = path.clone();
                self.show_tab(Tab::Design);
                self.show_left(LeftTab::Tokens);
            }
            Spot::Flows => self.show_tab(Tab::Flows),
        }
    }

    /// Drops whatever no longer exists from the selection.
    fn keep_selection(&mut self) {
        let screens = self.store.screens();
        let gone = |id: &String| !screens.contains(id);
        if self.screen.as_ref().is_none_or(gone) {
            (self.screen, self.state) = first_shown(&self.store);
            self.node = None;
        }
        if let (Some(screen), Some(state)) = (&self.screen, &self.state)
            && !self.store.states(screen).contains(state)
        {
            self.gone = Some(format!(
                "The state @{state} was removed, so the base screen is shown."
            ));
            self.state = None;
        }
        if let Some(focus) = &self.component {
            let file = self.store.file(&component_path(&focus.id));
            let kept = file.and_then(|file| file.get("base")).map(|base| {
                focus
                    .node
                    .as_deref()
                    .is_none_or(|node| crate::logic::value::find(base, node).is_some())
            });
            match kept {
                None => {
                    self.gone = Some(format!(
                        "Component {} no longer exists, so the screen is shown.",
                        focus.id
                    ));
                    self.component = None;
                    self.node = None;
                }
                Some(false) => {
                    let id = focus.id.clone();
                    self.focus_component(&id, None, 0);
                    self.gone = Some("This node is no longer in the component.".into());
                }
                Some(true) => {}
            }
        }
        let owner = self
            .node
            .as_deref()
            .map(|node| node.split('.').next().unwrap_or(node).to_owned());
        if let Some(owner) = owner {
            let known = self
                .tree()
                .is_some_and(|tree| crate::logic::value::find(&tree, &owner).is_some());
            if !known {
                self.node = None;
            }
        }
        let modes = &self.store.tokens.modes;
        if self.mode.as_ref().is_some_and(|mode| !modes.contains(mode)) {
            self.mode = None;
        }
    }

    pub fn reload(&mut self) -> bool {
        if self.gesture.is_some() {
            self.cancel();
        }
        let known = self.last_recorded();
        let changed = self.store.reload();
        self.keep_selection();
        let recorded = self.last_recorded() != known;
        for noticed in self.take_notice() {
            self.news = Some(format!("agent edited {}", noticed.place()));
            if !recorded {
                let whole =
                    |(screen, ids): &(String, Vec<String>)| format!("{screen}/{}", ids.join(", "));
                let what = noticed.nodes.first().map_or_else(|| noticed.place(), whole);
                self.on_disk.push(OnDisk {
                    at_ms: now_ms(),
                    what,
                    files: noticed.files,
                });
            }
        }
        changed
    }

    /// The newest entry of the history, and whether it is undone.
    fn last_recorded(&self) -> (Option<u64>, usize) {
        let history = &self.store.history;
        let newest = history.undo.iter().map(|entry| entry.seq).max();
        (newest, history.redo.len())
    }

    /// Lights up what changed since the last look.
    fn take_notice(&mut self) -> Vec<Noticed> {
        let noticed = self.store.take_noticed();
        self.fresh.retain(|fresh| fresh.at.elapsed() < FRESH);
        for change in &noticed {
            self.latest = change.screen().or(self.latest.take());
            self.fresh
                .extend(change.nodes.iter().map(|(screen, ids)| Fresh {
                    at: Instant::now(),
                    screen: screen.clone(),
                    ids: ids.clone(),
                }));
        }
        noticed
    }

    /// How brightly a layer of the open screen still shines, from 1 down to 0.
    pub fn pulse(&self, id: &str) -> Option<f32> {
        let of = |fresh: &&Fresh| {
            Some(&fresh.screen) == self.screen.as_ref() && fresh.ids.iter().any(|known| known == id)
        };
        let fresh = self.fresh.iter().rev().find(of)?;
        let left = 1.0 - fresh.at.elapsed().as_secs_f32() / FRESH.as_secs_f32();
        Some(left).filter(|left| *left > 0.0)
    }

    pub fn is_pulsing(&self) -> bool {
        self.fresh.iter().any(|fresh| fresh.at.elapsed() < FRESH)
    }

    /// The layers of the open screen that still shine.
    pub fn pulsing(&self) -> Vec<(String, f32)> {
        let ids = self.fresh.iter().flat_map(|fresh| &fresh.ids);
        ids.filter_map(|id| Some((id.clone(), self.pulse(id)?)))
            .collect()
    }

    pub fn reload_reports(&mut self) {
        let shown = self
            .reports
            .get(self.report)
            .map(|shown| shown.name.clone());
        self.reports = reports::list(&self.store.design());
        self.report = shown
            .and_then(|name| self.reports.iter().position(|listed| listed.name == name))
            .unwrap_or(0);
        self.imports = imports::list(&self.store.design());
        self.follow_view();
    }

    /// The report on show.
    pub fn compared(&self) -> Option<&Report> {
        self.reports.get(self.report)?.read.as_ref().ok()
    }

    pub fn imported(&self) -> Option<&Import> {
        self.imports.first()?.read.as_ref().ok()
    }

    pub fn open_report(&mut self, at: usize) {
        self.report = at;
        self.cancel();
        self.tab = Tab::Compare;
        self.follow_view();
    }

    /// Opens the screen that the shown report is about, so that its layers can be chosen.
    fn follow_view(&mut self) {
        let about = match self.tab {
            Tab::Compare => self
                .compared()
                .map(|report| (report.screen.clone(), report.state().map(str::to_owned))),
            Tab::Import => self.imported().map(|import| (import.screen.clone(), None)),
            _ => None,
        };
        let Some((screen, state)) = about else { return };
        if self.component.is_none() && self.screen.as_ref() == Some(&screen) && self.state == state
        {
            return;
        }
        let node = self
            .node
            .take()
            .filter(|_| self.screen.as_ref() == Some(&screen));
        if self.store.screens().contains(&screen) {
            self.choose_screen(&screen, state.as_deref());
            self.node = node;
            self.keep_selection();
        }
    }

    pub fn modes(&self) -> &[String] {
        &self.store.tokens.modes
    }

    pub fn shown_mode(&self) -> Option<String> {
        let own = || {
            let file = self.store.file(&screen_path(self.screen.as_deref()?))?;
            text_at(file, "mode").map(str::to_owned)
        };
        self.mode
            .clone()
            .or_else(own)
            .or_else(|| self.modes().first().cloned())
    }

    pub fn next_mode(&mut self) {
        let modes = self.modes();
        if modes.len() < 2 {
            return;
        }
        let shown = self.shown_mode();
        let at = modes.iter().position(|mode| Some(mode) == shown.as_ref());
        self.mode = Some(modes[(at.unwrap_or(0) + 1) % modes.len()].clone());
    }

    /// The device the open screen is shown on.
    pub fn shown_device(&self) -> Option<String> {
        self.device.clone().or_else(|| self.own_device())
    }

    pub fn own_device(&self) -> Option<String> {
        let file = self.store.file(&screen_path(self.screen.as_deref()?))?;
        let own = text_at(file, "device").map(str::to_owned);
        Some(own.unwrap_or_else(|| self.store.manifest().default_device.clone()))
    }

    /// Every device to show a screen on, and whether the project brought it.
    pub fn known_devices(&self) -> Vec<(DeviceProfile, bool)> {
        let own = self.store.manifest();
        let known = |device: &DeviceProfile| own.devices.iter().any(|own| own.id == device.id);
        let builtin = builtin_devices()
            .into_iter()
            .filter(|device| !known(device));
        builtin
            .map(|device| (device, false))
            .chain(own.devices.iter().map(|device| (device.clone(), true)))
            .collect()
    }

    pub fn devices(&self) -> Vec<String> {
        let known = self.known_devices().into_iter();
        known.map(|(device, _)| device.id).collect()
    }

    fn form_of(&self, device: &str) -> Option<Form> {
        let platform = self.store.manifest().device(device)?.platform;
        Some(if platform == Platform::Android {
            Form::Android
        } else {
            Form::Ios
        })
    }

    pub fn form(&self) -> Option<Form> {
        self.form_of(&self.shown_device()?)
    }

    /// Shows the open screen on a device of the other kind, or on its own when that fits.
    pub fn show_form(&mut self, form: Form) {
        if self.form() == Some(form) {
            return;
        }
        let own = self.own_device();
        if own.as_deref().and_then(|device| self.form_of(device)) == Some(form) {
            self.device = None;
            return;
        }
        let device = self
            .devices()
            .into_iter()
            .find(|device| self.form_of(device) == Some(form));
        self.device = device;
    }

    /// Whether the project says anything about iOS and Android differing.
    pub fn is_adaptive(&self) -> bool {
        fn differs(node: &Value) -> bool {
            node.get("platformSet").is_some()
                || node.get("platform").is_some()
                || crate::logic::value::children(node).iter().any(differs)
        }
        let files = self.store.files();
        files.values().any(|file| {
            ["root", "base"]
                .iter()
                .filter_map(|key| at(file, key))
                .any(differs)
        })
    }

    pub fn has_node(&self, id: &str) -> bool {
        self.tree()
            .is_some_and(|tree| collect_ids(&tree).contains(id))
    }

    /// Runs one edit; the message explains it when it was not written.
    pub fn perform(&mut self, plan: impl Fn(&dyn View) -> Outcome) -> Result<(), Failure> {
        self.perform_with(|view| plan(view).map(|edit| (edit, ())))
    }

    pub fn perform_with<T>(
        &mut self,
        plan: impl Fn(&dyn View) -> Result<(Edit, T), Refused>,
    ) -> Result<T, Failure> {
        let before = self.state.clone();
        self.alert = None;
        let done = self.store.write(|store| plan(store));
        self.keep_selection();
        self.take_notice();
        let raced = done
            .as_ref()
            .is_err_and(|failure| failure.message == CHANGED_BY_ANOTHER);
        if raced && let (Some(_), Some(state)) = (&self.gone, before) {
            self.gone = Some(format!(
                "{CHANGED_BY_ANOTHER} The state @{state} no longer exists, so the base screen is shown."
            ));
        }
        done.map(|(_, extra)| extra)
    }

    /// Runs one edit and shows any refusal over the canvas.
    pub fn apply(&mut self, plan: impl Fn(&dyn View) -> Outcome) -> bool {
        match self.perform(plan) {
            Ok(()) => true,
            Err(failure) => {
                self.refuse(failure.text(), None);
                false
            }
        }
    }

    pub fn refuse(&mut self, message: impl Into<String>, remedy: Option<Remedy>) {
        self.alert = Some(Alert {
            message: message.into(),
            is_error: true,
            remedy,
            ..Alert::default()
        });
    }

    /// Says at `place` why something was refused, with what stands in its way.
    pub fn refuse_in(&mut self, place: Place, notice: Notice, remedy: Option<Remedy>) {
        self.alert = Some(Alert {
            place,
            message: notice.message,
            hint: notice.hint,
            references: notice.references,
            is_error: true,
            remedy,
        });
    }

    pub fn note(&mut self, message: impl Into<String>) {
        self.alert = Some(Alert {
            message: message.into(),
            ..Alert::default()
        });
    }

    /// Does something for one part of the window, which then shows what came of it.
    pub fn at<T>(&mut self, place: Place, act: impl FnOnce(&mut Editor) -> T) -> T {
        self.alert = None;
        let done = act(self);
        if let Some(alert) = &mut self.alert {
            alert.place = place;
        }
        done
    }

    /// Shows an edit on the canvas without writing it.
    pub fn try_out(&self, plan: Outcome) {
        match plan {
            Ok(edit) if !is_free(&edit) => self.store.preview(&edit.batch),
            _ => self.store.cancel_preview(),
        }
    }

    pub fn undo(&mut self) -> Result<String, String> {
        self.step(true)
    }

    pub fn redo(&mut self) -> Result<String, String> {
        self.step(false)
    }

    /// Steps through this window's own changes; either way there is something to say.
    fn step(&mut self, back: bool) -> Result<String, String> {
        self.cancel();
        self.alert = None;
        let before = self.tree();
        let done = self.store.step(back);
        self.follow_rename(before);
        self.keep_selection();
        self.take_notice();
        done.map_err(|failure| failure.text())
    }

    /// Keeps the layer selected when its id is what changed.
    fn follow_rename(&mut self, before: Option<Value>) {
        let (Some(before), Some(after), Some(node)) = (before, self.tree(), &self.node) else {
            return;
        };
        let (own, inner) = node.split_once('.').unwrap_or((node, ""));
        if crate::logic::value::find(&after, own).is_some() {
            return;
        }
        let Some(path) = path_to(&before, own) else {
            return;
        };
        let there = path.iter().try_fold(&after, |at, index| {
            crate::logic::value::children(at).get(*index)
        });
        if let Some(there) = there.map(id_of)
            && !collect_ids(&before).contains(there)
        {
            self.node = Some(if inner.is_empty() {
                there.into()
            } else {
                format!("{there}.{inner}")
            });
        }
    }

    /// The values that make each cell of a component's canvas.
    pub fn component_cells(&self, id: &str) -> Vec<BTreeMap<String, Value>> {
        self.store
            .engine()
            .component_variants(id)
            .unwrap_or_default()
    }

    /// The id a component id shows in the file: the layer's own id and its variant.
    pub fn component_variants(&self) -> Vec<String> {
        let Some(focus) = &self.component else {
            return Vec::new();
        };
        self.component_cells(&focus.id)
            .iter()
            .map(|variant| {
                let parts: Vec<String> = variant
                    .iter()
                    .map(|(key, value)| format!("{key}={}", crate::logic::value::shown(value)))
                    .collect();
                if parts.is_empty() {
                    "default".into()
                } else {
                    parts.join(", ")
                }
            })
            .collect()
    }

    /// The layer the component panel lists, from the component's own file.
    pub fn component_layers(&self) -> Vec<(String, String, usize)> {
        fn walk(node: &Value, depth: usize, rows: &mut Vec<(String, String, usize)>) {
            let kind = crate::logic::value::type_of(node).to_owned();
            rows.push((id_of(node).to_owned(), kind, depth));
            for child in crate::logic::value::children(node) {
                walk(child, depth + 1, rows);
            }
        }
        let mut rows = Vec::new();
        let file = self
            .component
            .as_ref()
            .and_then(|focus| self.store.file(&component_path(&focus.id)));
        if let Some(base) = file.and_then(|file| file.get("base")) {
            walk(base, 0, &mut rows);
        }
        rows
    }
}

/// Which variant a layer on the component canvas belongs to, and its id in the component.
fn cell_of(id: &str) -> Option<(usize, Option<&str>)> {
    let (cell, node) = match id.split_once('.') {
        Some((cell, node)) => (cell, Some(node)),
        None => (id, None),
    };
    Some((cell.strip_prefix('v')?.parse().ok()?, node))
}

/// One line of the activity list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub at_ms: u64,
    pub who: &'static str,
    pub what: String,
    pub files: String,
    pub undone: bool,
}

/// How a change that steps back or forward is told.
fn worded(label: &str) -> String {
    for (verb, told) in [("undo ", "Undo: "), ("redo ", "Redo: ")] {
        if let Some(rest) = label.strip_prefix(verb) {
            return format!("{told}{rest}");
        }
    }
    label.into()
}

impl Editor {
    /// What was changed by anyone, newest first.
    pub fn activity(&self) -> Vec<Activity> {
        let history = &self.store.history;
        let done = history.undo.iter().map(|entry| (entry, false));
        let undone = history.redo.iter().map(|entry| (entry, true));
        let recorded = done.chain(undone).map(|(entry, undone)| Activity {
            at_ms: entry.at_ms,
            who: match entry.source {
                HistorySource::Cli => "agent",
                HistorySource::Editor => "you",
            },
            what: worded(&entry.label),
            files: entry.after.keys().cloned().collect::<Vec<_>>().join(", "),
            undone,
        });
        let on_disk = self.on_disk.iter().map(|change| Activity {
            at_ms: change.at_ms,
            who: "disk",
            what: change.what.clone(),
            files: change.files.join(", "),
            undone: false,
        });
        let mut rows: Vec<Activity> = recorded.chain(on_disk).collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.at_ms));
        rows.truncate(50);
        rows
    }
}

#[cfg(test)]
pub(crate) mod tests;
