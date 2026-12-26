use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

use protodactyl_model::validate::{DiagCode, Diagnostic, Severity};
use protodactyl_model::{
    Assets, ErrorCode, ImageFit, NodeKind, ProtodactylError, ResolvedNode, ResolvedPaint,
    ResolvedScreen, Result, SrcKind, classify_src, fnv1a64, parse_photo_src, photo_key,
};
use tiny_skia::{IntSize, Mask, Pixmap};

use crate::paint::DeviceRect;

pub const DECODED_LIMIT: usize = 24;
pub const RESAMPLED_BYTES: usize = 32 * 1024 * 1024;
pub const WEIGHT_ONE: i32 = 16384;

const COORD_LIMIT: f64 = 1.0e9;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPhoto {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub dest: (u32, u32, u32, u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taps {
    pub first: usize,
    pub weights: Vec<i32>,
}

const DIMS_LIMIT: usize = 4096;
const UNKNOWN_PHOTO_HINT: &str = "run protodactyl validate for the reason";

type Fingerprint = (String, u64);
type RasterKey = (Fingerprint, [u32; 2], [u64; 4], [u32; 4]);

#[derive(Default)]
struct DecodedCache {
    entries: BTreeMap<Fingerprint, (u64, Rc<DecodedPhoto>)>,
    tick: u64,
}

#[derive(Default)]
struct RasterCache {
    entries: HashMap<RasterKey, (u64, Rc<Pixmap>)>,
    bytes: usize,
    tick: u64,
}

thread_local! {
    static DECODED: RefCell<DecodedCache> = RefCell::new(DecodedCache::default());
    static DIMS: RefCell<BTreeMap<Fingerprint, (u32, u32)>> =
        const { RefCell::new(BTreeMap::new()) };
    static RESAMPLED: RefCell<RasterCache> = RefCell::new(RasterCache::default());
}

#[cfg(test)]
thread_local! {
    static DECODED_IDS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static HASHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static RESAMPLES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn fingerprint(id: &str, bytes: &[u8]) -> Fingerprint {
    #[cfg(test)]
    HASHES.with(|count| count.set(count.get() + 1));
    (id.to_string(), fnv1a64(bytes))
}

fn internal(message: &str) -> ProtodactylError {
    ProtodactylError::new(ErrorCode::Internal, message.to_string())
}

pub fn decode(bytes: &[u8]) -> Result<Rc<DecodedPhoto>> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP)
        .map_err(|error| {
            ProtodactylError::new(
                ErrorCode::ParseError,
                format!("cannot decode photo: {error}"),
            )
        })?
        .to_rgba8();
    Ok(Rc::new(DecodedPhoto {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }))
}

fn oldest<K: Clone, V>(entries: impl Iterator<Item = (K, u64, V)>) -> Option<K> {
    entries
        .min_by_key(|(_, tick, _)| *tick)
        .map(|(key, _, _)| key)
}

fn decoded_for(key: &Fingerprint, bytes: &[u8]) -> Result<Rc<DecodedPhoto>> {
    let found = DECODED.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.tick += 1;
        let tick = cache.tick;
        cache.entries.get_mut(key).map(|entry| {
            entry.0 = tick;
            Rc::clone(&entry.1)
        })
    });
    if let Some(found) = found {
        return Ok(found);
    }
    #[cfg(test)]
    DECODED_IDS.with(|ids| ids.borrow_mut().push(key.0.clone()));
    let decoded = decode(bytes).map_err(|error| {
        ProtodactylError::new(
            ErrorCode::ParseError,
            format!("{}: {}", photo_key(&key.0), error.message),
        )
    })?;
    DIMS.with(|dims| {
        let mut dims = dims.borrow_mut();
        if dims.len() >= DIMS_LIMIT {
            dims.clear();
        }
        dims.insert(key.clone(), (decoded.width, decoded.height));
    });
    DECODED.with(|cache| {
        let mut cache = cache.borrow_mut();
        while cache.entries.len() >= DECODED_LIMIT {
            let victim = oldest(
                cache
                    .entries
                    .iter()
                    .map(|(key, (tick, _))| (key.clone(), *tick, ())),
            );
            match victim {
                Some(victim) => {
                    cache.entries.remove(&victim);
                }
                None => break,
            }
        }
        cache.tick += 1;
        let tick = cache.tick;
        cache
            .entries
            .insert(key.clone(), (tick, Rc::clone(&decoded)));
    });
    Ok(decoded)
}

pub fn source_rect(src: (u32, u32), out: (u32, u32), fit: ImageFit) -> SourceRect {
    let (sw, sh) = (f64::from(src.0), f64::from(src.1));
    let (ow, oh) = (f64::from(out.0), f64::from(out.1));
    let whole = SourceRect {
        x: 0.0,
        y: 0.0,
        w: sw,
        h: sh,
        dest: (0, 0, out.0, out.1),
    };
    if src.0 == 0 || src.1 == 0 || out.0 == 0 || out.1 == 0 {
        return SourceRect {
            dest: (0, 0, 0, 0),
            ..whole
        };
    }
    match fit {
        ImageFit::Fill => whole,
        ImageFit::Cover => {
            if ow * sh > oh * sw {
                let h = sw * oh / ow;
                SourceRect {
                    y: (sh - h) / 2.0,
                    h,
                    ..whole
                }
            } else {
                let w = sh * ow / oh;
                SourceRect {
                    x: (sw - w) / 2.0,
                    w,
                    ..whole
                }
            }
        }
        ImageFit::Contain => {
            let scale = (ow / sw).min(oh / sh);
            let drawn_w = ((sw * scale).round() as u32).clamp(1, out.0);
            let drawn_h = ((sh * scale).round() as u32).clamp(1, out.1);
            SourceRect {
                dest: (
                    (out.0 - drawn_w) / 2,
                    (out.1 - drawn_h) / 2,
                    drawn_w,
                    drawn_h,
                ),
                ..whole
            }
        }
    }
}

fn quantise(raw: &[f64]) -> Vec<i32> {
    let total: f64 = raw.iter().sum();
    let scaled: Vec<f64> = raw
        .iter()
        .map(|w| (w / total) * f64::from(WEIGHT_ONE))
        .collect();
    let mut weights: Vec<i32> = scaled.iter().map(|w| w.floor() as i32).collect();
    let deficit = (WEIGHT_ONE - weights.iter().sum::<i32>()).max(0) as usize;
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by(|a, b| {
        let (fa, fb) = (scaled[*a].fract(), scaled[*b].fract());
        fb.total_cmp(&fa)
    });
    for index in order.into_iter().cycle().take(deficit) {
        weights[index] += 1;
    }
    weights
}

pub fn axis_taps(
    src_len: u32,
    start: f64,
    span: f64,
    out_len: u32,
    range: Range<u32>,
) -> Vec<Taps> {
    if src_len == 0 || out_len == 0 {
        return Vec::new();
    }
    let last = i64::from(src_len) - 1;
    let ratio = span / f64::from(out_len);
    let mut taps = Vec::with_capacity(range.len());
    for o in range {
        let o = f64::from(o);
        if ratio > 1.0 {
            let lo = start + o * ratio;
            let hi = lo + ratio;
            let first = (lo.floor() as i64).clamp(0, last);
            let end = ((hi.ceil() as i64) - 1).clamp(first, last);
            let raw: Vec<f64> = (first..=end)
                .map(|i| {
                    let overlap = hi.min((i + 1) as f64) - lo.max(i as f64);
                    overlap.max(0.0)
                })
                .collect();
            let raw = if raw.iter().sum::<f64>() > 0.0 {
                raw
            } else {
                vec![1.0; raw.len()]
            };
            taps.push(Taps {
                first: first as usize,
                weights: quantise(&raw),
            });
        } else {
            let centre = start + (o + 0.5) * ratio - 0.5;
            let base = centre.floor();
            let frac = centre - base;
            let i0 = (base as i64).clamp(0, last);
            let i1 = (base as i64 + 1).clamp(0, last);
            if i0 == i1 {
                taps.push(Taps {
                    first: i0 as usize,
                    weights: vec![WEIGHT_ONE],
                });
            } else {
                taps.push(Taps {
                    first: i0 as usize,
                    weights: quantise(&[1.0 - frac, frac]),
                });
            }
        }
    }
    taps
}

fn round_shift(acc: i32) -> u8 {
    ((acc + 8192) >> 14).clamp(0, 255) as u8
}

pub fn resample(photo: &DecodedPhoto, rect: &SourceRect, out_w: u32, out_h: u32) -> Result<Pixmap> {
    resample_window(photo, rect, out_w, out_h, (0, 0, out_w, out_h))
}

pub fn resample_window(
    photo: &DecodedPhoto,
    rect: &SourceRect,
    out_w: u32,
    out_h: u32,
    window: (u32, u32, u32, u32),
) -> Result<Pixmap> {
    let (wx, wy, ww, wh) = window;
    let fits = u64::from(wx) + u64::from(ww) <= u64::from(out_w)
        && u64::from(wy) + u64::from(wh) <= u64::from(out_h);
    if !fits || ww == 0 || wh == 0 || photo.width == 0 || photo.height == 0 {
        return Err(internal("invalid photo window"));
    }
    let size = IntSize::from_wh(ww, wh).ok_or_else(|| internal("invalid photo window"))?;
    let xt = axis_taps(photo.width, rect.x, rect.w, out_w, wx..wx + ww);
    let yt = axis_taps(photo.height, rect.y, rect.h, out_h, wy..wy + wh);
    let row_lo = yt.iter().map(|t| t.first).min().unwrap_or(0);
    let row_hi = yt
        .iter()
        .map(|t| t.first + t.weights.len())
        .max()
        .unwrap_or(0);
    let (ww, wh) = (ww as usize, wh as usize);
    let stride = photo.width as usize * 4;
    let mut middle = vec![0u8; (row_hi - row_lo) * ww * 4];
    for row in row_lo..row_hi {
        let source = &photo.rgba[row * stride..(row + 1) * stride];
        let target = &mut middle[(row - row_lo) * ww * 4..(row - row_lo + 1) * ww * 4];
        for (x, tap) in xt.iter().enumerate() {
            let mut acc = [0i32; 4];
            for (k, weight) in tap.weights.iter().enumerate() {
                let at = (tap.first + k) * 4;
                for channel in 0..4 {
                    acc[channel] += weight * i32::from(source[at + channel]);
                }
            }
            for channel in 0..4 {
                target[x * 4 + channel] = round_shift(acc[channel]);
            }
        }
    }
    let mut data = vec![0u8; ww * wh * 4];
    for (y, tap) in yt.iter().enumerate() {
        for x in 0..ww {
            let mut acc = [0i32; 4];
            for (k, weight) in tap.weights.iter().enumerate() {
                let at = ((tap.first + k - row_lo) * ww + x) * 4;
                for channel in 0..4 {
                    acc[channel] += weight * i32::from(middle[at + channel]);
                }
            }
            let alpha = u32::from(round_shift(acc[3]));
            let at = (y * ww + x) * 4;
            for channel in 0..3 {
                let value = u32::from(round_shift(acc[channel]));
                data[at + channel] = if alpha == 255 {
                    value as u8
                } else {
                    ((value * alpha + 127) / 255) as u8
                };
            }
            data[at + 3] = alpha as u8;
        }
    }
    Pixmap::from_vec(data, size).ok_or_else(|| internal("invalid photo raster"))
}

pub fn photo_cache_len() -> (usize, usize) {
    (
        DECODED.with(|cache| cache.borrow().entries.len()),
        RESAMPLED.with(|cache| cache.borrow().entries.len()),
    )
}

pub fn photo_cache_bytes() -> usize {
    RESAMPLED.with(|cache| cache.borrow().bytes)
}

pub fn clear_photo_caches() {
    DECODED.with(|cache| *cache.borrow_mut() = DecodedCache::default());
    DIMS.with(|dims| dims.borrow_mut().clear());
    RESAMPLED.with(|cache| *cache.borrow_mut() = RasterCache::default());
}

fn raster_key(
    fingerprint: &Fingerprint,
    rect: &SourceRect,
    window: (u32, u32, u32, u32),
) -> RasterKey {
    let (_, _, dw, dh) = rect.dest;
    (
        fingerprint.clone(),
        [dw, dh],
        [
            rect.x.to_bits(),
            rect.y.to_bits(),
            rect.w.to_bits(),
            rect.h.to_bits(),
        ],
        [window.0, window.1, window.2, window.3],
    )
}

fn cached_raster(key: &RasterKey) -> Option<Rc<Pixmap>> {
    RESAMPLED.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.tick += 1;
        let tick = cache.tick;
        cache.entries.get_mut(key).map(|entry| {
            entry.0 = tick;
            Rc::clone(&entry.1)
        })
    })
}

fn store_raster(cache: &mut RasterCache, key: RasterKey, raster: &Rc<Pixmap>, limit: usize) {
    let size = raster.data().len();
    if size > limit / 4 * 3 {
        return;
    }
    while cache.bytes + size > limit {
        let victim = oldest(
            cache
                .entries
                .iter()
                .map(|(key, (tick, _))| (key.clone(), *tick, ())),
        );
        let Some(victim) = victim else {
            break;
        };
        if let Some((_, gone)) = cache.entries.remove(&victim) {
            cache.bytes -= gone.data().len();
        }
    }
    cache.tick += 1;
    cache.bytes += size;
    cache.entries.insert(key, (cache.tick, Rc::clone(raster)));
}

fn bundled_bytes(assets: &dyn Assets, id: &str) -> Result<Vec<u8>> {
    let key = photo_key(id);
    assets.read(&key).ok_or_else(|| {
        ProtodactylError::new(ErrorCode::Io, format!("cannot read {key}")).with_hint(format!(
            "the editor fetches bundled photos from /api/files/{key}"
        ))
    })
}

struct Source {
    key: Fingerprint,
    bytes: Vec<u8>,
}

type Scope = Option<HashMap<String, Rc<Source>>>;

thread_local! {
    static SCOPE: RefCell<Scope> = const { RefCell::new(None) };
}

pub struct RenderScope(Scope);

pub fn render_scope() -> RenderScope {
    RenderScope(SCOPE.with(|scope| scope.replace(Some(HashMap::new()))))
}

impl Drop for RenderScope {
    fn drop(&mut self) {
        let previous = self.0.take();
        SCOPE.with(|scope| *scope.borrow_mut() = previous);
    }
}

fn load_source(assets: &dyn Assets, id: &str) -> Result<Rc<Source>> {
    let known = SCOPE.with(|scope| {
        scope
            .borrow()
            .as_ref()
            .and_then(|sources| sources.get(id).cloned())
    });
    if let Some(known) = known {
        return Ok(known);
    }
    let bytes = bundled_bytes(assets, id)?;
    let loaded = Rc::new(Source {
        key: fingerprint(id, &bytes),
        bytes,
    });
    SCOPE.with(|scope| {
        if let Some(sources) = scope.borrow_mut().as_mut() {
            sources.insert(id.to_string(), Rc::clone(&loaded));
        }
    });
    Ok(loaded)
}

fn snap(value: f32) -> Option<i64> {
    let value = f64::from(value);
    value
        .is_finite()
        .then(|| value.round().clamp(-COORD_LIMIT, COORD_LIMIT) as i64)
}

pub(crate) fn draw_photo(
    pixmap: &mut Pixmap,
    assets: &dyn Assets,
    id: &str,
    rect: DeviceRect,
    fit: ImageFit,
    clip: Option<&Mask>,
) -> Result<()> {
    let (Some(left), Some(top), Some(right), Some(bottom)) = (
        snap(rect.x),
        snap(rect.y),
        snap(rect.x + rect.w),
        snap(rect.y + rect.h),
    ) else {
        return Ok(());
    };
    let (box_w, box_h) = (right - left, bottom - top);
    if box_w <= 0 || box_h <= 0 {
        return Ok(());
    }
    let canvas = (i64::from(pixmap.width()), i64::from(pixmap.height()));
    if right <= 0 || bottom <= 0 || left >= canvas.0 || top >= canvas.1 {
        return Ok(());
    }
    let loaded = load_source(assets, id)?;
    let (key, bytes) = (&loaded.key, &loaded.bytes);
    let known = DIMS.with(|dims| dims.borrow().get(key).copied());
    let dims = match known {
        Some(dims) => dims,
        None => {
            let photo = decoded_for(key, bytes)?;
            (photo.width, photo.height)
        }
    };
    let source = source_rect(dims, (box_w as u32, box_h as u32), fit);
    let (dx, dy, dw, dh) = source.dest;
    let dest_x = left + i64::from(dx);
    let dest_y = top + i64::from(dy);
    let x0 = dest_x.max(0);
    let y0 = dest_y.max(0);
    let x1 = (dest_x + i64::from(dw)).min(canvas.0);
    let y1 = (dest_y + i64::from(dh)).min(canvas.1);
    if x0 >= x1 || y0 >= y1 {
        return Ok(());
    }
    let window = (
        (x0 - dest_x) as u32,
        (y0 - dest_y) as u32,
        (x1 - x0) as u32,
        (y1 - y0) as u32,
    );
    let raster_key = raster_key(key, &source, window);
    let raster = match cached_raster(&raster_key) {
        Some(found) => found,
        None => {
            let photo = decoded_for(key, bytes)?;
            #[cfg(test)]
            RESAMPLES.with(|count| count.set(count.get() + 1));
            let fresh = Rc::new(resample_window(&photo, &source, dw, dh, window)?);
            RESAMPLED.with(|cache| {
                store_raster(&mut cache.borrow_mut(), raster_key, &fresh, RESAMPLED_BYTES);
            });
            fresh
        }
    };
    crate::placeholder::blit(pixmap, &raster, x0 as i32, y0 as i32, clip);
    Ok(())
}

fn encode(image: &crate::Image) -> Result<Vec<u8>> {
    let png = crate::encode_png(image);
    if png.is_empty() {
        return Err(internal("cannot encode photo as PNG"));
    }
    Ok(png)
}

pub fn webp_to_png(bytes: &[u8]) -> Result<Vec<u8>> {
    let photo = decode(bytes)?;
    let photo = Rc::try_unwrap(photo).map_err(|_| internal("photo is still shared"))?;
    encode(&crate::Image {
        width: photo.width,
        height: photo.height,
        rgba: photo.rgba,
    })
}

fn unparsed(node: &ResolvedNode) -> Option<&str> {
    if node.kind == NodeKind::Image
        && let Some(src) = node.src.as_deref()
    {
        let photo = classify_src(NodeKind::Image, src) == SrcKind::Photo;
        return (photo && !matches!(node.fill, Some(ResolvedPaint::Photo { .. }))).then_some(src);
    }
    if let Some(ResolvedPaint::Image { src, .. }) = node.fill.as_ref()
        && classify_src(NodeKind::Image, src) == SrcKind::Photo
    {
        return Some(src);
    }
    None
}

fn hint_for(request: &str) -> String {
    parse_photo_src(protodactyl_model::photos::index::all(), request)
        .err()
        .and_then(|error| error.hint)
        .unwrap_or_else(|| UNKNOWN_PHOTO_HINT.to_string())
}

fn collect_warnings(screen: &str, node: &ResolvedNode, into: &mut Vec<Diagnostic>) {
    if !node.visible {
        return;
    }
    if let Some(request) = unparsed(node) {
        into.push(Diagnostic {
            severity: Severity::Warning,
            code: DiagCode::UnknownPhoto,
            file: format!("screens/{screen}.json"),
            at: Some(format!("{screen}/{}", node.id)),
            message: format!(
                "{} asks for {request:?}, which does not name a bundled photo, so nothing is drawn",
                node.id
            ),
            hint: Some(hint_for(request)),
            details: None,
        });
    }
    for child in &node.children {
        collect_warnings(screen, child, into);
    }
}

pub fn photo_warnings(screen: &ResolvedScreen) -> Vec<Diagnostic> {
    let mut warnings = Vec::new();
    collect_warnings(&screen.screen, &screen.root, &mut warnings);
    warnings
}

pub fn photo_warning_strings(screen: &ResolvedScreen) -> Vec<String> {
    photo_warnings(screen)
        .into_iter()
        .map(|warning| {
            format!(
                "UNKNOWN_PHOTO at {}: {}; {}",
                warning.at.unwrap_or_default(),
                warning.message,
                warning.hint.unwrap_or_default()
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bundled;

    impl Assets for Bundled {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            let id = path
                .strip_prefix(".protodactyl/photos/")?
                .strip_suffix(".webp")?;
            protodactyl_photos::bytes(id).map(<[u8]>::to_vec)
        }
    }

    fn decodes() -> usize {
        DECODED_IDS.with(|ids| ids.borrow().len())
    }

    fn decoded_since(from: usize) -> Vec<String> {
        DECODED_IDS.with(|ids| ids.borrow()[from..].to_vec())
    }

    fn hashes() -> usize {
        HASHES.with(std::cell::Cell::get)
    }

    fn ids(count: usize) -> Vec<&'static str> {
        let all = protodactyl_photos::all();
        assert!(all.len() >= count);
        all.iter().take(count).map(|entry| entry.id).collect()
    }

    fn fetch(id: &str) {
        let bytes = protodactyl_photos::bytes(id).unwrap();
        decoded_for(&fingerprint(id, bytes), bytes).unwrap();
    }

    #[test]
    fn the_decoded_cache_evicts_the_least_recently_used() {
        clear_photo_caches();
        let ids = ids(DECODED_LIMIT + 1);
        for id in &ids[..DECODED_LIMIT] {
            fetch(id);
        }
        assert_eq!(decodes(), DECODED_LIMIT);
        fetch(ids[0]);
        assert_eq!(decodes(), DECODED_LIMIT);
        fetch(ids[DECODED_LIMIT]);
        assert_eq!(decodes(), DECODED_LIMIT + 1);
        assert_eq!(photo_cache_len().0, DECODED_LIMIT);
        fetch(ids[0]);
        assert_eq!(decodes(), DECODED_LIMIT + 1);
        fetch(ids[DECODED_LIMIT]);
        assert_eq!(decodes(), DECODED_LIMIT + 1);
        fetch(ids[1]);
        assert_eq!(decodes(), DECODED_LIMIT + 2);
    }

    fn raster(side: u32) -> Rc<Pixmap> {
        Rc::new(Pixmap::new(side, side).unwrap())
    }

    fn key(n: u32) -> RasterKey {
        (("x".to_string(), 0), [n, n], [0; 4], [0; 4])
    }

    #[test]
    fn the_raster_cache_evicts_the_least_recently_used_by_bytes() {
        let size = raster(10).data().len();
        let limit = size * 9 / 2;
        let mut cache = RasterCache::default();
        for n in 0..4 {
            store_raster(&mut cache, key(n), &raster(10), limit);
        }
        assert_eq!(cache.entries.len(), 4);
        cache.tick += 1;
        let tick = cache.tick;
        cache.entries.get_mut(&key(0)).unwrap().0 = tick;
        store_raster(&mut cache, key(9), &raster(10), limit);
        assert_eq!(cache.entries.len(), 4);
        assert!(cache.entries.contains_key(&key(0)));
        assert!(!cache.entries.contains_key(&key(1)));
        assert!(cache.entries.contains_key(&key(9)));
        assert_eq!(cache.bytes, size * 4);
    }

    #[test]
    fn a_full_screen_photo_at_3x_is_resampled_once() {
        clear_photo_caches();
        let screens = [(1179, 2556), (1236, 2745), (1290, 2796)];
        for (width, height) in screens {
            let rect = DeviceRect {
                x: 0.0,
                y: 0.0,
                w: width as f32,
                h: height as f32,
            };
            let before = RESAMPLES.with(std::cell::Cell::get);
            let mut first = Pixmap::new(width, height).unwrap();
            draw_photo(&mut first, &Bundled, "food-01", rect, ImageFit::Cover, None).unwrap();
            let mut second = Pixmap::new(width, height).unwrap();
            draw_photo(
                &mut second,
                &Bundled,
                "food-01",
                rect,
                ImageFit::Cover,
                None,
            )
            .unwrap();
            assert_eq!(
                RESAMPLES.with(std::cell::Cell::get) - before,
                1,
                "{width}x{height}"
            );
            assert!(first.data() == second.data());
            assert!(photo_cache_bytes() <= RESAMPLED_BYTES);
        }
    }

    #[test]
    fn every_built_in_full_screen_that_fits_the_budget_is_resampled_once() {
        clear_photo_caches();
        let mut drawn = std::collections::BTreeSet::new();
        let mut over_budget = Vec::new();
        for device in protodactyl_model::builtin_devices() {
            for scale in [1.0, 2.0, 3.0, device.density] {
                let width = (device.width * scale).round() as u32;
                let height = (device.height * scale).round() as u32;
                if width as usize * height as usize * 4 > RESAMPLED_BYTES {
                    over_budget.push(format!("{}@{scale}", device.id));
                    continue;
                }
                if !drawn.insert((width, height)) {
                    continue;
                }
                let rect = DeviceRect {
                    x: 0.0,
                    y: 0.0,
                    w: width as f32,
                    h: height as f32,
                };
                let before = RESAMPLES.with(std::cell::Cell::get);
                let mut canvas = Pixmap::new(width, height).unwrap();
                for _ in 0..2 {
                    draw_photo(
                        &mut canvas,
                        &Bundled,
                        "food-01",
                        rect,
                        ImageFit::Cover,
                        None,
                    )
                    .unwrap();
                }
                assert_eq!(
                    RESAMPLES.with(std::cell::Cell::get) - before,
                    1,
                    "{}@{scale} {width}x{height}",
                    device.id
                );
                assert!(photo_cache_bytes() <= RESAMPLED_BYTES);
            }
        }
        over_budget.dedup();
        assert_eq!(over_budget, ["tablet-android@3", "web-desktop@3"]);
    }

    #[test]
    fn a_second_render_of_thirty_photos_decodes_nothing() {
        clear_photo_caches();
        let ids = ids(30);
        let mut canvas = Pixmap::new(200, 150).unwrap();
        let rect = DeviceRect {
            x: 10.0,
            y: 10.0,
            w: 100.0,
            h: 75.0,
        };
        for id in &ids {
            draw_photo(&mut canvas, &Bundled, id, rect, ImageFit::Cover, None).unwrap();
        }
        assert_eq!(decodes(), 30);
        assert_eq!(photo_cache_len().0, DECODED_LIMIT);
        for id in &ids {
            draw_photo(&mut canvas, &Bundled, id, rect, ImageFit::Cover, None).unwrap();
        }
        assert_eq!(decodes(), 30);
    }

    #[test]
    fn a_second_pass_at_another_size_decodes_exactly_the_evicted_photos() {
        clear_photo_caches();
        let ids = ids(30);
        let mut canvas = Pixmap::new(200, 150).unwrap();
        let first = DeviceRect {
            x: 10.0,
            y: 10.0,
            w: 100.0,
            h: 75.0,
        };
        let second = DeviceRect {
            x: 10.0,
            y: 10.0,
            w: 90.0,
            h: 60.0,
        };
        for id in &ids {
            draw_photo(&mut canvas, &Bundled, id, first, ImageFit::Cover, None).unwrap();
        }
        assert_eq!(decodes(), 30);
        let before = decodes();
        for id in ids.iter().rev() {
            draw_photo(&mut canvas, &Bundled, id, second, ImageFit::Cover, None).unwrap();
        }
        let again = decoded_since(before);
        let want: Vec<String> = ids[..30 - DECODED_LIMIT]
            .iter()
            .rev()
            .map(|id| (*id).to_string())
            .collect();
        assert_eq!(again, want);
    }

    fn six_photos_screen() -> String {
        let nodes: Vec<String> = (0..6)
            .map(|n| {
                format!(
                    r#"{{"id":"p{n}","type":"image","src":"photo:food-01","size":{{"w":50,"h":40}}}}"#
                )
            })
            .collect();
        format!(
            r##"{{"schema":"protodactyl/1","id":"six","name":"six","device":"iphone-15","root":{{"id":"root","type":"frame","layout":{{"mode":"column","gap":4}},"size":{{"w":"fill","h":"fill"}},"fill":"#FFFFFF","children":[{}]}}}}"##,
            nodes.join(",")
        )
    }

    #[test]
    fn a_screen_drawing_one_photo_six_times_hashes_it_once() {
        clear_photo_caches();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/photos");
        let mut project = protodactyl_model::Project::load(&root).unwrap();
        let screen: protodactyl_model::Screen =
            protodactyl_model::from_json_bytes(six_photos_screen().as_bytes(), "six").unwrap();
        project.screens.insert("six".to_string(), screen);
        let assets = protodactyl_model::DiskAssets::new(project.design_dir());
        let opts = crate::RenderOptions {
            system_ui: false,
            ..crate::RenderOptions::default()
        };
        let before = hashes();
        let rendered = crate::render_screen(
            &project,
            &protodactyl_model::ScreenRef::parse("six").unwrap(),
            Some("light"),
            None,
            &assets,
            &opts,
        )
        .unwrap();
        assert_eq!(hashes() - before, 1);
        assert_eq!(decoded_since(0), vec!["food-01".to_string()]);
        let again = crate::render_screen(
            &project,
            &protodactyl_model::ScreenRef::parse("six").unwrap(),
            Some("light"),
            None,
            &assets,
            &opts,
        )
        .unwrap();
        assert_eq!(hashes() - before, 2);
        assert_eq!(rendered.image, again.image);
    }
}
