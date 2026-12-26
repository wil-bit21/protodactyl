use std::path::Path;
use std::time::Duration;

use protodactyl_model::{
    AdapterInfo, CAPTURE_SCHEMA, Capture, CaptureSource, DeviceProfile, Element, ErrorCode,
    ProtodactylError, Result, SystemUi, Viewport,
};

use crate::chrome::Browser;

pub const ID_ATTR: &str = "data-mock-id";
pub const IMAGE_NAME: &str = "capture.png";
pub const ADAPTER_NAME: &str = "protodactyl-web";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct WebCapture {
    pub capture: Capture,
    pub png: Vec<u8>,
}

pub fn build_capture(
    screen: &str,
    state: &str,
    device: &DeviceProfile,
    elements: Vec<Element>,
) -> Capture {
    Capture {
        schema: CAPTURE_SCHEMA.to_string(),
        source: CaptureSource::Web,
        adapter: Some(AdapterInfo {
            name: ADAPTER_NAME.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            framework_version: None,
        }),
        screen: screen.to_string(),
        state: state.to_string(),
        device: device.id.clone(),
        viewport: Viewport {
            width: device.width,
            height: device.height,
            density: device.density,
            safe_area: None,
        },
        image: Some(IMAGE_NAME.to_string()),
        system_ui: SystemUi::Excluded,
        elements,
        device_info: None,
    }
}

pub fn count_elements(elements: &[Element]) -> usize {
    elements
        .iter()
        .map(|e| 1 + count_elements(&e.children))
        .sum()
}

pub fn capture_web(
    browser: &Browser,
    url: &str,
    screen: &str,
    state: &str,
    device: &DeviceProfile,
    timeout: Duration,
) -> Result<WebCapture> {
    let (elements, png) = browser.capture_page(url, device, ID_ATTR, timeout)?;
    Ok(WebCapture {
        capture: build_capture(screen, state, device, elements),
        png,
    })
}

impl WebCapture {
    pub fn write(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir).map_err(|e| {
            ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!("{}: cannot create capture directory: {e}", dir.display()),
            )
        })?;
        let image = dir.join(IMAGE_NAME);
        std::fs::write(&image, &self.png).map_err(|e| {
            ProtodactylError::new(
                ErrorCode::CaptureFailed,
                format!("{}: cannot write capture image: {e}", image.display()),
            )
        })?;
        self.capture.write(&dir.join("capture.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protodactyl_model::{CapturedStyle, Platform, StyleSource};

    fn device() -> DeviceProfile {
        DeviceProfile {
            id: "pixel-8".into(),
            width: 412.0,
            height: 915.0,
            density: 2.625,
            platform: Platform::Web,
            safe_area: [0.0; 4],
            status_bar: 0.0,
            nav_bar: 0.0,
            frame_radius: None,
            cutout: None,
            nav_style: None,
        }
    }

    fn element(id: &str, children: Vec<Element>) -> Element {
        Element {
            id: Some(id.to_string()),
            native_type: "div".into(),
            role: "none".into(),
            bounds: Some([0.0, 0.0, 10.0, 10.0]),
            text: None,
            style: CapturedStyle::default(),
            style_source: StyleSource::Exact,
            visible: true,
            window: None,
            children,
        }
    }

    #[test]
    fn capture_records_adapter_viewport_and_excluded_system_ui() {
        let capture = build_capture("login", "error", &device(), vec![]);
        assert_eq!(capture.source, CaptureSource::Web);
        assert_eq!(capture.system_ui, SystemUi::Excluded);
        let adapter = capture.adapter.unwrap();
        assert_eq!(adapter.name, "protodactyl-web");
        assert_eq!(adapter.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(capture.viewport.density, 2.625);
        assert_eq!(capture.state, "error");
        assert_eq!(capture.image.as_deref(), Some("capture.png"));
    }

    #[test]
    fn counts_nested_elements() {
        let tree = vec![element("a", vec![element("b", vec![element("c", vec![])])])];
        assert_eq!(count_elements(&tree), 3);
    }

    #[test]
    fn write_roundtrips_through_capture_load() {
        let dir = tempfile::tempdir().unwrap();
        let web = WebCapture {
            capture: build_capture("login", "default", &device(), vec![element("a", vec![])]),
            png: b"\x89PNG".to_vec(),
        };
        web.write(&dir.path().join("web").join("login@default"))
            .unwrap();
        let loaded = Capture::load(&dir.path().join("web/login@default/capture.json")).unwrap();
        assert_eq!(loaded, web.capture);
        assert!(dir.path().join("web/login@default/capture.png").is_file());
    }
}
