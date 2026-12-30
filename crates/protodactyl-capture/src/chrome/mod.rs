mod find;

use std::path::{Path, PathBuf};
use std::time::Duration;

use chromiumoxide::browser::{Browser as Cdp, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::emulation::{
    MediaFeature, SetDeviceMetricsOverrideParams, SetEmulatedMediaParams,
};
use chromiumoxide::cdp::browser_protocol::page::{CaptureScreenshotFormat, NavigateParams};
use chromiumoxide::cdp::js_protocol::runtime::EvaluateParams;
use chromiumoxide::page::{Page, ScreenshotParams};
use futures::StreamExt;
use protodactyl_model::{DeviceProfile, Element, ErrorCode, ProtodactylError, Result};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;
use tokio::time::timeout as within;

pub use find::{find_browser, find_browser_from_process, find_browser_with};

const COLLECT_JS: &str = include_str!("collect.js");
const READY_JS: &str = include_str!("ready.js");

const LAUNCH_FLAGS: [&str; 5] = [
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-background-networking",
    "--disable-sync",
    "--disable-extensions",
];

fn failed(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::CaptureFailed, message)
}

pub struct Browser {
    runtime: Runtime,
    cdp: Option<Cdp>,
    handler: Option<JoinHandle<()>>,
    profile: Option<tempfile::TempDir>,
    profile_path: PathBuf,
    pid: Option<u32>,
}

fn remove_dir_retrying(path: &Path) {
    for _ in 0..10 {
        if std::fs::remove_dir_all(path).is_ok() || !path.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn kill_tree(pid: u32) {
    let pid = pid.to_string();
    let _ = if cfg!(windows) {
        std::process::Command::new("taskkill")
            .args(["/PID", &pid, "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
    } else {
        std::process::Command::new("kill")
            .args(["-KILL", &pid])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
    };
}

fn viewport_mismatch(actual: f64, expected: f64) -> Option<ProtodactylError> {
    if (actual - expected).abs() <= 0.5 {
        return None;
    }
    Some(
        failed(format!(
            "page width {actual} px did not match device width {expected} px"
        ))
        .with_hint(format!(
            "check the page CSS for fixed widths or zoom; the layout width must equal the device width ({expected} px)"
        )),
    )
}

impl Browser {
    pub fn launch(path: &Path) -> Result<Browser> {
        Browser::launch_in(path, &std::env::temp_dir())
    }

    pub fn launch_in(path: &Path, profile_root: &Path) -> Result<Browser> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| failed(format!("cannot start async runtime: {e}")))?;
        let profile = tempfile::Builder::new()
            .prefix("protodactyl-browser-")
            .tempdir_in(profile_root)
            .map_err(|e| failed(format!("cannot create browser profile directory: {e}")))?;
        let config = BrowserConfig::builder()
            .chrome_executable(path)
            .user_data_dir(profile.path())
            .new_headless_mode()
            .viewport(None)
            .args(LAUNCH_FLAGS)
            .build()
            .map_err(|e| failed(format!("invalid browser configuration: {e}")))?;
        let launched = runtime.block_on(async { Cdp::launch(config).await });
        let profile_path = profile.path().to_path_buf();
        let (mut cdp, mut handler) = match launched {
            Ok(pair) => pair,
            Err(e) => {
                drop(profile);
                remove_dir_retrying(&profile_path);
                return Err(failed(format!("cannot launch {}: {e}", path.display()))
                    .with_hint("set PROTODACTYL_BROWSER to a working Chrome or Edge executable"));
            }
        };
        let pid = cdp.get_mut_child().and_then(|c| c.as_mut_inner().id());
        let debug = std::env::var_os("PROTODACTYL_DEBUG").is_some();
        let task = runtime.spawn(async move {
            while let Some(event) = handler.next().await {
                if let Err(e) = event
                    && debug
                {
                    eprintln!("cdp: {e}");
                }
            }
        });
        Ok(Browser {
            runtime,
            cdp: Some(cdp),
            handler: Some(task),
            profile: Some(profile),
            profile_path,
            pid,
        })
    }

    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    pub fn profile_dir(&self) -> &Path {
        &self.profile_path
    }

    pub fn capture_page(
        &self,
        url: &str,
        device: &DeviceProfile,
        id_attr: &str,
        timeout: Duration,
    ) -> Result<(Vec<Element>, Vec<u8>)> {
        let cdp = self
            .cdp
            .as_ref()
            .ok_or_else(|| failed("browser is closed"))?;
        self.runtime.block_on(async {
            let page = within(Duration::from_secs(15), cdp.new_page("about:blank"))
                .await
                .map_err(|_| failed("timed out opening a browser page"))?
                .map_err(|e| failed(format!("cannot open a browser page: {e}")))?;
            let outcome = within(timeout, run_capture(&page, url, device, id_attr)).await;
            let _ = within(Duration::from_secs(3), page.close()).await;
            match outcome {
                Ok(result) => result,
                Err(_) => Err(failed(format!(
                    "timed out after {} s loading {url}",
                    timeout.as_secs_f64()
                ))
                .with_hint("check that the page finishes loading, or raise the timeout")),
            }
        })
    }
}

async fn eval<T: serde::de::DeserializeOwned>(page: &Page, expression: String) -> Result<T> {
    let params = EvaluateParams::builder()
        .expression(expression)
        .await_promise(true)
        .return_by_value(true)
        .build()
        .map_err(|e| failed(format!("invalid script: {e}")))?;
    let result = page
        .evaluate_expression(params)
        .await
        .map_err(|e| failed(format!("script failed: {e}")))?;
    result
        .into_value()
        .map_err(|e| failed(format!("unexpected script result: {e}")))
}

async fn run_capture(
    page: &Page,
    url: &str,
    device: &DeviceProfile,
    id_attr: &str,
) -> Result<(Vec<Element>, Vec<u8>)> {
    let metrics = SetDeviceMetricsOverrideParams::new(
        device.width.round() as i64,
        device.height.round() as i64,
        device.density,
        false,
    );
    page.execute(metrics)
        .await
        .map_err(|e| failed(format!("cannot set device metrics: {e}")))?;
    let still = SetEmulatedMediaParams::builder()
        .feature(MediaFeature::new("prefers-reduced-motion", "reduce"))
        .build();
    page.execute(still)
        .await
        .map_err(|e| failed(format!("cannot ask the page for reduced motion: {e}")))?;
    let navigated = page
        .execute(NavigateParams::new(url))
        .await
        .map_err(|e| failed(format!("navigation to {url} failed: {e}")))?;
    if let Some(error) = navigated.result.error_text {
        return Err(failed(format!("navigation to {url} failed: {error}"))
            .with_hint("check that the app is running and the URL is reachable"));
    }

    let status: i64 = loop {
        let (href, status): (String, i64) = eval(
            page,
            "(() => { const e = performance.getEntriesByType('navigation')[0]; return [location.href, e && typeof e.responseStatus === 'number' ? e.responseStatus : 0]; })()".to_string(),
        )
        .await?;
        if href != "about:blank" {
            break status;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    if status >= 400 {
        return Err(failed(format!("{url} responded with HTTP {status}"))
            .with_hint("start the app or fix the page URL in protodactyl.json"));
    }

    let _: bool = eval(page, format!("({READY_JS})()")).await?;

    let inner: f64 = eval(page, "window.innerWidth".to_string()).await?;
    if let Some(error) = viewport_mismatch(inner, device.width) {
        return Err(error);
    }

    let id_json = serde_json::to_string(id_attr).map_err(|e| failed(e.to_string()))?;
    let raw: String = eval(page, format!("({COLLECT_JS})({id_json})")).await?;
    let elements: Vec<Element> = serde_json::from_str(&raw)
        .map_err(|e| failed(format!("collected elements are malformed: {e}")))?;

    let png = page
        .screenshot(
            ScreenshotParams::builder()
                .format(CaptureScreenshotFormat::Png)
                .build(),
        )
        .await
        .map_err(|e| failed(format!("screenshot failed: {e}")))?;
    Ok((elements, png))
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _guard = self.runtime.enter();
        if let Some(mut cdp) = self.cdp.take() {
            let clean = self.runtime.block_on(async {
                let closed = within(Duration::from_secs(5), cdp.close()).await;
                let exited = within(Duration::from_secs(5), cdp.wait()).await;
                matches!(closed, Ok(Ok(_))) && matches!(exited, Ok(Ok(_)))
            });
            if !clean {
                if let Some(pid) = self.pid {
                    kill_tree(pid);
                }
                self.runtime.block_on(async {
                    let _ = within(Duration::from_secs(5), cdp.kill()).await;
                });
            }
        }
        if let Some(task) = self.handler.take() {
            task.abort();
        }
        if let Some(profile) = self.profile.take() {
            let path = profile.path().to_path_buf();
            drop(profile);
            remove_dir_retrying(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::viewport_mismatch;

    #[test]
    fn equal_widths_pass() {
        assert!(viewport_mismatch(412.0, 412.0).is_none());
        assert!(viewport_mismatch(412.4, 412.0).is_none());
    }

    #[test]
    fn different_widths_name_both_values() {
        let error = viewport_mismatch(980.0, 412.0).unwrap();
        assert_eq!(error.code, protodactyl_model::ErrorCode::CaptureFailed);
        assert!(error.message.contains("980"), "{}", error.message);
        assert!(error.message.contains("412"), "{}", error.message);
        let hint = error.hint.unwrap();
        assert!(hint.contains("fixed widths"), "{hint}");
        assert!(hint.contains("zoom"), "{hint}");
    }
}
