use crate::project::store::{Canvas, Store};
use gpui::{RenderImage, Window};
use protodactyl_motion::{Compositor, Frame};
use protodactyl_render_wasm::Image;
use smallvec::SmallVec;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Larger pictures are drawn at a lower scale and stretched.
const MOST_PIXELS: f64 = 20_000_000.0;
const KEPT: usize = 80;

#[derive(Clone)]
pub struct Picture {
    pub image: Arc<RenderImage>,
    /// Size in layout units, with the bezel when framed.
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    /// The rounding of the screen inside a device frame.
    pub corner: Option<f64>,
    /// What had to be left out or made up while drawing it.
    pub warnings: Arc<[String]>,
}

fn image_of(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    let buffer = image::RgbaImage::from_raw(width, height, bgra)?;
    let frames = SmallVec::from_elem(image::Frame::new(buffer), 1);
    Some(Arc::new(RenderImage::new(frames)))
}

fn upload(width: u32, height: u32, mut bytes: Vec<u8>) -> Option<Arc<RenderImage>> {
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    image_of(width, height, bytes)
}

/// Turns colors that are multiplied by their opacity into the ones the window draws.
fn straighten(bytes: &mut [u8]) {
    for pixel in bytes.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha != 0 && alpha != 255 {
            for part in &mut pixel[..3] {
                *part = (u16::from(*part) * 255 / u16::from(alpha)).min(255) as u8;
            }
        }
        pixel.swap(0, 2);
    }
}

/// Draws a frame of the preview, on several threads: a phone at twice its size is a lot of pixels.
pub fn draw_frame(
    compositor: &mut Compositor,
    frame: &Frame,
    scale: f64,
) -> Option<Arc<RenderImage>> {
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(8));
    let (width, height, bytes) = compositor.draw_on(frame, scale, threads, straighten)?;
    image_of(width, height, bytes)
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Key {
    Drawn(String),
    File(PathBuf),
}

struct Kept {
    /// What was drawn, when one slot shows different things in turn.
    what: String,
    revision: u64,
    used: u64,
    picture: Result<Picture, String>,
}

/// Pictures already on the graphics card, dropped once they are out of date or unused.
#[derive(Default)]
pub struct Pictures {
    kept: HashMap<Key, Kept>,
    old: Vec<Arc<RenderImage>>,
    clock: u64,
}

impl Pictures {
    fn keep(&mut self, key: Key, what: String, revision: u64, picture: Result<Picture, String>) {
        self.clock += 1;
        let kept = Kept {
            what,
            revision,
            used: self.clock,
            picture,
        };
        if let Some(Kept {
            picture: Ok(picture),
            ..
        }) = self.kept.insert(key, kept)
        {
            self.old.push(picture.image);
        }
        if self.kept.len() > KEPT {
            let oldest = self.kept.iter().min_by_key(|(_, kept)| kept.used);
            if let Some(key) = oldest.map(|(key, _)| key.clone())
                && let Some(Kept {
                    picture: Ok(picture),
                    ..
                }) = self.kept.remove(&key)
            {
                self.old.push(picture.image);
            }
        }
    }

    fn known(&mut self, key: &Key) -> Option<(u64, Result<Picture, String>)> {
        self.clock += 1;
        let clock = self.clock;
        let kept = self.kept.get_mut(key)?;
        kept.used = clock;
        Some((kept.revision, kept.picture.clone()))
    }

    /// The picture for `slot` if it is up to date at this scale.
    pub fn ready(&mut self, store: &Store, slot: &str) -> Option<Picture> {
        let (revision, picture) = self.known(&Key::Drawn(slot.into()))?;
        picture.ok().filter(|_| revision == store.revision())
    }

    /// Whatever was last drawn for `slot`, even if it is out of date.
    pub fn last(&mut self, slot: &str) -> Option<Picture> {
        self.known(&Key::Drawn(slot.into()))?.1.ok()
    }

    /// Draws a screen or component, reusing the last picture while nothing changed.
    pub fn draw(
        &mut self,
        store: &Store,
        slot: &str,
        canvas: &Canvas,
        scale: f64,
        framed: bool,
    ) -> Result<Picture, String> {
        let layout = store.layout(canvas)?;
        let most = (MOST_PIXELS / (layout.width * layout.height).max(1.0)).sqrt();
        let scale = scale.min(most).max(0.05);
        let key = Key::Drawn(slot.into());
        let what = format!("{canvas:?} {framed}");
        let same = self.kept.get(&key).is_some_and(|kept| kept.what == what);
        if let Some((revision, known)) = self.known(&key)
            && same
            && revision == store.revision()
            && known.as_ref().map_or(true, |known| known.scale == scale)
        {
            return known;
        }
        let drawn = store.render(canvas, scale, framed).and_then(|image| {
            let Image {
                width,
                height,
                rgba,
            } = image;
            let image = upload(width, height, rgba).ok_or("The picture has no pixels")?;
            Ok(Picture {
                image,
                width: f64::from(width) / scale,
                height: f64::from(height) / scale,
                scale,
                corner: store.corner(canvas).filter(|_| framed),
                warnings: store.engine().warnings().into(),
            })
        });
        self.keep(key, what, store.revision(), drawn.clone());
        drawn
    }

    /// A picture file, in its own pixels.
    pub fn file(&mut self, path: &Path) -> Result<Picture, String> {
        let key = Key::File(path.into());
        if let Some((_, known)) = self.known(&key) {
            return known;
        }
        let read = image::open(path)
            .map_err(|error| error.to_string())
            .and_then(|decoded| {
                let rgba = decoded.to_rgba8();
                let (width, height) = rgba.dimensions();
                Ok(Picture {
                    image: upload(width, height, rgba.into_raw()).ok_or("The picture is empty")?,
                    width: f64::from(width),
                    height: f64::from(height),
                    scale: 1.0,
                    corner: None,
                    warnings: Arc::default(),
                })
            });
        self.keep(key, String::new(), 0, read.clone());
        read
    }

    /// The picture `bytes` made for this name, if it still has it.
    pub fn known_bytes(&mut self, name: &str) -> Option<Picture> {
        self.known(&Key::Drawn(name.into()))?.1.ok()
    }

    /// Bytes of a picture that is not a file, such as a bundled photo.
    pub fn bytes(
        &mut self,
        name: &str,
        bytes: impl FnOnce() -> Option<Vec<u8>>,
    ) -> Option<Picture> {
        let key = Key::Drawn(name.into());
        if let Some((_, known)) = self.known(&key) {
            return known.ok();
        }
        let read = bytes()
            .and_then(|bytes| image::load_from_memory(&bytes).ok())
            .and_then(|decoded| {
                let small = decoded.thumbnail(160, 160).to_rgba8();
                let (width, height) = small.dimensions();
                Some(Picture {
                    image: upload(width, height, small.into_raw())?,
                    width: f64::from(width),
                    height: f64::from(height),
                    scale: 1.0,
                    corner: None,
                    warnings: Arc::default(),
                })
            });
        self.keep(key, String::new(), 0, read.clone().ok_or_else(String::new));
        read
    }

    /// Frees what was replaced since the last frame.
    pub fn sweep(&mut self, window: &mut Window) {
        for image in self.old.drain(..) {
            let _ = window.drop_image(image);
        }
    }

    pub fn clear(&mut self) {
        let kept = std::mem::take(&mut self.kept);
        self.old.extend(
            kept.into_values()
                .filter_map(|kept| Some(kept.picture.ok()?.image)),
        );
    }
}
