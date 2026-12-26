use std::path::{Path, PathBuf};

use protodactyl_capture::adb::{
    AdbDevice, AdbExec, AdbSource, Insets, STEP_TIMEOUT, read_density, read_insets,
    read_screen_size, select_device, status_bar_hidden,
};
use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    Cutout, DeviceProfile, ErrorCode, NavStyle, NodeId, Platform, ProtodactylError, Result,
    builtin_devices, from_json_bytes,
};
use protodactyl_ops::Op;
use serde_json::Value;

use crate::cli::{DeviceCommand, WriteFlags};
use crate::commands::capture::{open_adb, with_device_hint};
use crate::commands::common::{Reply, finish, internal, load, read_input, submit, usage};
use crate::output::table;

const BUTTONS_FROM_DP: f64 = 40.0;

fn list(project: Option<PathBuf>) -> Result<Reply> {
    let (_, loaded) = load(project)?;
    let sources = [
        ("builtin", builtin_devices()),
        ("project", loaded.manifest.devices.clone()),
    ];
    let mut data = Vec::new();
    let mut rows = vec![vec![
        "ID".to_string(),
        "SIZE".into(),
        "PLATFORM".into(),
        "SOURCE".into(),
    ]];
    for (source, devices) in sources {
        for device in devices {
            let mut value = serde_json::to_value(&device).map_err(internal)?;
            if let Value::Object(map) = &mut value {
                map.insert("source".into(), Value::String(source.to_string()));
            }
            let platform = value["platform"].as_str().unwrap_or_default().to_string();
            rows.push(vec![
                device.id.clone(),
                format!("{}x{}", device.width, device.height),
                platform,
                source.to_string(),
            ]);
            data.push(value);
        }
    }
    Ok(Reply::new(Value::Array(data), table(&rows)))
}

pub fn run(json: bool, project: Option<PathBuf>, command: DeviceCommand) -> i32 {
    finish(json, execute(project, command))
}

fn execute(project: Option<PathBuf>, command: DeviceCommand) -> Result<Reply> {
    match command {
        DeviceCommand::List => list(project),
        DeviceCommand::Add {
            source,
            from_adb,
            id,
            serial,
            adb_fixture,
            write,
        } => match source {
            Some(source) if !from_adb => {
                if id.is_some() || serial.is_some() || adb_fixture.is_some() {
                    return Err(usage(
                        "--id and --serial apply to --from-adb only",
                        "add --from-adb to read the profile from the phone, or drop --id and --serial",
                    ));
                }
                let (bytes, name) = read_input(&source)?;
                let device: DeviceProfile = from_json_bytes(&bytes, &name)?;
                submit(project, vec![Op::DeviceAdd { device }], &write, None)
            }
            _ => add_from_adb(
                project,
                id.as_deref(),
                serial.as_deref(),
                adb_fixture.as_deref(),
                &write,
            ),
        },
    }
}

fn text_of(adb: &dyn AdbExec, serial: &str, args: &[&str]) -> Result<String> {
    let bytes = adb
        .run(Some(serial), args, STEP_TIMEOUT)
        .map_err(with_device_hint)?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_string())
}

fn pick_device(adb: &dyn AdbExec, serial: Option<&str>) -> Result<AdbDevice> {
    if let Some(wanted) = serial {
        let source = if wanted.starts_with("emulator-") {
            AdbSource::Emulator
        } else {
            AdbSource::Device
        };
        return select_device(adb, source, Some(wanted));
    }
    let no_device = |error: &ProtodactylError| {
        error.code == ErrorCode::CaptureFailed && error.message.starts_with("no Android ")
    };
    match select_device(adb, AdbSource::Device, None) {
        Err(first) if no_device(&first) => match select_device(adb, AdbSource::Emulator, None) {
            Err(second) if no_device(&second) => Err(first),
            other => other,
        },
        other => other,
    }
}

pub(crate) fn model_slug(model: &str) -> String {
    let mut slug = String::new();
    for c in model.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_string()
}

fn rects_after(text: &str, marker: &str) -> Vec<[i64; 4]> {
    let Some(start) = text.find(marker) else {
        return Vec::new();
    };
    let tail = &text[start..];
    let tail = tail.split("waterfall").next().unwrap_or(tail);
    let mut rects = Vec::new();
    for part in tail.split("Rect(").skip(1) {
        let Some((inside, _)) = part.split_once(')') else {
            continue;
        };
        let numbers: Vec<i64> = inside
            .replace(" - ", ",")
            .split(',')
            .filter_map(|n| n.trim().parse::<i64>().ok())
            .collect();
        if let [left, top, right, bottom] = numbers[..]
            && right > left
            && bottom > top
        {
            rects.push([left, top, right, bottom]);
        }
    }
    rects
}

enum CutoutRead {
    PunchHole,
    Absent,
    Unrecognised,
}

fn is_punch_hole(rect: [i64; 4], screen: (f64, f64), round: bool) -> bool {
    let width = (rect[2] - rect[0]) as f64;
    let height = (rect[3] - rect[1]) as f64;
    let ratio = width / height;
    let centre = (rect[0] + rect[2]) as f64 / 2.0;
    rect[1] as f64 <= screen.1 / 20.0
        && (round || (0.8..=1.25).contains(&ratio))
        && (centre - screen.0 / 2.0).abs() <= screen.0 * 0.1
}

fn is_round_hole(line: &str) -> bool {
    let Some(start) = line.find("cutoutSpec={") else {
        return false;
    };
    let rest = &line[start + "cutoutSpec={".len()..];
    let Some(end) = rest.find('}') else {
        return false;
    };
    let spec = rest[..end].split('@').next().unwrap_or_default();
    let tokens: Vec<&str> = spec.split_whitespace().collect();
    let [first, _, rest @ .., last] = &tokens[..] else {
        return false;
    };
    let is_command = |token: &str, letter: &str| token.eq_ignore_ascii_case(letter);
    if !is_command(first, "m") || !is_command(last, "z") {
        return false;
    }
    let [command, body @ ..] = rest else {
        return false;
    };
    if !is_command(command, "a") {
        return false;
    }
    let mut arcs: Vec<&[&str]> = Vec::new();
    let mut at = 0;
    while at < body.len() {
        if is_command(body[at], "a") {
            at += 1;
            continue;
        }
        let Some(arc) = body.get(at..at + 5) else {
            return false;
        };
        arcs.push(arc);
        at += 5;
    }
    arcs.len() >= 2
        && arcs.iter().all(|arc| {
            arc[0]
                .split_once(',')
                .and_then(|(rx, ry)| Some((rx.parse::<f64>().ok()?, ry.parse::<f64>().ok()?)))
                .is_some_and(|(rx, ry)| rx > 0.0 && rx == ry)
        })
}

fn read_cutout(window: &str, screen: (f64, f64)) -> CutoutRead {
    let sets: Vec<(Vec<[i64; 4]>, bool)> = window
        .lines()
        .filter(|line| line.contains("DisplayCutout{") && line.contains("boundingRect"))
        .map(|line| (rects_after(line, "boundingRect"), is_round_hole(line)))
        .collect();
    if sets.is_empty() {
        let said_none = window.contains("NO_CUTOUT") || window.contains("DisplayCutout=null");
        return if said_none {
            CutoutRead::Absent
        } else {
            CutoutRead::Unrecognised
        };
    }
    match sets.iter().find(|(rects, _)| !rects.is_empty()) {
        None => CutoutRead::Absent,
        Some((rects, round)) => match rects[..] {
            [rect] if is_punch_hole(rect, screen, *round) => CutoutRead::PunchHole,
            _ => CutoutRead::Unrecognised,
        },
    }
}

fn profile_id(model: &str, chosen: Option<&str>) -> Result<String> {
    let id = match chosen {
        Some(id) => id.to_string(),
        None => model_slug(model),
    };
    if id.is_empty() {
        return Err(usage(
            "the phone did not report a model name to build an id from",
            "pass --id <id>, e.g. --id my-pixel",
        ));
    }
    NodeId::new(&id).map_err(|error| {
        let error = ProtodactylError::new(
            error.code,
            format!("{id:?} is not a valid device id: {}", error.message),
        );
        error.with_hint(
            "pass --id with lowercase letters and digits separated by hyphens, e.g. --id my-pixel",
        )
    })?;
    Ok(id)
}

struct ProfileRead {
    profile: DeviceProfile,
    insets_readable: bool,
    status_bar_hidden: bool,
    cutout_recognised: bool,
}

fn read_profile(
    adb: &dyn AdbExec,
    serial: Option<&str>,
    chosen: Option<&str>,
) -> Result<ProfileRead> {
    let device = pick_device(adb, serial).map_err(with_device_hint)?;
    let serial = device.serial.as_str();
    let (width_px, height_px) = read_screen_size(adb, serial).map_err(with_device_hint)?;
    let (width_px, height_px) = (width_px as f64, height_px as f64);
    let density = read_density(adb, serial).map_err(with_device_hint)?;
    let model = text_of(adb, serial, &["shell", "getprop", "ro.product.model"])
        .ok()
        .filter(|model| !model.is_empty())
        .unwrap_or_else(|| device.model.replace('_', " "));
    let id = profile_id(&model, chosen)?;
    let window = text_of(adb, serial, &["shell", "dumpsys", "window"]).unwrap_or_default();
    let insets = read_insets(&window).filter(|insets: &Insets| {
        insets.top + insets.bottom <= height_px && insets.left + insets.right <= width_px
    });
    let readable = insets.is_some();
    let cutout = read_cutout(&window, (width_px, height_px));
    let safe_area = insets.unwrap_or_default().safe_area(density);
    let bar_hidden = readable && safe_area[0] == 0.0 && status_bar_hidden(&window);
    let nav_bar = safe_area[2];
    let profile = DeviceProfile {
        id,
        width: width_px / density,
        height: height_px / density,
        density,
        platform: Platform::Android,
        safe_area,
        status_bar: safe_area[0],
        nav_bar,
        frame_radius: None,
        cutout: Some(match cutout {
            CutoutRead::PunchHole => Cutout::PunchHole,
            _ => Cutout::None,
        }),
        nav_style: Some(if nav_bar >= BUTTONS_FROM_DP {
            NavStyle::Buttons
        } else {
            NavStyle::Gesture
        }),
    };
    Ok(ProfileRead {
        profile,
        insets_readable: readable,
        status_bar_hidden: bar_hidden,
        cutout_recognised: !matches!(cutout, CutoutRead::Unrecognised),
    })
}

fn add_from_adb(
    project: Option<PathBuf>,
    id: Option<&str>,
    serial: Option<&str>,
    fixture: Option<&Path>,
    write: &WriteFlags,
) -> Result<Reply> {
    let adb = open_adb(fixture)?;
    let read = read_profile(adb.as_ref(), serial, id)?;
    let device = read.profile;
    let readable = read.insets_readable;
    let cutout_name = match device.cutout {
        Some(Cutout::PunchHole) => "punch-hole",
        _ => "none",
    };
    let summary = format!(
        "device profile {}: {:.2}x{:.2} dp at density {}, bars {}/{} dp, cutout {cutout_name}",
        device.id, device.width, device.height, device.density, device.status_bar, device.nav_bar
    );
    let value = serde_json::to_value(&device).map_err(internal)?;
    let device_id = device.id.clone();
    let mut reply = submit(project, vec![Op::DeviceAdd { device }], write, None).map_err(
        |error| match error.code {
            ErrorCode::DuplicateId => error.with_hint(format!(
                "a device named {device_id:?} already exists; pass --id <new id> to add this phone under another name"
            )),
            _ => error,
        },
    )?;
    if let Value::Object(map) = &mut reply.data {
        map.insert("device".to_string(), value);
    }
    reply.text = format!(
        "{summary}\nuse it with --device {device_id} on capture and compare\n{}",
        reply.text
    );
    if !readable {
        reply.warnings.push(Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::DeviceCapture,
            file: "protodactyl.json".to_string(),
            at: None,
            message:
                "could not read the system bars from dumpsys window; the profile has no safe area"
                    .to_string(),
            hint: Some("unlock the phone with an app open and run the command again".to_string()),
        });
    }
    if read.status_bar_hidden {
        reply.warnings.push(Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::DeviceCapture,
            file: "protodactyl.json".to_string(),
            at: None,
            message: "the status bar was hidden when the phone was read (top inset 0), so the profile has no status bar".to_string(),
            hint: Some("keep an ordinary app with a visible status bar in front and run the command again (add --dry-run to check first; a profile already written needs --id <new id>, or its entry removed from design/protodactyl.json)".to_string()),
        });
    }
    if !read.cutout_recognised {
        reply.warnings.push(Diagnostic {
            severity: Severity::Warning,
            details: None,
            code: DiagCode::DeviceCapture,
            file: "protodactyl.json".to_string(),
            at: None,
            message: "cutout not detected: dumpsys window showed no single round camera hole at the top centre, so the profile has cutout none".to_string(),
            hint: Some(format!(
                "if the phone has a camera hole, notch or island, set the `cutout` of device {device_id:?} in design/protodactyl.json to punch-hole, notch or island"
            )),
        });
    }
    Ok(reply)
}
