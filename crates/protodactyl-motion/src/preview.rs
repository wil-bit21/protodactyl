use std::collections::BTreeMap;

use protodactyl_model::{Action, FlowLink, OverlayPosition};

use crate::ops::Rect;

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewState {
    pub history: Vec<String>,
    pub states: BTreeMap<String, String>,
    /// The states before each step to another screen, to go back to.
    past: Vec<BTreeMap<String, String>>,
    pub overlays: Vec<(String, OverlayPosition)>,
    pub toast: Option<String>,
    pub message: Option<String>,
}

pub fn overlay_rect(position: OverlayPosition, base: (f64, f64), over: (f64, f64)) -> Rect {
    let top = match position {
        OverlayPosition::Top => 0.0,
        OverlayPosition::Bottom => base.1 - over.1,
        OverlayPosition::Center => (base.1 - over.1) / 2.0,
    };
    [(base.0 - over.0) / 2.0, top, over.0, over.1]
}

/// A screen, and the state after an `@` when a link or start names one.
pub fn split_ref(reference: &str) -> (&str, Option<&str>) {
    match reference.split_once('@') {
        Some((screen, state)) => (screen, Some(state).filter(|state| !state.is_empty())),
        None => (reference, None),
    }
}

impl PreviewState {
    pub fn new(start: &str) -> PreviewState {
        let (screen, state) = split_ref(start);
        PreviewState {
            history: vec![screen.to_string()],
            states: state
                .map(|state| (screen.to_string(), state.to_string()))
                .into_iter()
                .collect(),
            past: Vec::new(),
            overlays: Vec::new(),
            toast: None,
            message: None,
        }
    }

    pub fn screen(&self) -> &str {
        self.history.last().map_or("", String::as_str)
    }

    pub fn state_of(&self, screen: &str) -> Option<&str> {
        self.states.get(screen).map(String::as_str)
    }

    pub fn can_go_back(&self) -> bool {
        self.history.len() > 1 || !self.overlays.is_empty()
    }

    pub fn back(&mut self) -> bool {
        self.toast = None;
        self.message = None;
        if self.overlays.pop().is_some() {
            return true;
        }
        if self.history.len() < 2 {
            return false;
        }
        let before = self.past.pop().unwrap_or_default();
        if let Some(left) = self.history.pop() {
            let again = self.history.contains(&left);
            match before.get(&left).filter(|_| again) {
                Some(state) => self.states.insert(left, state.clone()),
                None => self.states.remove(&left),
            };
        }
        true
    }

    fn enter(&mut self, screen: &str, state: Option<&str>) {
        match state {
            Some(state) => self.states.insert(screen.into(), state.into()),
            None => self.states.remove(screen),
        };
    }

    /// Lets go of screens that are gone, and starts again when the shown one is.
    /// Returns whether anything changed.
    pub fn keep(&mut self, known: &dyn Fn(&str) -> bool, start: &str) -> bool {
        if !known(self.screen()) {
            let gone = self.screen().to_string();
            *self = PreviewState::new(start);
            self.message = Some(format!(
                "Screen \"{gone}\" no longer exists; back at the start"
            ));
            return true;
        }
        let before = (self.history.len(), self.overlays.len());
        let mut index = 0;
        let history = &self.history;
        self.past.retain(|_| {
            index += 1;
            history.get(index).is_some_and(|screen| known(screen))
        });
        self.history.retain(|screen| known(screen));
        self.overlays.retain(|(screen, _)| known(screen));
        before != (self.history.len(), self.overlays.len())
    }

    pub fn follow(&mut self, link: &FlowLink, known: &dyn Fn(&str) -> bool) {
        self.toast = None;
        self.message = None;
        let missing = |target: &str| Some(format!("Screen \"{target}\" does not exist"));
        match link.action {
            Action::Navigate => {
                let Some(to) = &link.to else { return };
                let (screen, state) = split_ref(to);
                if !known(screen) {
                    self.message = missing(to);
                    return;
                }
                self.past.push(self.states.clone());
                self.enter(screen, state);
                self.overlays.clear();
                self.history.push(screen.to_string());
            }
            Action::Back => {
                self.back();
            }
            Action::Overlay => {
                let Some(to) = &link.to else { return };
                let (screen, state) = split_ref(to);
                if !known(screen) {
                    self.message = missing(to);
                    return;
                }
                self.enter(screen, state);
                self.overlays.push((
                    screen.to_string(),
                    link.position.unwrap_or(OverlayPosition::Center),
                ));
            }
            Action::CloseOverlay => {
                self.overlays.pop();
            }
            Action::OpenUrl => self.toast = link.url.clone(),
            Action::SetState => {
                let owner = link.from.screen.to_string();
                match &link.state {
                    Some(state) => self.states.insert(owner, state.clone()),
                    None => self.states.remove(&owner),
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn go(state: &mut PreviewState, action: &str, to: &str) {
        let link = json!({"from": "home/a", "on": "tap", "action": action, "to": to});
        let link: FlowLink = serde_json::from_value(link).unwrap();
        state.follow(&link, &|screen| ["home", "detail"].contains(&screen));
    }

    #[test]
    fn a_reference_can_name_a_state() {
        let mut state = PreviewState::new("home@empty");
        assert_eq!(
            (state.screen(), state.state_of("home")),
            ("home", Some("empty"))
        );
        go(&mut state, "navigate", "detail@error");
        assert_eq!(state.state_of("detail"), Some("error"));
        go(&mut state, "navigate", "home");
        assert_eq!(state.state_of("home"), None);
        state.back();
        assert_eq!(state.screen(), "detail");
        assert_eq!(state.state_of("home"), Some("empty"), "as it was before");
        go(&mut state, "overlay", "gone@x");
        assert_eq!(
            state.message.as_deref(),
            Some("Screen \"gone@x\" does not exist")
        );
    }

    #[test]
    fn a_removed_screen_leaves_the_path_or_starts_again() {
        let mut state = PreviewState::new("home");
        go(&mut state, "navigate", "detail@error");
        assert!(!state.clone().keep(&|_| true, "home"));
        let mut rest = state.clone();
        assert!(rest.keep(&|screen| screen == "detail", "detail"));
        assert_eq!((rest.history.len(), rest.message), (1, None));
        assert!(state.keep(&|screen| screen == "home", "home"));
        assert_eq!(state.screen(), "home");
        assert!(state.message.unwrap().contains("no longer exists"));
    }
}
