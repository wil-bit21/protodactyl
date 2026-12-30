use serde_json::{Map, Value};

pub fn at<'a>(node: &'a Value, field: &str) -> Option<&'a Value> {
    field.split('.').try_fold(node, |value, part| match value {
        Value::Object(map) => map.get(part),
        Value::Array(items) => items.get(part.parse::<usize>().ok()?),
        _ => None,
    })
}

pub fn text_at<'a>(node: &'a Value, field: &str) -> Option<&'a str> {
    at(node, field)?.as_str()
}

pub fn number_at(node: &Value, field: &str) -> Option<f64> {
    at(node, field)?.as_f64()
}

pub fn present<'a>(node: &'a Value, field: &str) -> Option<&'a Value> {
    at(node, field).filter(|value| !value.is_null())
}

pub fn id_of(node: &Value) -> &str {
    text_at(node, "id").unwrap_or_default()
}

pub fn type_of(node: &Value) -> &str {
    text_at(node, "type").unwrap_or_default()
}

pub fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// A JSON number that stays an integer when it is one, the way the files are written.
pub fn num(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9e15 {
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| same(value, other)))
        }
        _ => a == b,
    }
}

pub fn find<'a>(root: &'a Value, id: &str) -> Option<&'a Value> {
    if id_of(root) == id && root.is_object() {
        return Some(root);
    }
    children(root).iter().find_map(|child| find(child, id))
}

pub fn find_mut<'a>(root: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    if text_at(root, "id") == Some(id) {
        return Some(root);
    }
    root.get_mut("children")?
        .as_array_mut()?
        .iter_mut()
        .find_map(|child| find_mut(child, id))
}

pub fn parent_of<'a>(root: &'a Value, id: &str) -> Option<&'a Value> {
    children(root).iter().find_map(|child| {
        if id_of(child) == id {
            Some(root)
        } else {
            parent_of(child, id)
        }
    })
}

pub fn walk<'a>(root: &'a Value, visit: &mut impl FnMut(&'a Value)) {
    visit(root);
    for child in children(root) {
        walk(child, visit);
    }
}

/// Text for a value field: strings as they are, everything else as JSON.
pub fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Number(number) => number
            .as_f64()
            .map(trim_number)
            .unwrap_or_else(|| number.to_string()),
        other => other.to_string(),
    }
}

pub fn trim_number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

/// The number or token reference a person typed.
pub fn parse_literal(text: &str) -> Value {
    let text = text.trim();
    match text.trim_end_matches("px").trim_end().parse::<f64>() {
        Ok(number) if number.is_finite() => num(number),
        _ => Value::from(text),
    }
}

/// `{color.ink}`, but not an object written as JSON.
pub fn is_token(value: &Value) -> bool {
    let named = |text: &str| text.strip_prefix('{')?.strip_suffix('}').map(str::to_owned);
    let name = value.as_str().and_then(named);
    name.is_some_and(|name| !name.is_empty() && !name.contains('"'))
}

pub fn object(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect::<Map<_, _>>(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_nested_values_and_list_items() {
        let node = json!({"layout": {"padding": [1, 2, 3, 4]}});
        assert_eq!(number_at(&node, "layout.padding.2"), Some(3.0));
        assert_eq!(at(&node, "layout.gap"), None);
    }

    #[test]
    fn typed_text_becomes_a_number_or_a_token() {
        assert_eq!(parse_literal(" 12px "), json!(12));
        assert_eq!(parse_literal("1.5"), json!(1.5));
        assert_eq!(parse_literal("{space.4}"), json!("{space.4}"));
        assert!(is_token(&parse_literal("{space.4}")));
    }

    #[test]
    fn numbers_compare_by_value() {
        assert!(same(&json!({"a": 1}), &json!({"a": 1.0})));
        assert!(!same(&json!([1]), &json!([1, 2])));
    }
}
