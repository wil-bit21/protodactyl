use super::geometry::{Axis, Box4, Line, pt};

pub const SNAP_PX: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    pub axis: Axis,
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

impl Guide {
    pub fn line(&self) -> Line {
        match self.axis {
            Axis::X => Line {
                from: pt(self.at, self.from),
                to: pt(self.at, self.to),
            },
            Axis::Y => Line {
                from: pt(self.from, self.at),
                to: pt(self.to, self.at),
            },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapped {
    pub dx: f64,
    pub dy: f64,
    pub guides: Vec<Guide>,
}

fn lines(rect: &Box4, axis: Axis) -> [f64; 3] {
    let (start, size) = (rect[axis.index()], rect[axis.index() + 2]);
    [start, start + size / 2.0, start + size]
}

fn nearest<'a>(
    moving: &Box4,
    targets: &'a [Box4],
    axis: Axis,
    limit: f64,
) -> Option<(f64, f64, &'a Box4)> {
    let mut best: Option<(f64, f64, &Box4)> = None;
    for other in targets {
        for line in lines(moving, axis) {
            for at in lines(other, axis) {
                let delta = at - line;
                if delta.abs() <= limit && best.is_none_or(|(known, ..)| delta.abs() < known.abs())
                {
                    best = Some((delta, at, other));
                }
            }
        }
    }
    best
}

pub fn snap_move(rect: &Box4, parent: &Box4, siblings: &[Box4], zoom: f64) -> Snapped {
    let limit = SNAP_PX / zoom;
    let mut targets = vec![*parent];
    targets.extend_from_slice(siblings);
    let x = nearest(rect, &targets, Axis::X, limit);
    let y = nearest(rect, &targets, Axis::Y, limit);
    let (dx, dy) = (x.map_or(0.0, |hit| hit.0), y.map_or(0.0, |hit| hit.0));
    let moved = [rect[0] + dx, rect[1] + dy, rect[2], rect[3]];
    let mut guides = Vec::new();
    for (axis, cross, hit) in [(Axis::X, 1, x), (Axis::Y, 0, y)] {
        if let Some((_, at, other)) = hit {
            guides.push(Guide {
                axis,
                at,
                from: moved[cross].min(other[cross]),
                to: (moved[cross] + moved[cross + 2]).max(other[cross] + other[cross + 2]),
            });
        }
    }
    Snapped { dx, dy, guides }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_the_nearest_edge_within_reach() {
        let parent = [0.0, 0.0, 200.0, 200.0];
        let siblings = [[50.0, 100.0, 40.0, 40.0]];
        let snapped = snap_move(&[52.0, 20.0, 30.0, 30.0], &parent, &siblings, 1.0);
        assert_eq!((snapped.dx, snapped.dy), (-2.0, 0.0));
        assert_eq!(
            snapped.guides,
            [Guide {
                axis: Axis::X,
                at: 50.0,
                from: 20.0,
                to: 140.0
            }]
        );
    }

    #[test]
    fn zooming_in_shortens_the_reach() {
        let parent = [0.0, 0.0, 200.0, 200.0];
        assert_eq!(
            snap_move(&[2.0, 60.0, 30.0, 30.0], &parent, &[], 4.0),
            Snapped::default()
        );
    }
}
