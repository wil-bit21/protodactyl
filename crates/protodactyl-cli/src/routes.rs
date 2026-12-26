use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteEntry {
    pub screen: String,
    pub route: String,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteSkip {
    pub file: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Routes {
    pub found: Vec<RouteEntry>,
    pub skipped: Vec<RouteSkip>,
}

pub type RouteParams = BTreeMap<String, BTreeMap<String, String>>;

const NO_ID_REASON: &str = "no usable screen id";
const DYNAMIC_REASON: &str = "dynamic route; add sample params in capture.rn.params";
const SOURCE_EXTENSIONS: [&str; 4] = ["tsx", "ts", "jsx", "js"];
const SKIPPED_DIRS: [&str; 3] = ["__tests__", "__protodactyl__", "node_modules"];

pub fn app_dir(root: &Path) -> Option<PathBuf> {
    ["app", "src/app"]
        .iter()
        .map(|rel| root.join(rel))
        .find(|path| path.is_dir())
}

pub fn discover_routes(app_dir: &Path, params: &RouteParams) -> Routes {
    let parent = app_dir.parent().unwrap_or(app_dir);
    let in_src = parent.file_name().is_some_and(|name| name == "src");
    let base = if in_src {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    discover_labeled(app_dir, base, params)
}

pub fn discover_project(root: &Path, params: &RouteParams) -> Option<Routes> {
    app_dir(root).map(|dir| discover_routes(&dir, params))
}

struct Candidate {
    label: String,
    segments: Vec<String>,
}

fn discover_labeled(app_dir: &Path, base: &Path, params: &RouteParams) -> Routes {
    let mut files = Vec::new();
    walk(app_dir, app_dir, base, &mut files);
    files.sort_by(|a, b| a.label.cmp(&b.label));

    let mut routes = Routes::default();
    let mut by_route: BTreeMap<String, String> = BTreeMap::new();
    let mut by_screen: BTreeMap<String, String> = BTreeMap::new();
    for file in files {
        if file.segments.last().is_some_and(|s| s.is_empty()) {
            routes.skipped.push(RouteSkip {
                file: file.label,
                reason: NO_ID_REASON.to_string(),
            });
            continue;
        }
        let pattern = pattern_route(&file.segments);
        let Some(screen) = slug(&pattern) else {
            routes.skipped.push(RouteSkip {
                file: file.label,
                reason: NO_ID_REASON.to_string(),
            });
            continue;
        };
        let route = match fill(&file.segments, &pattern, params) {
            Some(route) => route,
            None => {
                routes.skipped.push(RouteSkip {
                    file: file.label,
                    reason: DYNAMIC_REASON.to_string(),
                });
                continue;
            }
        };
        if let Some(first) = by_route.get(&route) {
            routes.skipped.push(RouteSkip {
                reason: format!("route collision with {first}"),
                file: file.label,
            });
            continue;
        }
        if let Some(first) = by_screen.get(&screen) {
            routes.skipped.push(RouteSkip {
                reason: format!("screen id collision with {first}"),
                file: file.label,
            });
            continue;
        }
        by_route.insert(route.clone(), file.label.clone());
        by_screen.insert(screen.clone(), file.label.clone());
        routes.found.push(RouteEntry {
            screen,
            route,
            file: file.label,
        });
    }
    routes
        .found
        .sort_by(|a, b| (&a.route, &a.file).cmp(&(&b.route, &b.file)));
    routes.skipped.sort_by(|a, b| a.file.cmp(&b.file));
    routes
}

fn walk(dir: &Path, app_dir: &Path, base: &Path, out: &mut Vec<Candidate>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if !SKIPPED_DIRS.contains(&name.as_str()) {
                walk(&path, app_dir, base, out);
            }
            continue;
        }
        let Some((stem, extension)) = name.rsplit_once('.') else {
            continue;
        };
        if !SOURCE_EXTENSIONS.contains(&extension) || is_ignored(&name) {
            continue;
        }
        let Ok(inside) = path.strip_prefix(app_dir) else {
            continue;
        };
        let mut segments: Vec<String> = inside
            .parent()
            .map(|parent| {
                parent
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        segments.push(stem.to_string());
        out.push(Candidate {
            label: label(base, &path),
            segments,
        });
    }
}

fn label(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn is_ignored(name: &str) -> bool {
    name.starts_with("_layout.")
        || name.starts_with('+')
        || name.contains("+api.")
        || name.contains(".test.")
        || name.contains(".spec.")
        || name.ends_with(".d.ts")
}

fn is_group(segment: &str) -> bool {
    segment.starts_with('(') && segment.ends_with(')')
}

fn dynamic_name(segment: &str) -> Option<&str> {
    let inner = segment.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.strip_prefix("...").unwrap_or(inner))
}

fn kept(segments: &[String]) -> Vec<&str> {
    let mut kept: Vec<&str> = segments
        .iter()
        .map(String::as_str)
        .filter(|s| !is_group(s))
        .collect();
    if kept.last() == Some(&"index") {
        kept.pop();
    }
    kept
}

fn pattern_route(segments: &[String]) -> String {
    format!("/{}", kept(segments).join("/"))
}

fn fill(segments: &[String], pattern: &str, params: &RouteParams) -> Option<String> {
    let kept = kept(segments);
    if !kept.iter().any(|s| dynamic_name(s).is_some()) {
        return Some(pattern.to_string());
    }
    let values = params.get(pattern)?;
    let mut parts = Vec::new();
    for segment in kept {
        match dynamic_name(segment) {
            Some(name) => parts.push(values.get(name)?.trim_matches('/').to_string()),
            None => parts.push(segment.to_string()),
        }
    }
    Some(format!("/{}", parts.join("/")))
}

fn slug(pattern: &str) -> Option<String> {
    if pattern == "/" {
        return Some("index".to_string());
    }
    let mut out = String::new();
    for ch in pattern.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_end_matches('-');
    (!trimmed.is_empty() && !reserved(trimmed)).then(|| trimmed.to_string())
}

fn reserved(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|prefix| {
            name.strip_prefix(prefix)
                .is_some_and(|digit| matches!(digit.as_bytes(), [b'1'..=b'9']))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(root: &Path, files: &[&str]) {
        let root = root.canonicalize().unwrap();
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "export default function X() { return null }").unwrap();
        }
    }

    fn pairs(routes: &Routes) -> Vec<(String, String, String)> {
        routes
            .found
            .iter()
            .map(|e| (e.route.clone(), e.screen.clone(), e.file.clone()))
            .collect()
    }

    fn tree(root: &Path) {
        touch(
            root,
            &[
                "app/index.tsx",
                "app/(tabs)/index.tsx",
                "app/(tabs)/home.tsx",
                "app/(tabs)/_layout.tsx",
                "app/_layout.tsx",
                "app/user/[id].tsx",
                "app/docs/[...rest].tsx",
                "app/settings/profile.tsx",
                "app/+not-found.tsx",
                "app/+html.tsx",
                "app/health+api.ts",
                "app/home.test.tsx",
                "app/about.spec.ts",
                "app/__tests__/about.tsx",
                "app/types.d.ts",
                "app/__protodactyl__/harness.tsx",
                "app/readme.md",
            ],
        );
    }

    fn row(route: &str, screen: &str, file: &str) -> (String, String, String) {
        (route.to_string(), screen.to_string(), file.to_string())
    }

    #[test]
    fn route_discovery_handles_groups_and_dynamic() {
        let dir = tempfile::tempdir().unwrap();
        tree(dir.path());
        let app = dir.path().join("app");

        let plain = discover_routes(&app, &RouteParams::new());
        assert_eq!(
            pairs(&plain),
            vec![
                row("/", "index", "app/(tabs)/index.tsx"),
                row("/home", "home", "app/(tabs)/home.tsx"),
                row(
                    "/settings/profile",
                    "settings-profile",
                    "app/settings/profile.tsx"
                ),
            ]
        );
        let skipped: Vec<(&str, &str)> = plain
            .skipped
            .iter()
            .map(|s| (s.file.as_str(), s.reason.as_str()))
            .collect();
        assert_eq!(
            skipped,
            vec![
                (
                    "app/docs/[...rest].tsx",
                    "dynamic route; add sample params in capture.rn.params"
                ),
                ("app/index.tsx", "route collision with app/(tabs)/index.tsx"),
                (
                    "app/user/[id].tsx",
                    "dynamic route; add sample params in capture.rn.params"
                ),
            ]
        );

        let mut params = RouteParams::new();
        params.insert(
            "/user/[id]".to_string(),
            BTreeMap::from([("id".to_string(), "42".to_string())]),
        );
        let filled = discover_routes(&app, &params);
        assert_eq!(
            pairs(&filled),
            vec![
                row("/", "index", "app/(tabs)/index.tsx"),
                row("/home", "home", "app/(tabs)/home.tsx"),
                row(
                    "/settings/profile",
                    "settings-profile",
                    "app/settings/profile.tsx"
                ),
                row("/user/42", "user-id", "app/user/[id].tsx"),
            ]
        );
        assert_eq!(filled.skipped.len(), 2);
        assert!(
            filled
                .skipped
                .iter()
                .any(|s| s.file == "app/docs/[...rest].tsx")
        );

        let mut rest = RouteParams::new();
        rest.insert(
            "/docs/[...rest]".to_string(),
            BTreeMap::from([("rest".to_string(), "a/b".to_string())]),
        );
        let spread = discover_routes(&app, &rest);
        assert!(
            pairs(&spread).contains(&row("/docs/a/b", "docs-rest", "app/docs/[...rest].tsx")),
            "{spread:?}"
        );

        let ignored = [
            "_layout",
            "+not-found",
            "+html",
            "health",
            "about",
            "types",
            "harness",
            "readme",
        ];
        for entry in plain.found.iter().chain(&filled.found) {
            assert!(
                !ignored.iter().any(|name| entry.file.contains(name)),
                "{entry:?}"
            );
        }
    }

    #[test]
    fn results_are_sorted_by_route_then_file() {
        let dir = tempfile::tempdir().unwrap();
        touch(
            dir.path(),
            &[
                "app/zeta.tsx",
                "app/alpha.tsx",
                "app/(g)/mid.tsx",
                "app/beta/index.tsx",
            ],
        );
        let routes = discover_routes(&dir.path().join("app"), &RouteParams::new());
        let order: Vec<&str> = routes.found.iter().map(|e| e.route.as_str()).collect();
        assert_eq!(order, vec!["/alpha", "/beta", "/mid", "/zeta"]);
        assert_eq!(routes.found[1].screen, "beta");
    }

    #[test]
    fn src_app_is_used_only_when_app_is_absent() {
        let alone = tempfile::tempdir().unwrap();
        touch(alone.path(), &["src/app/index.tsx", "src/app/about.tsx"]);
        let dir = app_dir(alone.path()).unwrap();
        assert_eq!(dir, alone.path().join("src/app"));
        let routes = discover_routes(&dir, &RouteParams::new());
        assert_eq!(
            pairs(&routes),
            vec![
                row("/", "index", "src/app/index.tsx"),
                row("/about", "about", "src/app/about.tsx"),
            ]
        );

        let both = tempfile::tempdir().unwrap();
        touch(both.path(), &["app/only.tsx", "src/app/other.tsx"]);
        assert_eq!(app_dir(both.path()).unwrap(), both.path().join("app"));

        let neither = tempfile::tempdir().unwrap();
        assert!(app_dir(neither.path()).is_none());
    }

    #[test]
    fn screen_ids_are_slugs_and_slug_clashes_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        touch(
            dir.path(),
            &["app/a-b.tsx", "app/a/b.tsx", "app/Profile_Page.tsx"],
        );
        let routes = discover_routes(&dir.path().join("app"), &RouteParams::new());
        assert_eq!(
            pairs(&routes),
            vec![
                row("/Profile_Page", "profile-page", "app/Profile_Page.tsx"),
                row("/a-b", "a-b", "app/a-b.tsx"),
            ]
        );
        assert_eq!(routes.skipped.len(), 1);
        assert_eq!(routes.skipped[0].file, "app/a/b.tsx");
        assert_eq!(
            routes.skipped[0].reason,
            "screen id collision with app/a-b.tsx"
        );
    }

    #[test]
    fn nested_groups_vanish() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), &["app/(a)/(b)/x.tsx", "app/(a)/(b)/index.tsx"]);
        let routes = discover_routes(&dir.path().join("app"), &RouteParams::new());
        assert_eq!(
            pairs(&routes),
            vec![
                row("/", "index", "app/(a)/(b)/index.tsx"),
                row("/x", "x", "app/(a)/(b)/x.tsx"),
            ]
        );
    }

    #[test]
    fn unusable_slugs_are_skipped_not_mapped_to_index() {
        let reason = "no usable screen id";
        let alone = tempfile::tempdir().unwrap();
        touch(alone.path(), &["app/日本.tsx", "app/.tsx"]);
        let routes = discover_routes(&alone.path().join("app"), &RouteParams::new());
        assert!(routes.found.is_empty(), "{routes:?}");
        let skipped: Vec<(&str, &str)> = routes
            .skipped
            .iter()
            .map(|s| (s.file.as_str(), s.reason.as_str()))
            .collect();
        assert_eq!(
            skipped,
            vec![("app/.tsx", reason), ("app/日本.tsx", reason)]
        );

        let with_index = tempfile::tempdir().unwrap();
        touch(with_index.path(), &["app/日本.tsx", "app/index.tsx"]);
        let routes = discover_routes(&with_index.path().join("app"), &RouteParams::new());
        assert_eq!(pairs(&routes), vec![row("/", "index", "app/index.tsx")]);
        assert_eq!(routes.skipped.len(), 1);
        assert_eq!(routes.skipped[0].file, "app/日本.tsx");
        assert_eq!(routes.skipped[0].reason, reason);
    }

    #[test]
    fn windows_reserved_slugs_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        touch(
            dir.path(),
            &[
                "app/aux.tsx",
                "app/con/index.tsx",
                "app/NUL.tsx",
                "app/com1.tsx",
                "app/lpt9.tsx",
                "app/prn.tsx",
                "app/aux-x.tsx",
                "app/com10.tsx",
            ],
        );
        let routes = discover_routes(&dir.path().join("app"), &RouteParams::new());
        let found: Vec<&str> = routes.found.iter().map(|e| e.screen.as_str()).collect();
        assert_eq!(found, vec!["aux-x", "com10"]);
        assert_eq!(routes.skipped.len(), 6, "{routes:?}");
        assert!(
            routes
                .skipped
                .iter()
                .all(|s| s.reason == "no usable screen id")
        );
    }
}
