use super::geometry::{Box4, Pt, pt};
use super::target::{CHANGED_BY_ANOTHER, Edit, Outcome, View, refuse};
use super::value::{num, text_at};
use protodactyl_model::{Action, FlowLink, Flows};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const CARD_MAX: (f64, f64) = (480.0, 520.0);
pub const LABEL_H: f64 = 28.0;
pub const BORDER: f64 = 1.0;
const FALLBACK: (f64, f64) = (240.0, 520.0);
const COL_GAP: f64 = 96.0;
const ROW_GAP: f64 = 24.0;
const PAD: f64 = 24.0;

/// Screens in columns by how many steps they are from the start.
pub fn columns(screens: &[String], flows: &Flows) -> Vec<Vec<String>> {
    let known: BTreeSet<&str> = screens.iter().map(String::as_str).collect();
    let Some(start) = start_screen(screens, flows, None) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::from([start.clone()]);
    let mut columns = Vec::new();
    let mut frontier = vec![start];
    while !frontier.is_empty() {
        let mut next = Vec::new();
        for id in &frontier {
            for link in flows
                .links
                .iter()
                .filter(|link| link.from.screen.as_str() == id.as_str())
            {
                if let Some(to) = target_of(link).filter(|to| known.contains(to))
                    && seen.insert(to.to_owned())
                {
                    next.push(to.to_owned());
                }
            }
        }
        columns.push(frontier);
        frontier = next;
    }
    let mut rest: Vec<String> = screens
        .iter()
        .filter(|id| !seen.contains(*id))
        .cloned()
        .collect();
    rest.sort();
    if !rest.is_empty() {
        columns.push(rest);
    }
    columns
}

/// The screen a link opens, without the state it may ask for.
pub fn target_of(link: &FlowLink) -> Option<&str> {
    matches!(link.action, Action::Navigate | Action::Overlay)
        .then(|| link.to.as_deref().map(screen_part))
        .flatten()
}

pub fn screen_part(reference: &str) -> &str {
    reference.split('@').next().unwrap_or(reference)
}

pub fn start_screen(screens: &[String], flows: &Flows, selected: Option<&str>) -> Option<String> {
    let known = |id: &&str| screens.iter().any(|screen| screen == id);
    flows
        .start
        .as_deref()
        .map(screen_part)
        .filter(known)
        .or(selected.filter(known))
        .map(str::to_owned)
        .or_else(|| screens.iter().min().cloned())
}

/// Where the mockup starts, with the state when it names one.
pub fn start_ref(screens: &[String], flows: &Flows, selected: Option<&str>) -> Option<String> {
    let screen = start_screen(screens, flows, selected)?;
    let start = flows.start.as_deref();
    Some(
        start
            .filter(|start| screen_part(start) == screen)
            .map_or(screen, str::to_owned),
    )
}

/// The state after the `@`, when a link or the start names one.
pub fn state_part(reference: &str) -> Option<&str> {
    protodactyl_motion::split_ref(reference).1
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub id: String,
    pub rect: Box4,
    /// Card pixels per screen pixel.
    pub scale: f64,
}

pub fn card_size(width: f64, height: f64) -> (f64, f64, f64) {
    let scale = 1.0_f64.min(CARD_MAX.0 / width).min(CARD_MAX.1 / height);
    (width * scale, height * scale, scale)
}

pub fn place_cards(columns: &[Vec<String>], sizes: &BTreeMap<String, (f64, f64)>) -> Vec<Card> {
    let mut cards = Vec::new();
    let mut x = PAD;
    for column in columns {
        let mut y = PAD;
        let mut widest: f64 = 0.0;
        for id in column {
            let (w, h, scale) = sizes
                .get(id)
                .map_or((FALLBACK.0, FALLBACK.1, 0.25), |(w, h)| card_size(*w, *h));
            let rect = [x, y, w + BORDER * 2.0, h + LABEL_H + BORDER * 2.0];
            y += rect[3] + ROW_GAP;
            widest = widest.max(rect[2]);
            cards.push(Card {
                id: id.clone(),
                rect,
                scale,
            });
        }
        x += widest + COL_GAP;
    }
    cards
}

pub fn board_size(cards: &[Card]) -> (f64, f64) {
    let reach = |side: usize| {
        cards
            .iter()
            .map(|card| card.rect[side] + card.rect[side + 2])
            .fold(0.0, f64::max)
            + PAD
    };
    (reach(0), reach(1))
}

pub fn edge_point(from: &Box4, to: &Box4) -> Pt {
    let middle = (to[0] + to[2] / 2.0, to[1] + to[3] / 2.0);
    if to[0] > from[0] + from[2] {
        pt(to[0], middle.1)
    } else if to[0] + to[2] < from[0] {
        pt(to[0] + to[2], middle.1)
    } else if to[1] >= from[1] {
        pt(middle.0, to[1])
    } else {
        pt(middle.0, to[1] + to[3])
    }
}

/// The middle of the part of an arrow that is outside its own card.
pub fn label_point(from: &Box4, origin: Pt, end: Pt) -> Pt {
    let leaves = |start: f64, size: f64, origin: f64, delta: f64| match delta {
        d if d > 0.0 => (start + size - origin) / d,
        d if d < 0.0 => (start - origin) / d,
        _ => f64::INFINITY,
    };
    let (dx, dy) = (end.x - origin.x, end.y - origin.y);
    let across = leaves(from[0], from[2], origin.x, dx);
    let down = leaves(from[1], from[3], origin.y, dy);
    let middle = (across.min(down).clamp(0.0, 1.0) + 1.0) / 2.0;
    pt(origin.x + dx * middle, origin.y + dy * middle)
}

pub fn name_of<T: serde::Serialize>(value: T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub const TRIGGERS: &[(&str, &str)] = &[
    ("tap", "Tap"),
    ("long-press", "Long press"),
    ("swipe-left", "Swipe left"),
    ("swipe-right", "Swipe right"),
    ("after-delay", "After a delay"),
];
pub const ACTIONS: &[(&str, &str)] = &[
    ("navigate", "Go to a screen"),
    ("back", "Go back"),
    ("overlay", "Open as overlay"),
    ("close-overlay", "Close overlay"),
    ("open-url", "Open a URL"),
    ("set-state", "Show a state"),
];
pub const POSITIONS: &[(&str, &str)] = &[
    ("", "Default (center)"),
    ("center", "Center"),
    ("top", "Top"),
    ("bottom", "Bottom"),
];
pub const TRANSITIONS: &[(&str, &str)] = &[
    ("", "Default"),
    ("push", "Push"),
    ("slide", "Slide"),
    ("modal", "Rise from below"),
    ("dissolve", "Dissolve"),
    ("smart", "Move matching layers"),
    ("expand", "Expand from layer"),
    ("zoom", "Zoom"),
    ("shared-axis", "Shared axis"),
    ("fade-through", "Fade through"),
    ("instant", "Instant"),
];
pub const DIRECTIONS: &[(&str, &str)] = &[
    ("", "Default direction"),
    ("left", "Moves left"),
    ("right", "Moves right"),
    ("up", "Moves up"),
    ("down", "Moves down"),
];
pub const EASINGS: &[(&str, &str)] = &[
    ("", "Default curve"),
    ("standard", "Standard"),
    ("emphasized", "Emphasized"),
    ("ease-out", "Ease out"),
    ("ease-in", "Ease in"),
    ("ease-in-out", "Ease in and out"),
    ("linear", "Linear"),
    ("spring", "Spring"),
    ("bounce", "Bounce"),
];
pub const CUSTOM: &str = "custom";
const DEFAULT_DURATION: u64 = 250;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkForm {
    pub on: String,
    pub action: String,
    pub to: String,
    pub url: String,
    pub state: String,
    pub position: String,
    pub transition: String,
    pub duration: String,
    pub easing: String,
    pub direction: String,
    pub delay: String,
    /// The trigger the link has now, when it exists.
    pub was: Option<String>,
}

pub fn moves(action: &str) -> bool {
    matches!(action, "navigate" | "overlay" | "set-state")
}

pub fn directed(transition: &str) -> bool {
    matches!(transition, "push" | "slide" | "modal" | "shared-axis")
}

impl LinkForm {
    pub fn of(link: Option<&Value>, on: &str) -> LinkForm {
        let text = |field: &str| {
            link.and_then(|link| text_at(link, field))
                .unwrap_or_default()
                .to_owned()
        };
        let number = |field: &str| {
            link.and_then(|link| super::value::number_at(link, field))
                .map(super::value::trim_number)
                .unwrap_or_default()
        };
        let curve = link.and_then(|link| super::value::at(link, "transition.easing"));
        LinkForm {
            on: on.into(),
            action: link
                .and_then(|link| text_at(link, "action"))
                .unwrap_or("navigate")
                .into(),
            to: text("to"),
            url: text("url"),
            state: text("state"),
            position: text("position"),
            transition: text("transition.type"),
            duration: number("transition.duration"),
            easing: if curve.is_some_and(Value::is_array) {
                CUSTOM.into()
            } else {
                text("transition.easing")
            },
            direction: text("transition.direction"),
            delay: number("delay"),
            was: link.map(|_| on.into()),
        }
    }

    /// Chooses what starts the link: shows the link already on that trigger, if there is one.
    pub fn switch(&mut self, links: &[Value], on: &str) {
        let there = links.iter().find(|link| text_at(link, "on") == Some(on));
        if there.is_some() && self.was.as_deref() != Some(on) {
            *self = LinkForm::of(there, on);
        } else {
            self.on = on.into();
        }
    }

    /// The link this form describes, keeping what the form does not show.
    pub fn build(&self, from: &str, existing: Option<&Value>) -> Result<Value, &'static str> {
        let mut link: Map<String, Value> = existing
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for key in ["to", "url", "state", "position", "transition"] {
            link.remove(key);
        }
        link.insert("from".into(), json!(from));
        link.insert("on".into(), json!(self.on));
        link.insert("action".into(), json!(self.action));
        let required = |value: &str, missing| {
            if value.trim().is_empty() {
                Err(missing)
            } else {
                Ok(json!(value.trim()))
            }
        };
        match self.action.as_str() {
            "navigate" | "overlay" => {
                link.insert(
                    "to".into(),
                    required(&self.to, "Choose the screen to go to")?,
                );
                if self.action == "overlay" && !self.position.is_empty() {
                    link.insert("position".into(), json!(self.position));
                }
            }
            "open-url" => {
                link.insert(
                    "url".into(),
                    required(&self.url, "Enter the address to open")?,
                );
            }
            "set-state" => {
                link.insert(
                    "state".into(),
                    required(&self.state, "Choose the state to show")?,
                );
            }
            _ => {}
        }
        if !self.transition.is_empty() && moves(&self.action) {
            let duration = whole(
                &self.duration,
                "Enter the transition time in milliseconds as a whole number",
            )?
            .unwrap_or(DEFAULT_DURATION);
            let mut transition = json!({"type": self.transition, "duration": duration});
            if self.easing == CUSTOM {
                let kept = existing.and_then(|link| super::value::at(link, "transition.easing"));
                if let Some(kept) = kept {
                    transition["easing"] = kept.clone();
                }
            } else if !self.easing.is_empty() {
                transition["easing"] = json!(self.easing);
            }
            if !self.direction.is_empty() && directed(&self.transition) {
                transition["direction"] = json!(self.direction);
            }
            link.insert("transition".into(), transition);
        }
        if self.on == "after-delay" {
            match whole(
                &self.delay,
                "Enter the delay in milliseconds as a whole number",
            )? {
                Some(delay) => link.insert("delay".into(), json!(delay)),
                None => link.remove("delay"),
            };
        } else {
            link.remove("delay");
        }
        Ok(Value::Object(link))
    }
}

fn whole(text: &str, wrong: &'static str) -> Result<Option<u64>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse().map(Some).map_err(|_| wrong)
}

fn links(view: &dyn View) -> &[Value] {
    view.file("flows.json")
        .and_then(|file| file.get("links")?.as_array())
        .map(Vec::as_slice)
        .unwrap_or_default()
}

pub fn links_from(view: &dyn View, from: &str) -> Vec<Value> {
    links(view)
        .iter()
        .filter(|link| text_at(link, "from") == Some(from))
        .cloned()
        .collect()
}

pub fn plan_link(view: &dyn View, from: &str, form: &LinkForm) -> Outcome {
    let (screen, node) = from.split_once('/').unwrap_or((from, ""));
    let links = links_from(view, from);
    let on = |on: &str| links.iter().find(|link| text_at(link, "on") == Some(on));
    // Another trigger moves the link instead of leaving a second one behind.
    let moved = form.was.as_deref().filter(|was| *was != form.on);
    let existing = match moved {
        Some(_) if on(&form.on).is_some() => return refuse(CHANGED_BY_ANOTHER),
        Some(was) => on(was),
        None => on(&form.on),
    }
    .cloned();
    if moved.is_some() && existing.is_none() {
        return refuse(CHANGED_BY_ANOTHER);
    }
    let mut link = form
        .build(from, existing.as_ref())
        .map_err(|reason| super::target::Refused(reason.into()))?;
    let label = match &existing {
        Some(_) => format!("change {} link of {node}", form.on),
        None => format!("link {node} on {}", form.on),
    };
    if existing
        .as_ref()
        .is_some_and(|known| super::value::same(known, &link))
    {
        return Ok(Edit {
            batch: Vec::new(),
            label,
        });
    }
    link["op"] = json!("flow.link");
    let mut batch = vec![link];
    if let Some(was) = moved {
        batch.insert(0, json!({"op": "flow.unlink", "from": from, "on": was}));
    }
    let started = view
        .file("flows.json")
        .is_some_and(|flows| text_at(flows, "start").is_some());
    if existing.is_none() && !started {
        batch.push(json!({"op": "flow.start", "screen": screen}));
    }
    Ok(Edit { batch, label })
}

pub fn plan_unlink(view: &dyn View, from: &str, on: &str) -> Outcome {
    if !links_from(view, from)
        .iter()
        .any(|link| text_at(link, "on") == Some(on))
    {
        return refuse(CHANGED_BY_ANOTHER);
    }
    let node = from.split_once('/').map_or(from, |(_, node)| node);
    Ok(Edit {
        batch: vec![json!({"op": "flow.unlink", "from": from, "on": on})],
        label: format!("remove {on} link of {node}"),
    })
}

pub fn summary(link: &Value) -> String {
    let named = |options: &[(&str, &str)], key: &str| {
        let value = text_at(link, key).unwrap_or_default();
        options
            .iter()
            .find(|(id, _)| *id == value)
            .map_or(value.to_owned(), |(_, label)| (*label).to_owned())
    };
    let trigger = match super::value::number_at(link, "delay") {
        Some(delay) if text_at(link, "on") == Some("after-delay") => {
            format!("After {} ms", num(delay))
        }
        _ => named(TRIGGERS, "on"),
    };
    let detail = ["to", "url", "state"]
        .into_iter()
        .find_map(|key| text_at(link, key));
    match detail {
        Some(detail) => format!(
            "{trigger}: {} {detail}",
            match text_at(link, "action") {
                Some("navigate") => "go to",
                Some("overlay") => "open",
                Some("set-state") => "show",
                _ => "open",
            }
        ),
        None => format!("{trigger}: {}", named(ACTIONS, "action").to_lowercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::target::testing::Files;
    use super::*;

    fn flows() -> Flows {
        serde_json::from_value(
            json!({"schema": "protodactyl/1", "start": "home", "links": [
                {"from": "home/list", "on": "tap", "action": "navigate", "to": "detail"},
                {"from": "detail/back", "on": "tap", "action": "back"},
                {"from": "detail/share", "on": "tap", "action": "overlay", "to": "sheet"}
            ]}),
        )
        .unwrap()
    }

    fn names(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn choosing_another_trigger_moves_the_link_or_shows_the_one_there() {
        let mut files = Files::default();
        files.0.insert(
            "flows.json".into(),
            json!({"schema": "protodactyl/1", "start": "home", "links": [
                {"from": "home/a", "on": "tap", "action": "navigate", "to": "detail"},
                {"from": "home/a", "on": "long-press", "action": "back"}
            ]}),
        );
        let links = links_from(&files, "home/a");
        let mut form = LinkForm::of(links.first(), "tap");
        form.switch(&links, "long-press");
        assert_eq!(form.action, "back", "the link already there is shown");
        assert!(plan_link(&files, "home/a", &form).unwrap().batch.is_empty());

        let mut form = LinkForm::of(links.first(), "tap");
        form.switch(&links, "swipe-left");
        let edit = plan_link(&files, "home/a", &form).unwrap();
        assert_eq!(
            edit.batch,
            [
                json!({"op": "flow.unlink", "from": "home/a", "on": "tap"}),
                json!({"op": "flow.link", "from": "home/a", "on": "swipe-left",
                    "action": "navigate", "to": "detail"})
            ]
        );
    }

    #[test]
    fn screens_stand_in_columns_from_the_start() {
        let screens = names(&["about", "detail", "home", "sheet"]);
        assert_eq!(
            columns(&screens, &flows()),
            [
                names(&["home"]),
                names(&["detail"]),
                names(&["sheet"]),
                names(&["about"])
            ]
        );
    }

    #[test]
    fn the_preview_starts_at_the_start_or_the_selection() {
        let screens = names(&["about", "home"]);
        assert_eq!(
            start_screen(&screens, &flows(), Some("about")).as_deref(),
            Some("home")
        );
        let none = Flows {
            start: None,
            ..flows()
        };
        assert_eq!(
            start_screen(&screens, &none, Some("home")).as_deref(),
            Some("home")
        );
        assert_eq!(
            start_screen(&screens, &none, None).as_deref(),
            Some("about")
        );
    }

    #[test]
    fn cards_shrink_to_fit_and_never_grow() {
        assert_eq!(card_size(240.0, 260.0), (240.0, 260.0, 1.0));
        assert_eq!(card_size(400.0, 1040.0), (200.0, 520.0, 0.5));
    }

    #[test]
    fn a_link_needs_its_target() {
        let mut form = LinkForm::of(None, "tap");
        assert_eq!(
            form.build("home/list", None),
            Err("Choose the screen to go to")
        );
        form.to = "detail".into();
        form.transition = "push".into();
        form.direction = "left".into();
        assert_eq!(
            form.build("home/list", None),
            Ok(
                json!({"from": "home/list", "on": "tap", "action": "navigate", "to": "detail",
                "transition": {"type": "push", "duration": 250, "direction": "left"}})
            )
        );
        form.duration = "1.5".into();
        assert!(form.build("home/list", None).is_err());
    }

    #[test]
    fn a_custom_curve_is_kept() {
        let link = json!({"from": "home/list", "on": "tap", "action": "navigate", "to": "detail",
            "transition": {"type": "slide", "duration": 300, "easing": [0.1, 0.2, 0.3, 1]}});
        let form = LinkForm::of(Some(&link), "tap");
        assert_eq!(form.easing, CUSTOM);
        assert_eq!(form.build("home/list", Some(&link)), Ok(link));
    }

    #[test]
    fn the_first_link_also_sets_the_start() {
        let files = Files::default().with("flows.json", json!({"links": []}));
        let form = LinkForm {
            to: "detail".into(),
            ..LinkForm::of(None, "tap")
        };
        let edit = plan_link(&files, "home/list", &form).unwrap();
        assert_eq!(edit.batch.len(), 2);
        assert_eq!(edit.batch[1], json!({"op": "flow.start", "screen": "home"}));
        assert!(plan_unlink(&files, "home/list", "tap").is_err());
    }

    #[test]
    fn labels_sit_outside_the_source_card() {
        let at = label_point(&[0.0, 0.0, 100.0, 100.0], pt(50.0, 50.0), pt(200.0, 50.0));
        assert_eq!(at, pt(150.0, 50.0));
    }
}
