use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use protodactyl_model::Color;
use protodactyl_render::layer::Layer;
use serde::{Serialize, Serializer};
use tiny_skia::Pixmap;

pub type Rect = [f64; 4];
pub type Matrix = [f64; 6];

pub const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Clip {
    pub rect: Rect,
    pub radii: [f64; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ink {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Ink {
    pub const CLEAR: Ink = Ink::black(0.0);

    pub const fn black(a: f64) -> Ink {
        Ink {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a,
        }
    }

    pub const fn white(a: f64) -> Ink {
        Ink {
            r: 255.0,
            g: 255.0,
            b: 255.0,
            a,
        }
    }

    pub fn luminance(self) -> f64 {
        (0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b) / 255.0
    }

    pub fn mix(self, other: Ink, t: f64) -> Ink {
        let a = lerp(self.a, other.a, t);
        if a <= 0.0 {
            return Ink { a: 0.0, ..self };
        }
        let channel = |x: f64, y: f64| lerp(x * self.a, y * other.a, t) / a;
        Ink {
            r: channel(self.r, other.r),
            g: channel(self.g, other.g),
            b: channel(self.b, other.b),
            a,
        }
    }
}

impl From<Color> for Ink {
    fn from(color: Color) -> Ink {
        Ink {
            r: f64::from(color.r),
            g: f64::from(color.g),
            b: f64::from(color.b),
            a: f64::from(color.a) / 255.0,
        }
    }
}

pub struct Raster {
    pub id: u32,
    pub rect: Rect,
    pub pixels: Pixmap,
}

impl std::fmt::Debug for Raster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Raster({}, {:?})", self.id, self.rect)
    }
}

impl Raster {
    pub fn new(layer: Layer) -> Arc<Raster> {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        Arc::new(Raster {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            rect: [layer.x, layer.y, layer.w, layer.h],
            pixels: layer.pixels,
        })
    }

    pub fn straight_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.pixels().len() * 4);
        for pixel in self.pixels.pixels() {
            let color = pixel.demultiply();
            out.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
        }
        out
    }
}

fn raster_id<S: Serializer>(raster: &Arc<Raster>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u32(raster.id)
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Op {
    Group {
        matrix: Matrix,
        opacity: f64,
        clip: Option<Clip>,
        isolate: bool,
        ops: Vec<Op>,
    },
    Layer {
        #[serde(serialize_with = "raster_id")]
        raster: Arc<Raster>,
        rect: Rect,
    },
    Fill {
        rect: Rect,
        radii: [f64; 4],
        fill: Ink,
        stroke: Option<(Ink, f64)>,
    },
    Blur {
        rect: Rect,
        radii: [f64; 4],
        radius: f64,
    },
    Sheen {
        rect: Rect,
        at: f64,
        ink: Ink,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct Frame {
    pub width: f64,
    pub height: f64,
    pub bezel: f64,
    pub corner: f64,
    pub active: bool,
    pub ops: Vec<Op>,
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

pub fn lerp4(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    std::array::from_fn(|i| lerp(a[i], b[i], t))
}

pub fn span(t: f64, from: f64, to: f64) -> f64 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

pub fn translate(x: f64, y: f64) -> Matrix {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

pub fn center(rect: Rect) -> (f64, f64) {
    (rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)
}

pub fn scale_about(scale: f64, (cx, cy): (f64, f64)) -> Matrix {
    [
        scale,
        0.0,
        0.0,
        scale,
        cx * (1.0 - scale),
        cy * (1.0 - scale),
    ]
}

pub fn rotate_about(angle: f64, (cx, cy): (f64, f64)) -> Matrix {
    let (sin, cos) = angle.sin_cos();
    [
        cos,
        sin,
        -sin,
        cos,
        cx - cos * cx + sin * cy,
        cy - sin * cx - cos * cy,
    ]
}

pub fn fit(from: Rect, to: Rect) -> Matrix {
    let sx = if from[2] > 0.0 { to[2] / from[2] } else { 1.0 };
    let sy = if from[3] > 0.0 { to[3] / from[3] } else { 1.0 };
    [sx, 0.0, 0.0, sy, to[0] - from[0] * sx, to[1] - from[1] * sy]
}

pub fn concat(outer: Matrix, inner: Matrix) -> Matrix {
    let [a, b, c, d, e, f] = outer;
    let [g, h, i, j, k, l] = inner;
    [
        a * g + c * h,
        b * g + d * h,
        a * i + c * j,
        b * i + d * j,
        a * k + c * l + e,
        b * k + d * l + f,
    ]
}

pub fn group(matrix: Matrix, opacity: f64, clip: Option<Clip>, ops: Vec<Op>, out: &mut Vec<Op>) {
    if opacity <= 0.0 || ops.is_empty() {
        return;
    }
    if matrix == IDENTITY && opacity >= 1.0 && clip.is_none() {
        out.extend(ops);
        return;
    }
    out.push(Op::Group {
        matrix,
        opacity: opacity.min(1.0),
        clip,
        isolate: false,
        ops,
    });
}

pub fn fill(rect: Rect, ink: Ink) -> Op {
    Op::Fill {
        rect,
        radii: [0.0; 4],
        fill: ink,
        stroke: None,
    }
}

pub fn layers_in(ops: &[Op], visit: &mut dyn FnMut(&Arc<Raster>)) {
    for op in ops {
        match op {
            Op::Layer { raster, .. } => visit(raster),
            Op::Group { ops, .. } => layers_in(ops, visit),
            _ => {}
        }
    }
}
