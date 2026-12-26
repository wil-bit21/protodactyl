use std::path::{Path, PathBuf};

use protodactyl_model::Result;
use protodactyl_server::api::{is_report_name, is_summary_name};
use serde_json::json;

use crate::cli::ReportCommand;
use crate::commands::common::{Reply, finish, load, system_open, usage};
use crate::commands::serve::{report_url, running_server};

pub fn run(json: bool, project: Option<PathBuf>, command: ReportCommand) -> i32 {
    finish(json, execute(project, command, &system_open))
}

fn execute(
    project: Option<PathBuf>,
    command: ReportCommand,
    opener: &dyn Fn(&Path) -> Result<()>,
) -> Result<Reply> {
    match command {
        ReportCommand::Open { folder, no_open } => {
            let (root, loaded) = load(project)?;
            let reports = loaded.design_dir().join(".protodactyl").join("reports");
            let html = report_html(&root, &reports, folder.as_deref())?;
            if let Some(info) = running_server(&loaded.design_dir()) {
                let name = html
                    .parent()
                    .and_then(Path::file_name)
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !is_report_name(&name) {
                    return Err(usage(
                        format!("{name} is not a report folder name"),
                        "pass a folder written by protodactyl compare",
                    ));
                }
                if is_summary_name(&name) {
                    return Err(usage(
                        format!("{name} is a summary folder, which the editor does not list"),
                        "pass a single-screen report folder, or stop the server to open report.html",
                    ));
                }
                let url = report_url(&info, &name);
                if !no_open {
                    opener(Path::new(&url))?;
                }
                return Ok(Reply::new(json!({"url": url}), url));
            }
            if !no_open {
                opener(&html)?;
            }
            let text = html.to_string_lossy().into_owned();
            Ok(Reply::new(json!({"path": text}), text))
        }
    }
}

fn report_html(root: &Path, reports: &Path, folder: Option<&Path>) -> Result<PathBuf> {
    let dir = match folder {
        Some(given) => resolve_folder(root, reports, given)?,
        None => newest(reports)?,
    };
    let html = dir.join("report.html");
    if !html.is_file() {
        return Err(usage(
            format!("{} has no report.html", dir.display()),
            "pass a report folder written by protodactyl compare",
        ));
    }
    Ok(html)
}

fn resolve_folder(root: &Path, reports: &Path, given: &Path) -> Result<PathBuf> {
    let candidates = [given.to_path_buf(), root.join(given), reports.join(given)];
    candidates
        .into_iter()
        .find(|path| path.is_dir())
        .ok_or_else(|| {
            usage(
                format!("report folder {} not found", given.display()),
                "run protodactyl compare first, or pass a folder under design/.protodactyl/reports",
            )
        })
}

fn newest(reports: &Path) -> Result<PathBuf> {
    let none = || {
        usage(
            "no reports found",
            "run protodactyl compare <screen> --target web first",
        )
    };
    let entries = std::fs::read_dir(reports).map_err(|_| none())?;
    let mut found: Vec<(String, std::time::SystemTime)> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| is_report_name(&entry.file_name().to_string_lossy()))
        .filter(|entry| entry.path().join("report.html").is_file())
        .map(|entry| {
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (entry.file_name().to_string_lossy().into_owned(), modified)
        })
        .collect();
    found.sort();
    found
        .pop()
        .map(|(name, _)| reports.join(name))
        .ok_or_else(none)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::common::open_command;
    use protodactyl_model::ErrorCode;
    use std::cell::RefCell;

    fn make(reports: &Path, name: &str) {
        let dir = reports.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("report.html"), "x").unwrap();
    }

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    #[test]
    fn newest_picks_greatest_name_with_a_report() {
        let dir = tempfile::tempdir().unwrap();
        make(dir.path(), "20261211T080000Z-a@default-web");
        make(dir.path(), "20261211T090000Z-b@default-web");
        std::fs::create_dir_all(dir.path().join("20261212T000000Z-all-web")).unwrap();
        let found = newest(dir.path()).unwrap();
        assert!(found.ends_with("20261211T090000Z-b@default-web"));
    }

    #[test]
    fn newest_ignores_folders_that_are_not_report_names() {
        let dir = tempfile::tempdir().unwrap();
        make(dir.path(), "20261211T080000Z-a@default-web");
        make(dir.path(), "zz&calc&");
        make(dir.path(), "zzz");
        let found = newest(dir.path()).unwrap();
        assert!(found.ends_with("20261211T080000Z-a@default-web"));
        assert!(is_report_name("20261211T080000Z-all-web"));
        assert!(!is_report_name("20261211T080000Z-a&b"));
        assert!(!is_report_name("20261211T080000Z-"));
    }

    #[test]
    fn a_screen_named_all_something_is_not_a_summary_folder() {
        assert!(!is_summary_name("20261211T080000Z-all-items@default-web"));
        assert!(!is_summary_name(
            "20261211T080000Z-all-products@checkout-web"
        ));
        assert!(is_summary_name("20261211T080000Z-all-web"));
        assert!(is_summary_name("20261211T080000Z-all"));
    }

    #[test]
    fn opener_gets_the_path_as_a_single_argument_without_a_shell() {
        let path = Path::new("C:/work/a&calc&/report.html");
        let command = open_command(path);
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, vec![path.as_os_str()]);
        let program = command.get_program().to_string_lossy().into_owned();
        assert!(!program.to_lowercase().starts_with("cmd"), "{program}");
        if cfg!(windows) {
            assert_eq!(program, "explorer.exe");
        }
    }

    #[test]
    fn newest_without_reports_is_usage() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(newest(dir.path()).unwrap_err().code, ErrorCode::Usage);
        assert_eq!(
            newest(&dir.path().join("missing")).unwrap_err().code,
            ErrorCode::Usage
        );
    }

    #[test]
    fn folder_resolves_against_cwd_root_or_reports() {
        let dir = tempfile::tempdir().unwrap();
        let reports = dir.path().join("design/.protodactyl/reports");
        make(&reports, "r1");
        let by_name = resolve_folder(dir.path(), &reports, Path::new("r1")).unwrap();
        assert_eq!(by_name, reports.join("r1"));
        let by_root = resolve_folder(
            dir.path(),
            &reports,
            Path::new("design/.protodactyl/reports/r1"),
        )
        .unwrap();
        assert!(by_root.ends_with("r1"));
        assert!(resolve_folder(dir.path(), &reports, Path::new("zz")).is_err());
    }

    #[test]
    fn opener_is_called_only_without_no_open() {
        let dir = tempfile::tempdir().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/compare/design");
        copy_dir(&source, &dir.path().join("design"));
        let project = dir.path().to_path_buf();
        make(
            &dir.path().join("design/.protodactyl/reports"),
            "20261211T080000Z-a@default-web",
        );
        let opened = RefCell::new(Vec::new());
        let opener = |path: &Path| {
            opened.borrow_mut().push(path.to_path_buf());
            Ok(())
        };
        let quiet = ReportCommand::Open {
            folder: None,
            no_open: true,
        };
        execute(Some(project.clone()), quiet, &opener).unwrap();
        assert!(opened.borrow().is_empty());
        let loud = ReportCommand::Open {
            folder: None,
            no_open: false,
        };
        execute(Some(project), loud, &opener).unwrap();
        assert_eq!(opened.borrow().len(), 1);
        assert!(opened.borrow()[0].ends_with("report.html"));
    }
}
