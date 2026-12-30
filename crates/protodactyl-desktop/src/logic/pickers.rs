//! What the pickers for tokens, icons, photos and components list.

use super::tokens::{TokenTable, resolve};
use super::value::shown;
use protodactyl_icons::Match;
use protodactyl_photos::PhotoEntry;
use serde_json::Value;

/// Shown before anything is searched for.
pub const COMMON_ICONS: [&str; 33] = [
    "house",
    "search",
    "user",
    "settings",
    "heart",
    "star",
    "bell",
    "menu",
    "check",
    "plus",
    "x",
    "chevron-right",
    "chevron-down",
    "arrow-left",
    "arrow-right",
    "mail",
    "phone",
    "camera",
    "image",
    "calendar",
    "clock",
    "pencil",
    "share-2",
    "shopping-cart",
    "lock",
    "eye",
    "bookmark",
    "map-pin",
    "message-circle",
    "download",
    "upload",
    "info",
    "log-out",
];
const ICONS: usize = 40;

/// One thing to pick.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: Value,
    pub title: String,
    pub detail: String,
    pub color: Option<String>,
}

fn plain(text: impl Into<String>, detail: impl Into<String>) -> Choice {
    let title = text.into();
    Choice {
        value: Value::from(title.clone()),
        title,
        detail: detail.into(),
        color: None,
    }
}

/// A token's value in a few words.
pub fn described(value: &Value, kind: &str) -> String {
    let part = |of: &Value, key: &str| of.get(key).map(shown).unwrap_or_default();
    if kind == "typography" && value.is_object() {
        let line = part(value, "lineHeight");
        let line = if line.is_empty() {
            line
        } else {
            format!("/{line}")
        };
        let parts = [
            part(value, "fontFamily"),
            format!("{}{line}", part(value, "fontSize")),
            part(value, "fontWeight"),
        ];
        return parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
    }
    if kind == "shadow" {
        let layers = match value {
            Value::Array(layers) => layers.clone(),
            layer => vec![layer.clone()],
        };
        let layers = layers
            .iter()
            .filter(|layer| layer.is_object())
            .map(|layer| {
                let side = |key: &str| layer.get(key).map_or("0".into(), shown);
                let text = format!(
                    "{} {} {} {}",
                    side("offsetX"),
                    side("offsetY"),
                    side("blur"),
                    part(layer, "color")
                );
                text.trim_end().to_owned()
            });
        return layers.collect::<Vec<_>>().join(", ");
    }
    shown(value)
}

/// The tokens of these kinds whose path or value holds every word.
pub fn tokens(table: &TokenTable, kinds: &[&str], mode: &str, query: &str) -> Vec<Choice> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<Choice> = table
        .rows
        .iter()
        .filter(|row| kinds.contains(&row.kind.as_str()))
        .filter_map(|row| {
            let value = resolve(table, &row.path, mode).unwrap_or(Value::Null);
            let detail = described(&value, &row.kind);
            let text = format!("{} {detail}", row.path).to_lowercase();
            words
                .iter()
                .all(|word| text.contains(word))
                .then(|| Choice {
                    value: Value::from(format!("{{{}}}", row.path)),
                    color: value
                        .as_str()
                        .filter(|_| row.kind == "color")
                        .map(str::to_owned),
                    ..plain(row.path.clone(), detail)
                })
        })
        .collect();
    found.sort_by(|a, b| a.title.cmp(&b.title));
    found
}

pub fn no_tokens(kind: &str, query: &str) -> String {
    if query.is_empty() {
        format!("No {kind} tokens in this project")
    } else {
        format!("No {kind} token matches \"{query}\"")
    }
}

pub fn icons(query: &str) -> Vec<Choice> {
    let query = query.trim();
    if query.is_empty() {
        let known = COMMON_ICONS.iter();
        return known.map(|name| plain(*name, "")).collect();
    }
    protodactyl_icons::search_matches(query, ICONS)
        .into_iter()
        .map(|(name, how)| {
            let detail = match how {
                Match::Synonym => "via synonym".into(),
                Match::Alias | Match::AliasWord => "via alias".into(),
                _ => protodactyl_icons::resolve(name)
                    .map(|icon| icon.tags[..icon.tags.len().min(3)].join(", "))
                    .unwrap_or_default(),
            };
            plain(name, detail)
        })
        .collect()
}

pub fn icon_status(query: &str, found: usize) -> String {
    match (query.trim(), found) {
        ("", _) => "Common icons. Type a name or a topic to search.".into(),
        (query, 0) => {
            format!("No icon matches \"{query}\". Try a simpler word, such as home or arrow.")
        }
        (_, 1) => "1 icon".into(),
        (_, found) => format!("{found} icons"),
    }
}

/// Every photo that fits, in its category when one is chosen.
pub fn photos(query: &str, category: Option<&str>) -> Vec<&'static PhotoEntry> {
    let every = protodactyl_photos::all();
    if query.trim().is_empty() {
        let fits = |photo: &&PhotoEntry| category.is_none_or(|category| photo.category == category);
        return every.iter().filter(fits).collect();
    }
    protodactyl_photos::search(query, category, every.len())
}

fn titled(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The categories with how many photos each has; the first one stands for all.
pub fn photo_categories() -> Vec<(String, String)> {
    let every = protodactyl_photos::all();
    let mut list = vec![(String::new(), format!("All categories ({})", every.len()))];
    for name in protodactyl_photos::categories() {
        let count = every.iter().filter(|photo| photo.category == name).count();
        list.push((name.into(), format!("{} ({count})", titled(name))));
    }
    list
}

pub fn photo_status(query: &str, category: Option<&str>, found: usize) -> String {
    let query = query.trim();
    match (found, category) {
        (0, Some(category)) => format!(
            "No photo matches \"{query}\" in {}. Choose all categories, or try one plain word, such as noodles, sofa or street.",
            titled(category)
        ),
        (0, None) => format!(
            "No photo matches \"{query}\". Try one plain word, such as noodles, sofa or street."
        ),
        (1, _) => "1 photo".into(),
        _ => format!("{found} photos"),
    }
}

pub fn photo_credit(photo: &PhotoEntry) -> String {
    let notice = protodactyl_photos::notice(photo.id);
    let mut parts = vec![photo.title];
    parts.extend(
        notice
            .iter()
            .flat_map(|notice| [notice.author, notice.licence]),
    );
    parts.retain(|part| !part.is_empty());
    parts.join(" \u{b7} ")
}

pub fn components(ids: &[String], query: &str) -> Vec<Choice> {
    let query = query.trim().to_lowercase();
    ids.iter()
        .filter(|id| id.contains(&query))
        .map(|id| plain(id.clone(), ""))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tokens::read;
    use super::*;
    use serde_json::json;

    #[test]
    fn tokens_are_found_by_name_and_by_value() {
        let table = read(&json!({"$modes": ["light", "dark"],
            "color": {"$type": "color", "ink": {"$value": {"light": "#111111", "dark": "#EEEEEE"}},
                "text": {"$value": "{color.ink}"}},
            "space": {"md": {"$type": "dimension", "$value": 16}},
            "type": {"body": {"$type": "typography",
                "$value": {"fontFamily": "Inter", "fontSize": 14, "lineHeight": 20, "fontWeight": 400}}},
            "shadow": {"card": {"$type": "shadow", "$value": [
                {"offsetX": 0, "offsetY": 1, "blur": 2, "color": "#0002"}, {"offsetY": 8, "color": "#0001"}]}}}));
        let titles = |kinds: &[&str], query: &str| -> Vec<String> {
            let found = tokens(&table, kinds, "dark", query).into_iter();
            found.map(|token| token.title).collect()
        };
        assert_eq!(titles(&["color"], ""), ["color.ink", "color.text"]);
        assert_eq!(titles(&["color"], "eee text"), ["color.text"]);
        let first = &tokens(&table, &["color"], "dark", "ink")[0];
        assert_eq!(
            (first.value.clone(), first.color.as_deref()),
            (json!("{color.ink}"), Some("#EEEEEE"))
        );
        assert_eq!(
            tokens(&table, &["typography"], "", "")[0].detail,
            "Inter 14/20 400"
        );
        assert_eq!(
            tokens(&table, &["shadow"], "", "")[0].detail,
            "0 1 2 #0002, 0 8 0 #0001"
        );
        assert_eq!(no_tokens("color", "red"), "No color token matches \"red\"");
    }

    #[test]
    fn icons_start_with_common_ones_and_say_how_they_matched() {
        assert_eq!(icons("").len(), COMMON_ICONS.len());
        for name in COMMON_ICONS {
            assert!(protodactyl_icons::resolve(name).is_some(), "{name}");
        }
        assert!(!icons("arrow")[0].detail.is_empty());
        assert!(icon_status("zzzz", 0).starts_with("No icon matches"));
    }

    #[test]
    fn photos_are_found_in_their_category() {
        let all = photos("", None).len();
        let (name, _) = photo_categories().remove(1);
        let some = photos("", Some(&name));
        assert!(!some.is_empty() && some.len() < all);
        assert!(some.iter().all(|photo| photo.category == name));
        assert!(photo_credit(some[0]).starts_with(some[0].title));
        assert_eq!(photo_status("", None, 1), "1 photo");
    }
}
