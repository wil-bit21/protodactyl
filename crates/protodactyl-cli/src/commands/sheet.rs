use std::path::Path;

use protodactyl_model::{Result, ScreenRef};
use protodactyl_render::{Image, encode_png};

use crate::commands::common::internal;

const FOLDER: &str = "design/.protodactyl/renders";
pub(crate) const GAP: u32 = 16;
pub(crate) const WIDEST: u32 = 1568;
const PAPER: [u8; 4] = [255, 255, 255, 255];

pub(crate) struct Shot {
    pub(crate) screen: ScreenRef,
    pub(crate) label: String,
    pub(crate) image: Image,
}

pub(crate) struct Picture {
    pub(crate) label: String,
    pub(crate) screens: Vec<String>,
}

impl Picture {
    pub(crate) fn line(&self) -> String {
        match self.screens.as_slice() {
            [_] => format!("picture {}", self.label),
            many => format!(
                "picture {} (left to right: {})",
                self.label,
                many.join(", ")
            ),
        }
    }
}

fn rows(widths: &[u32]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (at, width) in widths.iter().enumerate() {
        if at > start && used + GAP + width > WIDEST {
            out.push(start..at);
            (start, used) = (at, *width);
        } else {
            used += width + if at > start { GAP } else { 0 };
        }
    }
    if start < widths.len() {
        out.push(start..widths.len());
    }
    out
}

fn over_paper(pixel: &[u8]) -> [u8; 4] {
    let alpha = u32::from(pixel[3]);
    let mix = |value: u8| ((u32::from(value) * alpha + 255 * (255 - alpha)) / 255) as u8;
    [mix(pixel[0]), mix(pixel[1]), mix(pixel[2]), 255]
}

fn side_by_side(shots: &[Shot]) -> Image {
    let images: Vec<&Image> = shots.iter().map(|shot| &shot.image).collect();
    join_all(&images)
}

pub(crate) fn join(images: &[Image]) -> Image {
    join_all(&images.iter().collect::<Vec<_>>())
}

fn join_all(images: &[&Image]) -> Image {
    let width = images.iter().map(|image| image.width).sum::<u32>()
        + GAP * (images.len() as u32).saturating_sub(1);
    let height = images.iter().map(|image| image.height).max().unwrap_or(0);
    let mut rgba = PAPER.repeat(width as usize * height as usize);
    let mut left = 0_usize;
    for image in images {
        let wide = image.width as usize;
        for (row, line) in image.rgba.chunks_exact(wide * 4).enumerate() {
            let from = (row * width as usize + left) * 4;
            for (to, pixel) in rgba[from..from + wide * 4]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(line.as_chunks::<4>().0)
            {
                to.copy_from_slice(&over_paper(pixel));
            }
        }
        left += wide + GAP as usize;
    }
    Image {
        width,
        height,
        rgba,
    }
}

fn clear(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with("_sheet") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn write(root: &Path, shots: &[Shot]) -> Result<Vec<Picture>> {
    let folder = root.join(FOLDER);
    clear(&folder);
    let widths: Vec<u32> = shots.iter().map(|shot| shot.image.width).collect();
    let mut pictures = Vec::new();
    let mut sheets = 0;
    for range in rows(&widths) {
        let part = &shots[range];
        let screens = part.iter().map(|shot| shot.screen.to_string()).collect();
        if let [only] = part {
            pictures.push(Picture {
                label: only.label.clone(),
                screens,
            });
            continue;
        }
        sheets += 1;
        let name = match sheets {
            1 => "_sheet.png".to_string(),
            number => format!("_sheet-{number}.png"),
        };
        std::fs::write(folder.join(&name), encode_png(&side_by_side(part))).map_err(internal)?;
        pictures.push(Picture {
            label: format!("{FOLDER}/{name}"),
            screens,
        });
    }
    Ok(pictures)
}

pub(crate) fn write_pair(root: &Path, label: &str, shots: &[Shot]) -> Result<String> {
    let folder = root.join(FOLDER);
    std::fs::create_dir_all(&folder).map_err(internal)?;
    let name = format!("_diff-{label}.png");
    std::fs::write(folder.join(&name), encode_png(&side_by_side(shots))).map_err(internal)?;
    Ok(format!("{FOLDER}/{name}"))
}

#[cfg(test)]
mod tests {
    use super::rows;

    #[test]
    fn screens_fill_a_sheet_up_to_its_width() {
        assert_eq!(rows(&[422, 422, 422]), Vec::from_iter(Some(0..3)));
        assert_eq!(rows(&[422, 422, 422, 422]), [0..3, 3..4]);
        assert_eq!(rows(&[1472, 422]), [0..1, 1..2]);
        assert_eq!(rows(&[]), []);
    }
}
