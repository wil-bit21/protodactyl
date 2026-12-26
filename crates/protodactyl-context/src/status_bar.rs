use std::collections::HashMap;

use protodactyl_layout::{LayoutBox, layout_screen};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    DiskAssets, Edge, ImageFit, Layout, LayoutMode, Node, NodeKind, Project, ResolvedNode,
    ResolvedPaint, ResolvedScreen, Result, Screen, ScreenRef, platform::other_form_builtin,
    resolve_screen, uses_platform_fields,
};
use protodactyl_text::FontSet;
use serde_json::{Value, json};

struct Covered {
    state: Option<String>,
    id: String,
    y: f64,
    inset: f64,
    device: String,
}

fn index<'a>(node: &'a ResolvedNode, into: &mut HashMap<&'a str, &'a ResolvedNode>) {
    into.insert(node.id.as_str(), node);
    for child in &node.children {
        index(child, into);
    }
}

fn is_content(node: &ResolvedNode, frame: &LayoutBox, width: f64, inset: f64) -> bool {
    let spans_the_screen = frame.x <= 0.5 && frame.x + frame.w >= width - 0.5;
    let reaches_past_the_bar = frame.y + frame.h >= inset - 0.5;
    let painted = node.fill.is_some() || node.stroke.is_some();
    let background = spans_the_screen
        && reaches_past_the_bar
        && !(node.kind == NodeKind::Image && node.fit == Some(ImageFit::Contain));
    match node.kind {
        NodeKind::Text | NodeKind::Icon => true,
        NodeKind::Image | NodeKind::Vector => !background,
        NodeKind::Rect | NodeKind::Ellipse | NodeKind::Line => painted && !background,
        NodeKind::Frame => painted && !background && (node.children.is_empty() || spans_the_screen),
        _ => false,
    }
}

fn highest<'a>(
    frame: &'a LayoutBox,
    nodes: &HashMap<&str, &ResolvedNode>,
    clip_top: f64,
    screen: (f64, f64),
    best: &mut Option<(f64, &'a str)>,
) {
    let Some(node) = nodes.get(frame.id.as_str()) else {
        return;
    };
    if node.opacity == 0.0 {
        return;
    }
    let shown = frame.w > 0.0 && frame.h > 0.0 && frame.y + frame.h > clip_top + 0.5;
    let top = frame.y.max(clip_top);
    if shown
        && !frame.offscreen
        && is_content(node, frame, screen.0, screen.1)
        && best.is_none_or(|(y, _)| top < y)
    {
        *best = Some((top, frame.id.as_str()));
    }
    let child_clip = if node.clip || node.scroll.is_some() {
        top
    } else {
        clip_top
    };
    for child in &frame.children {
        highest(child, nodes, child_clip, screen, best);
    }
}

fn number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

fn first_covered(resolved: &ResolvedScreen, fonts: &mut FontSet) -> Option<Covered> {
    let inset = resolved.insets[0];
    if inset <= 0.0 {
        return None;
    }
    let layout = layout_screen(resolved, fonts).ok()?;
    let mut nodes = HashMap::new();
    index(&resolved.root, &mut nodes);
    let mut best = None;
    let screen = (resolved.device.width, inset);
    highest(&layout.root, &nodes, 0.0, screen, &mut best);
    let (y, id) = best.filter(|(y, _)| y + 0.5 < inset)?;
    Some(Covered {
        state: resolved.state.clone(),
        id: id.to_string(),
        y,
        inset,
        device: resolved.device.id.clone(),
    })
}

fn devices(project: &Project, screen: &Screen) -> Vec<Option<String>> {
    let mut devices = vec![None];
    if uses_platform_fields(project, screen) {
        devices.extend(other_form_builtin(project, screen).map(Some));
    }
    devices
}

fn resolved_forms(project: &Project, stem: &str) -> Vec<Result<ResolvedScreen>> {
    let Some(screen) = project.screens.get(stem) else {
        return Vec::new();
    };
    let names: Vec<String> = std::iter::once(stem.to_string())
        .chain(screen.states.keys().map(|state| format!("{stem}@{state}")))
        .collect();
    devices(project, screen)
        .iter()
        .flat_map(|device| names.iter().map(move |name| (device, name)))
        .map(|(device, name)| {
            resolve_screen(project, &ScreenRef::parse(name)?, None, device.as_deref())
        })
        .collect()
}

fn covered_forms(project: &Project, stem: &str, fonts: &mut FontSet) -> Vec<Covered> {
    resolved_forms(project, stem)
        .iter()
        .flatten()
        .filter_map(|resolved| first_covered(resolved, fonts))
        .collect()
}

fn deepest(forms: &[Covered]) -> Option<&Covered> {
    forms.iter().reduce(|worst, form| {
        if form.inset - form.y > worst.inset - worst.y {
            form
        } else {
            worst
        }
    })
}

fn clears(project: &Project, stem: &str, fonts: &mut FontSet) -> bool {
    let forms = resolved_forms(project, stem);
    !forms.is_empty()
        && forms.iter().all(|form| {
            form.as_ref()
                .is_ok_and(|resolved| first_covered(resolved, fonts).is_none())
        })
}

fn reserve_on(node: &mut Node, default_mode: &str) -> Option<(String, String)> {
    if node.safe_area.contains(&Edge::Top) {
        return None;
    }
    let mut mode = String::new();
    if node.layout.is_none() {
        node.layout = serde_json::from_value::<Layout>(json!({"mode": default_mode})).ok();
        mode = format!("layout.mode={default_mode} ");
    }
    if node.layout.as_ref()?.mode == LayoutMode::None {
        return None;
    }
    node.safe_area.push(Edge::Top);
    let edges: Vec<&str> = [
        (Edge::Top, "top"),
        (Edge::Right, "right"),
        (Edge::Bottom, "bottom"),
        (Edge::Left, "left"),
    ]
    .into_iter()
    .filter_map(|(edge, name)| node.safe_area.contains(&edge).then_some(name))
    .collect();
    Some((mode, edges.join(",")))
}

fn frame_root_edit(project: &Project, stem: &str, fonts: &mut FontSet) -> Option<String> {
    let mut edited = project.clone();
    let root = &mut edited.screens.get_mut(stem)?.root;
    if root.r#type != NodeKind::Frame {
        return None;
    }
    let id = root.id.as_str().to_string();
    let (mode, edges) = reserve_on(root, "row")?;
    clears(&edited, stem, fonts)
        .then(|| format!("protodactyl node set {stem}/{id} {mode}safeArea={edges}"))
}

fn argument(key: &str, value: &Value) -> Option<String> {
    let text = match value {
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        Value::String(text) => {
            let read_back_as_text = serde_json::from_str::<Value>(text).is_err();
            let safe = !text.contains(['"', '$', '`', '\\', '\n']);
            (read_back_as_text && safe).then(|| text.clone())?
        }
        _ => return None,
    };
    let pair = format!("{key}={text}");
    Some(
        if pair.contains(|c: char| !(c.is_alphanumeric() || "=._-,#".contains(c))) {
            format!("\"{pair}\"")
        } else {
            pair
        },
    )
}

fn only_the_root_is_referenced(project: &Project, stem: &str, screen: &Screen) -> bool {
    let root = screen.root.id.as_str();
    screen
        .states
        .values()
        .all(|state| state.overrides.is_empty())
        && screen.annotations.iter().all(|a| a.target == root)
        && project
            .flows
            .links
            .iter()
            .filter(|link| link.from.screen.as_str() == stem)
            .all(|link| link.from.path.iter().all(|id| id.as_str() == root))
}

fn root_fill(project: &Project, stem: &str) -> Option<Option<String>> {
    let sref = ScreenRef::parse(stem).ok()?;
    let mut fills = devices(project, project.screens.get(stem)?)
        .into_iter()
        .map(|device| {
            let resolved = resolve_screen(project, &sref, None, device.as_deref()).ok()?;
            written_fill(resolved.root)
        });
    let own = fills.next()??;
    fills.all(|fill| fill.as_ref() == Some(&own)).then_some(own)
}

fn written_fill(root: ResolvedNode) -> Option<Option<String>> {
    let Some(paint) = root.fill else {
        return Some(None);
    };
    if let Some(token) = root.tokens.get("fill") {
        return Some(Some(format!("{{{token}}}")));
    }
    match paint {
        ResolvedPaint::Color(color) => Some(Some(color.to_string())),
        _ => None,
    }
}

fn wrap_instance(project: &Project, stem: &str, fonts: &mut FontSet) -> Option<String> {
    let mut edited = project.clone();
    let screen = edited.screens.get(stem)?;
    if screen.root.r#type != NodeKind::Instance
        || !screen.root.children.is_empty()
        || !screen.root.platform_set.is_empty()
        || !only_the_root_is_referenced(project, stem, screen)
    {
        return None;
    }
    let fill = root_fill(project, stem)?;
    let root = &mut edited.screens.get_mut(stem)?.root;
    let component = root.component.take()?;
    let root_id = root.id.as_str().to_string();
    let child_id = format!("{component}-content");
    if child_id == root_id {
        return None;
    }
    let mut set = "type=frame component=null".to_string();
    if let Some(fill) = fill {
        set.push_str(&format!(" {}", argument("fill", &json!(fill))?));
        root.fill = serde_json::from_value(json!(fill)).ok();
    }
    let mut child = format!(
        "protodactyl node add {stem} --parent {root_id} --type instance --id {child_id} --set component={component}"
    );
    for (name, values) in [("variant", &root.variant), ("props", &root.props)] {
        if !values.is_empty() {
            set.push_str(&format!(" \"{name}={{}}\""));
        }
        for (key, value) in values {
            child.push_str(&format!(
                " --set {}",
                argument(&format!("{name}.{key}"), value)?
            ));
        }
    }
    child.push_str(" --set size.w=fill --set size.h=fill");
    let inner: Node = serde_json::from_value(json!({
        "id": child_id,
        "type": "instance",
        "component": component,
        "variant": std::mem::take(&mut root.variant),
        "props": std::mem::take(&mut root.props),
        "size": {"w": "fill", "h": "fill"}
    }))
    .ok()?;
    root.r#type = NodeKind::Frame;
    root.children.push(inner);
    let (mode, edges) = reserve_on(root, "column")?;
    clears(&edited, stem, fonts).then(|| {
        format!("protodactyl node set {stem}/{root_id} {set} {mode}safeArea={edges} then {child}")
    })
}

fn places(project: &Project, node: &Node, component: &str, depth: usize) -> usize {
    node.walk()
        .filter_map(|inner| inner.component.as_deref())
        .map(|used| {
            if used == component {
                return 1;
            }
            match project.components.get(used) {
                Some(other) if depth < 16 => places(project, &other.base, component, depth + 1),
                _ => 0,
            }
        })
        .sum()
}

fn uses_of(project: &Project, component: &str) -> usize {
    project
        .screens
        .values()
        .map(|screen| {
            places(project, &screen.root, component, 0)
                + screen
                    .state_added_nodes()
                    .map(|(_, node)| places(project, node, component, 0))
                    .sum::<usize>()
        })
        .sum()
}

fn component_edit(project: &Project, stem: &str, fonts: &mut FontSet) -> Option<String> {
    let mut edited = project.clone();
    let root = &edited.screens.get(stem)?.root;
    if root.r#type != NodeKind::Instance {
        return None;
    }
    let id = root.component.clone()?;
    let base = &mut edited.components.get_mut(&id)?.base;
    if base.r#type != NodeKind::Frame {
        return None;
    }
    let node = base.id.as_str().to_string();
    let (mode, edges) = reserve_on(base, "row")?;
    let uses = uses_of(project, &id);
    let plural = if uses == 1 { "use" } else { "uses" };
    clears(&edited, stem, fonts).then(|| {
        format!(
            "changing every use of component {id:?} ({uses} {plural}): protodactyl component set {id} --node {node} {mode}safeArea={edges}"
        )
    })
}

fn holds(node: &Node, id: &str) -> bool {
    node.walk().any(|inner| inner.id.as_str() == id)
}

fn moves_freely(parent: &Node, child: &Node) -> bool {
    parent
        .layout
        .as_ref()
        .is_some_and(|layout| layout.mode == LayoutMode::None)
        || child.position.as_ref().is_some_and(|p| p.absolute)
}

fn has_positioned(node: &Node, id: &str) -> bool {
    node.children
        .iter()
        .find(|child| holds(child, id))
        .is_some_and(|child| moves_freely(node, child) || has_positioned(child, id))
}

fn positioned<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    let index = node.children.iter().position(|child| holds(child, id))?;
    if has_positioned(&node.children[index], id) {
        return positioned(&mut node.children[index], id);
    }
    let moves = moves_freely(node, &node.children[index]);
    moves.then(|| &mut node.children[index])
}

fn move_down(
    project: &Project,
    stem: &str,
    covered: &Covered,
    fonts: &mut FontSet,
) -> Option<String> {
    let mut edited = project.clone();
    let mut commands: Vec<String> = Vec::new();
    let mut moved: Vec<String> = Vec::new();
    let (mut id, mut shortfall) = (covered.id.clone(), covered.inset - covered.y);
    loop {
        let screen = edited.screens.get_mut(stem)?;
        let node = positioned(&mut screen.root, &id)?;
        let name = node.id.as_str().to_string();
        if moved.contains(&name) {
            return None;
        }
        let (x, y, absolute) = node
            .position
            .as_ref()
            .map_or((0.0, 0.0, false), |p| (p.x, p.y, p.absolute));
        let target = y + shortfall.ceil();
        node.position =
            serde_json::from_value(json!({"x": x, "y": target, "absolute": absolute})).ok();
        commands.push(format!(
            "protodactyl node set {stem}/{name} position.x={} position.y={}",
            number(x),
            number(target)
        ));
        moved.push(name);
        if clears(&edited, stem, fonts) {
            return Some(commands.join(" then "));
        }
        let left = covered_forms(&edited, stem, fonts);
        let next = deepest(&left)?;
        (id, shortfall) = (next.id.clone(), next.inset - next.y);
    }
}

fn words(covered: &Covered) -> String {
    let state = covered
        .state
        .as_ref()
        .map_or_else(String::new, |state| format!(" in state {state:?}"));
    let target = match covered.id.split_once('.') {
        Some((instance, _)) => format!(
            "{instance:?} (a component instance; {:?} inside it is covered)",
            covered.id
        ),
        None => format!("{:?} (or the frame that holds it)", covered.id),
    };
    format!(
        "no single command fixes this for this screen alone: move {target}{state} down by {} px, so that it starts at y {} or lower",
        number((covered.inset - covered.y).ceil()),
        number(covered.inset)
    )
}

fn hint_for(project: &Project, stem: &str, covered: &Covered, fonts: &mut FontSet) -> String {
    if let Some(command) =
        frame_root_edit(project, stem, fonts).or_else(|| move_down(project, stem, covered, fonts))
    {
        return format!("reserve the inset with: {command}");
    }
    let here = wrap_instance(project, stem, fonts).map(|commands| {
        format!("reserve the inset on this screen only, with two commands: {commands}")
    });
    let shared = component_edit(project, stem, fonts);
    match (here, shared) {
        (Some(here), Some(shared)) => format!("{here} ; or, {shared}"),
        (Some(here), None) => here,
        (None, Some(shared)) => format!("{} ; or, {shared}", words(covered)),
        (None, None) => words(covered),
    }
}

pub fn status_bar_diagnostics(project: &Project) -> Vec<Diagnostic> {
    let assets = DiskAssets::new(project.design_dir());
    let Ok(mut fonts) = FontSet::from_project(&project.manifest, &assets) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for stem in project.screens.keys() {
        let forms = covered_forms(project, stem, &mut fonts);
        let (Some(covered), Some(worst)) = (forms.first(), deepest(&forms)) else {
            continue;
        };
        let hint = hint_for(project, stem, worst, &mut fonts);
        let mut states: Vec<&str> = Vec::new();
        for state in forms.iter().filter_map(|c| c.state.as_deref()) {
            if !states.contains(&state) {
                states.push(state);
            }
        }
        let whereabouts = match (covered.state.is_some(), states.is_empty()) {
            (_, true) => String::new(),
            (true, false) => format!(" in state {}", states.join(", ")),
            (false, false) => format!(" (also in state {})", states.join(", ")),
        };
        out.push(Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::ContentUnderStatusBar,
            file: format!("screens/{stem}.json"),
            at: Some(covered.id.clone()),
            message: format!(
                "{:?} starts {} px from the top of {stem:?}{whereabouts}, inside the top {} px that the status bar and camera cutout of {} cover",
                covered.id,
                number(covered.y),
                number(covered.inset),
                covered.device
            ),
            hint: Some(hint),
        });
    }
    out
}
