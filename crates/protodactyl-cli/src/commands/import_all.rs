use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use protodactyl_import::{
    AnalyseCtx, Analysis, ImportOpts, ImportPlan, InferredTokens, TokenMode, TokenUse, analyse,
    apply_inferred, cell, import_screen, infer_tokens, match_tokens, render_import_report,
    token_ops,
};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    Capture, DeviceProfile, ErrorCode, Project, ProtodactylError, Result, ScreenRef,
};
use protodactyl_ops::Op;
use protodactyl_render::Image;
use serde_json::{Value, json};

use crate::cli::ImportArgs;
use crate::commands::common::{Reply, load, usage};
use crate::commands::import::{
    HINT, check_capture, check_replace, enum_name, import_warnings, known_families, mode_op,
    report_dir, resolve_mode, root_node_count, token_mode_name, write_report,
};
use crate::commands::rn::{RnOptions, RnSession};
use crate::commands::shared::{
    capture_dir, created_stamp, device_by_id, load_image, relative_label,
};
use crate::routes::{RouteEntry, discover_project};
use crate::run::{WriteOpts, run_ops};

const ASSET_ROOT: &str = "assets/images/imported/";

struct Prepared {
    entry: RouteEntry,
    exists: bool,
    capture: Capture,
    image: Image,
}

struct Imported {
    entry: RouteEntry,
    exists: bool,
    plan: ImportPlan,
}

pub(crate) fn execute(
    project: Option<PathBuf>,
    args: ImportArgs,
    url: Option<String>,
    capture_root: Option<PathBuf>,
) -> Result<Reply> {
    let (root, project) = load(project)?;
    let device = device_by_id(&project, args.device.as_deref())?;
    let created = created_stamp()?;
    let routes = discover_project(&root, &project.manifest.capture.rn.params).ok_or_else(|| {
        usage(
            "no app/ or src/app/ folder found in the project",
            "run protodactyl import rn --all from the Expo app folder",
        )
    })?;
    if routes.found.is_empty() && routes.skipped.is_empty() {
        return Err(usage(
            "no routes found under app/",
            "add Expo Router screens, or import one screen by id",
        ));
    }

    let mut skipped: Vec<Value> = routes
        .skipped
        .iter()
        .map(|s| json!({"file": s.file, "reason": s.reason}))
        .collect();
    let mut failures: Vec<ProtodactylError> = Vec::new();
    let mut prepared: Vec<Prepared> = Vec::new();
    let mut session = RnSession::new(
        &root,
        &project,
        RnOptions {
            route: None,
            harness: false,
            structural: false,
            url,
        },
    );
    for entry in routes.found {
        let exists = project.screens.contains_key(&entry.screen);
        if exists {
            if !args.replace {
                skipped.push(skip_row(&entry, "screen already exists; pass --replace"));
                continue;
            }
            if let Err(error) = check_replace(&project, &entry.screen, true, &args) {
                let reason = format!("{}; pass --cascade with --replace", error.message);
                skipped.push(skip_row(&entry, &reason));
                continue;
            }
        }
        match fetch(
            &project,
            &mut session,
            &entry,
            &device,
            capture_root.as_deref(),
        ) {
            Ok((capture, image)) => prepared.push(Prepared {
                entry,
                exists,
                capture,
                image,
            }),
            Err(error) => {
                skipped.push(skip_row(&entry, &error.message));
                failures.push(error);
            }
        }
    }

    if prepared.is_empty() {
        return nothing_imported(failures, skipped);
    }

    let tolerances = project.manifest.tolerances.clone();
    let mode = resolve_mode(&args, &project);
    if args.mode.is_some() {
        token_mode_name(&project.tokens, args.mode.as_deref())?;
    }
    let mut analyses: Vec<Analysis> = prepared
        .iter()
        .map(|p| {
            let ctx = AnalyseCtx {
                tolerances: tolerances.clone(),
                known_families: known_families(&project),
                device: device.id.clone(),
                density: p.capture.viewport.density,
            };
            analyse(&p.capture, Some(&p.image), &ctx)
        })
        .collect();
    let mut token_op_list: Vec<Op> = Vec::new();
    let mut inferred: Option<InferredTokens> = None;
    let mut uses: Vec<TokenUse> = vec![TokenUse::default(); analyses.len()];
    match mode {
        TokenMode::Infer => {
            let refs: Vec<&Analysis> = analyses.iter().collect();
            let found = infer_tokens(&refs, &project.tokens, &tolerances);
            for analysis in &mut analyses {
                apply_inferred(analysis, &found);
            }
            token_op_list = token_ops(&found, &project.tokens)?;
            inferred = Some(found);
        }
        TokenMode::Match => {
            let name = token_mode_name(&project.tokens, args.mode.as_deref())?;
            for (analysis, slot) in analyses.iter_mut().zip(uses.iter_mut()) {
                *slot = match_tokens(analysis, &project.tokens, &name, &tolerances);
            }
        }
        TokenMode::None => {}
    }

    let mut imported: Vec<Imported> = Vec::new();
    for ((p, analysis), token_use) in prepared.into_iter().zip(&analyses).zip(uses) {
        let opts = ImportOpts {
            device: device.id.clone(),
            created: created.clone(),
            source: enum_name(&p.capture.source),
            adapter: p
                .capture
                .adapter
                .as_ref()
                .map(|a| format!("{} {}", a.name, a.version)),
            id_tag_prefix: project.manifest.id_tag_prefix.clone(),
            token_use,
            inferred: inferred.clone(),
        };
        let mut view = project.clone();
        view.screens.remove(&p.entry.screen);
        let plan = match import_screen(&view, analysis, Some(&p.image), &p.entry.screen, &opts) {
            Ok(plan) => plan,
            Err(error) => {
                skipped.push(skip_row(&p.entry, &error.message));
                failures.push(error);
                continue;
            }
        };
        imported.push(Imported {
            entry: p.entry,
            exists: p.exists,
            plan,
        });
    }

    if imported.is_empty() {
        return nothing_imported(failures, skipped);
    }

    let mut ops: Vec<Op> = token_op_list;
    let mut assets: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for item in &imported {
        if item.exists {
            ops.push(Op::ScreenRm {
                id: item.entry.screen.clone(),
                cascade: args.cascade,
            });
        }
        ops.extend(item.plan.ops.iter().cloned());
        ops.extend(mode_op(&item.entry.screen, args.mode.as_deref()));
        assets.extend(item.plan.assets.clone());
    }
    ops.extend(routes_op(&project, &imported));

    let write = WriteOpts {
        dry_run: args.write.dry_run,
        expect_rev: args.write.expectation(),
        replace_assets_prefixes: imported
            .iter()
            .filter(|i| i.exists)
            .map(|i| format!("{ASSET_ROOT}{}/", i.entry.screen))
            .collect(),
        restore: false,
        record: crate::commands::common::cli_record("import --all".to_string()),
    };
    let outcome = run_ops(&root, ops, &write, &assets)?;

    let design = project.design_dir();
    let summary_folder = report_dir(&design, &created, "all")?.join("summary");
    let mut report_failure = None;
    if outcome.commit.is_some()
        && let Err(error) = write_reports(
            &design,
            &summary_folder,
            &created,
            &imported,
            &skipped,
            inferred.as_ref(),
        )
    {
        report_failure = Some(error);
    }

    let mut warnings = outcome.warnings;
    if let Some(error) = &report_failure {
        warnings.push(Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::ImportReportFailed,
            file: relative_label(&root, &summary_folder),
            at: None,
            message: format!(
                "the import was written but its report was not: {}",
                error.message
            ),
            hint: Some("check that design/.protodactyl/imports is a writable folder".to_string()),
        });
    }
    for item in &imported {
        warnings.extend(import_warnings(&item.plan, &item.entry.screen, mode));
    }

    let dry = outcome.diff.is_some();
    let kept_report =
        (!dry && report_failure.is_none()).then(|| relative_label(&root, &summary_folder));
    let screens: Vec<&str> = imported.iter().map(|i| i.entry.screen.as_str()).collect();
    let routes_map: BTreeMap<&str, &str> = imported
        .iter()
        .map(|i| (i.entry.screen.as_str(), i.entry.route.as_str()))
        .collect();
    let matched: usize = imported.iter().map(|i| i.plan.report.tokens.matched).sum();
    let unmatched: usize = imported
        .iter()
        .map(|i| i.plan.report.tokens.unmatched.len())
        .sum();
    let inferred_count = inferred.as_ref().map_or(0, |f| f.tokens.len());
    let collision_count = inferred.as_ref().map_or(0, |f| f.collisions.len());
    let mut data = json!({
        "imported": screens,
        "routes": routes_map,
        "skipped": skipped,
        "tokens": {
            "matched": matched,
            "unmatched": unmatched,
            "inferred": inferred_count,
            "collisions": collision_count,
        },
        "assets": assets.keys().collect::<Vec<_>>(),
        "report": kept_report,
    });
    let mut text = summary_text(
        &imported,
        &skipped,
        inferred_count,
        collision_count,
        kept_report.as_deref(),
    );
    if let Some(diff) = &outcome.diff {
        data["diff"] = json!(diff);
        data["dryRun"] = json!(true);
        text = format!("dry run: nothing written\n{}\n{text}", diff.trim_end());
    }
    let exit = failures_exit(&failures);
    Ok(Reply {
        warnings,
        exit,
        ..Reply::new(data, text)
    })
}

fn nothing_imported(mut failures: Vec<ProtodactylError>, skipped: Vec<Value>) -> Result<Reply> {
    if !failures.is_empty() {
        let at = failures
            .iter()
            .position(|e| e.code == ErrorCode::CaptureFailed)
            .unwrap_or(0);
        let chosen = failures.remove(at);
        return Err(chosen.with_details(json!({"skipped": skipped})));
    }
    let data = json!({
        "imported": Vec::<String>::new(),
        "skipped": skipped,
        "report": Value::Null,
    });
    Ok(Reply::new(data, nothing_text(&skipped)))
}

fn failures_exit(failures: &[ProtodactylError]) -> i32 {
    if failures.iter().any(|e| e.code == ErrorCode::CaptureFailed) {
        ErrorCode::CaptureFailed.exit_code()
    } else {
        0
    }
}

fn skip_row(entry: &RouteEntry, reason: &str) -> Value {
    json!({"screen": entry.screen, "route": entry.route, "file": entry.file, "reason": reason})
}

fn fetch(
    project: &Project,
    session: &mut RnSession,
    entry: &RouteEntry,
    device: &DeviceProfile,
    capture_root: Option<&Path>,
) -> Result<(Capture, Image)> {
    let sref = ScreenRef::parse(&entry.screen)?;
    let dir = match capture_root {
        Some(root) => root.join(&entry.screen),
        None => {
            let dir = capture_dir(project, &sref, "rn-web");
            session.capture_at(&entry.route, &sref, device, &dir)?;
            dir
        }
    };
    let mut capture = Capture::load(&dir.join("capture.json"))?;
    check_capture(&capture, device)?;
    let mut notes = Vec::new();
    let image = load_image(&dir, &capture, &mut notes)?.ok_or_else(|| {
        usage(
            "import needs a pixel capture; the capture has no image",
            HINT,
        )
    })?;
    capture.state = "default".to_string();
    capture.screen = entry.screen.clone();
    Ok((capture, image))
}

fn routes_op(project: &Project, imported: &[Imported]) -> Option<Op> {
    let existing = &project.manifest.capture.rn.routes;
    let mut map = existing.clone();
    for item in imported {
        map.insert(item.entry.screen.clone(), item.entry.route.clone());
    }
    if &map == existing {
        return None;
    }
    let mut set = BTreeMap::new();
    set.insert(
        "capture.rn.routes".to_string(),
        serde_json::to_value(&map).unwrap_or(Value::Null),
    );
    Some(Op::ManifestSet { set })
}

fn write_reports(
    design: &Path,
    summary_folder: &Path,
    created: &str,
    imported: &[Imported],
    skipped: &[Value],
    inferred: Option<&InferredTokens>,
) -> Result<()> {
    let mut rows = Vec::new();
    for item in imported {
        let folder = report_dir(design, created, &item.entry.screen)?;
        let (json_bytes, markdown) = render_import_report(&item.plan.report);
        write_report(&folder, &json_bytes, &markdown)?;
        rows.push(json!({
            "screen": item.entry.screen,
            "route": item.entry.route,
            "file": item.entry.file,
            "nodes": root_node_count(&item.plan),
            "report": format!(
                "../../{}",
                folder
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
        }));
    }
    let tokens: Vec<Value> = inferred
        .map(|f| {
            f.tokens
                .iter()
                .map(|t| json!({"path": t.path, "uses": t.uses}))
                .collect()
        })
        .unwrap_or_default();
    let collisions: Vec<Value> = inferred
        .map(|f| {
            f.collisions
                .iter()
                .map(|c| json!({"wanted": c.wanted, "assigned": c.assigned}))
                .collect()
        })
        .unwrap_or_default();
    let summary = json!({
        "created": created,
        "imported": rows,
        "skipped": skipped,
        "tokens": {"inferred": tokens, "collisions": collisions},
    });
    let mut json_bytes = serde_json::to_vec_pretty(&summary).unwrap_or_default();
    json_bytes.push(b'\n');
    let markdown = summary_markdown(created, &rows, skipped, &tokens, &collisions);
    write_report(summary_folder, &json_bytes, &markdown)
}

fn text(value: &Value) -> String {
    cell(value.as_str().unwrap_or_default())
}

fn summary_markdown(
    created: &str,
    rows: &[Value],
    skipped: &[Value],
    tokens: &[Value],
    collisions: &[Value],
) -> String {
    let mut md = String::from("# Import summary\n\n");
    md.push_str(&format!("- Created: {}\n", cell(created)));
    md.push_str(&format!("- Imported: {}\n", rows.len()));
    md.push_str(&format!("- Skipped: {}\n", skipped.len()));
    md.push_str(&format!("- Inferred tokens: {}\n", tokens.len()));
    md.push_str("\n## Imported screens\n\n");
    if rows.is_empty() {
        md.push_str("none\n");
    } else {
        md.push_str("| Screen | Route | File | Report |\n| --- | --- | --- | --- |\n");
        for row in rows {
            md.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                text(&row["screen"]),
                text(&row["route"]),
                text(&row["file"]),
                text(&row["report"]),
            ));
        }
    }
    md.push_str("\n## Skipped\n\n");
    if skipped.is_empty() {
        md.push_str("none\n");
    } else {
        for row in skipped {
            let name = if row.get("screen").is_some() {
                text(&row["screen"])
            } else {
                text(&row["file"])
            };
            md.push_str(&format!("- {name}: {}\n", text(&row["reason"])));
        }
    }
    md.push_str("\n## Inferred tokens\n\n");
    if tokens.is_empty() {
        md.push_str("none\n");
    } else {
        for token in tokens {
            md.push_str(&format!(
                "- {} ({} uses)\n",
                text(&token["path"]),
                token["uses"]
            ));
        }
    }
    if !collisions.is_empty() {
        md.push_str("\n## Token collisions\n\n");
        for collision in collisions {
            md.push_str(&format!(
                "- {} became {}\n",
                text(&collision["wanted"]),
                text(&collision["assigned"])
            ));
        }
    }
    md
}

fn skipped_lines(skipped: &[Value]) -> Vec<String> {
    skipped
        .iter()
        .map(|row| {
            let name = row
                .get("screen")
                .or_else(|| row.get("file"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            format!("  {name}: {}", row["reason"].as_str().unwrap_or_default())
        })
        .collect()
}

fn nothing_text(skipped: &[Value]) -> String {
    let mut lines = vec!["imported 0 screens".to_string()];
    if !skipped.is_empty() {
        lines.push(format!("skipped {}:", skipped.len()));
        lines.extend(skipped_lines(skipped));
    }
    lines.join("\n")
}

fn summary_text(
    imported: &[Imported],
    skipped: &[Value],
    inferred: usize,
    collisions: usize,
    report: Option<&str>,
) -> String {
    let names: Vec<&str> = imported.iter().map(|i| i.entry.screen.as_str()).collect();
    let mut lines = vec![format!(
        "imported {} screens: {}",
        imported.len(),
        names.join(", ")
    )];
    if inferred > 0 {
        lines.push(format!("tokens: {inferred} inferred"));
    }
    if collisions > 0 {
        lines.push(format!("token collisions: {collisions}"));
    }
    if !skipped.is_empty() {
        lines.push(format!("skipped {}:", skipped.len()));
        lines.extend(skipped_lines(skipped));
    }
    if let Some(report) = report {
        lines.push(format!("report: {report}"));
    }
    lines.join("\n")
}
