use std::path::PathBuf;

use protodactyl_context::{ExportTarget, build_context, to_markdown};
use protodactyl_model::{DiskAssets, Project, ScreenRef, StatusBarSetting, StatusBarStyle};

fn markdown(target: ExportTarget, setting: Option<StatusBarSetting>) -> (String, bool) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/basic");
    let mut project = Project::load(&root).unwrap();
    project.screens.get_mut("login").unwrap().status_bar = setting;
    let assets = DiskAssets::new(root.join("design"));
    let bundle = build_context(
        &project,
        &ScreenRef::parse("login").unwrap(),
        target,
        None,
        &assets,
    )
    .unwrap();
    (to_markdown(&bundle), bundle.status_bar.is_some())
}

fn per_mode() -> StatusBarSetting {
    StatusBarSetting::PerMode(
        [
            ("light".to_string(), StatusBarStyle::DarkContent),
            ("dark".to_string(), StatusBarStyle::LightContent),
        ]
        .into_iter()
        .collect(),
    )
}

#[test]
fn context_lists_the_style_per_mode_with_target_notes() {
    let (text, present) = markdown(ExportTarget::Flutter, Some(per_mode()));
    assert!(present);
    assert!(text.contains("## Status bar"), "{text}");
    assert!(text.contains("- Mode `light`: `dark-content`"), "{text}");
    assert!(text.contains("- Mode `dark`: `light-content`"), "{text}");
    assert!(text.contains("SystemUiOverlayStyle.light"), "{text}");
    assert!(text.contains("protodactyl compare"), "{text}");
    let (text, _) = markdown(ExportTarget::Compose, Some(per_mode()));
    assert!(text.contains("SystemBarStyle.dark"), "{text}");
    let (text, _) = markdown(ExportTarget::Rn, Some(per_mode()));
    assert!(text.contains("<StatusBar style=\"light\" />"), "{text}");
    let (text, _) = markdown(ExportTarget::Web, Some(per_mode()));
    assert!(text.contains("not applicable"), "{text}");
}

#[test]
fn context_has_no_status_bar_section_when_nothing_is_set() {
    let (text, present) = markdown(ExportTarget::Flutter, None);
    assert!(!present);
    assert!(!text.contains("Status bar"), "{text}");
}
