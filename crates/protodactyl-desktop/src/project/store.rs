use super::undo::{self, Step, Steps};
use crate::logic::changes::changed_nodes;
use crate::logic::geometry::{LayoutNode, LayoutResult};
use crate::logic::references::{self, Notice};
use crate::logic::target::{
    CHANGED_BY_ANOTHER, Edit, LayoutRequest, Op, Refused, View, component_path, screen_path,
};
use crate::logic::tokens::{self, TokenTable};
use protodactyl_context::{ExportTarget, Tagging, build_context};
use protodactyl_model::photos::{PHOTO_KEY_PREFIX, PHOTO_KEY_SUFFIX};
use protodactyl_model::project_rev;
use protodactyl_model::{
    DiskAssets, ErrorCode, Flows, Manifest, Project, ProtodactylError, ScreenRef,
};
use protodactyl_ops::history::{self, History, Way};
use protodactyl_ops::store::{ExpectRev, read_disk};
use protodactyl_render_wasm::{Engine, Image};
use serde_json::{Map, Value};
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const LOCK_TRIES: u32 = 6;
const LOCK_WAIT: Duration = Duration::from_millis(60);

/// Why a change was not written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Failure {
    pub message: String,
    pub hint: Option<String>,
    /// What still uses the thing that was to be removed.
    pub references: Vec<String>,
    /// The error's own code and details, for finding the field it is about.
    pub code: Option<ErrorCode>,
    pub details: Option<Value>,
}

impl Failure {
    fn new(message: impl Into<String>) -> Failure {
        Failure {
            message: message.into(),
            ..Failure::default()
        }
    }

    pub fn notice(&self) -> Notice {
        references::notice(&self.message, self.hint.as_deref(), &self.references)
    }

    /// The message for the field that was being written, which knows best what is wrong with it.
    pub fn at_field(&self, field: &str) -> String {
        let details = self.details.as_ref();
        let found = details.and_then(|details| details.get("diagnostics")?.as_array());
        let of = |entry: &&Value| {
            let named = entry.pointer("/details/field").and_then(Value::as_str);
            named.is_some_and(|named| named.replace('[', ".").replace(']', "") == field)
        };
        let told = |entry: &&Value| entry.get("message").is_some_and(Value::is_string);
        let best = found.and_then(|found| {
            let own = found.iter().find(of).filter(told);
            own.or_else(|| found.iter().find(told))
        });
        let Some(best) = best else {
            let at = details.and_then(|details| details.get("node")?.as_str());
            return match at {
                Some(at) => format!("{} (at {at})", self.text()),
                None => self.text(),
            };
        };
        let part = |key: &str| best.get(key).and_then(Value::as_str);
        let message = part("message").unwrap_or_default();
        match part("hint").or(self.hint.as_deref()) {
            Some(hint) => format!("{message}. {hint}"),
            None => message.into(),
        }
    }

    pub fn text(&self) -> String {
        match &self.hint {
            Some(hint) if self.references.is_empty() => format!("{}. {hint}", self.message),
            _ => self.message.clone(),
        }
    }
}

impl From<ProtodactylError> for Failure {
    fn from(error: ProtodactylError) -> Failure {
        let references = error
            .details
            .as_ref()
            .filter(|_| error.code == ErrorCode::Referenced)
            .and_then(|details| details.get("references")?.as_array())
            .into_iter()
            .flatten()
            .map(crate::logic::value::shown)
            .collect();
        Failure {
            message: error.message,
            hint: error.hint,
            references,
            code: Some(error.code),
            details: error.details,
        }
    }
}

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Failure {
        Failure::new(refused.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Canvas {
    Screen(LayoutRequest),
    Component {
        id: String,
        mode: Option<String>,
        /// Every variant, not only the default one.
        all: bool,
    },
}

/// What one change of the files was about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Noticed {
    pub files: Vec<String>,
    /// The layers that differ, by screen.
    pub nodes: Vec<(String, Vec<String>)>,
}

impl Noticed {
    /// The screen it happened on.
    pub fn screen(&self) -> Option<String> {
        let named = |file: &String| {
            let id = file.strip_prefix("screens/")?.strip_suffix(".json")?;
            Some(id.to_owned())
        };
        let node = self.nodes.first().map(|(screen, _)| screen.clone());
        node.or_else(|| self.files.iter().find_map(named))
    }

    /// The first thing that changed, for one line of text.
    pub fn place(&self) -> String {
        match (self.nodes.first(), self.files.first()) {
            (Some((screen, ids)), _) => format!("{screen}/{}", ids[0]),
            (None, Some(file)) => file.clone(),
            (None, None) => "project".into(),
        }
    }
}

/// One open project: its files as they are on disk, and the engine that draws them.
pub struct Store {
    pub root: PathBuf,
    files: BTreeMap<String, Value>,
    raw: BTreeMap<String, Vec<u8>>,
    engine: RefCell<Engine>,
    /// Files the engine shows differently from the disk while something is being dragged.
    trying: RefCell<BTreeSet<String>>,
    revision: Cell<u64>,
    missing: BTreeSet<String>,
    layouts: RefCell<BTreeMap<String, (u64, Rc<LayoutResult>)>>,
    /// How layers are tagged in the code of the project's first target.
    tagging: RefCell<Option<(String, Tagging)>>,
    /// What every writer of the project did, for the activity list.
    pub history: History,
    /// What this window did, for undo and redo.
    pub steps: Steps,
    /// Why the files on disk cannot be shown, when they cannot.
    pub broken: Option<String>,
    /// The changes nobody has been told about yet.
    noticed: Vec<Noticed>,
    pub tokens: TokenTable,
}

/// The files that cannot be used as they are, and why.
type Invalid = BTreeMap<String, String>;

/// Reads the JSON files; one that does not parse keeps what it said before.
fn as_json(
    files: &BTreeMap<String, Vec<u8>>,
    before: &BTreeMap<String, Value>,
) -> (BTreeMap<String, Value>, Invalid) {
    let (mut read, mut invalid) = (BTreeMap::new(), Invalid::new());
    for (path, bytes) in files.iter().filter(|(path, _)| path.ends_with(".json")) {
        match serde_json::from_slice(bytes) {
            Ok(value) => {
                read.insert(path.clone(), value);
            }
            Err(error) => {
                invalid.insert(path.clone(), error.to_string());
                let kept = before.get(path).cloned();
                read.extend(kept.map(|kept| (path.clone(), kept)));
            }
        }
    }
    (read, invalid)
}

/// The first unusable file in one line, and how many more there are.
fn invalid_text(invalid: &Invalid) -> Option<String> {
    let (file, reason) = invalid.first_key_value()?;
    let more = match invalid.len() - 1 {
        0 => String::new(),
        more => format!(" (+{more} more)"),
    };
    Some(format!("{file} is invalid: {reason}{more}"))
}

/// An engine with every file it accepts; the rest is taken out of `files`.
fn lenient_engine(
    files: &mut BTreeMap<String, Value>,
) -> Result<(Engine, Invalid), ProtodactylError> {
    let text = |files: &BTreeMap<String, Value>| serde_json::to_string(files).unwrap_or_default();
    let whole = match Engine::new(&text(files)) {
        Ok(engine) => return Ok((engine, Invalid::new())),
        Err(error) => error,
    };
    let base = files.iter().filter(|(path, _)| *path == "protodactyl.json");
    let base = base
        .map(|(path, value)| (path.clone(), value.clone()))
        .collect();
    let Ok(mut engine) = Engine::new(&text(&base)) else {
        return Err(whole);
    };
    let mut invalid = Invalid::new();
    for (path, value) in files.iter().filter(|(path, _)| !base.contains_key(*path)) {
        let one = Value::Object(Map::from_iter([(path.clone(), value.clone())]));
        if let Err(error) = engine.update_files(&one.to_string()) {
            invalid.insert(path.clone(), described(&error));
        }
    }
    files.retain(|path, _| !invalid.contains_key(path));
    Ok((engine, invalid))
}

fn described(error: &ProtodactylError) -> String {
    match &error.hint {
        Some(hint) => format!("{}. {hint}", error.message),
        None => error.message.clone(),
    }
}

fn no_history() -> History {
    History::default()
}

impl Store {
    pub fn open(root: &Path) -> Result<Store, ProtodactylError> {
        // A file that cannot be read does not keep the others from being shown.
        let root = Project::load(root).map_or_else(|_| root.into(), |project| project.root);
        let raw = read_disk(&root.join("design"))?;
        let (mut files, mut invalid) = as_json(&raw, &BTreeMap::new());
        let (engine, refused) = lenient_engine(&mut files)?;
        invalid.extend(refused);
        let mut store = Store {
            history: history::load(&root.join("design")).unwrap_or_else(|_| no_history()),
            root,
            files,
            raw,
            engine: RefCell::new(engine),
            trying: RefCell::default(),
            revision: Cell::new(1),
            missing: BTreeSet::new(),
            layouts: RefCell::default(),
            tagging: RefCell::default(),
            steps: Steps::default(),
            broken: invalid_text(&invalid),
            noticed: Vec::new(),
            tokens: TokenTable::default(),
        };
        store.tokens = store.read_tokens();
        store.load_assets(None);
        Ok(store)
    }

    pub fn design(&self) -> PathBuf {
        self.root.join("design")
    }

    fn read_tokens(&self) -> TokenTable {
        self.file("tokens.json")
            .map(tokens::read)
            .unwrap_or_default()
    }

    /// Goes up whenever a picture of the project could look different.
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    fn touched(&self) {
        self.revision.set(self.revision.get() + 1);
    }

    pub fn files(&self) -> &BTreeMap<String, Value> {
        &self.files
    }

    pub fn engine(&self) -> RefMut<'_, Engine> {
        self.engine.borrow_mut()
    }

    pub fn project(&self) -> Ref<'_, Project> {
        Ref::map(self.engine.borrow(), Engine::project)
    }

    pub fn manifest(&self) -> Ref<'_, Manifest> {
        Ref::map(self.engine.borrow(), |engine| &engine.project().manifest)
    }

    pub fn flows(&self) -> Flows {
        self.project().flows.clone()
    }

    /// How to tag a layer in the project's own code, once it names a framework.
    pub fn tagging(&self, screen: &str) -> Option<Tagging> {
        let project = self.project();
        let target = ExportTarget::from(*project.manifest.targets.first()?);
        let key = format!("{target:?} {}", project.manifest.id_tag_prefix);
        if let Some((known, tagging)) = &*self.tagging.borrow()
            && *known == key
        {
            return Some(tagging.clone());
        }
        let assets = DiskAssets::new(project.design_dir());
        let place = ScreenRef::parse(screen).ok()?;
        let bundle = build_context(&project, &place, target, None, &assets).ok()?;
        *self.tagging.borrow_mut() = Some((key, bundle.tagging.clone()));
        Some(bundle.tagging)
    }

    pub fn screens(&self) -> Vec<String> {
        crate::logic::screens::screen_ids(&self.files, "screens")
    }

    pub fn components(&self) -> Vec<String> {
        crate::logic::screens::screen_ids(&self.files, "components")
    }

    pub fn states(&self, screen: &str) -> Vec<String> {
        self.screen(screen)
            .and_then(|file| file.get("states")?.as_object())
            .map(|states| states.keys().cloned().collect())
            .unwrap_or_default()
    }

    fn load_assets(&mut self, screens: Option<&[String]>) {
        let design = self.design();
        // A picture can bring in others, so look again until nothing new is found.
        for _ in 0..3 {
            let engine = self.engine.get_mut();
            let wanted: Vec<String> = match screens {
                Some(screens) => engine.missing_assets_in(screens),
                None => engine.missing_assets(),
            }
            .into_iter()
            .filter(|key| !self.missing.contains(key))
            .collect();
            if wanted.is_empty() {
                break;
            }
            for key in wanted {
                let photo = key
                    .strip_prefix(PHOTO_KEY_PREFIX)
                    .and_then(|key| key.strip_suffix(PHOTO_KEY_SUFFIX))
                    .and_then(protodactyl_photos::bytes);
                let found = match photo {
                    Some(bytes) => Some(bytes.to_vec()),
                    None => std::fs::read(design.join(&key)).ok(),
                };
                match found {
                    Some(bytes) => engine.add_asset(&key, &bytes),
                    None => {
                        self.missing.insert(key);
                    }
                }
            }
        }
        self.touched();
    }

    pub fn take_noticed(&mut self) -> Vec<Noticed> {
        std::mem::take(&mut self.noticed)
    }

    pub fn asset_changed(&mut self, key: &str) {
        self.engine.get_mut().remove_asset(key);
        self.missing.remove(key);
    }

    /// Reads the project again after something else wrote to it.
    pub fn reload(&mut self) -> bool {
        self.history = history::load(&self.design()).unwrap_or_else(|_| no_history());
        let before = self.revision();
        let was_broken = self.broken.is_some();
        match read_disk(&self.design()) {
            Ok(raw) => self.adopt(raw),
            Err(error) => self.broken = Some(described(&error)),
        }
        self.missing.clear();
        self.load_assets(None);
        self.revision() != before || was_broken != self.broken.is_some()
    }

    fn adopt(&mut self, raw: BTreeMap<String, Vec<u8>>) {
        self.restore();
        let (mut files, mut invalid) = as_json(&raw, &self.files);
        let mut changed = Map::new();
        for (path, value) in &files {
            if self.files.get(path) != Some(value) {
                changed.insert(path.clone(), value.clone());
            }
        }
        for path in self.files.keys().filter(|path| !files.contains_key(*path)) {
            changed.insert(path.clone(), Value::Null);
        }
        if !changed.is_empty() {
            let text = Value::Object(changed.clone()).to_string();
            if self.engine.get_mut().update_files(&text).is_err() {
                // Take what can be taken, one file at a time.
                let refused: Vec<(String, String)> = changed
                    .iter()
                    .filter_map(|(path, value)| {
                        let one = Map::from_iter([(path.clone(), value.clone())]);
                        let text = Value::Object(one).to_string();
                        let error = self.engine.get_mut().update_files(&text).err()?;
                        Some((path.clone(), described(&error)))
                    })
                    .collect();
                for (path, reason) in refused {
                    changed.remove(&path);
                    match self.files.get(&path) {
                        Some(kept) => files.insert(path.clone(), kept.clone()),
                        None => files.remove(&path),
                    };
                    invalid.insert(path, reason);
                }
            }
            self.touched();
        }
        self.broken = invalid_text(&invalid);
        if !changed.is_empty() {
            let nodes = changed.iter().filter_map(|(path, value)| {
                let id = path.strip_prefix("screens/")?.strip_suffix(".json")?;
                let ids = changed_nodes(self.files.get(path), value);
                (!ids.is_empty()).then(|| (id.to_owned(), ids))
            });
            let nodes = nodes.collect();
            let files = changed.keys().cloned().collect();
            self.noticed.push(Noticed { files, nodes });
        }
        self.files = files;
        self.raw = raw;
        self.tokens = self.read_tokens();
        let screens: Vec<String> = changed
            .keys()
            .filter_map(|path| Some(path.strip_prefix("screens/")?.strip_suffix(".json")?.into()))
            .collect();
        if screens.len() < changed.len() {
            self.load_assets(None);
        } else if !screens.is_empty() {
            self.load_assets(Some(&screens));
        }
    }

    fn after_write(&mut self) {
        self.history = history::load(&self.design()).unwrap_or_else(|_| no_history());
        if let Ok(raw) = read_disk(&self.design()) {
            self.adopt(raw);
        }
    }

    /// Plans a change against the files and writes it, once more if someone else wrote first.
    pub fn write<T>(
        &mut self,
        plan: impl Fn(&Store) -> Result<(Edit, T), Refused>,
    ) -> Result<(Edit, T), Failure> {
        self.cancel_preview();
        let mut raced = false;
        let mut tries = 0;
        loop {
            let (edit, extra) = plan(self)?;
            if edit.batch.is_empty() {
                return Ok((edit, extra));
            }
            match self.commit(&edit) {
                Ok(()) => {
                    self.after_write();
                    return Ok((edit, extra));
                }
                Err(error) if error.code == ErrorCode::RevConflict && !raced => {
                    raced = true;
                    self.reload();
                    if let Some(broken) = &self.broken {
                        return Err(Failure::new(broken.clone()));
                    }
                }
                Err(error) if error.code == ErrorCode::RevConflict => {
                    return Err(Failure::new(CHANGED_BY_ANOTHER));
                }
                Err(error) if is_locked(&error) && tries < LOCK_TRIES => {
                    tries += 1;
                    std::thread::sleep(LOCK_WAIT);
                }
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn commit(&mut self, edit: &Edit) -> Result<(), ProtodactylError> {
        let ops: Vec<protodactyl_ops::Op> =
            serde_json::from_value(Value::Array(edit.batch.clone())).map_err(|error| {
                ProtodactylError::new(ErrorCode::InvalidValue, error.to_string())
            })?;
        let expect = ExpectRev::Project(project_rev(&self.raw));
        let done = undo::write(&self.root, ops.clone(), expect, &edit.label)?;
        if let Some(step) = Step::of(&edit.label, ops, &done) {
            self.steps.undo.push(step);
            if self.steps.undo.len() > undo::LIMIT {
                self.steps.undo.remove(0);
            }
            self.steps.redo.clear();
        }
        Ok(())
    }

    /// Steps back or forward through what this window changed, and says what happened.
    pub fn step(&mut self, back: bool) -> Result<String, Failure> {
        self.cancel_preview();
        let (way, verb) = if back {
            (Way::Undo, "undo")
        } else {
            (Way::Redo, "redo")
        };
        let steps = if back {
            &self.steps.undo
        } else {
            &self.steps.redo
        };
        let Some(step) = steps.last().cloned() else {
            return Ok(format!("Nothing to {verb}"));
        };
        let (mut raced, mut tries) = (false, 0);
        let other = loop {
            match undo::take(&self.root, &step, way) {
                Ok(other) => break other,
                Err(error) if error.code == ErrorCode::RevConflict && !raced => raced = true,
                Err(error) if is_locked(&error) && tries < LOCK_TRIES => {
                    tries += 1;
                    std::thread::sleep(LOCK_WAIT);
                }
                Err(error) => {
                    self.reload();
                    let raced = error.code == ErrorCode::RevConflict;
                    let refused = error.message.starts_with("can't ");
                    return Err(if raced {
                        Failure::new(format!(
                            "the project changed while {verb}ing \"{}\", press {verb} again",
                            step.label
                        ))
                    } else if refused {
                        error.into()
                    } else {
                        let error = Failure::from(error);
                        Failure::new(format!(
                            "couldn't {verb} \"{}\": {}",
                            step.label,
                            error.text()
                        ))
                    });
                }
            }
        };
        let (from, to) = if back {
            (&mut self.steps.undo, &mut self.steps.redo)
        } else {
            (&mut self.steps.redo, &mut self.steps.undo)
        };
        from.pop();
        let returns = other.is_some();
        to.extend(other);
        self.after_write();
        let done = format!("{}: {}", if back { "Undo" } else { "Redo" }, step.label);
        Ok(match (returns, back) {
            (true, _) => done,
            (false, true) => format!("{done} (it cannot be redone)"),
            (false, false) => format!("{done} (it cannot be undone)"),
        })
    }

    fn restore(&self) -> bool {
        let paths = std::mem::take(&mut *self.trying.borrow_mut());
        if paths.is_empty() {
            return false;
        }
        let files: Map<String, Value> = paths
            .into_iter()
            .map(|path| {
                let file = self.files.get(&path).cloned().unwrap_or(Value::Null);
                (path, file)
            })
            .collect();
        let text = Value::Object(files).to_string();
        let restored = self.engine.borrow_mut().update_files(&text);
        debug_assert!(restored.is_ok(), "{restored:?}");
        self.touched();
        true
    }

    fn attempt(&self, batch: &[Op]) -> Result<(), ProtodactylError> {
        let text = serde_json::to_string(batch).unwrap_or_default();
        let changed = self.engine.borrow_mut().apply(&text)?;
        let paths = changed.as_object().into_iter().flat_map(Map::keys).cloned();
        self.trying.borrow_mut().extend(paths);
        self.touched();
        Ok(())
    }

    /// Shows a change that is not written yet, as while dragging.
    pub fn preview(&self, batch: &[Op]) {
        self.restore();
        if !batch.is_empty() {
            let _ = self.attempt(batch);
        }
    }

    pub fn cancel_preview(&self) {
        self.restore();
    }

    pub fn layout(&self, canvas: &Canvas) -> Result<Rc<LayoutResult>, String> {
        let key = format!("{canvas:?}");
        let revision = self.revision();
        if let Some((known, layout)) = self.layouts.borrow().get(&key)
            && *known == revision
        {
            return Ok(layout.clone());
        }
        let mut engine = self.engine.borrow_mut();
        let value = match canvas {
            Canvas::Screen(request) => engine.layout(
                &request.screen,
                request.state.as_deref(),
                request.mode.as_deref(),
                request.device.as_deref(),
            ),
            Canvas::Component { id, mode, all } => engine
                .component_layout(id, mode.as_deref(), *all)
                .map(|mut value| {
                    let mut layout = value["layout"].take();
                    layout["total"] = value["total"].take();
                    layout
                }),
        }
        .map_err(|error| described(&error))?;
        let layout: LayoutResult =
            serde_json::from_value(value).map_err(|error| error.to_string())?;
        let layout = Rc::new(layout);
        let mut layouts = self.layouts.borrow_mut();
        layouts.retain(|_, (known, _)| *known == revision);
        layouts.insert(key, (revision, layout.clone()));
        Ok(layout)
    }

    /// How round the corners of the device are that a screen is shown on.
    pub fn corner(&self, canvas: &Canvas) -> Option<f64> {
        let Canvas::Screen(request) = canvas else {
            return None;
        };
        let layout = self.engine.borrow_mut().framed_layout(
            &request.screen,
            request.state.as_deref(),
            request.mode.as_deref(),
            request.device.as_deref(),
        );
        layout.ok()?.get("frameRadius")?.as_f64()
    }

    pub fn render(&self, canvas: &Canvas, scale: f64, framed: bool) -> Result<Image, String> {
        let mut engine = self.engine.borrow_mut();
        match canvas {
            Canvas::Screen(request) => engine.render(
                &request.screen,
                request.state.as_deref(),
                request.mode.as_deref(),
                request.device.as_deref(),
                scale,
                framed,
            ),
            Canvas::Component { id, mode, all } => {
                engine.render_component(id, mode.as_deref(), scale, *all)
            }
        }
        .map_err(|error| described(&error))
    }
}

fn is_locked(error: &ProtodactylError) -> bool {
    let reason = error
        .details
        .as_ref()
        .and_then(|details| details.get("reason"));
    reason.is_some_and(|reason| reason == "write_locked")
}

impl View for Store {
    fn file(&self, path: &str) -> Option<&Value> {
        self.files.get(path)
    }

    fn lay(&self, request: &LayoutRequest, tried: &[Op]) -> Option<LayoutNode> {
        self.restore();
        if !tried.is_empty() {
            self.attempt(tried).ok()?;
        }
        let layout = self.layout(&Canvas::Screen(request.clone())).ok();
        self.restore();
        layout.map(|layout| layout.root.clone())
    }
}

/// Where in the project a problem is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    Screen { id: String, node: Option<String> },
    Component(String),
    Tokens(Option<String>),
    Flows,
}

impl Store {
    pub fn spot(&self, file: &str, at: Option<&str>) -> Option<Spot> {
        let named = |folder: &str| file.strip_prefix(folder)?.strip_suffix(".json");
        if let Some(id) = named("screens/") {
            let root = self.file(&screen_path(id))?.get("root")?;
            let tail = at.map(|at| at.split_once('/').map_or(at, |(_, tail)| tail));
            let node = tail
                .and_then(|tail| tail.split(['.', '[']).next())
                .filter(|node| crate::logic::value::find(root, node).is_some());
            return Some(Spot::Screen {
                id: id.into(),
                node: node.map(str::to_owned),
            });
        }
        if let Some(id) = named("components/") {
            return self
                .file(&component_path(id))
                .map(|_| Spot::Component(id.into()));
        }
        match file {
            "tokens.json" => Some(Spot::Tokens(at.map(str::to_owned))),
            "flows.json" => Some(Spot::Flows),
            _ => None,
        }
    }
}
