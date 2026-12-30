use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use protodactyl_layout::{LayoutTree, inspect_json, layout_screen};
use protodactyl_model::{
    Assets, Component, ErrorCode, Manifest, NodeKind, Project, ProtodactylError, ResolvedNode,
    ResolvedPaint, ResolvedScreen, Result, Screen, ScreenRef, SrcKind, Trigger, classify_src,
    photo_key, resolve_screen,
};
use protodactyl_motion::Scene;
use protodactyl_ops::{Op, apply_ops};
use protodactyl_render::photo::photo_warning_strings;
use protodactyl_render::{Image, RenderOptions, render_image};
use protodactyl_text::FontSet;
use serde_json::{Value, json};

use crate::stage::{Cast, Stage};

#[derive(Default)]
pub(crate) struct Store {
    files: BTreeMap<String, Vec<u8>>,
}

impl Assets for Store {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }
}

const LAYOUT_CACHE_BYTES: usize = 32 * 1024 * 1024;
const LAYOUT_NODE_COST: usize = 4096;

type LayoutKey = (String, Option<String>, Option<String>, Option<String>);

pub struct Engine {
    project: Project,
    assets: Store,
    fonts: Option<FontSet>,
    layouts: BTreeMap<LayoutKey, (ResolvedScreen, LayoutTree, usize)>,
    layout_bytes: usize,
    canonical: Option<BTreeMap<String, Vec<u8>>>,
    warnings: Vec<String>,
    edition: u64,
    pub stage: Stage,
}

pub fn error_value(error: &ProtodactylError) -> Value {
    json!({
        "code": error.code,
        "message": error.message,
        "hint": error.hint,
    })
}

pub fn internal_error_value(message: &str) -> Value {
    json!({"code": ErrorCode::Internal, "message": message, "hint": Value::Null})
}

fn parse_error(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::ParseError, message)
        .with_hint("pass the files object of GET /api/project")
}

fn file_entries(files_json: &str) -> Result<Vec<(String, Option<Vec<u8>>)>> {
    let value: Value = serde_json::from_str(files_json)
        .map_err(|error| parse_error(format!("cannot parse project files: {error}")))?;
    let Some(entries) = value.as_object() else {
        return Err(parse_error("project files must be a JSON object"));
    };
    let mut files = Vec::new();
    for (path, content) in entries {
        if content.is_null() {
            files.push((path.clone(), None));
            continue;
        }
        let bytes =
            serde_json::to_vec(content).map_err(|error| parse_error(format!("{path}: {error}")))?;
        files.push((path.clone(), Some(bytes)));
    }
    Ok(files)
}

fn build_project(files_json: &str) -> Result<Project> {
    let files = file_entries(files_json)?
        .into_iter()
        .filter_map(|(path, bytes)| bytes.map(|bytes| (path, bytes)))
        .collect();
    Project::from_files(files, PathBuf::new())
}

fn parse_ops(ops_json: &str) -> Result<Vec<Op>> {
    serde_json::from_str(ops_json).map_err(|error| {
        let code = if error.is_data() {
            ErrorCode::InvalidValue
        } else {
            ErrorCode::ParseError
        };
        ProtodactylError::new(code, format!("cannot read ops: {error}"))
            .with_hint("pass a JSON array of ops")
    })
}

fn affects_every_screen(path: &str) -> bool {
    path == "protodactyl.json" || path == "tokens.json" || path.starts_with("components/")
}

fn font_files(manifest: &Manifest) -> BTreeSet<&str> {
    manifest
        .fonts
        .iter()
        .flat_map(|decl| decl.files.iter().map(String::as_str))
        .collect()
}

fn collect_assets(node: &ResolvedNode, into: &mut BTreeSet<String>) {
    if matches!(node.kind, NodeKind::Image | NodeKind::Icon)
        && let Some(src) = &node.src
        && !src.is_empty()
        && classify_src(node.kind, src) == SrcKind::Asset
    {
        into.insert(format!("assets/{src}"));
    }
    if let Some(ResolvedPaint::Image { src, .. }) = &node.fill
        && !src.is_empty()
        && classify_src(NodeKind::Image, src) == SrcKind::Asset
    {
        into.insert(format!("assets/{src}"));
    }
    if let Some(ResolvedPaint::Photo { id, .. }) = &node.fill {
        into.insert(photo_key(id));
    }
    for child in &node.children {
        collect_assets(child, into);
    }
}

const PLATFORM_DEVICES: [&str; 2] = ["iphone-15", "pixel-8"];

fn asset_devices<'a>(manifest: &'a Manifest, screen: &'a Screen) -> BTreeSet<&'a str> {
    let mut devices: BTreeSet<&str> = manifest
        .devices
        .iter()
        .map(|device| device.id.as_str())
        .collect();
    devices.insert(manifest.default_device.as_str());
    if let Some(device) = screen.device.as_deref() {
        devices.insert(device);
    }
    devices.extend(PLATFORM_DEVICES);
    devices
}

fn count_boxes(node: &protodactyl_layout::LayoutBox) -> usize {
    1 + node.children.iter().map(count_boxes).sum::<usize>()
}

fn screen_ref(screen: &str, state: Option<&str>) -> Result<ScreenRef> {
    match state {
        Some(state) if !state.is_empty() => ScreenRef::parse(&format!("{screen}@{state}")),
        _ => ScreenRef::parse(screen),
    }
}

impl Engine {
    pub fn new(files_json: &str) -> Result<Engine> {
        let project = build_project(files_json)?;
        Ok(Engine {
            project,
            assets: Store::default(),
            fonts: None,
            layouts: BTreeMap::new(),
            layout_bytes: 0,
            canonical: None,
            warnings: Vec::new(),
            edition: 0,
            stage: Stage::default(),
        })
    }

    pub fn add_asset(&mut self, path: &str, bytes: &[u8]) {
        if font_files(&self.project.manifest).contains(path) {
            self.fonts = None;
            self.clear_layouts();
        }
        self.assets.files.insert(path.to_string(), bytes.to_vec());
    }

    pub fn remove_asset(&mut self, path: &str) {
        if self.assets.files.remove(path).is_some() {
            if font_files(&self.project.manifest).contains(path) {
                self.fonts = None;
            }
            self.clear_layouts();
        }
    }

    pub fn update(&mut self, files_json: &str) -> Result<()> {
        let project = build_project(files_json)?;
        if project.manifest.fonts != self.project.manifest.fonts {
            self.fonts = None;
        }
        self.project = project;
        self.canonical = None;
        self.clear_layouts();
        Ok(())
    }

    pub fn files(&mut self) -> BTreeMap<String, Vec<u8>> {
        self.canonical_files().clone()
    }

    fn canonical_files(&mut self) -> &BTreeMap<String, Vec<u8>> {
        self.canonical.get_or_insert_with(|| self.project.files())
    }

    pub fn cached_layouts(&self, screen: &str) -> usize {
        self.layouts.keys().filter(|key| key.0 == screen).count()
    }

    fn invalidate<'a>(&mut self, paths: impl Iterator<Item = &'a str> + Clone) {
        if paths.clone().any(affects_every_screen) {
            self.clear_layouts();
            return;
        }
        let screens: Vec<&str> = paths
            .filter_map(|path| path.strip_prefix("screens/")?.strip_suffix(".json"))
            .collect();
        if screens.is_empty() {
            return;
        }
        self.edition += 1;
        let mut freed = 0;
        self.layouts.retain(|key, entry| {
            let keep = !screens.contains(&key.0.as_str());
            if !keep {
                freed += entry.2;
            }
            keep
        });
        self.layout_bytes = self.layout_bytes.saturating_sub(freed);
    }

    pub fn update_files(&mut self, files_json: &str) -> Result<()> {
        let given = file_entries(files_json)?;
        let mut merged = self.canonical_files().clone();
        for (path, bytes) in &given {
            match bytes {
                Some(bytes) => merged.insert(path.clone(), bytes.clone()),
                None => merged.remove(path),
            };
        }
        let project = Project::from_files(merged, PathBuf::new())?;
        if project.manifest.fonts != self.project.manifest.fonts {
            self.fonts = None;
        }
        self.project = project;
        self.canonical = None;
        self.invalidate(given.iter().map(|(path, _)| path.as_str()));
        Ok(())
    }

    pub fn apply(&mut self, ops_json: &str) -> Result<Value> {
        let ops = parse_ops(ops_json)?;
        self.canonical_files();
        let mut next = self.project.clone();
        apply_ops(&mut next, &ops)?;
        let after = next.files();
        let before = self.canonical.as_ref().expect("canonical files cached");
        let mut changed = serde_json::Map::new();
        for (path, bytes) in &after {
            if before.get(path) != Some(bytes) {
                let text = String::from_utf8(bytes.clone()).map_err(|error| {
                    ProtodactylError::new(ErrorCode::Internal, format!("{path}: {error}"))
                })?;
                changed.insert(path.clone(), Value::String(text));
            }
        }
        for path in before.keys() {
            if !after.contains_key(path) {
                changed.insert(path.clone(), Value::Null);
            }
        }
        if next.manifest.fonts != self.project.manifest.fonts {
            self.fonts = None;
        }
        self.project = next;
        self.canonical = Some(after);
        self.invalidate(changed.keys().map(String::as_str));
        Ok(Value::Object(changed))
    }

    pub fn fonts_cached(&self) -> bool {
        self.fonts.is_some()
    }

    pub fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }

    pub fn missing_assets(&self) -> Vec<String> {
        self.missing_in(None)
    }

    pub fn missing_assets_in(&self, screens: &[String]) -> Vec<String> {
        self.missing_in(Some(screens))
    }

    fn missing_in(&self, only: Option<&[String]>) -> Vec<String> {
        let mut needed: BTreeSet<String> = font_files(&self.project.manifest)
            .into_iter()
            .map(str::to_string)
            .collect();
        let manifest = &self.project.manifest;
        let modes: Vec<Option<&str>> = if self.project.tokens.modes.is_empty() {
            vec![None]
        } else {
            self.project
                .tokens
                .modes
                .iter()
                .map(|mode| Some(mode.as_str()))
                .collect()
        };
        for (id, screen) in &self.project.screens {
            if only.is_some_and(|only| !only.iter().any(|wanted| wanted == id)) {
                continue;
            }
            let devices = asset_devices(manifest, screen);
            let states =
                std::iter::once(None).chain(screen.states.keys().map(|key| Some(key.as_str())));
            for state in states {
                let Ok(sref) = screen_ref(id, state) else {
                    continue;
                };
                for mode in &modes {
                    for device in &devices {
                        if let Ok(resolved) =
                            resolve_screen(&self.project, &sref, *mode, Some(device))
                        {
                            collect_assets(&resolved.root, &mut needed);
                        }
                    }
                }
            }
        }
        if only.is_none() {
            self.collect_preview_assets(&modes, &mut needed);
        }
        needed
            .into_iter()
            .filter(|path| !self.assets.files.contains_key(path))
            .collect()
    }

    fn collect_preview_assets(&self, modes: &[Option<&str>], needed: &mut BTreeSet<String>) {
        if self.project.components.is_empty() {
            return;
        }
        let Ok(sref) = screen_ref(PREVIEW_SCREEN, None) else {
            return;
        };
        let mut project = self.project.clone();
        for id in self.project.components.keys() {
            for all in [false, true] {
                let Some(screen) = self
                    .component_screen(id, all)
                    .ok()
                    .and_then(|value| serde_json::from_value::<Screen>(value).ok())
                else {
                    continue;
                };
                project.screens.insert(PREVIEW_SCREEN.to_string(), screen);
                for mode in modes {
                    if let Ok(resolved) = resolve_screen(&project, &sref, *mode, None) {
                        collect_assets(&resolved.root, needed);
                    }
                }
            }
        }
    }

    fn ensure_fonts(&mut self) -> Result<()> {
        if self.fonts.is_none() {
            let fonts = FontSet::from_project(&self.project.manifest, &self.assets)
                .map_err(|error| error.with_hint("add the font file with Session.add_asset"))?;
            self.fonts = Some(fonts);
        }
        Ok(())
    }

    fn clear_layouts(&mut self) {
        self.edition += 1;
        self.layouts.clear();
        self.layout_bytes = 0;
    }

    fn prepare(
        &mut self,
        screen: &str,
        state: Option<&str>,
        mode: Option<&str>,
        device: Option<&str>,
    ) -> Result<LayoutKey> {
        let key: LayoutKey = (
            screen.to_string(),
            state.map(str::to_string),
            mode.map(str::to_string),
            device.map(str::to_string),
        );
        if self.layouts.contains_key(&key) {
            return Ok(key);
        }
        let sref = screen_ref(screen, state)?;
        let resolved = resolve_screen(&self.project, &sref, mode, device)?;
        self.ensure_fonts()?;
        let fonts = self.fonts.as_mut().expect("fonts ensured");
        let tree = layout_screen(&resolved, fonts)?;
        let cost = count_boxes(&tree.root) * LAYOUT_NODE_COST;
        if self.layout_bytes + cost > LAYOUT_CACHE_BYTES {
            self.clear_layouts();
        }
        self.layout_bytes += cost;
        self.layouts.insert(key.clone(), (resolved, tree, cost));
        Ok(key)
    }

    pub fn layout(
        &mut self,
        screen: &str,
        state: Option<&str>,
        mode: Option<&str>,
        device: Option<&str>,
    ) -> Result<Value> {
        let key = self.prepare(screen, state, mode, device)?;
        let (resolved, tree, _) = &self.layouts[&key];
        inspect_json(resolved, tree, None)
    }

    pub fn framed_layout(
        &mut self,
        screen: &str,
        state: Option<&str>,
        mode: Option<&str>,
        device: Option<&str>,
    ) -> Result<Value> {
        let mut layout = self.layout(screen, state, mode, device)?;
        let key = self.prepare(screen, state, mode, device)?;
        layout["frameRadius"] = json!(self.layouts[&key].0.device.frame_radius.unwrap_or(0.0));
        Ok(layout)
    }

    pub fn render(
        &mut self,
        screen: &str,
        state: Option<&str>,
        mode: Option<&str>,
        device: Option<&str>,
        scale: f64,
        frame: bool,
    ) -> Result<Image> {
        self.warnings.clear();
        let key = self.prepare(screen, state, mode, device)?;
        let (resolved, tree, _) = &self.layouts[&key];
        let fonts = self.fonts.as_mut().expect("fonts ensured");
        let options = RenderOptions {
            scale,
            frame,
            system_ui: frame,
            ..RenderOptions::default()
        };
        let image = render_image(resolved, tree, fonts, &self.assets, &options)?;
        fonts.take_warnings();
        self.warnings = photo_warning_strings(resolved);
        Ok(image)
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    pub fn edition(&self) -> u64 {
        self.edition
    }

    fn scene(&mut self, screen: &str, state: Option<&str>, cast: &Cast) -> Result<Arc<Scene>> {
        let key = self.prepare(screen, state, cast.mode.as_deref(), cast.device.as_deref())?;
        let (resolved, tree, _) = self.layouts[&key].clone();
        let touchable = self
            .project
            .flows
            .links
            .iter()
            .filter(|link| link.on != Trigger::AfterDelay && link.from.screen.to_string() == screen)
            .map(|link| {
                let path: Vec<String> = link.from.path.iter().map(ToString::to_string).collect();
                path.join("/")
            })
            .collect();
        let fonts = self.fonts.as_mut().expect("fonts ensured");
        let assets = &self.assets;
        Scene::build(
            resolved,
            tree,
            cast.scale,
            touchable,
            cast.framed,
            fonts,
            assets,
        )
        .map(Arc::new)
    }

    pub fn play(&mut self, cast: &Cast, now: f64) -> Result<()> {
        let edition = self.edition;
        self.stage.refresh(cast, edition);
        let mut wanted = vec![(cast.screen.clone(), cast.state.clone())];
        for overlay in &cast.overlays {
            wanted.push((overlay.screen.clone(), overlay.state.clone()));
        }
        let mut scenes = Vec::new();
        for (at, (screen, state)) in wanted.into_iter().enumerate() {
            let key = (screen, state, at == 0);
            let scene = match self.stage.scene(&key) {
                Some(scene) => scene,
                None => {
                    let cast = Cast {
                        framed: cast.framed && at == 0,
                        ..cast.clone()
                    };
                    let scene = self.scene(&key.0, key.1.as_deref(), &cast)?;
                    self.stage.keep(key, scene.clone());
                    scene
                }
            };
            scenes.push(scene);
        }
        self.ensure_fonts()?;
        let fonts = self.fonts.as_mut().expect("fonts ensured");
        self.stage.show(scenes, cast, now, fonts, &self.assets)
    }

    pub fn component_variants(&self, id: &str) -> Result<Vec<BTreeMap<String, Value>>> {
        Ok(variant_combinations(self.project.component(id)?))
    }

    pub fn component_screen(&self, id: &str, all: bool) -> Result<Value> {
        let component = self.project.component(id)?;
        let combos = if all {
            variant_combinations(component)
        } else {
            vec![default_variant(component)]
        };
        let children: Vec<Value> = combos
            .iter()
            .enumerate()
            .map(|(index, combo)| {
                json!({
                    "id": format!("v{index}"),
                    "type": "instance",
                    "component": id,
                    "variant": combo,
                })
            })
            .collect();
        let mut root = json!({
            "id": "root",
            "type": "frame",
            "layout": {"mode": "wrap", "gap": PREVIEW_GAP, "padding": PREVIEW_GAP},
            "size": {"w": "fill", "h": "hug"},
            "children": children,
        });
        if self.project.tokens.get(PREVIEW_BACKDROP_TOKEN).is_some() {
            root["fill"] = json!(format!("{{{PREVIEW_BACKDROP_TOKEN}}}"));
        }
        Ok(json!({
            "schema": "protodactyl/1",
            "id": PREVIEW_SCREEN,
            "root": root,
        }))
    }

    fn with_preview<T>(
        &mut self,
        id: &str,
        all: bool,
        work: impl FnOnce(&mut Engine) -> Result<T>,
    ) -> Result<T> {
        let value = self.component_screen(id, all)?;
        let screen: Screen = serde_json::from_value(value).map_err(|error| {
            ProtodactylError::new(ErrorCode::Internal, format!("component preview: {error}"))
        })?;
        let previous = self
            .project
            .screens
            .insert(PREVIEW_SCREEN.to_string(), screen);
        self.invalidate(std::iter::once(PREVIEW_PATH));
        let outcome = work(self);
        match previous {
            Some(previous) => self
                .project
                .screens
                .insert(PREVIEW_SCREEN.to_string(), previous),
            None => self.project.screens.remove(PREVIEW_SCREEN),
        };
        self.invalidate(std::iter::once(PREVIEW_PATH));
        outcome
    }

    pub fn component_layout(&mut self, id: &str, mode: Option<&str>, all: bool) -> Result<Value> {
        let variants = self.component_variants(id)?;
        let variants = if all {
            variants
        } else {
            variants.into_iter().take(1).collect()
        };
        let total = if all {
            all_combinations(self.project.component(id)?).len()
        } else {
            1
        };
        let layout = self.with_preview(id, all, |engine| {
            engine.layout(PREVIEW_SCREEN, None, mode, None)
        })?;
        Ok(json!({"variants": variants, "total": total, "layout": layout}))
    }

    pub fn render_component(
        &mut self,
        id: &str,
        mode: Option<&str>,
        scale: f64,
        all: bool,
    ) -> Result<Image> {
        self.with_preview(id, all, |engine| {
            engine.render(PREVIEW_SCREEN, None, mode, None, scale, false)
        })
    }
}

const PREVIEW_SCREEN: &str = "component-preview";
const PREVIEW_PATH: &str = "screens/component-preview.json";
const PREVIEW_GAP: u32 = 32;
const PREVIEW_BACKDROP_TOKEN: &str = "color.surface";
const PREVIEW_LIMIT: usize = 64;

fn default_variant(component: &Component) -> BTreeMap<String, Value> {
    component
        .variants
        .iter()
        .filter_map(|(key, values)| values.first().map(|value| (key.clone(), value.clone())))
        .collect()
}

fn variant_combinations(component: &Component) -> Vec<BTreeMap<String, Value>> {
    let mut combos = all_combinations(component);
    combos.truncate(PREVIEW_LIMIT);
    combos
}

fn all_combinations(component: &Component) -> Vec<BTreeMap<String, Value>> {
    let defaults = default_variant(component);
    let mut combos = vec![defaults];
    for rule in &component.variant_rules {
        let mut partial: Vec<BTreeMap<String, Value>> = vec![BTreeMap::new()];
        for (key, values) in &component.variants {
            let choices: Vec<Value> = match rule.when.get(key) {
                Some(value) => vec![value.clone()],
                None => values.clone(),
            };
            partial = partial
                .into_iter()
                .flat_map(|prefix| {
                    choices.iter().map(move |choice| {
                        let mut next = prefix.clone();
                        next.insert(key.clone(), choice.clone());
                        next
                    })
                })
                .collect();
        }
        for mut combo in partial {
            for (key, value) in &rule.when {
                combo.entry(key.clone()).or_insert_with(|| value.clone());
            }
            if !combos.contains(&combo) {
                combos.push(combo);
            }
        }
    }
    combos
}

#[cfg(test)]
mod tests {
    use protodactyl_model::{Manifest, Screen, from_json_bytes};

    use super::asset_devices;

    #[test]
    fn both_platform_forms_are_resolved_for_a_one_platform_project() {
        let manifest: Manifest = from_json_bytes(
            br#"{"schema":"protodactyl/1","name":"One","defaultDevice":"iphone-15","targets":["flutter"],"fonts":[]}"#,
            "protodactyl.json",
        )
        .unwrap();
        let screen: Screen = from_json_bytes(
            br#"{"schema":"protodactyl/1","id":"one","name":"One","root":{"id":"root","type":"frame"}}"#,
            "one",
        )
        .unwrap();
        let devices: Vec<&str> = asset_devices(&manifest, &screen).into_iter().collect();
        assert_eq!(devices, ["iphone-15", "pixel-8"]);
    }
}
