use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};

use crate::commands::common::dedup_diagnostics;

const MARKER: &str = "UNKNOWN_PHOTO";

pub fn unresolved_photo_warnings(screen: &str, rendered: &[String]) -> Vec<Diagnostic> {
    dedup_diagnostics(
        rendered
            .iter()
            .filter(|message| message.starts_with(MARKER))
            .map(|message| Diagnostic {
                severity: Severity::Warning,
                details: None,
                code: DiagCode::UnknownPhoto,
                file: format!("screens/{screen}.json"),
                at: None,
                message: message.clone(),
                hint: Some(
                    "write a photo id, or photo:<category>/<seed>; run protodactyl photo list to see the categories and protodactyl photo search <words> to find one"
                        .to_string(),
                ),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unresolved_photo_warnings_are_surfaced() {
        let rendered = vec![
            "UNKNOWN_PHOTO at hero: no photo for photo:ramen".to_string(),
            "font Inter is not declared".to_string(),
            "title: text overflows".to_string(),
            "UNKNOWN_PHOTO at hero: no photo for photo:ramen".to_string(),
            "UNKNOWN_PHOTO at card: no photo for photo:sushi".to_string(),
        ];
        let found = unresolved_photo_warnings("home", &rendered);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].code, DiagCode::UnknownPhoto);
        assert_eq!(found[0].file, "screens/home.json");
        assert_eq!(found[0].message, rendered[0]);
        assert_eq!(found[1].message, rendered[4]);
    }

    #[test]
    fn no_unresolved_photo_gives_nothing() {
        let rendered = vec![
            "font Inter is not declared".to_string(),
            "an UNKNOWN_PHOTO mentioned mid-sentence".to_string(),
        ];
        assert!(unresolved_photo_warnings("home", &rendered).is_empty());
        assert!(unresolved_photo_warnings("home", &[]).is_empty());
    }
}
