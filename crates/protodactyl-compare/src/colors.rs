use std::collections::BTreeMap;

use protodactyl_model::Color;
use protodactyl_render::Image;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

const WHITE: [f64; 3] = [0.950_47, 1.0, 1.088_83];
const CLUSTERS: usize = 3;
const ITERATIONS: usize = 10;

fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn pivot(t: f64) -> f64 {
    const DELTA: f64 = 6.0 / 29.0;
    if t > DELTA * DELTA * DELTA {
        t.cbrt()
    } else {
        t / (3.0 * DELTA * DELTA) + 4.0 / 29.0
    }
}

pub fn srgb_to_lab(color: Color) -> Lab {
    let (r, g, b) = (linear(color.r), linear(color.g), linear(color.b));
    let x = 0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175 * b;
    let z = 0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b;
    let (fx, fy, fz) = (
        pivot(x / WHITE[0]),
        pivot(y / WHITE[1]),
        pivot(z / WHITE[2]),
    );
    Lab {
        l: 116.0 * fy - 16.0,
        a: 500.0 * (fx - fy),
        b: 200.0 * (fy - fz),
    }
}

fn hue_degrees(b: f64, a_prime: f64) -> f64 {
    if b == 0.0 && a_prime == 0.0 {
        return 0.0;
    }
    let h = b.atan2(a_prime).to_degrees();
    if h < 0.0 { h + 360.0 } else { h }
}

pub fn ciede2000_lab(x: Lab, y: Lab) -> f64 {
    let c1 = x.a.hypot(x.b);
    let c2 = y.a.hypot(y.b);
    let c_mean = (c1 + c2) / 2.0;
    let c_mean7 = c_mean.powi(7);
    let g = 0.5 * (1.0 - (c_mean7 / (c_mean7 + 25f64.powi(7))).sqrt());
    let a1 = (1.0 + g) * x.a;
    let a2 = (1.0 + g) * y.a;
    let cp1 = a1.hypot(x.b);
    let cp2 = a2.hypot(y.b);
    let h1 = hue_degrees(x.b, a1);
    let h2 = hue_degrees(y.b, a2);

    let dl = y.l - x.l;
    let dc = cp2 - cp1;
    let dh_angle = if cp1 * cp2 == 0.0 {
        0.0
    } else {
        let d = h2 - h1;
        if d > 180.0 {
            d - 360.0
        } else if d < -180.0 {
            d + 360.0
        } else {
            d
        }
    };
    let dh = 2.0 * (cp1 * cp2).sqrt() * (dh_angle.to_radians() / 2.0).sin();

    let l_mean = (x.l + y.l) / 2.0;
    let cp_mean = (cp1 + cp2) / 2.0;
    let h_mean = if cp1 * cp2 == 0.0 {
        h1 + h2
    } else if (h1 - h2).abs() <= 180.0 {
        (h1 + h2) / 2.0
    } else if h1 + h2 < 360.0 {
        (h1 + h2 + 360.0) / 2.0
    } else {
        (h1 + h2 - 360.0) / 2.0
    };

    let t = 1.0 - 0.17 * (h_mean - 30.0).to_radians().cos()
        + 0.24 * (2.0 * h_mean).to_radians().cos()
        + 0.32 * (3.0 * h_mean + 6.0).to_radians().cos()
        - 0.20 * (4.0 * h_mean - 63.0).to_radians().cos();
    let delta_theta = 30.0 * (-((h_mean - 275.0) / 25.0).powi(2)).exp();
    let cp_mean7 = cp_mean.powi(7);
    let rc = 2.0 * (cp_mean7 / (cp_mean7 + 25f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (l_mean - 50.0).powi(2) / (20.0 + (l_mean - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cp_mean;
    let sh = 1.0 + 0.015 * cp_mean * t;
    let rt = -(2.0 * delta_theta).to_radians().sin() * rc;

    let tl = dl / sl;
    let tc = dc / sc;
    let th = dh / sh;
    (tl * tl + tc * tc + th * th + rt * tc * th).sqrt()
}

pub(crate) fn over(top: Color, base: Color) -> Color {
    let alpha = f64::from(top.a) / 255.0;
    let blend = |t: u8, b: u8| (f64::from(t) * alpha + f64::from(b) * (1.0 - alpha)).round() as u8;
    Color {
        r: blend(top.r, base.r),
        g: blend(top.g, base.g),
        b: blend(top.b, base.b),
        a: 255,
    }
}

pub(crate) const WHITE_BACKDROP: Color = Color {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

pub(crate) fn over_white(color: Color) -> Color {
    over(color, WHITE_BACKDROP)
}

pub fn ciede2000(a: Color, b: Color) -> f64 {
    ciede2000_lab(srgb_to_lab(a), srgb_to_lab(b))
}

fn region(img: &Image, bbox: [f64; 4], density: f64) -> Option<(u32, u32, u32, u32)> {
    let x0 = (bbox[0] * density).round().max(0.0);
    let y0 = (bbox[1] * density).round().max(0.0);
    let x1 = ((bbox[0] + bbox[2]) * density)
        .round()
        .min(f64::from(img.width));
    let y1 = ((bbox[1] + bbox[3]) * density)
        .round()
        .min(f64::from(img.height));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0 as u32, y0 as u32, x1 as u32, y1 as u32))
}

fn inside(boxes: &[[f64; 4]], x: f64, y: f64) -> bool {
    boxes
        .iter()
        .any(|b| x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3])
}

fn histogram(
    img: &Image,
    bbox: [f64; 4],
    density: f64,
    exclude: &[[f64; 4]],
) -> BTreeMap<[u8; 3], u64> {
    let mut counts = BTreeMap::new();
    let Some((x0, y0, x1, y1)) = region(img, bbox, density) else {
        return counts;
    };
    for y in y0..y1 {
        for x in x0..x1 {
            if inside(
                exclude,
                (f64::from(x) + 0.5) / density,
                (f64::from(y) + 0.5) / density,
            ) {
                continue;
            }
            let at = ((y * img.width + x) * 4) as usize;
            let Some(px) = img.rgba.get(at..at + 4) else {
                continue;
            };
            if px[3] == 0 {
                continue;
            }
            *counts.entry([px[0], px[1], px[2]]).or_insert(0) += 1;
        }
    }
    counts
}

struct Cluster {
    centre: Lab,
    count: u64,
    mean: Color,
}

fn lab_distance(a: Lab, b: Lab) -> f64 {
    (a.l - b.l).powi(2) + (a.a - b.a).powi(2) + (a.b - b.b).powi(2)
}

fn cluster(counts: &BTreeMap<[u8; 3], u64>) -> Vec<Cluster> {
    let colors: Vec<([u8; 3], u64, Lab)> = counts
        .iter()
        .map(|(c, &n)| {
            (
                *c,
                n,
                srgb_to_lab(Color {
                    r: c[0],
                    g: c[1],
                    b: c[2],
                    a: 255,
                }),
            )
        })
        .collect();
    if colors.is_empty() {
        return Vec::new();
    }
    let k = CLUSTERS.min(colors.len());
    let mut centres: Vec<Lab> = (0..k)
        .map(|i| {
            let at = if k == 1 {
                0
            } else {
                i * (colors.len() - 1) / (k - 1)
            };
            colors[at].2
        })
        .collect();
    let mut assignment = vec![0usize; colors.len()];
    for _ in 0..ITERATIONS {
        for (i, entry) in colors.iter().enumerate() {
            let mut best = 0;
            let mut best_distance = f64::MAX;
            for (c, centre) in centres.iter().enumerate() {
                let d = lab_distance(entry.2, *centre);
                if d < best_distance {
                    best_distance = d;
                    best = c;
                }
            }
            assignment[i] = best;
        }
        for (c, centre) in centres.iter_mut().enumerate() {
            let mut total = 0.0;
            let mut sum = [0.0; 3];
            for (i, entry) in colors.iter().enumerate() {
                if assignment[i] == c {
                    let w = entry.1 as f64;
                    total += w;
                    sum[0] += w * entry.2.l;
                    sum[1] += w * entry.2.a;
                    sum[2] += w * entry.2.b;
                }
            }
            if total > 0.0 {
                *centre = Lab {
                    l: sum[0] / total,
                    a: sum[1] / total,
                    b: sum[2] / total,
                };
            }
        }
    }
    let mut out = Vec::new();
    for (c, centre) in centres.iter().enumerate() {
        let mut count = 0u64;
        let mut sum = [0.0; 3];
        for (i, entry) in colors.iter().enumerate() {
            if assignment[i] == c {
                let w = entry.1 as f64;
                count += entry.1;
                for (channel, total) in sum.iter_mut().enumerate() {
                    *total += w * f64::from(entry.0[channel]);
                }
            }
        }
        if count == 0 {
            continue;
        }
        let n = count as f64;
        out.push(Cluster {
            centre: *centre,
            count,
            mean: Color {
                r: (sum[0] / n).round() as u8,
                g: (sum[1] / n).round() as u8,
                b: (sum[2] / n).round() as u8,
                a: 255,
            },
        });
    }
    out
}

pub fn sample_fill(
    img: &Image,
    bbox: [f64; 4],
    density: f64,
    text_boxes: &[[f64; 4]],
) -> Option<Color> {
    let clusters = cluster(&histogram(img, bbox, density, text_boxes));
    let mut best: Option<&Cluster> = None;
    for c in &clusters {
        if best.is_none_or(|b| c.count > b.count) {
            best = Some(c);
        }
    }
    best.map(|c| c.mean)
}

pub fn sample_text_color(
    img: &Image,
    bbox: [f64; 4],
    density: f64,
    background: Color,
) -> Option<Color> {
    let clusters = cluster(&histogram(img, bbox, density, &[]));
    let reference = srgb_to_lab(background);
    let mut best: Option<(&Cluster, f64)> = None;
    for c in &clusters {
        let d = ciede2000_lab(c.centre, reference);
        if best.is_none_or(|(_, bd)| d > bd) {
            best = Some((c, d));
        }
    }
    best.map(|(c, _)| c.mean)
}
