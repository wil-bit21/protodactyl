use std::io;

use serde::de::DeserializeOwned;
use serde::{Serialize, Serializer};
use serde_json::Value;
use serde_json::ser::{Formatter, PrettyFormatter};

use crate::error::{ErrorCode, ProtodactylError, Result};

struct CanonicalFormatter(PrettyFormatter<'static>);

impl CanonicalFormatter {
    fn new() -> Self {
        CanonicalFormatter(PrettyFormatter::with_indent(b"  "))
    }
}

fn is_whole(v: f64) -> bool {
    v.is_finite() && v.fract() == 0.0 && v.abs() < 9_007_199_254_740_992.0
}

impl Formatter for CanonicalFormatter {
    fn write_f64<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        if is_whole(value) {
            self.0.write_i64(writer, value as i64)
        } else {
            self.0.write_f64(writer, value)
        }
    }

    fn write_f32<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        if is_whole(f64::from(value)) {
            self.0.write_i64(writer, value as i64)
        } else {
            self.0.write_f32(writer, value)
        }
    }

    fn begin_array<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_array(writer)
    }

    fn end_array<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_array(writer)
    }

    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.0.begin_array_value(writer, first)
    }

    fn end_array_value<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_array_value(writer)
    }

    fn begin_object<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_object(writer)
    }

    fn end_object<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_object(writer)
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.0.begin_object_key(writer, first)
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.begin_object_value(writer)
    }

    fn end_object_value<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.0.end_object_value(writer)
    }
}

/// Sorts the keys of every object. `serde_json` keeps them sorted by itself, unless another crate in
/// the build turns on its `preserve_order` feature, and a file must read the same from every build.
pub(crate) fn in_order(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut pairs: Vec<(String, Value)> = map.into_iter().collect();
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(
                pairs
                    .into_iter()
                    .map(|(key, value)| (key, in_order(value)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.into_iter().map(in_order).collect()),
        other => other,
    }
}

pub(crate) fn ser_in_order<T: Serialize, S: Serializer>(
    value: &T,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    let value = serde_json::to_value(value).map_err(serde::ser::Error::custom)?;
    in_order(value).serialize(serializer)
}

pub fn to_canonical_bytes<T: Serialize>(v: &T) -> Vec<u8> {
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, CanonicalFormatter::new());
    v.serialize(&mut ser)
        .expect("model types serialize to JSON");
    out.push(b'\n');
    out
}

pub fn from_json_bytes<T: DeserializeOwned>(bytes: &[u8], file: &str) -> Result<T> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let parsed: std::result::Result<T, serde_path_to_error::Error<serde_json::Error>> =
        serde_path_to_error::deserialize(&mut deserializer);
    let value = match parsed {
        Ok(value) => value,
        Err(error) => return Err(parse_failure(bytes, file, &error)),
    };
    deserializer
        .end()
        .map_err(|e| ProtodactylError::new(ErrorCode::ParseError, format!("{file}: {e}")))?;
    Ok(value)
}

fn parse_failure(
    bytes: &[u8],
    file: &str,
    error: &serde_path_to_error::Error<serde_json::Error>,
) -> ProtodactylError {
    let text = error.inner().to_string();
    let located = if error.inner().classify() == serde_json::error::Category::Data {
        locate(bytes, error.path())
    } else {
        None
    };
    let message = match &located {
        Some((Some(node), field)) if !field.is_empty() => {
            format!("{file}: node \"{node}\", field \"{field}\": {text}")
        }
        Some((Some(node), _)) => format!("{file}: node \"{node}\": {text}"),
        Some((None, field)) if !field.is_empty() => format!("{file}: field \"{field}\": {text}"),
        _ => format!("{file}: {text}"),
    };
    let error = ProtodactylError::new(ErrorCode::ParseError, message);
    if text.contains("unknown field `statusBar`") && text.contains("`children`") {
        return error.with_hint(
            "statusBar is a screen setting: put it at the top level of the screen file, next to \"root\", or on a state"
                .to_string(),
        );
    }
    match accepted_hint(&text, located.as_ref().map(|(_, field)| field.as_str())) {
        Some(hint) => error.with_hint(hint),
        None => error,
    }
}

fn locate(bytes: &[u8], path: &serde_path_to_error::Path) -> Option<(Option<String>, String)> {
    let mut current: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let mut node: Option<String> = None;
    let mut field: Vec<String> = Vec::new();
    for segment in path.iter() {
        let (next, label) = match segment {
            serde_path_to_error::Segment::Map { key } => (current.get(key).cloned(), key.clone()),
            serde_path_to_error::Segment::Seq { index } => {
                (current.get(*index).cloned(), format!("[{index}]"))
            }
            _ => continue,
        };
        field.push(label);
        current = next?;
        if let Some(id) = current.get("id").and_then(serde_json::Value::as_str) {
            node = Some(id.to_string());
            field.clear();
        }
    }
    let mut joined = String::new();
    for part in &field {
        if !joined.is_empty() && !part.starts_with('[') {
            joined.push('.');
        }
        joined.push_str(part);
    }
    Some((node, joined))
}

fn accepted_hint(text: &str, field: Option<&str>) -> Option<String> {
    if let Some(at) = text.find("expected ")
        && (text.contains("unknown variant") || text.contains("unknown field"))
    {
        let tail = &text[at + "expected ".len()..];
        let tail = tail.split([')', ';']).next().unwrap_or(tail);
        let names: Vec<&str> = tail
            .split('`')
            .enumerate()
            .filter(|(i, _)| i % 2 == 1)
            .map(|(_, name)| name)
            .collect();
        if !names.is_empty() {
            let what = if text.contains("unknown field") {
                "valid fields"
            } else {
                "accepted values"
            };
            return Some(format!("{what}: {}", names.join(", ")));
        }
    }
    if let Some(at) = text.find("missing field `") {
        let rest = &text[at + "missing field `".len()..];
        let name = rest.split('`').next().unwrap_or(rest);
        return Some(format!(
            "add the missing \"{name}\" field; run protodactyl schema node for every field"
        ));
    }
    if text.contains("invalid type:") && text.contains("expected f64")
        || text.contains("expected a number")
        || text.contains("expected f32")
    {
        let what = field.filter(|f| !f.is_empty()).unwrap_or("this field");
        return Some(format!("\"{what}\" must be a number, for example 120"));
    }
    None
}
