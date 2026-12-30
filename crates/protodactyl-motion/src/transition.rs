use protodactyl_model::{Direction, TransitionType};

use crate::ops::{
    Clip, IDENTITY, Ink, Op, Rect, center, fill, fit, group, lerp4, scale_about, span, translate,
};

const PARALLAX: f64 = 0.3;
const SHARED_TRAVEL: f64 = 30.0;

pub struct Side {
    pub ops: Vec<Op>,
    pub window: Ink,
}

pub struct Plan {
    pub kind: TransitionType,
    pub direction: Option<Direction>,
    pub origin: Option<Clip>,
    pub size: (f64, f64),
}

fn vector(direction: Direction, (w, h): (f64, f64)) -> (f64, f64) {
    match direction {
        Direction::Left => (w, 0.0),
        Direction::Right => (-w, 0.0),
        Direction::Up => (0.0, h),
        Direction::Down => (0.0, -h),
    }
}

impl Plan {
    pub fn blend(&self, from: Side, to: Side, k: f64, t: f64, out: &mut Vec<Op>) {
        let (w, h) = self.size;
        let page: Rect = [0.0, 0.0, w, h];
        let screen = Clip {
            rect: page,
            radii: [0.0; 4],
        };
        let direction = self.direction.unwrap_or(Direction::Left);
        let (dx, dy) = vector(direction, self.size);
        let kind = if self.kind == TransitionType::Expand && self.origin.is_none() {
            TransitionType::Zoom
        } else {
            self.kind
        };
        let opaque = |side: Side| {
            let mut ops = vec![fill(page, side.window)];
            ops.extend(side.ops);
            ops
        };
        match kind {
            TransitionType::Instant => out.extend(opaque(to)),
            TransitionType::Push | TransitionType::Slide => {
                let lag = if kind == TransitionType::Push {
                    PARALLAX
                } else {
                    1.0
                };
                let mut behind = opaque(from);
                if kind == TransitionType::Push {
                    behind.push(fill(page, Ink::black(0.12 * k)));
                }
                group(
                    translate(-dx * k * lag, -dy * k * lag),
                    1.0,
                    Some(screen),
                    behind,
                    out,
                );
                group(
                    translate(dx * (1.0 - k), dy * (1.0 - k)),
                    1.0,
                    Some(screen),
                    opaque(to),
                    out,
                );
            }
            TransitionType::Modal => {
                let (dx, dy) = vector(self.direction.unwrap_or(Direction::Up), self.size);
                out.extend(opaque(from));
                out.push(fill(page, Ink::black(0.24 * k)));
                group(
                    translate(dx * (1.0 - k), dy * (1.0 - k)),
                    1.0,
                    Some(screen),
                    opaque(to),
                    out,
                );
            }
            TransitionType::Zoom => {
                group(
                    scale_about(1.0 + 0.05 * k, center(page)),
                    1.0,
                    Some(screen),
                    opaque(from),
                    out,
                );
                group(
                    scale_about(0.85 + 0.15 * k, center(page)),
                    span(t, 0.0, 0.5),
                    Some(screen),
                    opaque(to),
                    out,
                );
            }
            TransitionType::SharedAxis => {
                let scale = SHARED_TRAVEL / dx.abs().max(dy.abs()).max(1.0);
                let (dx, dy) = (dx * scale, dy * scale);
                out.push(fill(page, from.window.mix(to.window, t)));
                group(
                    translate(-dx * k, -dy * k),
                    1.0 - span(t, 0.0, 0.35),
                    None,
                    opaque(from),
                    out,
                );
                group(
                    translate(dx * (1.0 - k), dy * (1.0 - k)),
                    span(t, 0.3, 1.0),
                    None,
                    opaque(to),
                    out,
                );
            }
            TransitionType::FadeThrough => {
                out.push(fill(page, from.window.mix(to.window, t)));
                group(IDENTITY, 1.0 - span(t, 0.0, 0.35), None, opaque(from), out);
                group(
                    scale_about(0.92 + 0.08 * span(k, 0.0, 1.0), center(page)),
                    span(t, 0.3, 1.0),
                    None,
                    opaque(to),
                    out,
                );
            }
            TransitionType::Expand => {
                let origin = self.origin.unwrap_or(screen);
                let grow = k.clamp(0.0, 1.0);
                let rect = lerp4(origin.rect, page, k);
                let holder = Clip {
                    rect,
                    radii: lerp4(origin.radii, [0.0; 4], grow),
                };
                let scale = if w > 0.0 { rect[2] / w } else { 1.0 };
                let mut inner = Vec::new();
                let source = fit(
                    origin.rect,
                    [
                        rect[0],
                        rect[1],
                        rect[2],
                        origin.rect[3] * rect[2] / origin.rect[2].max(1.0),
                    ],
                );
                inner.push(fill(rect, to.window));
                group(
                    source,
                    1.0 - span(t, 0.05, 0.3),
                    Some(origin),
                    opaque(Side {
                        ops: from.ops.clone(),
                        window: from.window,
                    }),
                    &mut inner,
                );
                group(
                    [scale, 0.0, 0.0, scale, rect[0], rect[1]],
                    span(t, 0.15, 0.5),
                    None,
                    opaque(to),
                    &mut inner,
                );
                out.extend(opaque(from));
                out.push(fill(page, Ink::black(0.24 * grow)));
                group(IDENTITY, 1.0, Some(holder), inner, out);
            }
            TransitionType::Dissolve | TransitionType::Smart => {
                out.extend(opaque(from));
                group(IDENTITY, k.clamp(0.0, 1.0), None, opaque(to), out);
            }
        }
    }
}
