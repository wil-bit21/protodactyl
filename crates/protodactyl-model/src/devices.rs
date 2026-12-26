use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::value::{ser_num, ser_num_vec, ser_opt_num};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Android,
    Ios,
    Web,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Cutout {
    Island,
    PunchHole,
    Notch,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NavStyle {
    Gesture,
    Buttons,
    None,
}

fn no_insets(v: &[f64; 4]) -> bool {
    v.iter().all(|x| *x == 0.0)
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeviceProfile {
    pub id: String,
    #[serde(serialize_with = "ser_num")]
    pub width: f64,
    #[serde(serialize_with = "ser_num")]
    pub height: f64,
    #[serde(serialize_with = "ser_num")]
    pub density: f64,
    pub platform: Platform,
    #[serde(
        default,
        skip_serializing_if = "no_insets",
        serialize_with = "ser_num_vec"
    )]
    pub safe_area: [f64; 4],
    #[serde(default, skip_serializing_if = "is_zero", serialize_with = "ser_num")]
    pub status_bar: f64,
    #[serde(default, skip_serializing_if = "is_zero", serialize_with = "ser_num")]
    pub nav_bar: f64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "ser_opt_num"
    )]
    pub frame_radius: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutout: Option<Cutout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nav_style: Option<NavStyle>,
}

impl DeviceProfile {
    pub fn effective_cutout(&self) -> Cutout {
        self.cutout.unwrap_or(Cutout::None)
    }

    pub fn effective_nav_style(&self) -> NavStyle {
        self.nav_style.unwrap_or(if self.nav_bar <= 0.0 {
            NavStyle::None
        } else if self.nav_bar >= 40.0 {
            NavStyle::Buttons
        } else {
            NavStyle::Gesture
        })
    }
}

fn with_system(mut device: DeviceProfile, cutout: Cutout, nav_style: NavStyle) -> DeviceProfile {
    device.cutout = Some(cutout);
    device.nav_style = Some(nav_style);
    device
}

fn profile(
    id: &str,
    size: (f64, f64),
    density: f64,
    platform: Platform,
    safe_area: [f64; 4],
    bars: (f64, f64),
    frame_radius: Option<f64>,
) -> DeviceProfile {
    DeviceProfile {
        id: id.to_string(),
        width: size.0,
        height: size.1,
        density,
        platform,
        safe_area,
        status_bar: bars.0,
        nav_bar: bars.1,
        frame_radius,
        cutout: None,
        nav_style: None,
    }
}

pub fn builtin_devices() -> Vec<DeviceProfile> {
    use Cutout::{Island, PunchHole};
    use Platform::{Android, Ios, Web};
    vec![
        with_system(
            profile(
                "pixel-8",
                (412.0, 915.0),
                2.625,
                Android,
                [24.0, 0.0, 24.0, 0.0],
                (24.0, 24.0),
                Some(28.0),
            ),
            PunchHole,
            NavStyle::Gesture,
        ),
        with_system(
            profile(
                "small-android",
                (360.0, 640.0),
                2.0,
                Android,
                [24.0, 0.0, 48.0, 0.0],
                (24.0, 48.0),
                None,
            ),
            Cutout::None,
            NavStyle::Buttons,
        ),
        with_system(
            profile(
                "galaxy-s24",
                (360.0, 780.0),
                3.0,
                Android,
                [24.0, 0.0, 24.0, 0.0],
                (24.0, 24.0),
                Some(24.0),
            ),
            PunchHole,
            NavStyle::Gesture,
        ),
        with_system(
            profile(
                "iphone-15",
                (393.0, 852.0),
                3.0,
                Ios,
                [59.0, 0.0, 34.0, 0.0],
                (54.0, 34.0),
                Some(55.0),
            ),
            Island,
            NavStyle::Gesture,
        ),
        with_system(
            profile(
                "iphone-se",
                (375.0, 667.0),
                2.0,
                Ios,
                [20.0, 0.0, 0.0, 0.0],
                (20.0, 0.0),
                None,
            ),
            Cutout::None,
            NavStyle::None,
        ),
        with_system(
            profile(
                "tablet-android",
                (800.0, 1280.0),
                2.0,
                Android,
                [24.0, 0.0, 48.0, 0.0],
                (24.0, 48.0),
                Some(16.0),
            ),
            Cutout::None,
            NavStyle::Buttons,
        ),
        with_system(
            profile(
                "web-mobile",
                (390.0, 844.0),
                3.0,
                Web,
                [0.0; 4],
                (0.0, 0.0),
                None,
            ),
            Cutout::None,
            NavStyle::None,
        ),
        with_system(
            profile(
                "web-desktop",
                (1440.0, 900.0),
                1.0,
                Web,
                [0.0; 4],
                (0.0, 0.0),
                None,
            ),
            Cutout::None,
            NavStyle::None,
        ),
    ]
}
