use protodactyl_model::Result;

use super::invalid;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Word {
    pub(super) key: Option<String>,
    pub(super) text: String,
    pub(super) quoted: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Line {
    pub(super) number: usize,
    pub(super) head: String,
    pub(super) id: Option<String>,
    pub(super) words: Vec<Word>,
    pub(super) children: Vec<Line>,
}

impl Line {
    pub(super) fn split_link(&self) -> (Vec<Word>, Option<Vec<Word>>) {
        let arrow = self
            .words
            .iter()
            .position(|word| !word.quoted && word.key.is_none() && word.text == "->");
        match arrow {
            Some(at) => (
                self.words[..at].to_vec(),
                Some(self.words[at + 1..].to_vec()),
            ),
            None => (self.words.clone(), None),
        }
    }
}

fn is_key(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn words(text: &str) -> std::result::Result<Vec<Word>, String> {
    let mut found = Vec::new();
    let mut chars = text.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return Ok(found);
        }
        let mut word = Word {
            key: None,
            text: String::new(),
            quoted: false,
        };
        while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
            match c {
                '"' => {
                    word.quoted = true;
                    loop {
                        match chars.next() {
                            Some('"') => break,
                            Some('\\') => match chars.next() {
                                Some('n') => word.text.push('\n'),
                                Some(next) => word.text.push(next),
                                None => return Err("a quote is not closed".to_string()),
                            },
                            Some(next) => word.text.push(next),
                            None => return Err("a quote is not closed".to_string()),
                        }
                    }
                }
                '=' if word.key.is_none() && !word.quoted && is_key(&word.text) => {
                    word.key = Some(std::mem::take(&mut word.text));
                }
                other => word.text.push(other),
            }
        }
        found.push(word);
    }
}

fn parse(number: usize, text: &str) -> Result<Line> {
    let mut words = words(text).map_err(|problem| invalid(format!("line {number}: {problem}")))?;
    let first = words.remove(0);
    if first.key.is_some() || first.quoted {
        return Err(invalid(format!(
            "line {number}: a line starts with a word such as text or row, not {:?}",
            text.split_whitespace().next().unwrap_or_default()
        )));
    }
    let (head, id) = match first.text.split_once('#') {
        Some((head, id)) if !head.is_empty() => (head.to_string(), Some(id.to_string())),
        _ => (first.text, None),
    };
    Ok(Line {
        number,
        head,
        id,
        words,
        children: Vec::new(),
    })
}

fn nest(
    flat: &mut std::iter::Peekable<std::vec::IntoIter<(usize, Line)>>,
    depth: usize,
) -> Vec<Line> {
    let mut lines = Vec::new();
    while let Some((indent, mut line)) = flat.next_if(|(indent, _)| *indent >= depth) {
        line.children = nest(flat, indent + 1);
        lines.push(line);
    }
    lines
}

pub(super) fn read(source: &str) -> Result<Vec<Line>> {
    let mut flat = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let raw = raw.trim_start_matches('\u{feff}').replace('\t', "  ");
        let text = raw.trim();
        if text.is_empty() || text.starts_with("//") {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        flat.push((indent, parse(index + 1, text)?));
    }
    Ok(nest(&mut flat.into_iter().peekable(), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indentation_nests_and_blank_and_comment_lines_are_skipped() {
        let lines =
            read("screen a\n\n  col\n    // note\n    body \"Hi\"\n\tbar\nscreen b\n").unwrap();
        assert_eq!(lines.len(), 2);
        let children: Vec<&str> = lines[0].children.iter().map(|l| l.head.as_str()).collect();
        assert_eq!(children, ["col", "bar"]);
        assert_eq!(lines[0].children[0].children[0].number, 5);
    }

    #[test]
    fn words_keep_quotes_keys_ids_and_links_apart() {
        let line =
            &read("btn#go \"Say \\\"hi\\\" = now\" kind=tinted note=\"a b\" -> home").unwrap()[0];
        assert_eq!(
            (line.head.as_str(), line.id.as_deref()),
            ("btn", Some("go"))
        );
        let (words, target) = line.split_link();
        assert_eq!(words[0].text, "Say \"hi\" = now");
        assert!(words[0].quoted && words[0].key.is_none());
        assert_eq!(words[1].key.as_deref(), Some("kind"));
        assert_eq!(
            (words[2].key.as_deref(), words[2].text.as_str()),
            (Some("note"), "a b")
        );
        assert_eq!(target.unwrap()[0].text, "home");
    }

    #[test]
    fn a_quoted_arrow_is_text_and_a_colour_is_not_an_id() {
        let line = &read("body \"a -> b\"").unwrap()[0];
        assert!(line.split_link().1.is_none());
        let token = &read("color.primary #0F766E").unwrap()[0];
        assert_eq!(token.id, None);
        assert_eq!(token.words[0].text, "#0F766E");
    }
}
