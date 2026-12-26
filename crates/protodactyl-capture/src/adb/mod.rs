mod device;
mod dump;
mod exec;
mod insets;
mod select;

use std::time::Duration;

use protodactyl_model::Result;

pub use device::{
    Clock, DEVICE_ADAPTER_NAME, DEVICE_DUMP_PATH, DEVICE_IMAGE_NAME, DUMP_ATTEMPTS,
    DeviceCaptureRequest, DeviceCaptured, SystemClock, Timing, capture_device,
    capture_device_with_clock, read_density, read_screen_size, resolve_device_link,
};
pub use dump::{
    ParsedDump, dump_is_unready, parse_dump, resource_id_note, resource_id_partial_note,
};
pub use exec::{FakeAdb, SystemAdb};
pub use insets::{INSETS_FALLBACK_WARNING, Insets, profile_insets, read_insets, status_bar_hidden};
pub use select::{AdbDevice, AdbSource, select_device};

pub trait AdbExec {
    fn run(&self, serial: Option<&str>, args: &[&str], timeout: Duration) -> Result<Vec<u8>>;
}

pub const STEP_TIMEOUT: Duration = Duration::from_secs(30);
pub const DUMP_TIMEOUT: Duration = Duration::from_secs(60);

pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
