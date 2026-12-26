use protodactyl_model::{CaptureSource, ErrorCode, ProtodactylError, Result};

use super::{AdbExec, STEP_TIMEOUT};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub model: String,
    pub state: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdbSource {
    Device,
    Emulator,
}

impl AdbSource {
    pub fn capture_source(self) -> CaptureSource {
        match self {
            AdbSource::Device => CaptureSource::Device,
            AdbSource::Emulator => CaptureSource::Emulator,
        }
    }

    fn accepts(self, serial: &str) -> bool {
        serial.starts_with("emulator-") == (self == AdbSource::Emulator)
    }
}

fn parse_devices(text: &str) -> Vec<AdbDevice> {
    let mut devices = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('*') || line.starts_with("List of devices") {
            continue;
        }
        let mut fields = line.split_whitespace();
        let (Some(serial), Some(state)) = (fields.next(), fields.next()) else {
            continue;
        };
        let model = fields
            .find_map(|field| field.strip_prefix("model:"))
            .unwrap_or("unknown");
        devices.push(AdbDevice {
            serial: serial.to_string(),
            model: model.to_string(),
            state: state.to_string(),
        });
    }
    devices
}

fn failed(message: impl Into<String>) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::CaptureFailed, message)
}

fn kind_word(source: AdbSource) -> &'static str {
    match source {
        AdbSource::Device => "phone",
        AdbSource::Emulator => "emulator",
    }
}

fn other_kind(source: AdbSource) -> AdbSource {
    match source {
        AdbSource::Device => AdbSource::Emulator,
        AdbSource::Emulator => AdbSource::Device,
    }
}

fn source_flag(source: AdbSource) -> &'static str {
    match source {
        AdbSource::Device => "--source device",
        AdbSource::Emulator => "--source emulator",
    }
}

fn article(word: &str) -> &'static str {
    if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

fn wrong_kind(source: AdbSource, found: &AdbDevice, named: bool) -> ProtodactylError {
    let wanted = kind_word(source);
    let actual = kind_word(other_kind(source));
    let label = format!("{} ({})", found.serial, found.model);
    let flag = source_flag(other_kind(source));
    if named {
        failed(format!(
            "{label} is {} {actual}, not {} {wanted}",
            article(actual),
            article(wanted)
        ))
        .with_hint(format!(
            "pass {flag} to use it, or pick {} {wanted} serial",
            article(wanted)
        ))
    } else {
        let tail = match source {
            AdbSource::Device => "connect a phone with USB debugging",
            AdbSource::Emulator => "start an emulator",
        };
        let use_it = match source {
            AdbSource::Device => "the emulator",
            AdbSource::Emulator => "the phone",
        };
        failed(format!(
            "no Android {wanted} found, but {label} is {} {actual}",
            article(actual)
        ))
        .with_hint(format!("pass {flag} to use {use_it}, or {tail}"))
    }
}

pub fn select_device(
    adb: &dyn AdbExec,
    source: AdbSource,
    serial: Option<&str>,
) -> Result<AdbDevice> {
    let out = adb.run(None, &["devices", "-l"], STEP_TIMEOUT)?;
    let all = parse_devices(&String::from_utf8_lossy(&out));
    let candidates: Vec<AdbDevice> = all
        .iter()
        .filter(|device| source.accepts(&device.serial))
        .cloned()
        .collect();
    let chosen = match serial {
        Some(wanted) => match candidates
            .into_iter()
            .find(|device| device.serial == wanted)
        {
            Some(found) => found,
            None => {
                if let Some(other) = all.iter().find(|device| device.serial == wanted) {
                    return Err(wrong_kind(source, other, true));
                }
                return Err(failed(format!("Android device {wanted} is not connected"))
                    .with_hint("run adb devices to list the connected devices, or drop --serial"));
            }
        },
        None => {
            if candidates.is_empty() {
                if let Some(other) = all.iter().find(|device| !source.accepts(&device.serial)) {
                    return Err(wrong_kind(source, other, false));
                }
                return Err(failed(
                    "no Android device found; connect one with USB debugging or start an emulator",
                ));
            }
            if candidates.len() > 1 {
                let listed: Vec<String> = candidates
                    .iter()
                    .map(|device| format!("{} ({})", device.serial, device.model))
                    .collect();
                return Err(ProtodactylError::new(
                    ErrorCode::Usage,
                    format!(
                        "several Android devices are connected: {}",
                        listed.join(", ")
                    ),
                )
                .with_hint("pass --serial <serial> to choose one"));
            }
            candidates.into_iter().next().unwrap()
        }
    };
    match chosen.state.as_str() {
        "device" => Ok(chosen),
        "unauthorized" => Err(
            failed(format!("Android device {} is unauthorized", chosen.serial))
                .with_hint("accept the USB debugging prompt on the phone"),
        ),
        "offline" => Err(
            failed(format!("Android device {} is offline", chosen.serial))
                .with_hint("reconnect the cable or restart the emulator, then try again"),
        ),
        other => Err(failed(format!(
            "Android device {} is not ready (state: {other})",
            chosen.serial
        ))
        .with_hint("run adb devices and wait until the state is device")),
    }
}
