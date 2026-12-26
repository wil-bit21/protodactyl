mod common;
mod html;
mod images;
mod json;
mod markdown;

use std::fs;
use std::path::{Path, PathBuf};

use protodactyl_model::{AdapterInfo, ErrorCode, ProtodactylError, Result};
use protodactyl_render::{Image, encode_png};
use serde_json::{Value, json};

use crate::summary::Report;

use common::state_name;

pub use images::{ReportImages, comparison_images};

pub const SUMMARY_SCHEMA: &str = "protodactyl.summary/1";
pub const INPUTS_SCHEMA: &str = "protodactyl.report-inputs/1";

#[derive(Debug, Clone)]
pub struct ReportInputs {
    pub capture_dir: PathBuf,
    pub adapter: Option<AdapterInfo>,
    pub mockup_rev: String,
    pub project_rev: String,
    pub mockup: Image,
    pub capture: Option<Image>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryFailure {
    pub screen: String,
    pub state: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Present {
    pub capture: bool,
    pub comparisons: bool,
}

fn io_error(path: &Path, error: std::io::Error) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Io, format!("{}: {error}", path.display()))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".tmp");
    let temp = path.with_file_name(name);
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(&temp, error));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(io_error(path, error));
    }
    Ok(())
}

fn safe_part(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "_".to_string()
    } else {
        cleaned
    }
}

pub fn compact_timestamp(created: &str) -> Result<String> {
    let bytes = created.as_bytes();
    let shape = b"dddd-dd-ddTdd:dd:ddZ";
    let valid = bytes.len() == shape.len()
        && bytes.iter().zip(shape).all(|(b, s)| match s {
            b'd' => b.is_ascii_digit(),
            other => b == other,
        });
    if !valid {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            format!(
                "report timestamp {created:?} is not RFC 3339 UTC with seconds precision (YYYY-MM-DDTHH:MM:SSZ)"
            ),
        ));
    }
    Ok(created
        .chars()
        .filter(|c| !matches!(c, '-' | ':'))
        .collect())
}

pub(crate) fn target_name(report: &Report) -> String {
    serde_json::to_value(report.target)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub fn report_dir_name(report: &Report) -> Result<String> {
    Ok(format!(
        "{}-{}@{}-{}",
        compact_timestamp(&report.created)?,
        safe_part(&report.screen),
        safe_part(state_name(report)),
        target_name(report)
    ))
}

fn reports_root(design_dir: &Path) -> PathBuf {
    design_dir.join(".protodactyl").join("reports")
}

fn make_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(|e| io_error(dir, e))
}

fn write_png(dir: &Path, name: &str, image: &Image) -> Result<()> {
    let bytes = encode_png(image);
    if bytes.is_empty() {
        return Err(ProtodactylError::new(
            ErrorCode::Internal,
            format!("could not encode {name}"),
        ));
    }
    write_atomic(&dir.join(name), &bytes)
}

fn relative_capture_dir(design_dir: &Path, capture_dir: &Path) -> String {
    match capture_dir.strip_prefix(design_dir) {
        Ok(rest) if rest.as_os_str().is_empty() => ".".to_string(),
        Ok(rest) => rest.to_string_lossy().replace('\\', "/"),
        Err(_) => capture_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".to_string()),
    }
}

fn inputs_json(design_dir: &Path, inputs: &ReportInputs, files: &[String]) -> Value {
    let adapter = match &inputs.adapter {
        Some(a) => serde_json::to_value(a).unwrap_or(Value::Null),
        None => Value::Null,
    };
    json!({
        "schema": INPUTS_SCHEMA,
        "captureDir": relative_capture_dir(design_dir, &inputs.capture_dir),
        "adapter": adapter,
        "mockupRev": inputs.mockup_rev,
        "projectRev": inputs.project_rev,
        "files": files,
    })
}

fn sibling(dir: &Path, suffix: &str) -> PathBuf {
    let mut name = dir
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(suffix);
    dir.with_file_name(name)
}

fn replace_dir(staging: &Path, target: &Path) -> Result<()> {
    let retired = sibling(target, ".old");
    if retired.exists() {
        fs::remove_dir_all(&retired).map_err(|e| io_error(&retired, e))?;
    }
    if target.exists() {
        fs::rename(target, &retired).map_err(|e| io_error(target, e))?;
    }
    if let Err(error) = fs::rename(staging, target) {
        if retired.exists() {
            let _ = fs::rename(&retired, target);
        }
        return Err(io_error(target, error));
    }
    if retired.exists() {
        fs::remove_dir_all(&retired).map_err(|e| io_error(&retired, e))?;
    }
    Ok(())
}

pub fn write_report(
    design_dir: &Path,
    report: &Report,
    images: Option<ReportImages>,
    inputs: &ReportInputs,
) -> Result<PathBuf> {
    let capture_json = inputs.capture_dir.join("capture.json");
    let capture_bytes = fs::read(&capture_json).map_err(|e| io_error(&capture_json, e))?;
    let target = reports_root(design_dir).join(report_dir_name(report)?);
    let staging = sibling(&target, ".tmp");
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| io_error(&staging, e))?;
    }
    make_dir(&staging)?;
    let staged = stage_report(&staging, design_dir, report, images, inputs, &capture_bytes);
    if let Err(error) = staged {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if let Err(error) = replace_dir(&staging, &target) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    Ok(target)
}

fn stage_report(
    dir: &Path,
    design_dir: &Path,
    report: &Report,
    images: Option<ReportImages>,
    inputs: &ReportInputs,
    capture_bytes: &[u8],
) -> Result<()> {
    let mut files = vec![
        "report.json".to_string(),
        "report.md".to_string(),
        "report.html".to_string(),
        "inputs.json".to_string(),
        "capture.json".to_string(),
        "mockup.png".to_string(),
    ];
    if inputs.capture.is_some() {
        files.push("capture.png".to_string());
    }
    if images.is_some() {
        files.push("side-by-side.png".to_string());
        files.push("overlay.png".to_string());
        files.push("heatmap.png".to_string());
    }
    let present = Present {
        capture: inputs.capture.is_some(),
        comparisons: images.is_some(),
    };

    write_png(dir, "mockup.png", &inputs.mockup)?;
    if let Some(capture) = &inputs.capture {
        write_png(dir, "capture.png", capture)?;
    }
    if let Some(images) = &images {
        write_png(dir, "side-by-side.png", &images.side_by_side)?;
        write_png(dir, "overlay.png", &images.overlay)?;
        write_png(dir, "heatmap.png", &images.heatmap)?;
    }
    write_atomic(&dir.join("capture.json"), capture_bytes)?;
    write_atomic(&dir.join("report.json"), &json::report_json(report))?;
    write_atomic(
        &dir.join("report.md"),
        markdown::render(report, present, &files).as_bytes(),
    )?;
    write_atomic(
        &dir.join("report.html"),
        html::render(report, present, &files).as_bytes(),
    )?;
    write_atomic(
        &dir.join("inputs.json"),
        &json::canonical(&inputs_json(design_dir, inputs, &files)),
    )?;
    Ok(())
}

pub fn write_summary(design_dir: &Path, reports: &[(Report, PathBuf)]) -> Result<PathBuf> {
    write_summary_with(design_dir, reports, &[])
}

pub fn write_summary_with(
    design_dir: &Path,
    reports: &[(Report, PathBuf)],
    failures: &[SummaryFailure],
) -> Result<PathBuf> {
    let Some(first) = reports.first() else {
        return Err(ProtodactylError::new(
            ErrorCode::Usage,
            "no reports to summarise",
        ));
    };
    let target = target_name(&first.0);
    if reports.iter().any(|(r, _)| target_name(r) != target) {
        return Err(ProtodactylError::new(
            ErrorCode::InvalidValue,
            "summary reports must all share one target",
        ));
    }
    for (report, _) in reports {
        compact_timestamp(&report.created)?;
    }
    let created = reports
        .iter()
        .map(|(r, _)| r.created.as_str())
        .max()
        .unwrap_or_default();
    let dir =
        reports_root(design_dir).join(format!("{}-all-{target}", compact_timestamp(created)?));
    make_dir(&dir)?;
    let mut rows: Vec<(&Report, String)> = reports
        .iter()
        .map(|(report, path)| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (report, name)
        })
        .collect();
    rows.sort_by(|a, b| (&a.0.screen, &a.0.state, &a.1).cmp(&(&b.0.screen, &b.0.state, &b.1)));
    write_atomic(
        &dir.join("summary.json"),
        &json::summary_json(created, &rows, failures),
    )?;
    write_atomic(
        &dir.join("summary.md"),
        markdown::render_summary(created, &rows, failures).as_bytes(),
    )?;
    Ok(dir)
}
