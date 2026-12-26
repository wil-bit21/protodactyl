use crate::project::Project;
use crate::validate::{DiagCode, Diagnostic, Severity};

pub(crate) fn check_flow_start(project: &Project) -> Vec<Diagnostic> {
    let flows = &project.flows;
    if flows.start.is_some() {
        return Vec::new();
    }
    let Some(first) = flows.links.first() else {
        return Vec::new();
    };
    let screen = first.from.screen.to_string();
    vec![Diagnostic {
        severity: Severity::Warning,
        details: None,
        code: DiagCode::FlowStartMissing,
        file: "flows.json".to_string(),
        at: None,
        message: "the flow has links but no start screen, so a prototype has nowhere to begin"
            .to_string(),
        hint: Some(format!(
            "run: protodactyl flow start {screen} (use the screen the app opens on)"
        )),
    }]
}
