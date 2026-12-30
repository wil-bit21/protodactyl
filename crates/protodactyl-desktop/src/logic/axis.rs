use super::geometry::{Axis, Box4, Handle};
use super::value::{number_at, text_at};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    End,
    Stretch,
    Center,
    Scale,
}

pub fn anchor_of(node: &Value, axis: Axis) -> Anchor {
    let key = match axis {
        Axis::X => "constraints.h",
        Axis::Y => "constraints.v",
    };
    match text_at(node, key).unwrap_or_default() {
        "right" | "bottom" => Anchor::End,
        "left-right" | "top-bottom" => Anchor::Stretch,
        "center" => Anchor::Center,
        "scale" => Anchor::Scale,
        _ => Anchor::Start,
    }
}

pub fn anchor_value(anchor: Anchor, start: f64, size: f64, parent: f64) -> f64 {
    match anchor {
        Anchor::End => parent - (start + size),
        Anchor::Center => start + size / 2.0 - parent / 2.0,
        Anchor::Scale if parent == 0.0 => 0.0,
        Anchor::Scale => (start / parent) * 100.0,
        _ => start,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Limits {
    pub min: [Option<f64>; 2],
    pub max: [Option<f64>; 2],
}

pub fn limits_of(node: &Value) -> Limits {
    Limits {
        min: [number_at(node, "size.minW"), number_at(node, "size.minH")],
        max: [number_at(node, "size.maxW"), number_at(node, "size.maxH")],
    }
}

impl Limits {
    fn within(&self, axis: Axis, value: f64) -> f64 {
        let at = axis.index();
        let value = self.max[at].map_or(value, |max| value.min(max));
        self.min[at].map_or(value, |min| value.max(min))
    }

    pub fn fit(&self, axis: Axis, value: f64) -> f64 {
        self.within(axis, value).max(1.0)
    }
}

pub fn stretch_inset(axis: Axis, current: f64, grown: f64, parent: f64, limits: &Limits) -> f64 {
    let at = axis.index();
    let widest = ((parent - 1.0) / 2.0).floor().max(0.0);
    let highest = widest
        .min(limits.min[at].map_or(f64::INFINITY, |min| ((parent - min) / 2.0).floor().max(0.0)));
    let floor = current.min(0.0);
    let lowest =
        highest.min(limits.max[at].map_or(floor, |max| floor.max(((parent - max) / 2.0).ceil())));
    let hold = |inset: f64| highest.min(lowest.max(inset));
    hold(js_round(hold(current) - grown))
}

/// Rounds halves up, as the web editor does, so both write the same files.
pub fn js_round(value: f64) -> f64 {
    let rounded = (value + 0.5).floor();
    if rounded == 0.0 { 0.0 } else { rounded }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    Stretch,
    Fill,
}

pub fn pin_of(node: &Value, axis: Axis) -> Option<Pin> {
    let anchor = anchor_of(node, axis);
    if anchor == Anchor::Stretch {
        return Some(Pin::Stretch);
    }
    let filled = text_at(node, axis.size_key()) == Some("fill");
    (filled && matches!(anchor, Anchor::Start | Anchor::End)).then_some(Pin::Fill)
}

pub fn pin_note(axis: Axis, pin: Pin) -> &'static str {
    match (pin, axis) {
        (Pin::Stretch, Axis::X) => {
            "This layer stretches left to right. Change its constraint to move it sideways."
        }
        (Pin::Stretch, Axis::Y) => {
            "This layer stretches top to bottom. Change its constraint to move it up or down."
        }
        (Pin::Fill, Axis::X) => {
            "This layer fills the width. Give it a fixed width to move it sideways."
        }
        (Pin::Fill, Axis::Y) => {
            "This layer fills the height. Give it a fixed height to move it up or down."
        }
    }
}

pub fn percent_of(delta: f64, parent: f64) -> f64 {
    if parent == 0.0 {
        0.0
    } else {
        (delta / parent) * 100.0
    }
}

pub fn round_for(anchor: Anchor, value: f64) -> f64 {
    if anchor == Anchor::Scale {
        js_round(value * 100.0) / 100.0
    } else {
        js_round(value)
    }
}

pub fn share_of(size: f64, parent: f64, up: bool) -> f64 {
    let smallest = (percent_of(1.0, parent) * 100.0).ceil() / 100.0;
    let share = percent_of(size, parent);
    let share = if up {
        (share * 100.0).ceil() / 100.0
    } else {
        round_for(Anchor::Scale, share)
    };
    share.max(smallest).max(0.01)
}

pub fn clamp_resize(handle: Handle, from: &Box4, to: &Box4, limits: &Limits) -> Box4 {
    let [mut x, mut y, mut w, mut h] = *to;
    if handle.x != 0 {
        w = limits.within(Axis::X, w);
        if handle.x < 0 {
            x = from[0] + from[2] - w;
        }
    }
    if handle.y != 0 {
        h = limits.within(Axis::Y, h);
        if handle.y < 0 {
            y = from[1] + from[3] - h;
        }
    }
    [x, y, w, h]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn anchors_measure_from_their_own_edge() {
        let node = json!({"constraints": {"h": "right", "v": "scale"}});
        assert_eq!(anchor_of(&node, Axis::X), Anchor::End);
        assert_eq!(anchor_of(&node, Axis::Y), Anchor::Scale);
        assert_eq!(anchor_value(Anchor::End, 10.0, 20.0, 100.0), 70.0);
        assert_eq!(anchor_value(Anchor::Scale, 25.0, 0.0, 50.0), 50.0);
        assert_eq!(anchor_value(Anchor::Center, 40.0, 20.0, 100.0), 0.0);
    }

    #[test]
    fn a_filled_axis_is_pinned_unless_it_is_centred() {
        let node = json!({"size": {"w": "fill"}, "constraints": {"h": "left", "v": "top"}});
        assert_eq!(pin_of(&node, Axis::X), Some(Pin::Fill));
        assert_eq!(pin_of(&node, Axis::Y), None);
        let node = json!({"size": {"w": "fill"}, "constraints": {"h": "center"}});
        assert_eq!(pin_of(&node, Axis::X), None);
    }

    #[test]
    fn stretching_keeps_a_pixel_and_the_limits() {
        let none = Limits::default();
        assert_eq!(stretch_inset(Axis::X, 10.0, 6.0, 100.0, &none), 4.0);
        assert_eq!(stretch_inset(Axis::X, 10.0, -500.0, 100.0, &none), 49.0);
        let limits = Limits {
            min: [Some(60.0), None],
            max: [None, None],
        };
        assert_eq!(stretch_inset(Axis::X, 10.0, -500.0, 100.0, &limits), 20.0);
    }

    #[test]
    fn resizing_stops_at_the_limits_and_holds_the_far_edge() {
        let limits = Limits {
            min: [Some(50.0), None],
            max: [None, None],
        };
        let west = Handle { x: -1, y: 0 };
        assert_eq!(
            clamp_resize(
                west,
                &[0.0, 0.0, 100.0, 10.0],
                &[80.0, 0.0, 20.0, 10.0],
                &limits
            ),
            [50.0, 0.0, 50.0, 10.0]
        );
    }

    #[test]
    fn halves_round_up_like_the_web_editor() {
        assert_eq!(js_round(-0.5), 0.0);
        assert_eq!(js_round(-1.5), -1.0);
        assert_eq!(js_round(2.5), 3.0);
    }
}
