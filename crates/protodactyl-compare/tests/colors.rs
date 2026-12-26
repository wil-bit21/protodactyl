use protodactyl_compare::{
    Lab, ciede2000, ciede2000_lab, sample_fill, sample_text_color, srgb_to_lab,
};
use protodactyl_model::Color;
use protodactyl_render::Image;

fn lab(l: f64, a: f64, b: f64) -> Lab {
    Lab { l, a, b }
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b, a: 255 }
}

#[test]
fn ciede2000_reference_pairs() {
    let rows: [([f64; 3], [f64; 3], f64); 13] = [
        ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
        ([50.0, 3.1571, -77.2803], [50.0, 0.0, -82.7485], 2.8615),
        ([50.0, 2.8361, -74.0200], [50.0, 0.0, -82.7485], 3.4412),
        ([50.0, -1.3802, -84.2814], [50.0, 0.0, -82.7485], 1.0000),
        ([50.0, 0.0, 0.0], [50.0, -1.0, 2.0], 2.3669),
        ([50.0, -1.0, 2.0], [50.0, 0.0, 0.0], 2.3669),
        ([50.0, 2.49, -0.001], [50.0, -2.49, 0.0009], 7.1792),
        ([50.0, -0.001, 2.49], [50.0, 0.0009, -2.49], 4.8045),
        ([50.0, 2.5, 0.0], [50.0, 0.0, -2.5], 4.3065),
        (
            [60.2574, -34.0099, 36.2677],
            [60.4626, -34.1751, 39.4387],
            1.2644,
        ),
        (
            [63.0109, -31.0961, -5.8663],
            [62.8187, -29.7946, -4.0864],
            1.2630,
        ),
        (
            [22.7233, 20.0904, -46.694],
            [23.0331, 14.973, -42.5619],
            2.0373,
        ),
        ([2.0776, 0.0795, -1.135], [0.9033, -0.0636, -0.5514], 0.9082),
    ];
    for (a, b, expected) in rows {
        let got = ciede2000_lab(lab(a[0], a[1], a[2]), lab(b[0], b[1], b[2]));
        assert!(
            (got - expected).abs() < 5e-5,
            "{a:?} vs {b:?}: got {got}, expected {expected}"
        );
    }
}

#[test]
fn srgb_to_lab_known_values() {
    let white = srgb_to_lab(rgb(255, 255, 255));
    assert!((white.l - 100.0).abs() < 0.01 && white.a.abs() < 0.01 && white.b.abs() < 0.01);
    let black = srgb_to_lab(rgb(0, 0, 0));
    assert!(black.l.abs() < 0.01 && black.a.abs() < 0.01 && black.b.abs() < 0.01);
    let red = srgb_to_lab(rgb(255, 0, 0));
    assert!((red.l - 53.24).abs() < 0.01, "{red:?}");
    assert!((red.a - 80.09).abs() < 0.01, "{red:?}");
    assert!((red.b - 67.20).abs() < 0.01, "{red:?}");
}

#[test]
fn ciede2000_wrapper_is_symmetric_and_zero_on_equal() {
    let a = rgb(15, 23, 42);
    let b = rgb(51, 65, 85);
    assert_eq!(ciede2000(a, a), 0.0);
    assert!((ciede2000(a, b) - ciede2000(b, a)).abs() < 1e-9);
    assert!(ciede2000(rgb(255, 255, 255), rgb(0, 0, 0)) > 90.0);
}

fn image(width: u32, height: u32, pixel: impl Fn(u32, u32) -> Color) -> Image {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let c = pixel(x, y);
            rgba.extend_from_slice(&[c.r, c.g, c.b, c.a]);
        }
    }
    Image {
        width,
        height,
        rgba,
    }
}

#[test]
fn sample_fill_ignores_text_boxes() {
    let blue = rgb(37, 99, 235);
    let white = rgb(255, 255, 255);
    let img = image(40, 20, |x, y| {
        if (10..30).contains(&x) && (5..15).contains(&y) {
            white
        } else {
            blue
        }
    });
    let with_text = sample_fill(&img, [0.0, 0.0, 40.0, 20.0], 1.0, &[]);
    assert_eq!(with_text, Some(blue));
    let heavy = image(40, 20, |x, _| if x < 30 { white } else { blue });
    assert_eq!(
        sample_fill(&heavy, [0.0, 0.0, 40.0, 20.0], 1.0, &[]),
        Some(white)
    );
    assert_eq!(
        sample_fill(
            &heavy,
            [0.0, 0.0, 40.0, 20.0],
            1.0,
            &[[0.0, 0.0, 30.0, 20.0]]
        ),
        Some(blue)
    );
    assert_eq!(
        sample_fill(
            &heavy,
            [0.0, 0.0, 40.0, 20.0],
            1.0,
            &[[0.0, 0.0, 40.0, 20.0]]
        ),
        None
    );
}

#[test]
fn sample_text_color_is_farthest_from_background() {
    let blue = rgb(37, 99, 235);
    let white = rgb(255, 255, 255);
    let img = image(40, 20, |x, y| {
        if (10..14).contains(&x) && (5..15).contains(&y) {
            white
        } else {
            blue
        }
    });
    assert_eq!(
        sample_text_color(&img, [0.0, 0.0, 40.0, 20.0], 1.0, blue),
        Some(white)
    );
    assert_eq!(
        sample_text_color(&img, [0.0, 0.0, 0.0, 0.0], 1.0, blue),
        None
    );
}

#[test]
fn sampling_respects_density() {
    let blue = rgb(37, 99, 235);
    let red = rgb(220, 38, 38);
    let img = image(80, 40, |x, _| if x < 40 { blue } else { red });
    assert_eq!(
        sample_fill(&img, [0.0, 0.0, 20.0, 20.0], 2.0, &[]),
        Some(blue)
    );
    assert_eq!(
        sample_fill(&img, [20.0, 0.0, 20.0, 20.0], 2.0, &[]),
        Some(red)
    );
}
