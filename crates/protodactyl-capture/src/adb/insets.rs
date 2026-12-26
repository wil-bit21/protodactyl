use protodactyl_model::DeviceProfile;

pub const INSETS_FALLBACK_WARNING: &str = "could not read insets; used device profile bars";

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

impl Insets {
    pub fn safe_area(&self, density: f64) -> [f64; 4] {
        [
            round2(self.top / density),
            round2(self.right / density),
            round2(self.bottom / density),
            round2(self.left / density),
        ]
    }
}

pub(crate) fn integers(text: &str) -> Vec<i64> {
    let mut found = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let negative = bytes[index] == b'-'
            && bytes
                .get(index + 1)
                .is_some_and(|next| next.is_ascii_digit());
        if bytes[index].is_ascii_digit() || negative {
            let start = index;
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            if let Ok(value) = text[start..index].parse::<i64>() {
                found.push(value);
            }
        } else {
            index += 1;
        }
    }
    found
}

fn display_lines(text: &str) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    let header = |line: &str| -> Option<i64> {
        let trimmed = line.trim_start();
        let rest = trimmed.strip_prefix("Display: mDisplayId=")?;
        integers(rest).first().copied()
    };
    if !lines.iter().any(|line| header(line).is_some()) {
        return lines;
    }
    let Some(start) = lines.iter().position(|line| header(line) == Some(0)) else {
        return Vec::new();
    };
    let end = lines[start + 1..]
        .iter()
        .position(|line| header(line).is_some())
        .map_or(lines.len(), |offset| start + 1 + offset);
    lines[start..end].to_vec()
}

fn source_type(line: &str) -> Option<&str> {
    if !line.contains("InsetsSource") {
        return None;
    }
    let at = line.find("type=")?;
    line[at + "type=".len()..].split_whitespace().next()
}

fn frame_of(line: &str) -> Option<[i64; 4]> {
    let at = line.find("frame=")?;
    let numbers = integers(&line[at + "frame=".len()..]);
    (numbers.len() >= 4).then(|| [numbers[0], numbers[1], numbers[2], numbers[3]])
}

fn from_sources(lines: &[&str]) -> Option<Insets> {
    let mut insets = Insets::default();
    for line in lines {
        let Some(kind) = source_type(line) else {
            continue;
        };
        if line.contains("visible=false") {
            continue;
        }
        let Some([left, top, right, bottom]) = frame_of(line) else {
            continue;
        };
        let width = (right - left).max(0) as f64;
        let height = (bottom - top).max(0) as f64;
        match kind {
            "statusBars" | "ITYPE_STATUS_BAR" => insets.top = insets.top.max(height),
            "navigationBars" | "ITYPE_NAVIGATION_BAR" => {
                if height <= width {
                    insets.bottom = insets.bottom.max(height);
                } else if left == 0 {
                    insets.left = insets.left.max(width);
                } else {
                    insets.right = insets.right.max(width);
                }
            }
            _ => {}
        }
    }
    (insets != Insets::default()).then_some(insets)
}

fn focus_token(lines: &[&str]) -> Option<String> {
    lines.iter().find_map(|line| {
        let at = line.find("mCurrentFocus=Window{")?;
        let rest = &line[at + "mCurrentFocus=Window{".len()..];
        let token = rest.split_whitespace().next()?;
        Some(token.trim_end_matches('}').to_string())
    })
}

fn window_block<'a>(text: &'a str, token: &str) -> Vec<&'a str> {
    let marker = format!("Window{{{token} ");
    let mut block = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.trim_start().starts_with("Window #") {
            inside = line.contains(&marker);
            continue;
        }
        if inside {
            block.push(line);
        }
    }
    block
}

fn from_window(block: &[&str]) -> Option<Insets> {
    let on_default_display = block
        .iter()
        .filter_map(|line| line.trim_start().strip_prefix("mDisplayId="))
        .all(|rest| integers(rest).first() == Some(&0));
    if !on_default_display {
        return None;
    }
    for line in block {
        let numbers = if line.contains("Cur insets") {
            line.find("stable=[")
                .map(|at| integers(&line[at + "stable=".len()..]))
        } else {
            line.find("mStableInsets=")
                .map(|at| integers(&line[at + "mStableInsets=".len()..]))
        };
        let Some(numbers) = numbers.filter(|numbers| numbers.len() >= 4) else {
            continue;
        };
        let insets = Insets {
            left: numbers[0] as f64,
            top: numbers[1] as f64,
            right: numbers[2] as f64,
            bottom: numbers[3] as f64,
        };
        return (insets != Insets::default()).then_some(insets);
    }
    None
}

pub fn status_bar_hidden(dumpsys_window: &str) -> bool {
    display_lines(dumpsys_window).iter().any(|line| {
        matches!(source_type(line), Some("statusBars" | "ITYPE_STATUS_BAR"))
            && line.contains("visible=false")
    })
}

pub fn read_insets(dumpsys_window: &str) -> Option<Insets> {
    let lines = display_lines(dumpsys_window);
    if let Some(insets) = from_sources(&lines) {
        return Some(insets);
    }
    let token = focus_token(&lines)?;
    from_window(&window_block(dumpsys_window, &token))
}

pub fn profile_insets(profile: &DeviceProfile, density: f64) -> (Insets, String) {
    (
        Insets {
            top: (profile.status_bar * density).round(),
            bottom: (profile.nav_bar * density).round(),
            left: 0.0,
            right: 0.0,
        },
        INSETS_FALLBACK_WARNING.to_string(),
    )
}
