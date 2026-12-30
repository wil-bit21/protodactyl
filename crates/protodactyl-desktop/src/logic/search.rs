//! Finding a command by a few words in any order.

/// What a person can look for.
pub trait Searchable {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn keywords(&self) -> &[String];
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|letter: char| !letter.is_ascii_lowercase() && !letter.is_ascii_digit())
        .filter(|word| !word.is_empty())
}

/// All letters of `word` are in `text`, in their order.
fn scattered(text: &str, word: &str) -> bool {
    let mut letters = text.chars();
    word.chars()
        .all(|wanted| letters.any(|letter| letter == wanted))
}

struct Known<'a> {
    title: &'a str,
    title_words: Vec<&'a str>,
    keywords: Vec<&'a str>,
}

impl Known<'_> {
    fn exact(&self, word: &str) -> i32 {
        if self.title.starts_with(word) {
            100
        } else if self.title_words.iter().any(|own| own.starts_with(word)) {
            80
        } else if self.keywords.contains(&word) {
            70
        } else if self.title.contains(word) {
            50
        } else if self.keywords.iter().any(|own| own.starts_with(word)) {
            40
        } else if self.keywords.iter().any(|own| own.contains(word)) {
            25
        } else if scattered(self.title, word) {
            10
        } else {
            0
        }
    }

    /// A word in the plural also finds the singular, a little lower.
    fn word(&self, word: &str) -> i32 {
        let singular = word.strip_suffix('s').filter(|_| word.chars().count() > 3);
        let reduced = singular.map_or(0, |word| self.exact(word));
        self.exact(word)
            .max(if reduced > 0 { reduced - 25 } else { 0 })
    }
}

/// How well something matches: higher is better, 0 when it does not.
pub fn score(title: &str, keywords: &[String], query: &str) -> i32 {
    let query = query.to_lowercase();
    let parted = |letter: char| letter.is_whitespace() || matches!(letter, '.' | '_' | '-');
    let wanted: Vec<&str> = query
        .split(parted)
        .filter(|word| !word.is_empty())
        .collect();
    if wanted.is_empty() {
        return 1;
    }
    let title = title.to_lowercase();
    let keywords: Vec<String> = keywords.iter().map(|word| word.to_lowercase()).collect();
    let known = Known {
        title: &title,
        title_words: words(&title).collect(),
        keywords: keywords.iter().flat_map(|word| words(word)).collect(),
    };
    let mut total = 0;
    for word in &wanted {
        match known.word(word) {
            0 => return 0,
            value => total += value,
        }
    }
    if title.starts_with(&wanted.join(" ")) {
        total += 50;
    }
    let mut dotted = query.split_whitespace().filter(|name| name.contains('.'));
    if dotted.any(|name| title.split_whitespace().any(|own| own == name)) {
        total += 25;
    }
    total
}

/// The matching items, best first; ties go to what was used last, then keep their order.
pub fn rank<T: Searchable>(items: Vec<T>, query: &str, recent: &[String]) -> Vec<T> {
    let place = |item: &T| {
        let known = recent.iter().position(|id| id == item.id());
        known.unwrap_or(usize::MAX)
    };
    let mut scored: Vec<(i32, usize, T)> = items
        .into_iter()
        .map(|item| {
            (
                score(item.title(), item.keywords(), query),
                place(&item),
                item,
            )
        })
        .filter(|(score, ..)| *score > 0)
        .collect();
    scored.sort_by_key(|(score, place, _)| (std::cmp::Reverse(*score), *place));
    scored.into_iter().map(|(_, _, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Item(&'static str, Vec<String>);

    impl Searchable for Item {
        fn id(&self) -> &str {
            self.0
        }
        fn title(&self) -> &str {
            self.0
        }
        fn keywords(&self) -> &[String] {
            &self.1
        }
    }

    fn found(query: &str, recent: &[String]) -> Vec<&'static str> {
        let items = vec![
            Item("Add screen", vec!["new page".into()]),
            Item("Zoom to fit", vec![]),
            Item("Go to token: color.ink", vec![]),
            Item("Go to token: color.ink-2", vec![]),
        ];
        let ranked = rank(items, query, recent);
        ranked.into_iter().map(|item| item.0).collect()
    }

    #[test]
    fn words_match_in_any_order_and_in_the_plural() {
        assert_eq!(found("screen add", &[]), ["Add screen"]);
        assert_eq!(found("screens", &[]), ["Add screen"]);
        assert_eq!(found("page", &[]), ["Add screen"]);
        assert_eq!(found("fit zoom", &[]), ["Zoom to fit"]);
        assert_eq!(found("color.ink", &[])[0], "Go to token: color.ink");
        assert!(found("xyz", &[]).is_empty());
    }

    #[test]
    fn what_was_used_last_comes_first_without_a_query() {
        let recent = ["Zoom to fit".to_owned()];
        assert_eq!(found("", &recent)[..2], ["Zoom to fit", "Add screen"]);
    }
}
