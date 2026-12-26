use std::path::{Path, PathBuf};

use protodactyl_model::{
    Capture, DeviceProfile, ErrorCode, Project, ProtodactylError, Result, ScreenRef, SystemUi,
};
use protodactyl_render::{Image, decode_png};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

pub(crate) fn state_name(sref: &ScreenRef) -> String {
    sref.state
        .as_ref()
        .map(|state| state.as_str().to_string())
        .unwrap_or_else(|| "default".to_string())
}

pub(crate) fn capture_dir(project: &Project, sref: &ScreenRef, kind: &str) -> PathBuf {
    project
        .design_dir()
        .join(".protodactyl")
        .join("captures")
        .join(kind)
        .join(format!("{}@{}", sref.screen.as_str(), state_name(sref)))
}

pub(crate) fn relative_label(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative.to_string_lossy().replace('\\', "/")
}

pub(crate) fn normalize_timestamp(raw: &str) -> Result<String> {
    let parsed = OffsetDateTime::parse(raw.trim(), &Rfc3339).map_err(|e| {
        ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!("PROTODACTYL_NOW {raw:?} is not an RFC 3339 timestamp: {e}"),
        )
        .with_hint("use a value like 2026-12-11T10:20:30Z")
    })?;
    Ok(stamp(parsed.to_offset(UtcOffset::UTC)))
}

fn stamp(moment: OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        moment.year(),
        u8::from(moment.month()),
        moment.day(),
        moment.hour(),
        moment.minute(),
        moment.second()
    )
}

pub(crate) fn created_stamp() -> Result<String> {
    match std::env::var("PROTODACTYL_NOW") {
        Ok(raw) if !raw.trim().is_empty() => normalize_timestamp(&raw),
        _ => Ok(stamp(OffsetDateTime::now_utc())),
    }
}

pub(crate) fn device_by_id(project: &Project, id: Option<&str>) -> Result<DeviceProfile> {
    let id = id.unwrap_or(project.manifest.default_device.as_str());
    project.manifest.device(id).ok_or_else(|| {
        ProtodactylError::new(
            ErrorCode::DeviceNotFound,
            format!("device {id:?} not found"),
        )
        .with_hint("add it with protodactyl device add, or pass a device id from protodactyl.json")
    })
}

pub(crate) fn capture_failed(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::CaptureFailed, message)
}

pub(crate) fn load_image(
    dir: &Path,
    capture: &Capture,
    notes: &mut Vec<String>,
) -> Result<Option<Image>> {
    if capture.system_ui == SystemUi::Included {
        let name = serde_json::to_value(capture.system_ui)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        notes.push(format!(
            "capture has systemUi {name}: pixel diff skipped (only excluded captures are compared pixel by pixel)"
        ));
        return Ok(None);
    }
    let Some(name) = &capture.image else {
        return Ok(None);
    };
    let relative = Path::new(name);
    let plain = relative
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)));
    if !plain {
        return Err(capture_failed(format!(
            "capture image {name:?} must be a file inside the capture directory"
        )));
    }
    let path = dir.join(relative);
    let bytes = std::fs::read(&path).map_err(|e| {
        capture_failed(format!(
            "{}: cannot read capture image: {e}",
            path.display()
        ))
        .with_hint("run the capture again or check the capture directory")
    })?;
    decode_png(&bytes).map(Some).map_err(|e| {
        capture_failed(format!("{}: {}", path.display(), e.message))
            .with_hint("run the capture again")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_become_utc_and_fractions_are_dropped() {
        assert_eq!(
            normalize_timestamp("2026-12-11T10:20:30.987+02:00").unwrap(),
            "2026-12-11T08:20:30Z"
        );
        assert_eq!(
            normalize_timestamp("2026-12-11T23:59:59-05:30").unwrap(),
            "2026-12-12T05:29:59Z"
        );
        assert_eq!(
            normalize_timestamp("2026-12-11T10:20:30Z").unwrap(),
            "2026-12-11T10:20:30Z"
        );
        assert_eq!(
            normalize_timestamp("2026-12-11T10:20:30.5Z").unwrap(),
            "2026-12-11T10:20:30Z"
        );
    }

    #[test]
    fn garbage_timestamp_is_invalid_value() {
        let error = normalize_timestamp("yesterday").unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
    }

    #[test]
    fn clock_stamp_has_the_report_shape() {
        let text = stamp(OffsetDateTime::now_utc());
        assert_eq!(text.len(), 20);
        assert!(text.ends_with('Z') && text.as_bytes()[10] == b'T');
    }
}
