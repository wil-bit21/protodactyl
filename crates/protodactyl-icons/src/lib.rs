use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

pub const SET: &str = "lucide";

const TSV: &str = include_str!("../data/lucide.tsv");
const VERSION_FILE: &str = include_str!("../data/VERSION");
const SYNONYMS: &str = include_str!("../data/synonyms.tsv");
const LICENSE: &str = include_str!("../data/LICENSE");
const FILLED_SUFFIX: &str = "-filled";
const SVG_OPEN: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#000000\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\">";

pub struct IconEntry {
    pub name: &'static str,
    pub tags: Vec<&'static str>,
    pub aliases: Vec<&'static str>,
    body: &'static str,
}

impl IconEntry {
    pub fn svg(&self) -> String {
        let mut out = String::with_capacity(SVG_OPEN.len() + self.body.len() + 6);
        out.push_str(SVG_OPEN);
        out.push_str(self.body);
        out.push_str("</svg>");
        out
    }
}

struct Data {
    entries: Vec<IconEntry>,
    aliases: Vec<(&'static str, usize)>,
    synonyms: Vec<(&'static str, Vec<usize>)>,
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut entries = Vec::new();
        for (index, line) in TSV.lines().enumerate() {
            let mut fields = line.splitn(4, '\t');
            let (Some(name), Some(tags), Some(aliases), Some(body)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                panic!("lucide.tsv line {}: malformed", index + 1);
            };
            if name.is_empty() || body.is_empty() {
                panic!("lucide.tsv line {}: empty name or body", index + 1);
            }
            entries.push(IconEntry {
                name,
                tags: split_list(tags),
                aliases: split_list(aliases),
                body,
            });
        }
        let mut aliases: Vec<(&'static str, usize)> = entries
            .iter()
            .enumerate()
            .flat_map(|(index, entry)| entry.aliases.iter().map(move |alias| (*alias, index)))
            .collect();
        aliases.sort();
        let mut synonyms = Vec::new();
        for (index, line) in SYNONYMS.lines().enumerate() {
            let Some((word, targets)) = line.split_once('\t') else {
                panic!("synonyms.tsv line {}: malformed", index + 1);
            };
            let mut indexes = Vec::new();
            for target in targets.split(',') {
                let Ok(found) = entries.binary_search_by(|entry| entry.name.cmp(target)) else {
                    panic!("synonyms.tsv line {}: unknown icon {target}", index + 1);
                };
                indexes.push(found);
            }
            synonyms.push((word, indexes));
        }
        Data {
            entries,
            aliases,
            synonyms,
        }
    })
}

fn synonym_targets(word: &str) -> Option<&'static [usize]> {
    let data = data();
    data.synonyms
        .binary_search_by(|(candidate, _)| (*candidate).cmp(word))
        .ok()
        .map(|index| data.synonyms[index].1.as_slice())
}

fn split_list(field: &'static str) -> Vec<&'static str> {
    if field.is_empty() {
        Vec::new()
    } else {
        field.split(',').collect()
    }
}

fn strip_prefix(name: &str) -> &str {
    name.strip_prefix("lucide:").unwrap_or(name)
}

pub fn version() -> &'static str {
    VERSION_FILE.lines().next().unwrap_or("")
}

pub fn source_sha256() -> &'static str {
    VERSION_FILE
        .lines()
        .nth(1)
        .and_then(|line| line.strip_prefix("sha256 "))
        .unwrap_or("")
}

pub fn license_text() -> &'static str {
    LICENSE
}

pub fn count() -> usize {
    data().entries.len()
}

pub fn resolve(name: &str) -> Option<&'static IconEntry> {
    let name = strip_prefix(name);
    if name.is_empty() {
        return None;
    }
    let data = data();
    if let Ok(index) = data.entries.binary_search_by(|entry| entry.name.cmp(name)) {
        return Some(&data.entries[index]);
    }
    data.aliases
        .binary_search_by(|(alias, _)| (*alias).cmp(name))
        .ok()
        .map(|index| &data.entries[data.aliases[index].1])
        .or_else(|| filled(name))
}

fn filled(name: &str) -> Option<&'static IconEntry> {
    static FILLED: Mutex<BTreeMap<&'static str, &'static IconEntry>> = Mutex::new(BTreeMap::new());
    let outline = resolve(name.strip_suffix(FILLED_SUFFIX)?)?;
    let mut known = FILLED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(entry) = known.get(outline.name) {
        return Some(entry);
    }
    let entry: &'static IconEntry = Box::leak(Box::new(IconEntry {
        name: Box::leak(format!("{}{FILLED_SUFFIX}", outline.name).into_boxed_str()),
        tags: outline.tags.clone(),
        aliases: Vec::new(),
        body: Box::leak(format!("<g fill=\"#000000\">{}</g>", outline.body).into_boxed_str()),
    }));
    known.insert(outline.name, entry);
    Some(entry)
}

pub fn names() -> Vec<&'static str> {
    data().entries.iter().map(|entry| entry.name).collect()
}

fn has_word(text: &str, word: &str, separator: char) -> bool {
    text.split(separator).any(|part| part == word)
}

struct Query<'a> {
    joined: String,
    spaced: String,
    words: Vec<&'a str>,
}

fn rank(entry: &IconEntry, query: &Query) -> Option<(u8, usize)> {
    if entry.name == query.joined {
        return Some((1, 0));
    }
    if entry.aliases.contains(&query.joined.as_str()) {
        return Some((1, 1));
    }
    if query
        .words
        .iter()
        .all(|word| has_word(entry.name, word, '-'))
    {
        return Some((2, 0));
    }
    if entry.name.starts_with(query.joined.as_str()) {
        return Some((3, 0));
    }
    let tag_hit = entry
        .tags
        .iter()
        .any(|tag| tag.eq_ignore_ascii_case(&query.spaced))
        || query.words.iter().all(|word| {
            entry
                .tags
                .iter()
                .any(|tag| tag.split(' ').any(|part| part.eq_ignore_ascii_case(word)))
        });
    if tag_hit {
        return Some((4, 0));
    }
    if query
        .words
        .iter()
        .all(|word| entry.aliases.iter().any(|alias| has_word(alias, word, '-')))
    {
        return Some((5, 0));
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    Name,
    Alias,
    Synonym,
    Word,
    Prefix,
    Tag,
    AliasWord,
}

fn match_kind(key: (u8, usize)) -> Match {
    match key {
        (1, 0) => Match::Name,
        (1, 1) => Match::Alias,
        (1, _) => Match::Synonym,
        (2, _) => Match::Word,
        (3, _) => Match::Prefix,
        (4, _) => Match::Tag,
        _ => Match::AliasWord,
    }
}

pub fn search_matches(query: &str, limit: usize) -> Vec<(&'static str, Match)> {
    let lowered = query.to_lowercase();
    let words: Vec<&str> = lowered.split_whitespace().collect();
    if words.is_empty() || limit == 0 {
        return Vec::new();
    }
    let query = Query {
        joined: words.join("-"),
        spaced: words.join(" "),
        words,
    };
    let data = data();
    let mut hits: Vec<((u8, usize), &'static str)> = data
        .entries
        .iter()
        .filter_map(|entry| rank(entry, &query).map(|key| (key, entry.name)))
        .collect();
    if let Some(targets) = synonym_targets(&query.joined) {
        for (position, target) in targets.iter().enumerate() {
            let name = data.entries[*target].name;
            let key = (1, 2 + position);
            match hits.iter_mut().find(|(_, existing)| *existing == name) {
                Some(hit) if hit.0 > key => hit.0 = key,
                Some(_) => {}
                None => hits.push((key, name)),
            }
        }
    }
    hits.sort();
    hits.into_iter()
        .take(limit)
        .map(|(key, name)| (name, match_kind(key)))
        .collect()
}

pub fn search(query: &str, limit: usize) -> Vec<&'static str> {
    search_matches(query, limit)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn distance(a: &[u8], b: &[u8]) -> usize {
    let width = b.len() + 1;
    let mut table = vec![0usize; (a.len() + 1) * width];
    for (j, cell) in table.iter_mut().take(b.len() + 1).enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        table[i * width] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (table[(i - 1) * width + j - 1] + cost)
                .min(table[(i - 1) * width + j] + 1)
                .min(table[i * width + j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(table[(i - 2) * width + j - 2] + 1);
            }
            table[i * width + j] = best;
        }
    }
    table[a.len() * width + b.len()]
}

fn limit_for(length: usize) -> usize {
    match length {
        0..=4 => 1,
        5..=7 => 2,
        _ => 3,
    }
}

pub fn closest(name: &str) -> Option<&'static str> {
    let lowered = strip_prefix(name).to_lowercase();
    if lowered.is_empty() {
        return None;
    }
    let data = data();
    let target = lowered.as_bytes();
    let limit = limit_for(target.len());
    let mut best: Option<((usize, u8, &'static str), &'static str)> = None;
    let mut consider = |candidate: &'static str, kind: u8, owner: &'static str| {
        if candidate.len().abs_diff(target.len()) > limit {
            return;
        }
        let d = distance(target, candidate.as_bytes());
        if d > limit {
            return;
        }
        let key = (d, kind, owner);
        if best.is_none_or(|(current, _)| key < current) {
            best = Some((key, owner));
        }
    };
    for entry in &data.entries {
        consider(entry.name, 0, entry.name);
    }
    for (alias, index) in &data.aliases {
        consider(alias, 1, data.entries[*index].name);
    }
    for (word, targets) in &data.synonyms {
        consider(word, 2, data.entries[targets[0]].name);
    }
    best.map(|(_, owner)| owner)
}
