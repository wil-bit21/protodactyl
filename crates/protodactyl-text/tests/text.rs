use protodactyl_model::{
    ErrorCode, FontDecl, ResolvedTypography, TextAlign, TextOverflow, assets::MemoryAssets,
};
use protodactyl_text::{FontSet, PathOp};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const EXPECTED_SIGN_IN_WIDTH: f64 = 52.3984375;
const EXPECTED_G_MASK_SHA: &str =
    "0b229b5104ecd9790422c7136b8a27f2db0af27953288f8bada0dd9aa2dd9bd4";

fn inter(size: f64, weight: u16, line_height: f64) -> ResolvedTypography {
    ResolvedTypography {
        font_family: "Inter".into(),
        font_size: size,
        font_weight: weight,
        line_height,
        letter_spacing: 0.0,
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

const LONG: &str = "Shown on first launch and after logout.";

#[test]
fn shaping_is_stable() {
    let mut f = FontSet::new();
    let s = f.shape(
        "Sign in",
        &inter(16.0, 600, 24.0),
        None,
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    assert_eq!(s.lines.len(), 1);
    assert_eq!(s.height, 24.0);
    assert!(
        (s.width - EXPECTED_SIGN_IN_WIDTH).abs() < 0.01,
        "{}",
        s.width
    );
}

#[test]
fn wraps_at_max_width() {
    let mut f = FontSet::new();
    let s = f.shape(
        LONG,
        &inter(16.0, 400, 24.0),
        Some(120.0),
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    assert!(s.lines.len() >= 2);
    assert!(s.lines.iter().all(|l| l.width <= 120.0));
    assert_eq!(s.height, s.lines.len() as f64 * 24.0);
}

#[test]
fn ellipsis_fits_width() {
    let mut f = FontSet::new();
    let s = f.shape(
        LONG,
        &inter(16.0, 400, 24.0),
        Some(120.0),
        Some(1),
        TextOverflow::Ellipsis,
        TextAlign::Left,
    );
    assert_eq!(s.lines.len(), 1);
    assert!(s.lines[0].width <= 120.0);
    assert!(s.lines[0].glyphs.len() > 3);
}

#[test]
fn clip_drops_extra_lines() {
    let mut f = FontSet::new();
    let all = f.shape(
        LONG,
        &inter(16.0, 400, 24.0),
        Some(120.0),
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let two = f.shape(
        LONG,
        &inter(16.0, 400, 24.0),
        Some(120.0),
        Some(2),
        TextOverflow::Clip,
        TextAlign::Left,
    );
    assert!(all.lines.len() > 2);
    assert_eq!(two.lines.len(), 2);
    assert_eq!(two.height, 48.0);
    assert_eq!(two.lines[1].glyphs, all.lines[1].glyphs);
}

#[test]
fn missing_family_falls_back_with_warning() {
    let mut f = FontSet::new();
    let mut st = inter(16.0, 400, 24.0);
    st.font_family = "Roboto".into();
    let a = f.shape("Hi", &st, None, None, TextOverflow::Clip, TextAlign::Left);
    let _ = f.shape(
        "Hi again",
        &st,
        None,
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let b = f.shape(
        "Hi",
        &inter(16.0, 400, 24.0),
        None,
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    assert_eq!(a.width, b.width);
    assert_eq!(
        f.take_warnings(),
        vec!["font family \"Roboto\" is not available; rendered with Inter".to_string()]
    );
    assert!(f.take_warnings().is_empty());
}

#[test]
fn glyph_masks_are_deterministic() {
    let mut f = FontSet::new();
    let s = f.shape(
        "g",
        &inter(16.0, 400, 24.0),
        None,
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let m = f.glyph_mask(&s.lines[0].glyphs[0], 3.0, 0.0).unwrap();
    assert_eq!(sha256_hex(&m.alpha), EXPECTED_G_MASK_SHA);
}

#[test]
fn weight_matches_nearest_loaded() {
    let mut f = FontSet::new();
    let face = |f: &mut FontSet, w: u16| {
        f.shape(
            "A",
            &inter(16.0, w, 24.0),
            None,
            None,
            TextOverflow::Clip,
            TextAlign::Left,
        )
        .lines[0]
            .glyphs[0]
            .face
    };
    let w400 = face(&mut f, 400);
    let w500 = face(&mut f, 500);
    let w600 = face(&mut f, 600);
    let w700 = face(&mut f, 700);
    assert_eq!(face(&mut f, 100), w400);
    assert_eq!(face(&mut f, 430), w400);
    assert_eq!(face(&mut f, 470), w500);
    assert_eq!(face(&mut f, 560), w600);
    assert_eq!(face(&mut f, 900), w700);
    assert!(w400 != w500 && w500 != w600 && w600 != w700);
}

#[test]
fn align_offsets_glyphs() {
    let mut f = FontSet::new();
    let st = inter(16.0, 400, 24.0);
    let l = f.shape(
        "Hi",
        &st,
        Some(200.0),
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let c = f.shape(
        "Hi",
        &st,
        Some(200.0),
        None,
        TextOverflow::Clip,
        TextAlign::Center,
    );
    let r = f.shape(
        "Hi",
        &st,
        Some(200.0),
        None,
        TextOverflow::Clip,
        TextAlign::Right,
    );
    let w = l.lines[0].width;
    assert!((c.lines[0].glyphs[0].x - (200.0 - w) / 2.0).abs() < 1e-3);
    assert!((r.lines[0].glyphs[0].x - (200.0 - w)).abs() < 1e-3);
}

#[test]
fn letter_spacing_widens() {
    let mut f = FontSet::new();
    let mut st = inter(16.0, 400, 24.0);
    let a = f.shape("abcd", &st, None, None, TextOverflow::Clip, TextAlign::Left);
    st.letter_spacing = 2.0;
    let b = f.shape("abcd", &st, None, None, TextOverflow::Clip, TextAlign::Left);
    assert!((b.width - a.width - 8.0).abs() < 0.01);
}

#[test]
fn outline_is_available() {
    let mut f = FontSet::new();
    let s = f.shape(
        "o",
        &inter(16.0, 400, 24.0),
        None,
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let ops = f.glyph_outline(&s.lines[0].glyphs[0]).unwrap();
    assert!(matches!(ops.first(), Some(PathOp::MoveTo(..))));
    assert!(ops.iter().any(|o| matches!(o, PathOp::Close)));
}

fn font_bytes() -> Vec<u8> {
    include_bytes!("../fonts/Inter-Regular.ttf").to_vec()
}

#[test]
fn project_fonts_load_and_missing_file_errors() {
    let manifest = |files: &[&str]| {
        let mut m: protodactyl_model::Manifest = serde_json::from_str(
            r#"{"schema":"protodactyl/1","name":"x","defaultDevice":"iphone-15"}"#,
        )
        .unwrap();
        m.fonts = vec![FontDecl {
            family: "Brand".into(),
            files: files.iter().map(|s| s.to_string()).collect(),
        }];
        m
    };
    let mut files = BTreeMap::new();
    files.insert("fonts/brand.ttf".to_string(), font_bytes());
    files.insert("fonts/bad.ttf".to_string(), b"not a font".to_vec());
    let assets = MemoryAssets::new(files);

    let mut f = FontSet::from_project(&manifest(&["fonts/brand.ttf"]), &assets).unwrap();
    let mut st = inter(16.0, 400, 24.0);
    st.font_family = "Brand".into();
    let s = f.shape("Hi", &st, None, None, TextOverflow::Clip, TextAlign::Left);
    assert!(s.width > 0.0);
    assert!(f.take_warnings().is_empty());

    let e = FontSet::from_project(&manifest(&["fonts/none.ttf"]), &assets)
        .err()
        .unwrap();
    assert_eq!(e.code, ErrorCode::Io);
    assert!(e.message.contains("fonts/none.ttf"));
    let e = FontSet::from_project(&manifest(&["fonts/bad.ttf"]), &assets)
        .err()
        .unwrap();
    assert_eq!(e.code, ErrorCode::ParseError);
    assert!(e.message.contains("fonts/bad.ttf"));
}

#[test]
fn justify_fills_wrapped_lines_except_last() {
    let mut f = FontSet::new();
    let st = inter(16.0, 400, 24.0);
    let left = f.shape(
        LONG,
        &st,
        Some(120.0),
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let j = f.shape(
        LONG,
        &st,
        Some(120.0),
        None,
        TextOverflow::Clip,
        TextAlign::Justify,
    );
    assert_eq!(j.lines.len(), left.lines.len());
    let n = j.lines.len();
    assert!(n >= 3);
    for line in &j.lines[..n - 1] {
        assert!((line.width - 120.0).abs() < 1e-3, "{}", line.width);
        assert_eq!(line.glyphs[0].x, 0.0);
    }
    assert!(j.lines[0].glyphs.last().unwrap().x > left.lines[0].glyphs.last().unwrap().x);
    assert_eq!(j.lines[n - 1], left.lines[n - 1]);
}

#[test]
fn justify_leaves_single_words_and_newline_ends_alone() {
    let mut f = FontSet::new();
    let st = inter(16.0, 400, 24.0);
    let a = f.shape(
        "Word",
        &st,
        Some(200.0),
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let b = f.shape(
        "Word",
        &st,
        Some(200.0),
        None,
        TextOverflow::Clip,
        TextAlign::Justify,
    );
    assert_eq!(a, b);
    let c = f.shape(
        "a b\nc d",
        &st,
        Some(200.0),
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let d = f.shape(
        "a b\nc d",
        &st,
        Some(200.0),
        None,
        TextOverflow::Clip,
        TextAlign::Justify,
    );
    assert_eq!(c, d);
}

#[test]
fn ellipsis_never_exceeds_a_tiny_width() {
    let mut f = FontSet::new();
    let st = inter(16.0, 400, 24.0);
    for w in [0.0, 2.0, 5.0, 8.0, 12.0] {
        let s = f.shape(
            LONG,
            &st,
            Some(w),
            Some(1),
            TextOverflow::Ellipsis,
            TextAlign::Left,
        );
        assert_eq!(s.lines.len(), 1);
        assert!(s.lines[0].width <= w, "{w}: {}", s.lines[0].width);
        assert_eq!(s.height, 24.0);
    }
    let s = f.shape(
        LONG,
        &st,
        Some(5.0),
        Some(1),
        TextOverflow::Ellipsis,
        TextAlign::Left,
    );
    assert!(s.lines[0].glyphs.is_empty());
}

#[test]
fn repeated_shaping_hits_the_cache_and_matches() {
    let mut f = FontSet::new();
    let style = inter(16.0, 400, 24.0);
    assert_eq!(f.shape_cache_len(), 0);
    let first = f.shape(
        LONG,
        &style,
        Some(120.0),
        Some(2),
        TextOverflow::Ellipsis,
        TextAlign::Left,
    );
    assert_eq!(f.shape_cache_len(), 1);
    let second = f.shape(
        LONG,
        &style,
        Some(120.0),
        Some(2),
        TextOverflow::Ellipsis,
        TextAlign::Left,
    );
    assert_eq!(first, second);
    assert_eq!(f.shape_cache_len(), 1);
    f.shape(
        LONG,
        &style,
        Some(121.0),
        Some(2),
        TextOverflow::Ellipsis,
        TextAlign::Left,
    );
    assert_eq!(f.shape_cache_len(), 2);
    let fresh = FontSet::new().shape(
        LONG,
        &style,
        Some(120.0),
        Some(2),
        TextOverflow::Ellipsis,
        TextAlign::Left,
    );
    assert_eq!(first, fresh);
}

#[test]
fn repeated_glyph_masks_match() {
    let mut f = FontSet::new();
    let shaped = f.shape(
        "Sign in",
        &inter(16.0, 400, 24.0),
        None,
        None,
        TextOverflow::Clip,
        TextAlign::Left,
    );
    let glyph = shaped.lines[0].glyphs[1];
    let first = f.glyph_mask(&glyph, 2.0, 3.25);
    let second = f.glyph_mask(&glyph, 2.0, 3.25);
    assert!(first.is_some());
    assert_eq!(first, second);
    assert_eq!(first, FontSet::new().glyph_mask(&glyph, 2.0, 3.25));
}
