use std::path::{Path, PathBuf};

use protodactyl_capture::count_elements;
use protodactyl_capture::devserver::process_env;
use protodactyl_capture::flutter::{FLUTTER_TIMEOUT, FlutterRun, run_flutter};
use protodactyl_model::{DeviceProfile, Result, ScreenRef};

use crate::commands::shared::state_name;

pub(crate) struct FlutterSession {
    root: PathBuf,
    human: bool,
}

pub(crate) fn test_file(screen: &str) -> String {
    format!(
        "test/protodactyl/{}_protodactyl_test.dart",
        screen.replace('-', "_")
    )
}

impl FlutterSession {
    pub(crate) const KIND: &'static str = "flutter";

    pub(crate) fn new(root: &Path, human: bool) -> FlutterSession {
        FlutterSession {
            root: root.to_path_buf(),
            human,
        }
    }

    pub(crate) fn capture(
        &self,
        sref: &ScreenRef,
        device: &DeviceProfile,
        dir: &Path,
    ) -> Result<usize> {
        let screen = sref.screen.as_str();
        let state = state_name(sref);
        let run = FlutterRun {
            app_root: &self.root,
            test_file: test_file(screen),
            screen,
            state: &state,
            device,
            out_dir: dir.to_path_buf(),
            timeout: FLUTTER_TIMEOUT,
        };
        if self.human && self.root.join(&run.test_file).is_file() {
            eprintln!("running flutter test (first run can be slow)");
        }
        let capture = run_flutter(&run, &process_env())?;
        Ok(count_elements(&capture.elements))
    }
}
