use protodactyl_model::manifest::Target;
use protodactyl_model::{CapturedStyle, Element, ErrorCode, ProtodactylError, Result, StyleSource};

use super::insets::{Insets, integers};

fn failed(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::CaptureFailed, message)
}

struct Raw {
    class: String,
    resource_id: String,
    text: String,
    description: String,
    bounds: Option<[i64; 4]>,
    clickable: bool,
    checkable: bool,
    scrollable: bool,
    visible: bool,
    children: Vec<Raw>,
}

impl Raw {
    fn simple_class(&self) -> &str {
        self.class.rsplit('.').next().unwrap_or(&self.class)
    }

    fn carries_text(&self) -> bool {
        !self.text.is_empty()
            || !self.description.is_empty()
            || self.children.iter().any(Raw::carries_text)
    }

    fn has_text_child(&self) -> bool {
        self.children.iter().any(Raw::carries_text)
    }
}

fn flag(node: roxmltree::Node, name: &str) -> bool {
    node.attribute(name) == Some("true")
}

fn raw_from(node: roxmltree::Node) -> Raw {
    Raw {
        class: node.attribute("class").unwrap_or_default().to_string(),
        resource_id: node
            .attribute("resource-id")
            .unwrap_or_default()
            .to_string(),
        text: node.attribute("text").unwrap_or_default().to_string(),
        description: node
            .attribute("content-desc")
            .unwrap_or_default()
            .to_string(),
        bounds: node
            .attribute("bounds")
            .map(integers)
            .filter(|numbers| numbers.len() == 4)
            .map(|numbers| [numbers[0], numbers[1], numbers[2], numbers[3]]),
        clickable: flag(node, "clickable"),
        checkable: flag(node, "checkable"),
        scrollable: flag(node, "scrollable"),
        visible: node.attribute("visible-to-user") != Some("false"),
        children: node
            .children()
            .filter(|child| child.is_element() && child.has_tag_name("node"))
            .map(raw_from)
            .collect(),
    }
}

fn hierarchy_text(xml: &[u8]) -> Result<String> {
    let text = String::from_utf8_lossy(xml);
    let start = text
        .find("<?xml")
        .or_else(|| text.find("<hierarchy"))
        .ok_or_else(|| {
            let head: String = text.trim().chars().take(80).collect();
            failed(format!("the uiautomator dump has no hierarchy: {head}"))
        })?;
    let tail = &text[start..];
    let end = match tail.rfind("</hierarchy>") {
        Some(at) => at + "</hierarchy>".len(),
        None => tail.rfind('>').map_or(tail.len(), |at| at + 1),
    };
    Ok(tail[..end].to_string())
}

fn read_roots(xml: &[u8]) -> Result<Vec<Raw>> {
    let text = hierarchy_text(xml)?;
    let document = roxmltree::Document::parse(&text)
        .map_err(|error| failed(format!("the uiautomator dump is not valid XML: {error}")))?;
    Ok(document
        .root_element()
        .children()
        .filter(|child| child.is_element() && child.has_tag_name("node"))
        .map(raw_from)
        .collect())
}

fn read_tree(xml: &[u8]) -> Result<Vec<Raw>> {
    let roots = read_roots(xml)?;
    if roots.is_empty() {
        return Err(failed("the uiautomator dump has no UI elements").with_hint(
            "the screen may be locked, off or animating; unlock the phone, then retry",
        ));
    }
    Ok(roots)
}

fn role_of(raw: &Raw) -> &'static str {
    let simple = raw.simple_class();
    if simple.contains("Switch") {
        "switch"
    } else if simple.contains("CheckBox") || raw.checkable {
        "checkbox"
    } else if simple.ends_with("EditText") {
        "textfield"
    } else if simple.ends_with("Button") {
        "button"
    } else if simple.ends_with("ImageView") {
        "image"
    } else if raw.clickable && !raw.has_text_child() {
        "button"
    } else {
        "none"
    }
}

fn strip_package(resource_id: &str) -> Option<String> {
    let id = match resource_id.rsplit_once(":id/") {
        Some((_, rest)) => rest,
        None => resource_id,
    };
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

struct Context {
    density: f64,
    insets: Insets,
    screen: (i64, i64),
}

impl Context {
    fn inside_bars(&self, bounds: [i64; 4]) -> bool {
        let [x1, y1, x2, y2] = bounds.map(|value| value as f64);
        let (width, height) = (self.screen.0 as f64, self.screen.1 as f64);
        (self.insets.top > 0.0 && y2 <= self.insets.top)
            || (self.insets.left > 0.0 && x2 <= self.insets.left)
            || (self.insets.bottom > 0.0 && y1 >= height - self.insets.bottom)
            || (self.insets.right > 0.0 && x1 >= width - self.insets.right)
    }

    fn dp(&self, bounds: [i64; 4]) -> [f64; 4] {
        let d = self.density;
        let [x1, y1, x2, y2] = bounds.map(|value| value as f64);
        [
            round2(x1 / d),
            round2(y1 / d),
            round2((x2 - x1) / d),
            round2((y2 - y1) / d),
        ]
    }
}

fn is_clipped(bounds: [i64; 4], container: [i64; 4]) -> bool {
    bounds[3] >= container[3] - 1 && bounds[1] > container[1] + 1
}

type Built = (Element, Vec<Vec<usize>>);

fn convert(raw: &Raw, context: &Context, scroll: Option<[i64; 4]>) -> Vec<Built> {
    if raw.bounds.is_some_and(|bounds| context.inside_bars(bounds)) {
        return Vec::new();
    }
    let inner_scroll = if raw.scrollable { raw.bounds } else { scroll };
    let children: Vec<Built> = raw
        .children
        .iter()
        .flat_map(|child| convert(child, context, inner_scroll))
        .collect();
    let id = strip_package(&raw.resource_id);
    let text = if !raw.text.is_empty() {
        Some(raw.text.clone())
    } else if !raw.description.is_empty()
        && !children
            .iter()
            .any(|(child, _)| element_carries_text(child))
    {
        Some(raw.description.clone())
    } else {
        None
    };
    let role = role_of(raw);
    if id.is_none() && text.is_none() && role == "none" {
        return children;
    }
    let clipped = matches!(
        (raw.bounds, scroll),
        (Some(bounds), Some(container)) if is_clipped(bounds, container)
    );
    let mut marks = Vec::new();
    if clipped {
        marks.push(Vec::new());
    } else {
        for (index, (_, inner)) in children.iter().enumerate() {
            for path in inner {
                let mut full = vec![index];
                full.extend(path);
                marks.push(full);
            }
        }
    }
    let elements = children.into_iter().map(|(child, _)| child).collect();
    vec![(
        Element {
            id,
            native_type: raw.simple_class().to_string(),
            role: role.to_string(),
            bounds: raw.bounds.map(|bounds| context.dp(bounds)),
            text,
            style: CapturedStyle::default(),
            style_source: StyleSource::None,
            visible: raw.visible,
            window: None,
            children: elements,
        },
        marks,
    )]
}

fn element_carries_text(element: &Element) -> bool {
    element.text.is_some() || element.children.iter().any(element_carries_text)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedDump {
    pub elements: Vec<Element>,
    pub clipped: Vec<Vec<usize>>,
}

pub fn parse_dump(
    xml: &[u8],
    density: f64,
    insets: Insets,
    screen_px: (i64, i64),
) -> Result<ParsedDump> {
    if density <= 0.0 || !density.is_finite() {
        return Err(failed(format!(
            "the screen density {density} is not usable"
        )));
    }
    let roots = read_tree(xml)?;
    let context = Context {
        density,
        insets,
        screen: screen_px,
    };
    let built: Vec<Built> = roots
        .iter()
        .flat_map(|root| convert(root, &context, None))
        .collect();
    let mut clipped = Vec::new();
    for (index, (_, marks)) in built.iter().enumerate() {
        for path in marks {
            let mut full = vec![index];
            full.extend(path);
            clipped.push(full);
        }
    }
    Ok(ParsedDump {
        elements: built.into_iter().map(|(element, _)| element).collect(),
        clipped,
    })
}

pub fn dump_is_unready(xml: &[u8]) -> bool {
    let Ok(roots) = read_roots(xml) else {
        return false;
    };
    if roots.is_empty() {
        return true;
    }
    let mut level = &roots;
    loop {
        match level.as_slice() {
            [only] => {
                if only.children.is_empty() {
                    return only.simple_class().ends_with("FlutterView");
                }
                level = &only.children;
            }
            _ => return false,
        }
    }
}

fn any_id(elements: &[Element]) -> bool {
    elements
        .iter()
        .any(|element| element.id.is_some() || any_id(&element.children))
}

fn resource_id_fix(target: Target) -> Option<&'static str> {
    match target {
        Target::Compose => Some(
            "set `Modifier.semantics { testTagsAsResourceId = true }` on the root so testTag values reach the device dump",
        ),
        Target::Flutter => Some("use Semantics(identifier: …) on the nodes you tag"),
        Target::Rn => {
            Some("set `testID` on the nodes you tag (no change needed in the app's setup)")
        }
        Target::Web => None,
    }
}

pub fn resource_id_note(
    target: Target,
    elements: &[Element],
    mockup_has_tags: bool,
) -> Option<String> {
    if !mockup_has_tags || any_id(elements) {
        return None;
    }
    let fix = resource_id_fix(target)?;
    Some(format!("no element has a resource-id; {fix}"))
}

pub fn resource_id_partial_note(target: Target, found: usize, tagged: usize) -> Option<String> {
    if tagged == 0 || found * 2 >= tagged {
        return None;
    }
    let fix = resource_id_fix(target)?;
    Some(format!(
        "only {found} of {tagged} tagged elements were found as resource-ids; {fix}"
    ))
}
