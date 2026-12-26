use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use protodactyl_layout::layout_screen;
use protodactyl_model::validate::DiagCode;
use protodactyl_model::{
    Assets, DiskAssets, ErrorCode, ImageFit, Project, Screen, ScreenRef, from_json_bytes,
    resolve_screen,
};
use protodactyl_render::photo::{
    self, DECODED_LIMIT, DecodedPhoto, RESAMPLED_BYTES, SourceRect, axis_taps,
};
use protodactyl_render::{
    Image, RenderOptions, Rendered, decode_png, encode_png, render_image, render_screen, render_svg,
};
use protodactyl_text::FontSet;

const M10_GOLDENS: &str = "\
0aa5cff294a37bb9e18e87dd56cbbccc2cda84ad89c6f4a0bab1702d5c2305d3 *absolute-cases@1x.png
bb7a43367f82bf2d0cabf1359b0fbc5cb5f8d0299d9c6aec9c7005314f525d06 *effects-cases@2x.png
767975beedf4ab8ab5c0911ab73d2cdd09b7d90492550574c2d5ebe6ccce9b10 *frame-android.frame@1x.png
e276ff48e04c2afcfab64f06b26e54f52361c1f151179fd381afbe55e59d3401 *frame-buttons.frame@1x.png
3800bee2b84b62789945a2d1c6702f026f39f309f6e180b3d53ad4dcc045f0e3 *frame-ios.frame@1x.png
803cb6584bd0222539778c2197c83b15e8ccdba9e3f635cb0cc221036f5b5cff *grid-cases@1x.png
2b95c27d66d47e350139ca3e27025f37f06f710343b71101099cfe594e51e75c *home@1x.png
1ecf072142c9487233f4d35a73c8fb56370e0de9cfba7128f714d925444cb327 *login.dark@1x.png
8193ecfc66aa0b68fcfe2854316427ebf1755d41307593cf6d7cf6e47b1ba2e3 *login.frame@1x.png
c79a498fd582363f438b0d49dfa47dc3f3170f6f720bcf8149a95079491bffd4 *login@1x.png
234d7481b735053481ba8b96af2890be48db14c05d0c562594bbb3eac46c27eb *login@3x.png
2db72d081a59d20b9eb0e71c11aa1d7dfd45452ef0bf1dcd2254ebddd08149cf *login@error@1x.png
c79a498fd582363f438b0d49dfa47dc3f3170f6f720bcf8149a95079491bffd4 *login@loading@1x.png
eb5030b894e8c4041e8fe00e61b65b57b1ce93eeff50ace858befc6ee0aea62e *m10-icons@2x.png
fee33c0f91359c1ae295b93d64125e6644b697cf5f938ee5e2859488a326081e *m10-images@2x.png
dfdcf15df39c4074b820d499a3d3b324d2bc94da100bcff316bd407619a0ebc7 *m10-layout@1x.png
be0508a68aea72aee22c6b70b6db2da01bf36c94c09484995766c94ca2bc1b5e *m10-scroll@1x.png
6a8fa5acdf0a808a2a95a3f8957e0d89f6dd47aad4e990f6c700466ffb73904d *m10-scroll@scrolled@1x.png
977a24c3be6754e907bfe9353d287ce19f311449aad8aff536ca43a9151c9c9e *row-cases@1x.png
86bb12525e4bb106a2a21a95d7039334cf840bcea10a6058a4f4afe42c188d14 *visual-cases@2x.png
";

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

fn photos_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/photos")
}

fn decoded_tsv() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../protodactyl-photos/data/decoded.tsv")
}

fn bless() -> bool {
    std::env::var("PROTODACTYL_BLESS").is_ok_and(|value| value == "1")
}

fn project() -> Project {
    Project::load(&photos_root()).unwrap()
}

fn render_in(project: &Project, screen: &str, scale: f64) -> Rendered {
    let assets = DiskAssets::new(project.design_dir());
    let opts = RenderOptions {
        scale,
        system_ui: false,
        ..RenderOptions::default()
    };
    render_screen(
        project,
        &ScreenRef::parse(screen).unwrap(),
        Some("light"),
        None,
        &assets,
        &opts,
    )
    .unwrap()
}

fn render_fixture(screen: &str, scale: f64) -> Rendered {
    render_in(&project(), screen, scale)
}

fn with_screens(screens: &[(&str, String)]) -> Project {
    let mut project = project();
    for (id, json) in screens {
        let screen: Screen = from_json_bytes(json.as_bytes(), id).unwrap();
        project.screens.insert((*id).to_string(), screen);
    }
    project
}

fn pixel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    [
        image.rgba[i],
        image.rgba[i + 1],
        image.rgba[i + 2],
        image.rgba[i + 3],
    ]
}

fn entries() -> &'static [protodactyl_photos::PhotoEntry] {
    protodactyl_photos::all()
}

fn photo_bytes(id: &str) -> &'static [u8] {
    protodactyl_photos::bytes(id).unwrap()
}

fn rgba_hash(id: &str) -> String {
    let decoded = photo::decode(photo_bytes(id)).unwrap();
    sha256_hex(&decoded.rgba)
}

#[test]
fn sha256_helper_matches_the_index() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    for entry in entries() {
        assert_eq!(
            sha256_hex(photo_bytes(entry.id)),
            entry.sha256,
            "{}",
            entry.id
        );
    }
}

#[test]
fn decoded_pixels_are_pinned() {
    let mut lines = Vec::new();
    for entry in entries() {
        let decoded = photo::decode(photo_bytes(entry.id)).unwrap();
        assert_eq!((decoded.width, decoded.height), (512, 384), "{}", entry.id);
        assert_eq!(decoded.rgba.len(), 512 * 384 * 4, "{}", entry.id);
        lines.push((entry.id.to_string(), sha256_hex(&decoded.rgba)));
    }
    lines.sort();
    let text: String = lines
        .iter()
        .map(|(id, hash)| format!("{id}\t{hash}\n"))
        .collect();
    if bless() {
        fs::write(decoded_tsv(), &text).unwrap();
        return;
    }
    let pinned = fs::read_to_string(decoded_tsv()).unwrap();
    assert_eq!(pinned.lines().count(), entries().len());
    assert_eq!(pinned, text);
}

#[test]
fn decoded_photos_are_deterministic_and_opaque() {
    let bytes = photo_bytes("food-01");
    let first = photo::decode(bytes).unwrap();
    let second = photo::decode(bytes).unwrap();
    assert_eq!(first.rgba, second.rgba);
    assert!(first.rgba.chunks(4).all(|pixel| pixel[3] == 255));
}

#[test]
fn decode_refuses_bytes_that_are_not_webp() {
    let error = photo::decode(b"not a photo").unwrap_err();
    assert_eq!(error.code, ErrorCode::ParseError);
}

fn synthetic(width: u32, height: u32, values: &[u8]) -> DecodedPhoto {
    let mut rgba = Vec::new();
    for value in values {
        rgba.extend_from_slice(&[*value, value + 1, value + 2, 255]);
    }
    assert_eq!(rgba.len() as u32, width * height * 4);
    DecodedPhoto {
        width,
        height,
        rgba,
    }
}

fn whole(photo: &DecodedPhoto) -> SourceRect {
    SourceRect {
        x: 0.0,
        y: 0.0,
        w: f64::from(photo.width),
        h: f64::from(photo.height),
        dest: (0, 0, 0, 0),
    }
}

fn texel(pixmap: &tiny_skia::Pixmap, x: u32, y: u32) -> [u8; 4] {
    let p = pixmap.pixel(x, y).unwrap();
    [p.red(), p.green(), p.blue(), p.alpha()]
}

#[test]
fn resampler_is_exact() {
    let photo = synthetic(4, 2, &[10, 20, 30, 40, 50, 60, 70, 80]);
    let small = photo::resample(&photo, &whole(&photo), 2, 1).unwrap();
    assert_eq!(texel(&small, 0, 0), [35, 36, 37, 255]);
    assert_eq!(texel(&small, 1, 0), [55, 56, 57, 255]);
    let big = photo::resample(&photo, &whole(&photo), 8, 4).unwrap();
    assert_eq!(texel(&big, 0, 0), [10, 11, 12, 255]);
    assert_eq!(texel(&big, 7, 0), [40, 41, 42, 255]);
    assert_eq!(texel(&big, 0, 3), [50, 51, 52, 255]);
    assert_eq!(texel(&big, 7, 3), [80, 81, 82, 255]);
    let same = photo::resample(&photo, &whole(&photo), 4, 2).unwrap();
    for y in 0..2 {
        for x in 0..4 {
            let v = photo.rgba[((y * 4 + x) * 4) as usize];
            assert_eq!(texel(&same, x, y), [v, v + 1, v + 2, 255]);
        }
    }
    let again = photo::resample(&photo, &whole(&photo), 8, 4).unwrap();
    assert_eq!(big.data(), again.data());
}

#[test]
fn resampler_weights_always_sum_to_one() {
    let cases: [(u32, f64, f64, u32); 9] = [
        (4, 0.0, 4.0, 2),
        (4, 0.0, 4.0, 8),
        (512, 0.0, 512.0, 100),
        (512, 64.0, 384.0, 100),
        (512, 0.0, 512.0, 1536),
        (384, 0.0, 384.0, 1),
        (384, 0.0, 384.0, 1179),
        (512, 100.5, 77.3, 333),
        (512, 0.0, 512.0, 512),
    ];
    for (src, start, span, out) in cases {
        let taps = axis_taps(src, start, span, out, 0..out);
        assert_eq!(taps.len() as u32, out);
        for (index, tap) in taps.iter().enumerate() {
            assert_eq!(
                tap.weights.iter().sum::<i32>(),
                16384,
                "{src} {start} {span} {out} at {index}"
            );
            assert!(
                tap.weights.iter().all(|w| *w >= 0),
                "{src} {start} {span} {out} at {index}: {:?}",
                tap.weights
            );
            assert!(tap.first + tap.weights.len() <= src as usize);
        }
    }
}

#[test]
fn no_resampler_weight_is_negative_for_any_ratio() {
    for src in [512u32, 384] {
        for (start, trim) in [(0.0, 0.0), (40.5, 40.5), (0.25, 3.0)] {
            let span = f64::from(src) - trim;
            for out in 1..=src {
                for (index, tap) in axis_taps(src, start, span, out, 0..out).iter().enumerate() {
                    assert_eq!(
                        tap.weights.iter().sum::<i32>(),
                        photo::WEIGHT_ONE,
                        "{src} {start} {span} {out} at {index}"
                    );
                    assert!(
                        tap.weights.iter().all(|w| *w >= 0),
                        "{src} {start} {span} {out} at {index}: {:?}",
                        tap.weights
                    );
                }
            }
        }
    }
}

#[test]
fn the_weights_of_the_extreme_shrinks_are_spread_not_dumped() {
    let one = axis_taps(384, 0.0, 384.0, 1, 0..1);
    let weights = &one[0].weights;
    assert_eq!(weights.len(), 384);
    assert!(weights.iter().all(|w| (42..=43).contains(w)), "{weights:?}");
    let twelve = axis_taps(384, 0.0, 384.0, 12, 0..12);
    for tap in &twelve {
        assert_eq!(tap.weights, vec![512; 32]);
    }
    let wide = axis_taps(512, 0.0, 512.0, 393, 0..393);
    for tap in &wide {
        assert!(tap.weights.iter().all(|w| *w >= 0), "{:?}", tap.weights);
        assert_eq!(tap.weights.iter().sum::<i32>(), photo::WEIGHT_ONE);
    }
}

#[test]
fn resampler_window_matches_the_full_raster() {
    let photo = photo::decode(photo_bytes("food-02")).unwrap();
    let rect = photo::source_rect((512, 384), (300, 200), ImageFit::Cover);
    let full = photo::resample(&photo, &rect, 300, 200).unwrap();
    let window = photo::resample_window(&photo, &rect, 300, 200, (37, 11, 120, 90)).unwrap();
    for y in 0..90 {
        for x in 0..120 {
            assert_eq!(
                texel(&window, x, y),
                texel(&full, x + 37, y + 11),
                "{x},{y}"
            );
        }
    }
}

#[test]
fn source_rect_cover_contain_fill() {
    let cover = photo::source_rect((512, 384), (100, 100), ImageFit::Cover);
    assert_eq!(
        (cover.x, cover.y, cover.w, cover.h),
        (64.0, 0.0, 384.0, 384.0)
    );
    assert_eq!(cover.dest, (0, 0, 100, 100));
    let wide = photo::source_rect((512, 384), (200, 50), ImageFit::Cover);
    assert_eq!((wide.x, wide.w), (0.0, 512.0));
    assert_eq!(wide.h, 128.0);
    assert_eq!(wide.y, 128.0);
    let contain = photo::source_rect((512, 384), (100, 100), ImageFit::Contain);
    assert_eq!(contain.dest, (0, 12, 100, 75));
    assert_eq!(
        (contain.x, contain.y, contain.w, contain.h),
        (0.0, 0.0, 512.0, 384.0)
    );
    let tall = photo::source_rect((512, 384), (100, 200), ImageFit::Contain);
    assert_eq!(tall.dest, (0, 62, 100, 75));
    let fill = photo::source_rect((512, 384), (100, 100), ImageFit::Fill);
    assert_eq!((fill.x, fill.y, fill.w, fill.h), (0.0, 0.0, 512.0, 384.0));
    assert_eq!(fill.dest, (0, 0, 100, 100));
}

#[test]
fn source_rect_survives_degenerate_sizes() {
    for fit in [ImageFit::Cover, ImageFit::Contain, ImageFit::Fill] {
        for out in [(0, 0), (1, 1), (1, 5000), (5000, 1), (u32::MAX, 3)] {
            let rect = photo::source_rect((512, 384), out, fit);
            let (dx, dy, dw, dh) = rect.dest;
            assert!(
                u64::from(dx) + u64::from(dw) <= u64::from(out.0),
                "{fit:?} {out:?}"
            );
            assert!(
                u64::from(dy) + u64::from(dh) <= u64::from(out.1),
                "{fit:?} {out:?}"
            );
            assert!(rect.x >= 0.0 && rect.x + rect.w <= 512.0 + 1e-9);
            assert!(rect.y >= 0.0 && rect.y + rect.h <= 384.0 + 1e-9);
        }
    }
}

fn edge_screen(id: &str, node: &str) -> String {
    format!(
        r##"{{"schema":"protodactyl/1","id":"{id}","name":"{id}","device":"iphone-15","root":{{"id":"root","type":"frame","layout":{{"mode":"none"}},"size":{{"w":"fill","h":"fill"}},"fill":"#102030","children":[{node}]}}}}"##
    )
}

fn photo_node(x: f64, y: f64, w: f64, h: f64, radius: f64, visible: bool) -> String {
    format!(
        r#"{{"id":"p","type":"image","src":"photo:food-01","size":{{"w":{w},"h":{h}}},"position":{{"x":{x},"y":{y},"absolute":true}},"radius":{radius},"visible":{visible}}}"#
    )
}

struct Edge {
    name: &'static str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    scale: f64,
}

fn render_edge(edge: &Edge, visible: bool) -> Rendered {
    let node = photo_node(edge.x, edge.y, edge.w, edge.h, edge.radius, visible);
    let project = with_screens(&[("edge", edge_screen("edge", &node))]);
    render_in(&project, "edge", edge.scale)
}

fn outside_expanded_box_is_untouched(with: &Rendered, without: &Rendered, edge: &Edge) {
    let scale = edge.scale;
    let x0 = (edge.x * scale).floor() as i64 - 1;
    let y0 = (edge.y * scale).floor() as i64 - 1;
    let x1 = ((edge.x + edge.w) * scale).ceil() as i64 + 1;
    let y1 = ((edge.y + edge.h) * scale).ceil() as i64 + 1;
    let (a, b) = (&with.image, &without.image);
    assert_eq!((a.width, a.height), (b.width, b.height));
    let mut changed = 0;
    for y in 0..a.height {
        for x in 0..a.width {
            let differs = pixel(a, x, y) != pixel(b, x, y);
            if differs {
                changed += 1;
                let inside =
                    (x as i64) >= x0 && (x as i64) < x1 && (y as i64) >= y0 && (y as i64) < y1;
                assert!(
                    inside,
                    "{}: pixel {x},{y} changed outside the box",
                    edge.name
                );
            }
        }
    }
    assert!(
        changed > 0 || edge.w * edge.h * scale * scale < 0.25 || edge.x > 500.0 || edge.x < -400.0,
        "{}: nothing drawn",
        edge.name
    );
}

#[test]
fn photo_draw_edge_geometry() {
    let edges = [
        Edge {
            name: "zero size",
            x: 50.0,
            y: 50.0,
            w: 0.0,
            h: 0.0,
            radius: 0.0,
            scale: 3.0,
        },
        Edge {
            name: "wholly outside",
            x: 900.0,
            y: 1500.0,
            w: 120.0,
            h: 80.0,
            radius: 8.0,
            scale: 1.0,
        },
        Edge {
            name: "wholly outside, negative",
            x: -700.0,
            y: -400.0,
            w: 120.0,
            h: 80.0,
            radius: 8.0,
            scale: 2.0,
        },
        Edge {
            name: "one by one",
            x: 10.0,
            y: 10.0,
            w: 1.0,
            h: 1.0,
            radius: 0.0,
            scale: 1.0,
        },
        Edge {
            name: "one by one at 3x",
            x: 10.0,
            y: 10.0,
            w: 1.0,
            h: 1.0,
            radius: 0.0,
            scale: 3.0,
        },
        Edge {
            name: "larger than the screen",
            x: -100.0,
            y: -100.0,
            w: 1000.0,
            h: 2000.0,
            radius: 24.0,
            scale: 1.0,
        },
        Edge {
            name: "huge",
            x: -50000.0,
            y: -50000.0,
            w: 100000.0,
            h: 100000.0,
            radius: 0.0,
            scale: 1.0,
        },
        Edge {
            name: "radius larger than half the side",
            x: 20.5,
            y: 30.5,
            w: 60.0,
            h: 40.0,
            radius: 100.0,
            scale: 1.0,
        },
        Edge {
            name: "fractional position at 3x",
            x: 10.3,
            y: 20.7,
            w: 80.0,
            h: 60.0,
            radius: 12.0,
            scale: 3.0,
        },
        Edge {
            name: "fractional size at 3x",
            x: 10.0,
            y: 20.0,
            w: 80.37,
            h: 60.49,
            radius: 0.0,
            scale: 3.0,
        },
    ];
    for edge in &edges {
        let first = render_edge(edge, true);
        let second = render_edge(edge, true);
        assert_eq!(first.image, second.image, "{}: not repeatable", edge.name);
        let base = render_edge(edge, false);
        outside_expanded_box_is_untouched(&first, &base, edge);
    }
}

#[test]
fn a_large_radius_leaves_the_corners_clear() {
    let edge = Edge {
        name: "pill",
        x: 20.0,
        y: 30.0,
        w: 60.0,
        h: 40.0,
        radius: 100.0,
        scale: 1.0,
    };
    let with = render_edge(&edge, true);
    let without = render_edge(&edge, false);
    for (x, y) in [(20, 30), (79, 30), (20, 69), (79, 69)] {
        assert_eq!(
            pixel(&with.image, x, y),
            pixel(&without.image, x, y),
            "corner {x},{y}"
        );
    }
    let expected = expected_cover("food-01", 60, 40);
    assert_eq!(pixel(&with.image, 50, 50), texel(&expected, 30, 20));
}

fn expected_cover(id: &str, w: u32, h: u32) -> tiny_skia::Pixmap {
    let decoded = photo::decode(photo_bytes(id)).unwrap();
    let rect = photo::source_rect((decoded.width, decoded.height), (w, h), ImageFit::Cover);
    photo::resample(&decoded, &rect, w, h).unwrap()
}

#[test]
fn the_circle_avatar_is_clean() {
    let node = r#"{"id":"p","type":"ellipse","size":{"w":56,"h":56},"position":{"x":20,"y":20,"absolute":true},"fill":{"type":"image","src":"photo:food-01","fit":"cover"}}"#;
    let project = with_screens(&[("circle", edge_screen("circle", node))]);
    let rendered = render_in(&project, "circle", 3.0);
    let expected = expected_cover("food-01", 168, 168);
    let background = [0x10, 0x20, 0x30, 255];
    let (left, top, radius) = (60u32, 60u32, 84.0f64);
    let mut rim_seen = 0;
    for y in 0..168u32 {
        for x in 0..168u32 {
            let d = ((f64::from(x) + 0.5 - radius).powi(2) + (f64::from(y) + 0.5 - radius).powi(2))
                .sqrt();
            let got = pixel(&rendered.image, left + x, top + y);
            let photo = texel(&expected, x, y);
            if d < radius - 1.5 {
                assert_eq!(got, photo, "inside {x},{y}");
            } else if d > radius + 1.5 {
                assert_eq!(got, background, "outside {x},{y}");
            } else if d > radius - 0.5 && d < radius + 0.5 {
                for channel in 0..3 {
                    let (lo, hi) = (
                        photo[channel].min(background[channel]),
                        photo[channel].max(background[channel]),
                    );
                    assert!(got[channel] >= lo && got[channel] <= hi, "rim {x},{y}");
                }
                if got != photo && got != background {
                    rim_seen += 1;
                }
            }
        }
    }
    assert!(rim_seen > 100, "{rim_seen}");
    assert_eq!(
        pixel(&rendered.image, left, top),
        background,
        "the box corner is outside the circle"
    );
}

#[test]
fn a_24_pixel_circle_rim_never_overshoots_the_photo_or_the_background() {
    let node = r#"{"id":"p","type":"ellipse","size":{"w":24,"h":24},"position":{"x":20,"y":20,"absolute":true},"fill":{"type":"image","src":"photo:food-01","fit":"cover"}}"#;
    let project = with_screens(&[("circle24", edge_screen("circle24", node))]);
    let rendered = render_in(&project, "circle24", 1.0);
    let expected = expected_cover("food-01", 24, 24);
    let background = [0x10, 0x20, 0x30, 255];
    let (left, top, radius) = (20u32, 20u32, 12.0f64);
    let mut rim_seen = 0;
    for y in 0..24u32 {
        for x in 0..24u32 {
            let d = ((f64::from(x) + 0.5 - radius).powi(2) + (f64::from(y) + 0.5 - radius).powi(2))
                .sqrt();
            let got = pixel(&rendered.image, left + x, top + y);
            let photo = texel(&expected, x, y);
            if d > radius + 1.5 {
                assert_eq!(got, background, "outside {x},{y}");
            } else if d >= radius - 1.5 {
                for channel in 0..3 {
                    let (lo, hi) = (
                        photo[channel].min(background[channel]),
                        photo[channel].max(background[channel]),
                    );
                    assert!(
                        got[channel] >= lo && got[channel] <= hi,
                        "rim {x},{y} channel {channel}: {got:?} photo {photo:?}"
                    );
                }
                if got != photo && got != background {
                    rim_seen += 1;
                }
            }
        }
    }
    assert!(rim_seen > 10, "{rim_seen}");
}

#[test]
fn drawn_photo_equals_the_resampled_source() {
    for scale in [1.0, 2.0] {
        let edge = Edge {
            name: "plain",
            x: 16.0,
            y: 16.0,
            w: 160.0,
            h: 120.0,
            radius: 0.0,
            scale,
        };
        let rendered = render_edge(&edge, true);
        let (w, h) = ((160.0 * scale) as u32, (120.0 * scale) as u32);
        let decoded = photo::decode(photo_bytes("food-01")).unwrap();
        let rect = photo::source_rect((512, 384), (w, h), ImageFit::Cover);
        let expected = photo::resample(&decoded, &rect, w, h).unwrap();
        let (left, top) = ((16.0 * scale) as u32, (16.0 * scale) as u32);
        for y in 0..h {
            for x in 0..w {
                assert_eq!(
                    pixel(&rendered.image, left + x, top + y),
                    texel(&expected, x, y),
                    "{scale}: {x},{y}"
                );
            }
        }
    }
}

#[test]
fn contain_shows_the_wrapper_fill_around_the_photo() {
    let rendered = render_fixture("m11-photos", 1.0);
    let wrapper = rendered.layout.find("pinned-box").unwrap();
    let (x, y) = (wrapper.x as u32, wrapper.y as u32);
    assert_eq!(
        pixel(&rendered.image, x + 50, y + 10),
        [0xE2, 0xE8, 0xF0, 255]
    );
    assert_eq!(
        pixel(&rendered.image, x + 50, y + 190),
        [0xE2, 0xE8, 0xF0, 255]
    );
    let middle = pixel(&rendered.image, x + 50, y + 100);
    assert_ne!(middle, [0xE2, 0xE8, 0xF0, 255]);
    assert_eq!(middle[3], 255);
}

#[test]
fn the_hero_scrim_darkens_the_bottom_of_the_photo() {
    let node = r##"{"id":"p","type":"frame","layout":{"mode":"none"},"size":{"w":100,"h":80},"position":{"x":20,"y":20,"absolute":true},"fill":{"type":"image","src":"photo:food-01","fit":"cover"},"children":[{"id":"scrim","type":"frame","size":{"w":100,"h":40},"position":{"x":0,"y":40,"absolute":true},"fill":{"type":"linear","angle":180,"stops":[{"at":0,"color":"#00000000"},{"at":1,"color":"#000000FF"}]}}]}"##;
    let project = with_screens(&[("scrim", edge_screen("scrim", node))]);
    let rendered = render_in(&project, "scrim", 1.0);
    let expected = expected_cover("food-01", 100, 80);
    for x in [3, 40, 77] {
        assert_eq!(
            pixel(&rendered.image, 20 + x, 20 + 39),
            texel(&expected, x, 39),
            "above the scrim, column {x}"
        );
        let photo = texel(&expected, x, 79);
        let got = pixel(&rendered.image, 20 + x, 20 + 79);
        for channel in 0..3 {
            assert!(got[channel] <= 6, "bottom row {got:?} over {photo:?}");
        }
        let middle = pixel(&rendered.image, 20 + x, 20 + 60);
        let source = texel(&expected, x, 60);
        for channel in 0..3 {
            let half = f64::from(source[channel]) * 0.5;
            assert!(
                (f64::from(middle[channel]) - half).abs() <= 12.0,
                "middle {middle:?} over {source:?}"
            );
        }
    }
}

#[test]
fn photo_cache_hits_on_rerender() {
    photo::clear_photo_caches();
    assert_eq!(photo::photo_cache_len(), (0, 0));
    let project = project();
    let first = render_in(&project, "m11-photos", 2.0);
    let counts = photo::photo_cache_len();
    assert!(counts.0 >= 10 && counts.0 <= DECODED_LIMIT, "{counts:?}");
    assert!(counts.1 >= counts.0, "{counts:?}");
    let second = render_in(&project, "m11-photos", 2.0);
    assert_eq!(photo::photo_cache_len(), counts);
    assert_eq!(first.image, second.image);
}

#[test]
fn photo_cache_is_bounded() {
    photo::clear_photo_caches();
    let project = project();
    let mut peak = 0;
    for step in 0..40 {
        render_in(&project, "m11-photo-feed", 0.4 + 0.03 * f64::from(step));
        let (decoded, resampled) = photo::photo_cache_len();
        assert!(decoded <= DECODED_LIMIT, "{decoded}");
        peak = peak.max(resampled);
    }
    assert!(peak > 0);
    assert_eq!(photo::RESAMPLED_BYTES, RESAMPLED_BYTES);
    assert!(photo::photo_cache_bytes() <= RESAMPLED_BYTES);
}

struct Nothing;

impl Assets for Nothing {
    fn read(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }
}

#[test]
fn missing_photo_bytes_is_a_clear_error() {
    photo::clear_photo_caches();
    let project = project();
    let opts = RenderOptions {
        scale: 1.0,
        system_ui: false,
        ..RenderOptions::default()
    };
    let error = render_screen(
        &project,
        &ScreenRef::parse("m11-photos").unwrap(),
        Some("light"),
        None,
        &Nothing,
        &opts,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Io);
    assert!(
        error.message.contains(".protodactyl/photos/"),
        "{}",
        error.message
    );
    assert!(
        error.message.contains("cannot read .protodactyl/photos/"),
        "{}",
        error.message
    );
    assert!(error.message.ends_with(".webp"), "{}", error.message);
    let hint = error.hint.unwrap();
    assert!(hint.contains("/api/files/.protodactyl/photos/"), "{hint}");
}

#[test]
fn missing_photo_bytes_name_the_key_in_svg_too() {
    let project = project();
    let assets = Nothing;
    let sref = ScreenRef::parse("m11-photos").unwrap();
    let resolved = resolve_screen(&project, &sref, Some("light"), None).unwrap();
    let mut fonts = FontSet::from_project(&project.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    let error = render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions::default(),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Io);
    assert!(
        error.message.contains("cannot read .protodactyl/photos/"),
        "{}",
        error.message
    );
}

#[test]
fn svg_embeds_webp() {
    let project = project();
    let assets = DiskAssets::new(project.design_dir());
    let sref = ScreenRef::parse("m11-photos").unwrap();
    let resolved = resolve_screen(&project, &sref, Some("light"), None).unwrap();
    let mut fonts = FontSet::from_project(&project.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    let svg = render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions::default(),
    )
    .unwrap();
    assert_eq!(
        svg.matches("href=\"data:image/webp;base64,UklG").count(),
        11,
        "{}",
        &svg[..svg.len().min(400)]
    );
    assert_eq!(
        svg.matches("preserveAspectRatio=\"xMidYMid meet\"").count(),
        1
    );
    assert_eq!(
        svg.matches("preserveAspectRatio=\"xMidYMid slice\"")
            .count(),
        10
    );
    let again = render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions::default(),
    )
    .unwrap();
    assert_eq!(svg, again);
}

#[test]
fn m11_photos_golden_at_2x() {
    let rendered = render_fixture("m11-photos", 2.0);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/m11-photos@2x.png");
    if bless() {
        fs::write(&path, encode_png(&rendered.image)).unwrap();
        return;
    }
    let golden = decode_png(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        (golden.width, golden.height),
        (rendered.image.width, rendered.image.height)
    );
    assert!(
        golden.rgba == rendered.image.rgba,
        "m11-photos@2x differs from its golden"
    );
}

#[test]
fn a_screen_without_photos_matches_the_m10_golden() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/render");
    let loaded = Project::load(&root).unwrap();
    let assets = DiskAssets::new(root.join("design"));
    let opts = RenderOptions {
        scale: 1.0,
        system_ui: false,
        ..RenderOptions::default()
    };
    let rendered = render_screen(
        &loaded,
        &ScreenRef::parse("m10-layout").unwrap(),
        Some("light"),
        None,
        &assets,
        &opts,
    )
    .unwrap();
    let golden_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/m10-layout@1x.png");
    let golden = decode_png(&fs::read(golden_path).unwrap()).unwrap();
    assert_eq!(golden, rendered.image);
}

#[test]
fn m10_goldens_untouched() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut seen = 0;
    for line in M10_GOLDENS.lines() {
        let (hash, name) = line.split_once(" *").unwrap();
        let bytes = fs::read(dir.join(name)).unwrap();
        assert_eq!(sha256_hex(&bytes), hash, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 20);
    let mut others = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if !name.starts_with("m11-") {
            others += 1;
            assert!(
                M10_GOLDENS.contains(&format!(" *{name}\n")),
                "{name} is not an M10 golden"
            );
        }
    }
    assert_eq!(others, 20);
}

#[test]
fn webp_to_png_matches_decoded_pixels() {
    let png = photo::webp_to_png(photo_bytes("food-01")).unwrap();
    let decoded = decode_png(&png).unwrap();
    assert_eq!((decoded.width, decoded.height), (512, 384));
    let row = fs::read_to_string(decoded_tsv()).unwrap();
    let pinned = row
        .lines()
        .find_map(|line| line.strip_prefix("food-01\t"))
        .unwrap();
    assert_eq!(sha256_hex(&decoded.rgba), pinned);
    assert_eq!(sha256_hex(&decoded.rgba), rgba_hash("food-01"));
    assert!(photo::webp_to_png(b"nope").is_err());
}

fn unparsed_screen() -> String {
    r##"{"schema":"protodactyl/1","id":"warn","name":"warn","device":"iphone-15","root":{"id":"root","type":"frame","layout":{"mode":"column","gap":8},"size":{"w":"fill","h":"fill"},"fill":"#FFFFFF","children":[
{"id":"bad-image","type":"image","src":"photo:ramen","size":{"w":100,"h":60}},
{"id":"bad-fill","type":"frame","size":{"w":100,"h":60},"fill":{"type":"image","src":"photo:food-99"}},
{"id":"good","type":"image","src":"photo:food-01","size":{"w":100,"h":60}},
{"id":"hidden-bad","type":"image","src":"photo:ramen","visible":false,"size":{"w":100,"h":60}}
]}}"##
        .to_string()
}

#[test]
fn an_unparsed_request_is_a_warning_and_never_an_error() {
    let project = with_screens(&[("warn", unparsed_screen())]);
    let rendered = render_in(&project, "warn", 1.0);
    let warnings = photo::photo_warnings(&rendered.resolved);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    for (warning, request) in warnings.iter().zip(["photo:ramen", "photo:food-99"]) {
        assert_eq!(warning.code, DiagCode::UnknownPhoto);
        assert_eq!(warning.hint, validate_hint(request), "{request}");
        assert!(warning.hint.is_some());
        assert_eq!(warning.file, "screens/warn.json");
        assert!(
            warning
                .message
                .ends_with("does not name a bundled photo, so nothing is drawn"),
            "{}",
            warning.message
        );
    }
    assert_eq!(warnings[0].at.as_deref(), Some("warn/bad-image"));
    assert_eq!(warnings[1].at.as_deref(), Some("warn/bad-fill"));
    assert!(
        warnings[0].message.contains("photo:ramen"),
        "{}",
        warnings[0].message
    );
    assert!(
        warnings[1].message.contains("photo:food-99"),
        "{}",
        warnings[1].message
    );
}

fn validate_hint(request: &str) -> Option<String> {
    protodactyl_model::parse_photo_src(protodactyl_photos::all(), request)
        .unwrap_err()
        .hint
}

#[test]
fn the_warning_gives_the_hint_validate_gives() {
    let project = with_screens(&[("warn", unparsed_screen())]);
    let rendered = render_in(&project, "warn", 1.0);
    let strings: Vec<&String> = rendered
        .warnings
        .iter()
        .filter(|w| w.contains("UNKNOWN_PHOTO"))
        .collect();
    assert_eq!(strings.len(), 2, "{:?}", rendered.warnings);
    for (text, request) in strings.iter().zip(["photo:ramen", "photo:food-99"]) {
        let hint = validate_hint(request).unwrap();
        assert!(text.ends_with(&format!("; {hint}")), "{text}");
    }
    assert!(
        photo::photo_warnings(&rendered.resolved)[1]
            .hint
            .as_deref()
            .unwrap()
            .contains("photo list --category food")
    );
}

#[test]
fn the_library_reports_one_unresolved_request_exactly_once() {
    let one = r##"{"schema":"protodactyl/1","id":"once","name":"once","device":"iphone-15","root":{"id":"root","type":"frame","size":{"w":"fill","h":"fill"},"fill":"#FFFFFF","children":[
{"id":"bad","type":"image","src":"photo:food-99","size":{"w":100,"h":60}}
]}}"##
        .to_string();
    let project = with_screens(&[("once", one)]);
    let rendered = render_in(&project, "once", 1.0);
    let found: Vec<&String> = rendered
        .warnings
        .iter()
        .filter(|w| w.contains("UNKNOWN_PHOTO"))
        .collect();
    assert_eq!(found.len(), 1, "{:?}", rendered.warnings);
    assert!(
        found[0].starts_with("UNKNOWN_PHOTO at once/bad: "),
        "{}",
        found[0]
    );
}

#[test]
fn the_library_reports_an_unresolved_request_itself() {
    let project = with_screens(&[("warn", unparsed_screen())]);
    let rendered = render_in(&project, "warn", 1.0);
    let found: Vec<&String> = rendered
        .warnings
        .iter()
        .filter(|w| w.contains("UNKNOWN_PHOTO"))
        .collect();
    assert_eq!(found.len(), 2, "{:?}", rendered.warnings);
    assert!(found[0].contains("warn/bad-image"), "{}", found[0]);
    assert!(found[1].contains("warn/bad-fill"), "{}", found[1]);
    for text in found {
        assert!(text.contains("does not name a bundled photo"), "{text}");
        assert!(text.contains("protodactyl photo "), "{text}");
    }
}

#[test]
fn a_screen_with_valid_photos_has_no_photo_warnings() {
    let rendered = render_fixture("m11-photos", 1.0);
    assert!(photo::photo_warnings(&rendered.resolved).is_empty());
    assert!(
        rendered
            .warnings
            .iter()
            .all(|w| !w.contains("UNKNOWN_PHOTO")),
        "{:?}",
        rendered.warnings
    );
}

#[test]
fn photos_draw_into_a_transformed_layer() {
    let node = r#"{"id":"p","type":"image","src":"photo:food-01","opacity":0.5,"size":{"w":100,"h":80},"position":{"x":20,"y":20,"absolute":true},"radius":8}"#;
    let project = with_screens(&[("faded", edge_screen("faded", node))]);
    let faded = render_in(&project, "faded", 1.0);
    let expected = expected_cover("food-01", 100, 80);
    let background = [0x10, 0x20, 0x30];
    for (x, y) in [(10, 10), (50, 40), (90, 70), (30, 60)] {
        let photo = texel(&expected, x, y);
        let got = pixel(&faded.image, 20 + x, 20 + y);
        for channel in 0..3 {
            let blend = (f64::from(photo[channel]) + f64::from(background[channel])) / 2.0;
            assert!(
                (f64::from(got[channel]) - blend).abs() <= 1.0,
                "{x},{y} channel {channel}: {got:?} against {photo:?} over {background:?}"
            );
        }
        assert_eq!(got[3], 255);
    }
}

fn fit_node(w: u32, h: u32, fit: &str) -> String {
    format!(
        r#"{{"id":"p","type":"image","src":"photo:food-01","fit":"{fit}","size":{{"w":{w},"h":{h}}},"position":{{"x":16,"y":16,"absolute":true}}}}"#
    )
}

fn render_node(id: &str, node: &str, scale: f64) -> Rendered {
    let project = with_screens(&[(id, edge_screen(id, node))]);
    render_in(&project, id, scale)
}

#[test]
fn fill_stretches_the_whole_photo_into_the_box() {
    for scale in [1.0, 2.0] {
        let rendered = render_node("fillfit", &fit_node(200, 60, "fill"), scale);
        let (w, h) = ((200.0 * scale) as u32, (60.0 * scale) as u32);
        let decoded = photo::decode(photo_bytes("food-01")).unwrap();
        let rect = photo::source_rect((512, 384), (w, h), ImageFit::Fill);
        assert_eq!((rect.x, rect.y, rect.w, rect.h), (0.0, 0.0, 512.0, 384.0));
        let expected = photo::resample(&decoded, &rect, w, h).unwrap();
        let (left, top) = ((16.0 * scale) as u32, (16.0 * scale) as u32);
        for y in 0..h {
            for x in 0..w {
                assert_eq!(
                    pixel(&rendered.image, left + x, top + y),
                    texel(&expected, x, y),
                    "{scale}: {x},{y}"
                );
            }
        }
        let cover = photo::resample(
            &decoded,
            &photo::source_rect((512, 384), (w, h), ImageFit::Cover),
            w,
            h,
        )
        .unwrap();
        assert_ne!(expected.data(), cover.data());
    }
}

#[test]
fn contain_draws_the_letterboxed_rectangle_exactly() {
    let background = [0x10, 0x20, 0x30, 255];
    for scale in [1.0, 2.0] {
        let rendered = render_node("containfit", &fit_node(60, 160, "contain"), scale);
        let (w, h) = ((60.0 * scale) as u32, (160.0 * scale) as u32);
        let rect = photo::source_rect((512, 384), (w, h), ImageFit::Contain);
        let (dx, dy, dw, dh) = rect.dest;
        assert_eq!((dx, dw), (0, w));
        assert!(dy > 0 && dh < h && dy * 2 + dh <= h + 1);
        let decoded = photo::decode(photo_bytes("food-01")).unwrap();
        let expected = photo::resample(&decoded, &rect, dw, dh).unwrap();
        let (left, top) = ((16.0 * scale) as u32, (16.0 * scale) as u32);
        for y in 0..h {
            for x in 0..w {
                let got = pixel(&rendered.image, left + x, top + y);
                if y >= dy && y < dy + dh {
                    assert_eq!(got, texel(&expected, x - dx, y - dy), "{scale}: {x},{y}");
                } else {
                    assert_eq!(got, background, "{scale}: bar at {x},{y}");
                }
            }
        }
    }
}

struct Garbage;

impl Assets for Garbage {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        path.starts_with(".protodactyl/photos/")
            .then(|| b"RIFF\x04\x00\x00\x00WEBPVP8 not a picture".to_vec())
    }
}

#[test]
fn corrupt_photo_bytes_give_an_error_naming_the_key() {
    photo::clear_photo_caches();
    let project = with_screens(&[(
        "corrupt",
        edge_screen("corrupt", &fit_node(60, 40, "cover")),
    )]);
    let opts = RenderOptions {
        scale: 1.0,
        system_ui: false,
        ..RenderOptions::default()
    };
    let error = render_screen(
        &project,
        &ScreenRef::parse("corrupt").unwrap(),
        Some("light"),
        None,
        &Garbage,
        &opts,
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ParseError);
    assert!(
        error
            .message
            .starts_with(".protodactyl/photos/food-01.webp: "),
        "{}",
        error.message
    );
    assert_eq!(photo::photo_cache_len(), (0, 0));
}

struct Fixed(Vec<u8>);

impl Assets for Fixed {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        path.starts_with(".protodactyl/photos/")
            .then(|| self.0.clone())
    }
}

fn render_with(assets: &dyn Assets, project: &Project, screen: &str) -> Rendered {
    let opts = RenderOptions {
        scale: 1.0,
        system_ui: false,
        ..RenderOptions::default()
    };
    render_screen(
        project,
        &ScreenRef::parse(screen).unwrap(),
        Some("light"),
        None,
        assets,
        &opts,
    )
    .unwrap()
}

#[test]
fn the_decoded_cache_never_returns_other_bytes_of_the_same_length() {
    photo::clear_photo_caches();
    let first = photo_bytes("food-01").to_vec();
    let decoded_first = photo::decode(&first).unwrap();
    let mut found = None;
    for at in (first.len() / 2..first.len() - 64).step_by(97) {
        let mut candidate = first.clone();
        candidate[at] ^= 0x01;
        if let Ok(decoded) = photo::decode(&candidate)
            && decoded.rgba != decoded_first.rgba
        {
            found = Some((candidate, decoded));
            break;
        }
    }
    let (second, decoded_second) = found.expect("a one-bit change that still decodes");
    assert_eq!(first.len(), second.len());
    let project = with_screens(&[("same", edge_screen("same", &fit_node(512, 384, "fill")))]);
    let a = render_with(&Fixed(first), &project, "same");
    let b = render_with(&Fixed(second), &project, "same");
    assert_ne!(a.image, b.image);
    let (left, top) = (16, 16);
    for (x, y) in [(5, 5), (200, 100), (360, 380)] {
        let at = ((y * 512 + x) * 4) as usize;
        let want = &decoded_second.rgba[at..at + 4];
        assert_eq!(
            pixel(&b.image, left + x, top + y),
            [want[0], want[1], want[2], want[3]]
        );
    }
}

#[derive(Clone)]
struct WithPicture;

impl Assets for WithPicture {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        if path == "assets/pic.png" {
            let image = Image {
                width: 8,
                height: 8,
                rgba: [255, 0, 255, 255].repeat(64),
            };
            return Some(encode_png(&image));
        }
        protodactyl_photos::bytes(
            path.strip_prefix(".protodactyl/photos/")?
                .strip_suffix(".webp")?,
        )
        .map(<[u8]>::to_vec)
    }
}

#[test]
fn an_asset_src_beats_a_photo_fill() {
    photo::clear_photo_caches();
    let node = r#"{"id":"p","type":"image","src":"pic.png","fill":{"type":"image","src":"photo:food-01"},"size":{"w":60,"h":40},"position":{"x":16,"y":16,"absolute":true}}"#;
    let project = with_screens(&[("assetwins", edge_screen("assetwins", node))]);
    let rendered = render_with(&WithPicture, &project, "assetwins");
    for (x, y) in [(2, 2), (30, 20), (57, 37)] {
        assert_eq!(pixel(&rendered.image, 16 + x, 16 + y), [255, 0, 255, 255]);
    }
    assert_eq!(photo::photo_cache_len(), (0, 0));
    assert!(photo::photo_warnings(&rendered.resolved).is_empty());
}

fn svg_of(id: &str, node: &str) -> String {
    let project = with_screens(&[(id, edge_screen(id, node))]);
    let assets = DiskAssets::new(project.design_dir());
    let sref = ScreenRef::parse(id).unwrap();
    let resolved = resolve_screen(&project, &sref, Some("light"), None).unwrap();
    let mut fonts = FontSet::from_project(&project.manifest, &assets).unwrap();
    let layout = layout_screen(&resolved, &mut fonts).unwrap();
    render_svg(
        &resolved,
        &layout,
        &mut fonts,
        &assets,
        &RenderOptions::default(),
    )
    .unwrap()
}

#[test]
fn svg_draws_a_photo_fill_with_its_clip_and_fit() {
    let node = r#"{"id":"p","type":"frame","radius":12,"size":{"w":120,"h":80},"position":{"x":16,"y":16,"absolute":true},"fill":{"type":"image","src":"photo:food-01","fit":"contain"}}"#;
    let svg = svg_of("svgfill", node);
    assert_eq!(svg.matches("href=\"data:image/webp;base64,UklG").count(), 1);
    assert_eq!(svg.matches("<image ").count(), 1);
    assert!(svg.contains("preserveAspectRatio=\"xMidYMid meet\""));
    assert!(
        svg.contains("x=\"16\" y=\"16\" width=\"120\" height=\"80\""),
        "{}",
        &svg[..400.min(svg.len())]
    );
    let clip = svg.split("clip-path=\"url(#").nth(1).unwrap();
    let id = clip.split(')').next().unwrap();
    assert!(
        svg.contains(&format!(
            "<clipPath id=\"{id}\"><rect x=\"16\" y=\"16\" width=\"120\" height=\"80\" rx=\"12\""
        )),
        "{svg}"
    );
}

const TRIANGLE: &str = r#"{"id":"p","type":"vector","src":"M 0 0 L 100 0 L 50 100 Z","size":{"w":100,"h":100},"position":{"x":16,"y":16,"absolute":true},"fill":{"type":"image","src":"photo:food-01"}}"#;

#[test]
fn a_vector_with_a_photo_fill_is_clipped_to_its_path_in_png() {
    let rendered = render_node("vecpng", TRIANGLE, 1.0);
    let expected = expected_cover("food-01", 100, 100);
    assert_eq!(
        pixel(&rendered.image, 16 + 50, 16 + 40),
        texel(&expected, 50, 40)
    );
    assert_eq!(
        pixel(&rendered.image, 16 + 50, 16 + 10),
        texel(&expected, 50, 10)
    );
    for (x, y) in [(3, 90), (96, 90), (5, 60)] {
        assert_eq!(
            pixel(&rendered.image, 16 + x, 16 + y),
            [0x10, 0x20, 0x30, 255]
        );
    }
}

#[test]
fn a_vector_with_a_photo_fill_is_clipped_to_its_path_in_svg() {
    let svg = svg_of("vecsvg", TRIANGLE);
    assert_eq!(svg.matches("href=\"data:image/webp;base64,UklG").count(), 1);
    assert!(svg.contains("preserveAspectRatio=\"xMidYMid slice\""));
    let clip = svg.split("clip-path=\"url(#").nth(1).unwrap();
    let id = clip.split(')').next().unwrap();
    assert!(
        svg.contains(&format!("<clipPath id=\"{id}\"><path d=\"")),
        "{svg}"
    );
}

#[test]
fn a_large_photo_rerender_timing() {
    if cfg!(debug_assertions) {
        eprintln!(
            "skipped in a debug build; run: cargo test --release --locked -p protodactyl-render --test m11_render a_large_photo_rerender_timing -- --nocapture"
        );
        return;
    }
    for height in [240, 600, 852] {
        let screen = format!(
            r##"{{"schema":"protodactyl/1","id":"big","name":"Big","device":"iphone-15","root":{{"id":"root","type":"frame","size":{{"w":"fill","h":"fill"}},"fill":"#FFFFFF","children":[{{"id":"shot","type":"image","src":"photo:food-01","size":{{"w":393,"h":{height}}}}}]}}}}"##
        );
        let project = with_screens(&[("big", screen)]);
        let assets = DiskAssets::new(project.design_dir());
        let sref = ScreenRef::parse("big").unwrap();
        let opts = RenderOptions {
            scale: 3.0,
            system_ui: false,
            ..RenderOptions::default()
        };
        let resolved = resolve_screen(&project, &sref, Some("light"), None).unwrap();
        let mut fonts = FontSet::from_project(&project.manifest, &assets).unwrap();
        let layout = layout_screen(&resolved, &mut fonts).unwrap();
        photo::clear_photo_caches();
        let mut samples = Vec::new();
        for _ in 0..12 {
            let started = Instant::now();
            render_image(&resolved, &layout, &mut fonts, &assets, &opts).unwrap();
            samples.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        let mut warm = samples[1..].to_vec();
        warm.sort_by(f64::total_cmp);
        eprintln!(
            "393x{height} photo at 3x, paint only: cold {:.1} ms, warm median {:.1} ms (recorded, not asserted)",
            samples[0],
            warm[warm.len() / 2]
        );
    }
}

#[test]
fn photo_cache_hits_on_rerender_timing() {
    if cfg!(debug_assertions) {
        eprintln!(
            "skipped in a debug build; run: cargo test --release --locked -p protodactyl-render --test m11_render photo_cache_hits_on_rerender_timing -- --nocapture"
        );
        return;
    }
    let project = project();
    let assets = DiskAssets::new(project.design_dir());
    let sref = ScreenRef::parse("m11-photo-feed").unwrap();
    let opts = RenderOptions {
        scale: 3.0,
        system_ui: false,
        ..RenderOptions::default()
    };
    photo::clear_photo_caches();
    let mut samples = Vec::new();
    for _ in 0..11 {
        let resolved = resolve_screen(&project, &sref, Some("light"), None).unwrap();
        let mut fonts = FontSet::from_project(&project.manifest, &assets).unwrap();
        let layout = layout_screen(&resolved, &mut fonts).unwrap();
        let started = Instant::now();
        render_image(&resolved, &layout, &mut fonts, &assets, &opts).unwrap();
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let cold = samples[0];
    let mut warm = samples[1..].to_vec();
    warm.sort_by(f64::total_cmp);
    eprintln!(
        "photo feed at 3x, paint only: cold {cold:.1} ms, warm median {:.1} ms (recorded, not asserted)",
        warm[warm.len() / 2]
    );
}
