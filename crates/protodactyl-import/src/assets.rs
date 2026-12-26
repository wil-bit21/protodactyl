use protodactyl_model::Element;
use protodactyl_render::Image;

use crate::clean::CleanNode;

pub const IMAGE_NATIVE_TYPES: [&str; 6] = ["img", "image", "Image", "svg", "canvas", "video"];

pub fn image_like(element: &Element) -> bool {
    element.role == "image" || IMAGE_NATIVE_TYPES.contains(&element.native_type.as_str())
}

fn has_tagged_descendant(node: &CleanNode) -> bool {
    node.children
        .iter()
        .any(|c| c.element.id.is_some() || has_tagged_descendant(c))
}

pub fn tagged_image_children(node: &CleanNode) -> bool {
    !node.path.is_empty() && image_like(&node.element) && has_tagged_descendant(node)
}

fn to_px(v: f64) -> f64 {
    v.round().max(0.0)
}

pub fn expected_px(element: &Element, density: f64) -> Option<(u32, u32)> {
    let [_, _, w, h] = element.bounds?;
    Some((to_px(w * density) as u32, to_px(h * density) as u32))
}

pub fn crop_rect(element: &Element, image: &Image, density: f64) -> Option<[u32; 4]> {
    let [x, y, _, _] = element.bounds?;
    let (w_px, h_px) = expected_px(element, density)?;
    let left = (x * density).round();
    let top = (y * density).round();
    let x0 = left.max(0.0).min(f64::from(image.width));
    let y0 = top.max(0.0).min(f64::from(image.height));
    let x1 = (left + f64::from(w_px)).min(f64::from(image.width));
    let y1 = (top + f64::from(h_px)).min(f64::from(image.height));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some([x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32])
}

pub fn croppable(node: &CleanNode, image: Option<&Image>, density: f64) -> Option<[u32; 4]> {
    if !image_like(&node.element) || tagged_image_children(node) {
        return None;
    }
    crop_rect(&node.element, image?, density)
}

pub fn clamped(node: &CleanNode, rect: [u32; 4], density: f64) -> bool {
    expected_px(&node.element, density) != Some((rect[2], rect[3]))
}

pub fn crop(image: &Image, rect: [u32; 4]) -> Image {
    let [x, y, w, h] = rect;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * image.width + x) * 4) as usize;
        rgba.extend_from_slice(&image.rgba[start..start + (w * 4) as usize]);
    }
    Image {
        width: w,
        height: h,
        rgba,
    }
}
