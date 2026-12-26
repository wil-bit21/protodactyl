use protodactyl_model::{HConstraint, ResolvedNode, SizeSpec, VConstraint};
use taffy::prelude::{Dimension, LengthPercentageAuto, Rect, auto, length, percent};

pub(crate) struct AbsoluteStyle {
    pub(crate) inset: Rect<LengthPercentageAuto>,
    pub(crate) width: Option<Dimension>,
    pub(crate) height: Option<Dimension>,
}

pub(crate) fn style(node: &ResolvedNode) -> AbsoluteStyle {
    let x = node.position.as_ref().map_or(0.0, |position| position.x) as f32;
    let y = node.position.as_ref().map_or(0.0, |position| position.y) as f32;
    let constraints = node.constraints.as_ref();
    let horizontal = constraints.map_or(HConstraint::Left, |value| value.h);
    let vertical = constraints.map_or(VConstraint::Top, |value| value.v);
    let mut inset = Rect {
        top: auto(),
        right: auto(),
        bottom: auto(),
        left: auto(),
    };
    let mut width = None;
    let mut height = None;
    match horizontal {
        HConstraint::Left => {
            inset.left = length(x);
            if node.size.w == SizeSpec::Fill {
                inset.right = length(0.0);
                width = Some(auto());
            }
        }
        HConstraint::Right => {
            inset.right = length(x);
            if node.size.w == SizeSpec::Fill {
                inset.left = length(0.0);
                width = Some(auto());
            }
        }
        HConstraint::LeftRight => {
            inset.left = length(x);
            inset.right = length(x);
            width = Some(auto());
        }
        HConstraint::Center => {
            inset.left = length(0.0);
            if node.size.w == SizeSpec::Fill {
                width = Some(Dimension::percent(1.0));
            }
        }
        HConstraint::Scale => {
            inset.left = percent(x / 100.0);
            match node.size.w {
                SizeSpec::Px(value) => width = Some(Dimension::percent(value as f32 / 100.0)),
                SizeSpec::Fill => width = Some(Dimension::percent(1.0)),
                SizeSpec::Hug => {}
            }
        }
    }
    match vertical {
        VConstraint::Top => {
            inset.top = length(y);
            if node.size.h == SizeSpec::Fill {
                inset.bottom = length(0.0);
                height = Some(auto());
            }
        }
        VConstraint::Bottom => {
            inset.bottom = length(y);
            if node.size.h == SizeSpec::Fill {
                inset.top = length(0.0);
                height = Some(auto());
            }
        }
        VConstraint::TopBottom => {
            inset.top = length(y);
            inset.bottom = length(y);
            height = Some(auto());
        }
        VConstraint::Center => {
            inset.top = length(0.0);
            if node.size.h == SizeSpec::Fill {
                height = Some(Dimension::percent(1.0));
            }
        }
        VConstraint::Scale => {
            inset.top = percent(y / 100.0);
            match node.size.h {
                SizeSpec::Px(value) => height = Some(Dimension::percent(value as f32 / 100.0)),
                SizeSpec::Fill => height = Some(Dimension::percent(1.0)),
                SizeSpec::Hug => {}
            }
        }
    }
    AbsoluteStyle {
        inset,
        width,
        height,
    }
}

pub(crate) fn centered_location(
    node: &ResolvedNode,
    parent_width: f64,
    parent_height: f64,
    child_width: f64,
    child_height: f64,
) -> (Option<f64>, Option<f64>) {
    let x = node.position.as_ref().map_or(0.0, |position| position.x);
    let y = node.position.as_ref().map_or(0.0, |position| position.y);
    let constraints = node.constraints.as_ref();
    let horizontal = constraints.map_or(HConstraint::Left, |value| value.h);
    let vertical = constraints.map_or(VConstraint::Top, |value| value.v);
    (
        (horizontal == HConstraint::Center).then_some(parent_width / 2.0 + x - child_width / 2.0),
        (vertical == VConstraint::Center).then_some(parent_height / 2.0 + y - child_height / 2.0),
    )
}
