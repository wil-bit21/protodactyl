use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use cosmic_text::{CacheKey, FontSystem, SwashCache};
use protodactyl_model::{
    Assets, ErrorCode, Manifest, ProtodactylError, Result, TextAlign, TextOverflow,
};

use crate::raster::GlyphMask;
use crate::shape::ShapedText;

const BUNDLED: [&[u8]; 4] = [
    include_bytes!("../fonts/Inter-Regular.ttf"),
    include_bytes!("../fonts/Inter-Medium.ttf"),
    include_bytes!("../fonts/Inter-SemiBold.ttf"),
    include_bytes!("../fonts/Inter-Bold.ttf"),
];

pub(crate) const FALLBACK_FAMILY: &str = "Inter";

const BUNDLED_NAMES: [&str; 4] = [
    "Inter-Regular.ttf",
    "Inter-Medium.ttf",
    "Inter-SemiBold.ttf",
    "Inter-Bold.ttf",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFile {
    pub family: String,
    pub weight: u16,
    pub italic: bool,
    pub name: String,
    pub bytes: Vec<u8>,
}

fn describe(family: &str, name: &str, bytes: Vec<u8>) -> Option<FontFile> {
    let mut db = fontdb::Database::new();
    let ids = db.load_font_source(fontdb::Source::Binary(Arc::new(bytes.clone())));
    let face = db.face(*ids.first()?)?;
    Some(FontFile {
        family: family.to_string(),
        weight: face.weight.0,
        italic: face.style != fontdb::Style::Normal,
        name: name.to_string(),
        bytes,
    })
}

pub fn font_files(manifest: &Manifest, assets: &dyn Assets) -> Vec<FontFile> {
    let declared = |family: &str| manifest.fonts.iter().any(|decl| decl.family == family);
    let mut files = Vec::new();
    if !declared(FALLBACK_FAMILY) {
        for (name, bytes) in BUNDLED_NAMES.iter().zip(BUNDLED) {
            files.extend(describe(FALLBACK_FAMILY, name, bytes.to_vec()));
        }
    }
    for decl in &manifest.fonts {
        for file in &decl.files {
            let name = file.rsplit('/').next().unwrap_or(file);
            if let Some(bytes) = assets.read(file) {
                files.extend(describe(&decl.family, name, bytes));
            }
        }
    }
    files
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceId(pub(crate) fontdb::ID);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ShapeKey {
    pub(crate) text: String,
    pub(crate) family: String,
    pub(crate) weight: u16,
    pub(crate) size: u64,
    pub(crate) line_height: u64,
    pub(crate) letter_spacing: u64,
    pub(crate) max_width: Option<u64>,
    pub(crate) max_lines: Option<u32>,
    pub(crate) overflow: TextOverflow,
    pub(crate) align: TextAlign,
}

pub(crate) const SHAPE_CACHE_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const MASK_CACHE_BYTES: usize = 32 * 1024 * 1024;

pub struct FontSet {
    pub(crate) shaped: HashMap<ShapeKey, ShapedText>,
    pub(crate) shaped_bytes: usize,
    pub(crate) mask_bytes: usize,
    pub(crate) mask_cap: usize,
    pub(crate) masks: HashMap<CacheKey, Option<GlyphMask>>,
    pub(crate) system: FontSystem,
    pub(crate) swash: SwashCache,
    families: BTreeMap<String, (String, Vec<u16>)>,
    warned: BTreeSet<String>,
    warnings: Vec<String>,
}

fn load_face(
    db: &mut fontdb::Database,
    family: &str,
    bytes: Vec<u8>,
) -> Option<Vec<(fontdb::ID, u16)>> {
    let ids = db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
    if ids.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for id in ids {
        let mut info = db.face(id)?.clone();
        db.remove_face(id);
        info.families = vec![(family.to_string(), fontdb::Language::English_UnitedStates)];
        let weight = info.weight.0;
        let new_id = db.push_face_info(info);
        out.push((new_id, weight));
    }
    Some(out)
}

impl FontSet {
    fn empty() -> FontSet {
        FontSet {
            system: FontSystem::new_with_locale_and_db("en-US".into(), fontdb::Database::new()),
            swash: SwashCache::new(),
            shaped: HashMap::new(),
            shaped_bytes: 0,
            mask_bytes: 0,
            mask_cap: MASK_CACHE_BYTES,
            masks: HashMap::new(),
            families: BTreeMap::new(),
            warned: BTreeSet::new(),
            warnings: Vec::new(),
        }
    }

    fn add(&mut self, family: &str, bytes: Vec<u8>) -> bool {
        let Some(faces) = load_face(self.system.db_mut(), family, bytes) else {
            return false;
        };
        let entry = self
            .families
            .entry(family.to_lowercase())
            .or_insert_with(|| (family.to_string(), Vec::new()));
        for (_, weight) in faces {
            if !entry.1.contains(&weight) {
                entry.1.push(weight);
            }
        }
        entry.1.sort_unstable();
        true
    }

    pub fn new() -> FontSet {
        let mut set = FontSet::empty();
        for bytes in BUNDLED {
            set.add(FALLBACK_FAMILY, bytes.to_vec());
        }
        set
    }

    pub fn from_project(manifest: &Manifest, assets: &dyn Assets) -> Result<FontSet> {
        let mut set = FontSet::new();
        for decl in &manifest.fonts {
            for file in &decl.files {
                let bytes = assets.read(file).ok_or_else(|| {
                    ProtodactylError::new(ErrorCode::Io, format!("cannot read font file {file}"))
                })?;
                if !set.add(&decl.family, bytes) {
                    return Err(ProtodactylError::new(
                        ErrorCode::ParseError,
                        format!("cannot parse font file {file}"),
                    ));
                }
            }
        }
        Ok(set)
    }

    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    pub(crate) fn resolve_family(&mut self, requested: &str, weight: u16) -> (String, u16) {
        let key = requested.to_lowercase();
        let found = self.families.contains_key(&key);
        if !found && self.warned.insert(key) {
            self.warnings.push(format!(
                "font family \"{requested}\" is not available; rendered with {FALLBACK_FAMILY}"
            ));
        }
        let lookup = if found {
            requested.to_lowercase()
        } else {
            FALLBACK_FAMILY.to_lowercase()
        };
        let (name, weights) = &self.families[&lookup];
        let nearest = weights
            .iter()
            .copied()
            .min_by_key(|w| (w.abs_diff(weight), std::cmp::Reverse(*w)))
            .unwrap_or(weight);
        (name.clone(), nearest)
    }
}

impl Default for FontSet {
    fn default() -> Self {
        FontSet::new()
    }
}
