//! Refusals in words a person can act on.

/// Why something was refused, and what stands in its way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notice {
    pub message: String,
    pub hint: Option<String>,
    pub references: Vec<Reference>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub text: String,
    /// Where it is, as a path and a place in the file.
    pub file: String,
}

impl Notice {
    pub fn new(message: impl Into<String>) -> Notice {
        Notice {
            message: message.into(),
            ..Notice::default()
        }
    }

    pub fn hinting(message: impl Into<String>, hint: impl Into<String>) -> Notice {
        Notice {
            hint: Some(hint.into()),
            ..Notice::new(message)
        }
    }
}

/// `kind "name" is still referenced`, taken apart.
fn referenced(message: &str) -> Option<(&str, &str)> {
    let (kind, rest) = message.split_once(' ')?;
    let name = rest
        .strip_prefix('"')?
        .strip_suffix("\" is still referenced")?;
    Some((kind, name))
}

pub fn notice(message: &str, hint: Option<&str>, references: &[String]) -> Notice {
    let described = references.iter().map(|text| describe(text)).collect();
    let Some((kind, name)) = referenced(message) else {
        return Notice {
            message: message.into(),
            hint: hint.map(str::to_owned),
            references: described,
        };
    };
    let used = if references.is_empty() {
        "is still used."
    } else {
        "is still used by:"
    };
    let hint = match kind {
        "node" => {
            "Open the place listed, remove or change what points at this node, then try again."
        }
        "component" => {
            "Open the places listed and change or remove them first. To change the component itself, edit it here."
        }
        _ => "Open the places listed and change or remove them first.",
    };
    Notice {
        message: format!("The {kind} \"{name}\" {used}"),
        hint: Some(hint.into()),
        references: described,
    }
}

/// The number in `name[3]`, and what follows it.
fn indexed<'a>(text: &'a str, name: &str) -> Option<(usize, &'a str)> {
    let rest = text.strip_prefix(name)?.strip_prefix('[')?;
    let (index, rest) = rest.split_once(']')?;
    Some((index.parse().ok()?, rest))
}

fn node_text(rest: &str) -> Option<String> {
    let (node, field) = rest.split_once('.')?;
    if node.is_empty() || field.is_empty() || node.contains(char::is_whitespace) {
        return None;
    }
    Some(if field == "component" {
        format!("node \"{node}\" shows this component")
    } else {
        format!("node \"{node}\", {}", field.replace('.', " "))
    })
}

fn component_text(id: &str, rest: &str) -> String {
    if rest.is_empty() {
        return format!("Component {id}");
    }
    if let Some((index, _)) = indexed(rest, "variantRules") {
        return format!("Component {id}: variant rule {}", index + 1);
    }
    let inside = node_text(rest).unwrap_or_else(|| rest.into());
    format!("Component {id}: {inside}")
}

fn screen_text(id: &str, rest: &str) -> String {
    if let Some(inner) = rest.strip_prefix("states.") {
        let (state, tail) = inner.split_once('.').unwrap_or((inner, ""));
        if let Some((index, tail)) = indexed(tail, "overrides") {
            let inside = node_text(tail.trim_start()).map(|text| format!(", {text}"));
            return format!(
                "Screen {id}, state \"{state}\": override {}{}",
                index + 1,
                inside.unwrap_or_default()
            );
        }
        return format!("Screen {id}, state \"{state}\"");
    }
    if let Some((index, _)) = indexed(rest, "annotations") {
        return format!("Screen {id}: annotation {}", index + 1);
    }
    match node_text(rest) {
        Some(node) => format!("Screen {id}: {node}"),
        None if rest.is_empty() => format!("Screen {id}"),
        None => format!("Screen {id}: {rest}"),
    }
}

fn flow_text(rest: &str) -> String {
    if let Some((index, tail)) = indexed(rest, "links")
        && (tail.starts_with(".from") || tail.starts_with(".to"))
    {
        let side = if tail.starts_with(".from") {
            "starts"
        } else {
            "ends"
        };
        return format!("Flow link {} {side} at this node", index + 1);
    }
    if rest.is_empty() {
        "Flows".into()
    } else {
        format!("Flows: {rest}")
    }
}

pub fn describe(reference: &str) -> Reference {
    let whole = Reference {
        text: reference.into(),
        file: reference.into(),
    };
    let Some(end) = reference.trim().find(".json").map(|at| at + 5) else {
        return whole;
    };
    let (file, rest) = reference.trim().split_at(end);
    if file.contains(char::is_whitespace) {
        return whole;
    }
    let rest = rest.trim_start_matches(':').trim_start();
    let named = |folder: &str| file.strip_prefix(folder)?.strip_suffix(".json");
    let text = if let Some(id) = named("screens/") {
        screen_text(id, rest)
    } else if let Some(id) = named("components/") {
        component_text(id, rest)
    } else if file == "flows.json" {
        flow_text(rest)
    } else if file == "tokens.json" && rest.is_empty() {
        "Tokens".into()
    } else if file == "tokens.json" {
        format!("Token {rest}")
    } else {
        reference.into()
    };
    Reference {
        text,
        file: format!("{file} {rest}").trim_end().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_named_in_words() {
        for (reference, text) in [
            (
                "screens/home.json title.fill",
                "Screen home: node \"title\", fill",
            ),
            (
                "screens/home.json: states.error.overrides[1] title.style.fontSize",
                "Screen home, state \"error\": override 2, node \"title\", style fontSize",
            ),
            (
                "screens/home.json annotations[0]",
                "Screen home: annotation 1",
            ),
            (
                "components/card.json variantRules[2].set.fill",
                "Component card: variant rule 3",
            ),
            (
                "screens/home.json card.component",
                "Screen home: node \"card\" shows this component",
            ),
            ("flows.json links[3].to", "Flow link 4 ends at this node"),
            ("tokens.json color.text", "Token color.text"),
            ("somewhere", "somewhere"),
        ] {
            assert_eq!(describe(reference).text, text);
        }
    }

    #[test]
    fn a_thing_in_use_says_what_uses_it() {
        let used = notice(
            "token \"color.ink\" is still referenced",
            None,
            &["screens/home.json title.fill".into()],
        );
        assert_eq!(used.message, "The token \"color.ink\" is still used by:");
        assert_eq!(used.references[0].file, "screens/home.json title.fill");
        assert_eq!(notice("no", Some("try"), &[]).hint.as_deref(), Some("try"));
    }
}
