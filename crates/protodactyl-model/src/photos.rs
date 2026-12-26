use std::collections::BTreeMap;
use std::fmt;

use protodactyl_photos::{
    CATEGORIES, PhotoEntry, categories_in, guess_category_in, word_matches_tag, words,
};

use crate::node::NodeKind;
use crate::resolve::{ResolvedNode, ResolvedPaint};
use crate::validate::DiagCode;

pub const PHOTO_PREFIX: &str = "photo:";

pub const PHOTO_KEY_PREFIX: &str = ".protodactyl/photos/";

pub const PHOTO_KEY_SUFFIX: &str = ".webp";

pub mod index {
    pub use protodactyl_photos::{PhotoEntry, all, categories, get, guess_category, search};
}

const MAX_SEED_CHARS: usize = 64;

pub fn photo_key(id: &str) -> String {
    format!("{PHOTO_KEY_PREFIX}{id}{PHOTO_KEY_SUFFIX}")
}

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PhotoRequest {
    Id(String),
    Category(String),
    Seeded { category: String, seed: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoError {
    pub code: DiagCode,
    pub message: String,
    pub hint: Option<String>,
}

impl fmt::Display for PhotoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PhotoError {}

fn unknown(message: String, hint: String) -> PhotoError {
    PhotoError {
        code: DiagCode::UnknownPhoto,
        message,
        hint: Some(hint),
    }
}

fn invalid(message: String, hint: String) -> PhotoError {
    PhotoError {
        code: DiagCode::InvalidValue,
        message,
        hint: Some(hint),
    }
}

fn forms_hint(index: &[PhotoEntry]) -> String {
    let names = categories_in(index);
    let categories = if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    };
    format!(
        "write photo:<id> (for example photo:food-03), photo:<category>/<seed> or photo:<category>; categories: {categories}"
    )
}

fn no_photos(category: &str) -> PhotoError {
    unknown(
        format!("this build has no {category} photos"),
        format!("this build has no {category} photos; use placeholder:<seed>"),
    )
}

fn has_category(index: &[PhotoEntry], category: &str) -> bool {
    index.iter().any(|entry| entry.category == category)
}

fn split_id(text: &str) -> Option<(&str, &str)> {
    let (category, number) = text.rsplit_once('-')?;
    let letters = !category.is_empty() && category.chars().all(|c| c.is_ascii_lowercase());
    let digits = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
    (letters && digits).then_some((category, number))
}

fn unknown_word(index: &[PhotoEntry], src: &str, word: &str, seed: Option<&str>) -> PhotoError {
    let forms = forms_hint(index);
    let mut lowered = word.trim().to_lowercase();
    if !index.iter().any(|entry| entry.id == lowered)
        && let Some(category) = split_id(&lowered).map(|(category, _)| category.to_string())
    {
        lowered = category;
    }
    let seed = seed.map(str::trim).filter(|seed| check_seed(seed).is_ok());
    let suggestion = if has_category(index, &lowered) {
        Some(match seed {
            Some(seed) => format!("photo:{lowered}/{seed}"),
            None => format!("photo:{lowered}"),
        })
    } else if index.iter().any(|entry| entry.id == lowered) {
        Some(format!("photo:{lowered}"))
    } else {
        let written = src
            .strip_prefix(PHOTO_PREFIX)
            .unwrap_or(src)
            .trim()
            .to_lowercase();
        let kept = if check_seed(&written).is_ok() {
            written
        } else {
            lowered.clone()
        };
        guess_category_in(index, &lowered)
            .filter(|category| *category != lowered)
            .map(|category| format!("photo:{category}/{kept}"))
    };
    let search = if lowered.is_empty() {
        String::new()
    } else {
        format!(" or run protodactyl photo search {lowered}")
    };
    let guess = match suggestion {
        Some(text) => format!("; did you mean {text}?"),
        None if search.is_empty() => String::new(),
        None => ";".to_string(),
    };
    unknown(
        format!("unknown photo source {src:?}"),
        format!("{forms}{guess}{search}"),
    )
}

fn check_seed(seed: &str) -> Result<(), PhotoError> {
    let example = "write photo:<category>/<seed> with 1 to 64 characters, for example photo:food/smash-burger, or photo:<category> for the next unused photo";
    if seed.trim().is_empty() {
        return Err(invalid(
            "a photo seed is empty".to_string(),
            example.to_string(),
        ));
    }
    if seed.chars().count() > MAX_SEED_CHARS {
        return Err(invalid(
            format!("a photo seed is at most {MAX_SEED_CHARS} characters"),
            example.to_string(),
        ));
    }
    if seed.chars().any(char::is_control) {
        return Err(invalid(
            "a photo seed cannot hold control characters".to_string(),
            example.to_string(),
        ));
    }
    Ok(())
}

pub fn parse_photo_src(index: &[PhotoEntry], src: &str) -> Result<PhotoRequest, PhotoError> {
    let Some(rest) = src.strip_prefix(PHOTO_PREFIX) else {
        return Err(invalid(
            format!("{src:?} is not a photo source"),
            format!("a photo source starts with {PHOTO_PREFIX}"),
        ));
    };
    if rest.is_empty() {
        return Err(unknown(
            "a photo source names nothing".to_string(),
            forms_hint(index),
        ));
    }
    if let Some((category, seed)) = rest.split_once('/') {
        if has_category(index, category) {
            check_seed(seed)?;
            return Ok(PhotoRequest::Seeded {
                category: category.to_string(),
                seed: seed.to_string(),
            });
        }
        if CATEGORIES.contains(&category) {
            return Err(no_photos(category));
        }
        return Err(unknown_word(index, src, category, Some(seed)));
    }
    if has_category(index, rest) {
        return Ok(PhotoRequest::Category(rest.to_string()));
    }
    if CATEGORIES.contains(&rest) {
        return Err(no_photos(rest));
    }
    if index.iter().any(|entry| entry.id == rest) {
        return Ok(PhotoRequest::Id(rest.to_string()));
    }
    if let Some((category, _)) = split_id(rest) {
        if has_category(index, category) {
            return Err(unknown(
                format!("unknown photo {rest:?}"),
                format!(
                    "run protodactyl photo list --category {category} for the ids of that category"
                ),
            ));
        }
        if CATEGORIES.contains(&category) {
            return Err(no_photos(category));
        }
        return Err(unknown_word(index, src, category, None));
    }
    Err(unknown_word(index, src, rest, None))
}

fn category_entries<'a>(index: &'a [PhotoEntry], category: &str) -> Vec<&'a PhotoEntry> {
    let mut entries: Vec<&PhotoEntry> = index
        .iter()
        .filter(|entry| entry.category == category)
        .collect();
    entries.sort_by(|a, b| a.id.cmp(b.id));
    entries
}

fn seed_words(seed: &str) -> Vec<String> {
    let mut found = words(seed);
    found.sort();
    found.dedup();
    found
}

fn match_count(entry: &PhotoEntry, seed_words: &[String]) -> usize {
    seed_words
        .iter()
        .filter(|word| entry.tags.iter().any(|tag| word_matches_tag(word, tag)))
        .count()
}

fn seed_hash(seed: &str) -> u64 {
    fnv1a64(seed.to_lowercase().as_bytes())
}

fn effective_seed_words(entries: &[&PhotoEntry], seed: &str) -> Vec<String> {
    let found = seed_words(seed);
    if entries.iter().any(|entry| match_count(entry, &found) > 0) {
        return found;
    }
    let lead = entries
        .first()
        .and_then(|entry| protodactyl_photos::lead_tag(entry.category))
        .filter(|tag| entries.iter().any(|entry| entry.tags.contains(tag)));
    match lead {
        Some(tag) => vec![tag.to_string()],
        None => found,
    }
}

fn preferred_position(entries: &[&PhotoEntry], seed: &str) -> Option<usize> {
    if entries.is_empty() {
        return None;
    }
    let seed_words = effective_seed_words(entries, seed);
    let counts: Vec<usize> = entries
        .iter()
        .map(|entry| match_count(entry, &seed_words))
        .collect();
    let best = counts.iter().copied().max().unwrap_or(0);
    let candidates: Vec<usize> = if best >= 1 {
        (0..entries.len()).filter(|i| counts[*i] == best).collect()
    } else {
        (0..entries.len()).collect()
    };
    let at = (seed_hash(seed) % candidates.len() as u64) as usize;
    Some(candidates[at])
}

pub fn preferred<'a>(
    index: &'a [PhotoEntry],
    category: &str,
    seed: &str,
) -> Option<&'a PhotoEntry> {
    let entries = category_entries(index, category);
    preferred_position(&entries, seed).map(|at| entries[at])
}

pub struct PhotoAllocator<'a> {
    index: &'a [PhotoEntry],
    used: Vec<&'a str>,
    seeded: Vec<((String, String), &'a str)>,
    cycled: Vec<(String, usize)>,
}

impl<'a> PhotoAllocator<'a> {
    pub fn new(index: &'a [PhotoEntry]) -> Self {
        PhotoAllocator {
            index,
            used: Vec::new(),
            seeded: Vec::new(),
            cycled: Vec::new(),
        }
    }

    pub fn pin(&mut self, id: &str) {
        if let Some(entry) = self.index.iter().find(|entry| entry.id == id) {
            self.used.push(entry.id);
        }
    }

    pub fn can_match(&self, request: &PhotoRequest) -> bool {
        let PhotoRequest::Seeded { category, seed } = request else {
            return false;
        };
        let key = (category.clone(), seed.to_lowercase());
        if self.seeded.iter().any(|(known, _)| *known == key) {
            return true;
        }
        let words = seed_words(seed);
        category_entries(self.index, category)
            .iter()
            .any(|entry| !self.used.contains(&entry.id) && match_count(entry, &words) > 0)
    }

    pub fn pick(&mut self, request: &PhotoRequest) -> Option<&'a str> {
        match request {
            PhotoRequest::Id(id) => {
                let entry = self.index.iter().find(|entry| entry.id == id)?;
                self.used.push(entry.id);
                Some(entry.id)
            }
            PhotoRequest::Category(category) => {
                let entries = category_entries(self.index, category);
                if entries.is_empty() {
                    return None;
                }
                let chosen = match entries.iter().find(|entry| !self.used.contains(&entry.id)) {
                    Some(entry) => entry.id,
                    None => {
                        let at = self
                            .cycled
                            .iter()
                            .position(|(known, _)| known == category)
                            .unwrap_or_else(|| {
                                self.cycled.push((category.clone(), 0));
                                self.cycled.len() - 1
                            });
                        let turn = &mut self.cycled[at].1;
                        let id = entries[*turn % entries.len()].id;
                        *turn += 1;
                        id
                    }
                };
                self.used.push(chosen);
                Some(chosen)
            }
            PhotoRequest::Seeded { category, seed } => {
                let key = (category.clone(), seed.to_lowercase());
                if let Some((_, id)) = self.seeded.iter().find(|(known, _)| *known == key) {
                    return Some(*id);
                }
                let entries = category_entries(self.index, category);
                let start = preferred_position(&entries, seed)?;
                let seed_words = effective_seed_words(&entries, seed);
                let free = |at: usize| !self.used.contains(&entries[at].id);
                let wrapped = |step: usize| (start + step) % entries.len();
                let chosen = if free(start) {
                    start
                } else {
                    let mut best: Option<(usize, usize)> = None;
                    for at in (1..entries.len()).map(wrapped) {
                        let count = match_count(entries[at], &seed_words);
                        if free(at) && count >= 1 && best.is_none_or(|(_, top)| count > top) {
                            best = Some((at, count));
                        }
                    }
                    best.map(|(at, _)| at)
                        .or_else(|| (1..entries.len()).map(wrapped).find(|at| free(*at)))
                        .unwrap_or(start)
                };
                let id = entries[chosen].id;
                self.used.push(id);
                self.seeded.push((key, id));
                Some(id)
            }
        }
    }
}

fn collect_requests<'n>(node: &'n ResolvedNode, out: &mut Vec<(String, &'n str)>) {
    if node.kind == NodeKind::Image
        && let Some(src) = node.src.as_deref()
        && src.starts_with(PHOTO_PREFIX)
    {
        out.push((node.id.clone(), src));
    }
    if let Some(ResolvedPaint::Image { src, .. }) = &node.fill
        && src.starts_with(PHOTO_PREFIX)
        && !(node.kind == NodeKind::Image && node.src.is_some())
    {
        out.push((format!("{}#fill", node.id), src));
    }
    for child in &node.children {
        collect_requests(child, out);
    }
}

fn allocate_group<'a>(
    allocator: &mut PhotoAllocator<'a>,
    index: &[PhotoEntry],
    requests: &[(String, &str)],
    out: &mut BTreeMap<String, String>,
) {
    let parsed: Vec<(&String, PhotoRequest)> = requests
        .iter()
        .filter_map(|(key, src)| {
            parse_photo_src(index, src)
                .ok()
                .map(|request| (key, request))
        })
        .collect();
    let mut served = vec![false; parsed.len()];
    for (at, (key, request)) in parsed.iter().enumerate() {
        if matches!(request, PhotoRequest::Id(_)) {
            if let Some(id) = allocator.pick(request) {
                out.insert((*key).clone(), id.to_string());
            }
            served[at] = true;
        }
    }
    loop {
        let next = (0..parsed.len()).find(|at| !served[*at] && allocator.can_match(&parsed[*at].1));
        let Some(at) = next else {
            break;
        };
        served[at] = true;
        if let Some(id) = allocator.pick(&parsed[at].1) {
            out.insert(parsed[at].0.clone(), id.to_string());
        }
    }
    for (at, (key, request)) in parsed.iter().enumerate() {
        if !served[at]
            && let Some(id) = allocator.pick(request)
        {
            out.insert((*key).clone(), id.to_string());
        }
    }
}

pub fn allocate(
    index: &[PhotoEntry],
    base: &ResolvedNode,
    added: &[&ResolvedNode],
) -> BTreeMap<String, String> {
    let mut allocator = PhotoAllocator::new(index);
    let mut out = BTreeMap::new();
    let mut requests = Vec::new();
    collect_requests(base, &mut requests);
    allocate_group(&mut allocator, index, &requests, &mut out);
    let mut requests = Vec::new();
    for node in added {
        collect_requests(node, &mut requests);
    }
    allocate_group(&mut allocator, index, &requests, &mut out);
    out
}
