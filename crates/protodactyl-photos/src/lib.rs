use std::sync::OnceLock;

pub const CATEGORIES: [&str; 6] = ["food", "people", "product", "place", "interior", "nature"];

const INDEX: &str = include_str!("../data/index.tsv");
const SYNONYMS: &str = include_str!("../data/synonyms.tsv");
const NOTICES: &str = include_str!("../data/NOTICES.txt");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoEntry {
    pub id: &'static str,
    pub category: &'static str,
    pub tags: Vec<&'static str>,
    pub title: &'static str,
    pub width: u32,
    pub height: u32,
    pub sha256: &'static str,
}

struct Data {
    entries: Vec<PhotoEntry>,
    synonyms: Vec<(&'static str, &'static str)>,
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut entries = Vec::new();
        for line in sorted_lines(INDEX) {
            let fields: Vec<&'static str> = line.split('\t').collect();
            let [id, category, tags, title, width, height, sha256] = fields.as_slice() else {
                panic!("index.tsv: malformed line {line}");
            };
            let parse = |value: &str| -> u32 {
                value
                    .parse()
                    .unwrap_or_else(|_| panic!("index.tsv: bad size in line {line}"))
            };
            entries.push(PhotoEntry {
                id,
                category,
                tags: tags.split(',').filter(|tag| !tag.is_empty()).collect(),
                title,
                width: parse(width),
                height: parse(height),
                sha256,
            });
        }
        let mut synonyms = Vec::new();
        for line in sorted_lines(SYNONYMS) {
            let Some((word, category)) = line.split_once('\t') else {
                panic!("synonyms.tsv: malformed line {line}");
            };
            synonyms.push((word, category));
        }
        Data { entries, synonyms }
    })
}

fn sorted_lines(text: &'static str) -> Vec<&'static str> {
    let mut lines: Vec<&'static str> = text.lines().collect();
    lines.sort_unstable();
    lines
}

pub fn all() -> &'static [PhotoEntry] {
    &data().entries
}

pub fn get(id: &str) -> Option<&'static PhotoEntry> {
    let entries = all();
    entries
        .binary_search_by(|entry| entry.id.cmp(id))
        .ok()
        .map(|index| &entries[index])
}

pub fn categories() -> Vec<&'static str> {
    categories_in(all())
}

pub fn categories_in(index: &[PhotoEntry]) -> Vec<&'static str> {
    CATEGORIES
        .iter()
        .copied()
        .filter(|category| index.iter().any(|entry| entry.category == *category))
        .collect()
}

pub fn notices() -> &'static str {
    NOTICES
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notice {
    pub author: &'static str,
    pub source: &'static str,
    pub licence: &'static str,
    pub retrieved: &'static str,
}

pub fn notice(id: &str) -> Option<Notice> {
    notice_in(NOTICES, id)
}

pub fn notice_in(text: &'static str, id: &str) -> Option<Notice> {
    if id.is_empty() {
        return None;
    }
    let mut lines = text.lines();
    lines.find(|line| {
        let line = line.trim_end();
        line == id
            || line
                .strip_prefix(id)
                .is_some_and(|rest| rest.starts_with("  "))
    })?;
    let (mut author, mut source, mut licence, mut retrieved) = ("", "", "", "");
    for line in lines.take_while(|line| !line.trim().is_empty()) {
        if let Some(value) = line.strip_prefix("Author:") {
            author = value.trim();
        } else if let Some(value) = line.strip_prefix("Source:") {
            source = value.trim();
        } else if let Some(value) = line.strip_prefix("Licence:") {
            licence = value.trim();
        } else if let Some(value) = line.strip_prefix("Retrieved:") {
            retrieved = value.trim();
        }
    }
    if [author, source, licence, retrieved]
        .iter()
        .any(|field| field.is_empty())
    {
        return None;
    }
    Some(Notice {
        author,
        source,
        licence,
        retrieved,
    })
}

#[cfg(feature = "bytes")]
include!(concat!(env!("OUT_DIR"), "/photos_lookup.rs"));

#[cfg(feature = "bytes")]
pub fn bytes(id: &str) -> Option<&'static [u8]> {
    lookup(id)
}

#[cfg(not(feature = "bytes"))]
pub fn bytes(_id: &str) -> Option<&'static [u8]> {
    None
}

pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn word_matches_tag(word: &str, tag: &str) -> bool {
    if word == tag {
        return true;
    }
    let (long, short) = if word.len() > tag.len() {
        (word, tag)
    } else {
        (tag, word)
    };
    long.chars().count() >= 4 && long.strip_suffix('s') == Some(short)
}

fn synonym_lookup(word: &str) -> Option<&'static str> {
    let synonyms = &data().synonyms;
    synonyms
        .binary_search_by(|(candidate, _)| (*candidate).cmp(word))
        .ok()
        .map(|at| synonyms[at].1)
}

fn synonym_category(index: &[PhotoEntry], word: &str) -> Option<&'static str> {
    let mut found = synonym_lookup(word);
    if found.is_none() && word.chars().count() >= 4 {
        found = word.strip_suffix('s').and_then(synonym_lookup);
    }
    if found.is_none() {
        let plural = format!("{word}s");
        if plural.chars().count() >= 4 {
            found = synonym_lookup(&plural);
        }
    }
    let category = found?;
    index
        .iter()
        .any(|entry| entry.category == category)
        .then_some(category)
}

pub fn guess_category(word: &str) -> Option<&'static str> {
    guess_category_in(all(), word)
}

pub fn guess_category_in(index: &[PhotoEntry], word: &str) -> Option<&'static str> {
    let word = word.to_lowercase();
    let word = word.as_str();
    if word.is_empty() {
        return None;
    }
    if let Some(category) = index
        .iter()
        .map(|entry| entry.category)
        .find(|category| *category == word)
    {
        return Some(category);
    }
    let best_tag_category = |matches: &dyn Fn(&str) -> bool| -> Option<&'static str> {
        let mut best: Option<(&'static str, usize)> = None;
        for category in CATEGORIES {
            let count = index
                .iter()
                .filter(|entry| entry.category == category)
                .filter(|entry| entry.tags.iter().any(|tag| matches(tag)))
                .count();
            if count > 0 && best.is_none_or(|(_, top)| count > top) {
                best = Some((category, count));
            }
        }
        best.map(|(category, _)| category)
    };
    if let Some(category) = best_tag_category(&|tag| tag == word) {
        return Some(category);
    }
    if let Some(category) = synonym_category(index, word) {
        return Some(category);
    }
    best_tag_category(&|tag| word_matches_tag(word, tag))
}

pub fn lead_tag(category: &str) -> Option<&'static str> {
    (category == "people").then_some("portrait")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    Id,
    Tag,
    Category,
    Title,
}

impl MatchKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchKind::Id => "id",
            MatchKind::Tag => "tag",
            MatchKind::Category => "category",
            MatchKind::Title => "title",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SearchHit<'a> {
    pub entry: &'a PhotoEntry,
    pub kind: MatchKind,
}

pub fn search(query: &str, category: Option<&str>, limit: usize) -> Vec<&'static PhotoEntry> {
    search_in(all(), query, category, limit)
}

pub fn search_in<'a>(
    index: &'a [PhotoEntry],
    query: &str,
    category: Option<&str>,
    limit: usize,
) -> Vec<&'a PhotoEntry> {
    search_hits_in(index, query, category)
        .into_iter()
        .take(limit)
        .map(|hit| hit.entry)
        .collect()
}

fn is_tag_word(index: &[PhotoEntry], word: &str) -> bool {
    index
        .iter()
        .any(|entry| entry.tags.iter().any(|tag| word_matches_tag(word, tag)))
}

pub fn search_hits_in<'a>(
    index: &'a [PhotoEntry],
    query: &str,
    category: Option<&str>,
) -> Vec<SearchHit<'a>> {
    let lowered = query.trim().to_lowercase();
    let unprefixed = lowered
        .strip_prefix("photo:")
        .unwrap_or(&lowered)
        .trim()
        .to_string();
    let (slash_category, text) = match unprefixed.split_once('/') {
        Some((head, tail)) if CATEGORIES.contains(&head) => {
            let tail = tail.trim();
            (Some(head), if tail.is_empty() { head } else { tail })
        }
        _ => (None, unprefixed.as_str()),
    };
    let category = match (category, slash_category) {
        (Some(wanted), Some(named)) if wanted != named => return Vec::new(),
        (Some(wanted), _) => Some(wanted),
        (None, named) => named,
    };
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let query_words = words(text);
    let tag_words: Vec<bool> = query_words
        .iter()
        .map(|word| is_tag_word(index, word))
        .collect();
    let mut ranked: Vec<(u8, usize, bool, &PhotoEntry)> = Vec::new();
    for entry in index {
        if category.is_some_and(|wanted| entry.category != wanted) {
            continue;
        }
        let title_words = words(entry.title);
        let mut best: Option<u8> = None;
        let mut matched = 0usize;
        if tokens.contains(&entry.id) {
            best = Some(0);
            matched += 1;
        }
        for (word, tag_word) in query_words.iter().zip(&tag_words) {
            let tier = if entry.tags.iter().any(|tag| word_matches_tag(word, tag)) {
                Some(1)
            } else if entry.category == word.as_str() {
                Some(2)
            } else if !tag_word && synonym_category(index, word) == Some(entry.category) {
                Some(3)
            } else if title_words.contains(word) {
                Some(4)
            } else {
                None
            };
            if let Some(tier) = tier {
                matched += 1;
                best = Some(best.map_or(tier, |current| current.min(tier)));
            }
        }
        if let Some(tier) = best {
            let led = tier == 3
                && lead_tag(entry.category).is_some_and(|lead| entry.tags.contains(&lead));
            ranked.push((tier, matched, !led, entry));
        }
    }
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(b.1.cmp(&a.1))
            .then(a.2.cmp(&b.2))
            .then(a.3.id.cmp(b.3.id))
    });
    ranked
        .into_iter()
        .map(|(tier, _, _, entry)| SearchHit {
            entry,
            kind: match tier {
                0 => MatchKind::Id,
                1 => MatchKind::Tag,
                4 => MatchKind::Title,
                _ => MatchKind::Category,
            },
        })
        .collect()
}
