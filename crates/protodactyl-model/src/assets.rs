use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::node::NodeKind;
use crate::photos::{PHOTO_KEY_PREFIX, PHOTO_KEY_SUFFIX, PHOTO_PREFIX};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrcKind {
    Icon,
    Asset,
    Placeholder,
    Photo,
}

pub fn looks_like_icon_name(src: &str) -> bool {
    !src.contains(['/', '.'])
}

pub fn icon_exists(name: &str) -> bool {
    protodactyl_icons::resolve(name).is_some()
}

pub fn suggest_icon(name: &str) -> Option<&'static str> {
    protodactyl_icons::closest(name).or_else(|| protodactyl_icons::search(name, 1).first().copied())
}

pub const PLACEHOLDER_PREFIX: &str = "placeholder:";

pub fn classify_src(kind: NodeKind, src: &str) -> SrcKind {
    if src.starts_with(PHOTO_PREFIX) {
        return SrcKind::Photo;
    }
    match kind {
        NodeKind::Image if src.starts_with(PLACEHOLDER_PREFIX) => SrcKind::Placeholder,
        NodeKind::Icon if looks_like_icon_name(src) => SrcKind::Icon,
        _ => SrcKind::Asset,
    }
}

pub fn classify_icon_prop(src: &str) -> SrcKind {
    classify_src(NodeKind::Icon, src)
}

pub trait Assets {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

fn valid_key(key: &str) -> bool {
    key.split('/').all(|segment| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && !segment.contains(['\\', ':'])
            && matches!(
                Path::new(segment)
                    .components()
                    .collect::<Vec<_>>()
                    .as_slice(),
                [Component::Normal(_)]
            )
    })
}

fn reserved_photo_key(path: &str) -> bool {
    let plain = |segment: &str| segment.trim_end_matches(['.', ' ']).to_ascii_lowercase();
    let mut parts = path.split('/');
    matches!(
        (parts.next(), parts.next()),
        (Some(first), Some(second)) if plain(first) == ".protodactyl" && plain(second) == "photos"
    )
}

#[derive(Debug, Clone)]
pub struct DiskAssets {
    design_dir: PathBuf,
}

impl DiskAssets {
    pub fn new(design_dir: PathBuf) -> Self {
        DiskAssets { design_dir }
    }
}

impl Assets for DiskAssets {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        if reserved_photo_key(path) {
            return path
                .strip_prefix(PHOTO_KEY_PREFIX)
                .and_then(|name| name.strip_suffix(PHOTO_KEY_SUFFIX))
                .and_then(protodactyl_photos::bytes)
                .map(<[u8]>::to_vec);
        }
        if !valid_key(path) {
            return None;
        }
        let full = path
            .split('/')
            .fold(self.design_dir.clone(), |acc, segment| acc.join(segment));
        std::fs::read(full).ok()
    }
}

#[derive(Debug, Clone, Default)]
pub struct MemoryAssets {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemoryAssets {
    pub fn new(files: BTreeMap<String, Vec<u8>>) -> Self {
        MemoryAssets { files }
    }
}

impl Assets for MemoryAssets {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }
}
