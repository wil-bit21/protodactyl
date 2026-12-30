//! What a drawing had to leave out or make up, and the layer each remark is about.

use super::geometry::LayoutNode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub message: String,
    pub hint: Option<String>,
    pub node: Option<String>,
}

/// The deepest layer on a path like `home/card.photo.src` that is on the canvas.
fn node_at(root: &LayoutNode, at: &str) -> Option<String> {
    let path = at.split_once('/').map_or(at, |(_, path)| path);
    let mut id = path;
    loop {
        if !id.is_empty() && root.find(id).is_some() {
            return Some(id.into());
        }
        id = id.rsplit_once('.')?.0;
    }
}

/// Takes `CODE at place: message; hint` apart; anything else is a message as it stands.
fn parts(text: &str) -> Option<(&str, &str)> {
    let (code, rest) = text.split_once(" at ")?;
    let is_code = code.starts_with(|letter: char| letter.is_ascii_uppercase())
        && code
            .chars()
            .all(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit() || letter == '_');
    let (at, message) = rest.split_once(": ").filter(|_| is_code)?;
    (!at.contains(char::is_whitespace)).then_some((at, message))
}

pub fn read(texts: &[String], root: &LayoutNode) -> Vec<Warning> {
    let one = |text: &String| match parts(text) {
        Some((at, message)) => {
            let (message, hint) = match message.split_once("; ") {
                Some((message, hint)) => (message, Some(hint.to_owned())),
                None => (message, None),
            };
            Warning {
                message: message.into(),
                hint,
                node: node_at(root, at),
            }
        }
        None => Warning {
            message: text.clone(),
            hint: None,
            node: None,
        },
    };
    texts.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warning_names_the_layer_it_is_about() {
        let mut root = LayoutNode {
            id: "root".into(),
            ..LayoutNode::default()
        };
        root.children.push(LayoutNode {
            id: "card.photo".into(),
            ..LayoutNode::default()
        });
        let texts = [
            "PHOTO_UNKNOWN at home/card.photo.src: no such photo; pick another".to_owned(),
            "something else".to_owned(),
        ];
        let read = read(&texts, &root);
        assert_eq!(read[0].message, "no such photo");
        assert_eq!(read[0].hint.as_deref(), Some("pick another"));
        assert_eq!(read[0].node.as_deref(), Some("card.photo"));
        assert_eq!(
            (read[1].message.as_str(), &read[1].node),
            ("something else", &None)
        );
    }
}
