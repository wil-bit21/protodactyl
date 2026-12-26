use std::collections::BTreeMap;
use std::path::Path;

use protodactyl_capture::devserver::{DEFAULT_PORT, SERVER_TIMEOUT, process_env, warm_up};
use protodactyl_capture::rn::{STRUCTURAL_TIMEOUT, StructuralRun, capture_rn_web, run_structural};
use protodactyl_capture::{Browser, DevServer, count_elements};
use protodactyl_model::{DeviceProfile, Project, Result, ScreenRef};

use crate::commands::capture::{display_ref, has_scheme, launch_browser, with_state};
use crate::commands::shared::state_name;

#[derive(Debug, Clone, Default)]
pub(crate) struct RnOptions {
    pub route: Option<String>,
    pub harness: bool,
    pub structural: bool,
    pub url: Option<String>,
}

impl RnOptions {
    pub(crate) fn kind(&self) -> &'static str {
        if self.structural {
            "rn-structural"
        } else {
            "rn-web"
        }
    }
}

pub(crate) fn rn_route(project: &Project, sref: &ScreenRef, options: &RnOptions) -> String {
    let routes = &project.manifest.capture.rn.routes;
    let screen = sref.screen.as_str();
    let mut per_state = false;
    let path = if options.harness {
        format!("/__protodactyl__/{screen}")
    } else if let Some(route) = &options.route {
        route.clone()
    } else if sref.state.is_some()
        && let Some(route) = routes.get(&display_ref(sref))
    {
        per_state = true;
        route.clone()
    } else if let Some(route) = routes.get(screen) {
        route.clone()
    } else {
        format!("/{screen}")
    };
    let path = if has_scheme(&path) || path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    };
    match &sref.state {
        Some(state) if !per_state => with_state(&path, state.as_str()),
        _ => path,
    }
}

pub(crate) fn rn_page_url(base: &str, route: &str) -> String {
    if has_scheme(route) {
        route.to_string()
    } else {
        format!("{}{}", base.trim_end_matches('/'), route)
    }
}

pub(crate) struct RnSession<'a> {
    root: &'a Path,
    project: &'a Project,
    options: RnOptions,
    env: BTreeMap<String, String>,
    browser: Option<Result<Browser>>,
    server: Option<Result<DevServer>>,
    warmed: bool,
}

impl<'a> RnSession<'a> {
    pub(crate) fn new(root: &'a Path, project: &'a Project, options: RnOptions) -> Self {
        RnSession::with_env(root, project, options, process_env())
    }

    pub(crate) fn with_env(
        root: &'a Path,
        project: &'a Project,
        options: RnOptions,
        env: BTreeMap<String, String>,
    ) -> Self {
        RnSession {
            root,
            project,
            options,
            env,
            browser: None,
            server: None,
            warmed: false,
        }
    }

    fn base_url(&mut self) -> Result<String> {
        if let Some(url) = &self.options.url {
            return Ok(url.clone());
        }
        if let Some(url) = &self.project.manifest.capture.rn.dev_server {
            return Ok(url.clone());
        }
        let root = self.root;
        let env = &self.env;
        match self
            .server
            .get_or_insert_with(|| DevServer::start_with(root, DEFAULT_PORT, SERVER_TIMEOUT, env))
        {
            Ok(server) => Ok(server.base_url()),
            Err(error) => Err(error.clone()),
        }
    }

    pub(crate) fn capture_at(
        &mut self,
        route: &str,
        sref: &ScreenRef,
        device: &DeviceProfile,
        dir: &Path,
    ) -> Result<usize> {
        let saved = self.options.route.replace(route.to_string());
        let result = self.capture(sref, device, dir);
        self.options.route = saved;
        result
    }

    pub(crate) fn capture(
        &mut self,
        sref: &ScreenRef,
        device: &DeviceProfile,
        dir: &Path,
    ) -> Result<usize> {
        let screen = sref.screen.as_str();
        let state = state_name(sref);
        if self.options.structural {
            let run = StructuralRun {
                app_root: self.root,
                test_file: format!("protodactyl/{screen}.structural.test.tsx"),
                screen,
                state: &state,
                device,
                out: dir.join("capture.json"),
                timeout: STRUCTURAL_TIMEOUT,
            };
            let capture = run_structural(&run, &self.env)?;
            return Ok(count_elements(&capture.elements));
        }
        let base = self.base_url()?;
        let url = rn_page_url(&base, &rn_route(self.project, sref, &self.options));
        if !self.warmed {
            self.warmed = true;
            let _ = warm_up(&url, SERVER_TIMEOUT);
        }
        let browser = match self.browser.get_or_insert_with(launch_browser) {
            Ok(browser) => browser,
            Err(error) => return Err(error.clone()),
        };
        let captured = capture_rn_web(browser, &url, screen, &state, device)?;
        captured.write(dir)?;
        Ok(count_elements(&captured.capture.elements))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(routes: &[(&str, &str)]) -> Project {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/compare");
        let mut project = Project::load(&source).unwrap();
        for (key, value) in routes {
            project
                .manifest
                .capture
                .rn
                .routes
                .insert(key.to_string(), value.to_string());
        }
        project
    }

    fn route(project: &Project, screen: &str, options: &RnOptions) -> String {
        rn_route(project, &ScreenRef::parse(screen).unwrap(), options)
    }

    #[test]
    fn route_resolution_order() {
        let p = project(&[("login", "/auth/login"), ("login@error", "/auth/error")]);
        let none = RnOptions::default();
        assert_eq!(route(&p, "login", &none), "/auth/login");
        assert_eq!(
            route(&p, "login@loading", &none),
            "/auth/login?protodactyl-state=loading"
        );
        assert_eq!(route(&p, "login@error", &none), "/auth/error");
        assert_eq!(route(&p, "page", &none), "/page");
        assert_eq!(route(&p, "page@x", &none), "/page?protodactyl-state=x");
        let explicit = RnOptions {
            route: Some("/custom?a=1".into()),
            ..RnOptions::default()
        };
        assert_eq!(
            route(&p, "login@error", &explicit),
            "/custom?a=1&protodactyl-state=error"
        );
        let harness = RnOptions {
            harness: true,
            ..RnOptions::default()
        };
        assert_eq!(
            route(&p, "login@error", &harness),
            "/__protodactyl__/login?protodactyl-state=error"
        );
        assert_eq!(route(&p, "login", &harness), "/__protodactyl__/login");
    }

    #[test]
    fn page_url_joins_base_and_route() {
        assert_eq!(
            rn_page_url("http://localhost:8081/", "/login?protodactyl-state=a"),
            "http://localhost:8081/login?protodactyl-state=a"
        );
        assert_eq!(
            rn_page_url("http://localhost:8081", "http://other/x"),
            "http://other/x"
        );
    }
}
