//! What `protodactyl import` was not sure about.

use super::reports::{Listed, date_text, finding_value, listed};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Container {
    pub node: String,
    #[serde(default)]
    pub confidence: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedId {
    pub id: String,
    #[serde(default)]
    pub native_type: String,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Unmatched {
    pub node: String,
    pub field: String,
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Inferred {
    pub path: String,
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub uses: usize,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Tokens {
    pub matched: usize,
    pub unmatched: Vec<Unmatched>,
    pub inferred: Vec<Inferred>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Candidate {
    pub signature: String,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Import {
    pub screen: String,
    #[serde(default)]
    pub source: String,
    pub adapter: Option<String>,
    pub created: Option<String>,
    pub containers: Vec<Container>,
    pub generated_ids: Vec<GeneratedId>,
    pub tokens: Tokens,
    pub candidates: Vec<Candidate>,
    #[serde(default)]
    pub notes: Vec<String>,
}

impl Import {
    /// Containers whose layout the import only guessed.
    pub fn unsure(&self) -> impl Iterator<Item = &Container> {
        self.containers.iter().filter(|one| one.confidence == "low")
    }

    pub fn origin(&self) -> String {
        let when = self.created.as_deref().map(date_text);
        let parts = [
            Some(self.screen.clone()),
            Some(self.source.clone()),
            self.adapter.clone(),
            when,
        ];
        let parts: Vec<String> = parts
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect();
        parts.join(" \u{b7} ")
    }
}

impl GeneratedId {
    pub fn origin(&self) -> String {
        match self.text.as_deref().filter(|text| !text.is_empty()) {
            Some(text) => format!("{} \"{text}\"", self.native_type).trim().into(),
            None => self.native_type.clone(),
        }
    }
}

impl Unmatched {
    pub fn text(&self) -> String {
        format!("{}: {}", self.field, finding_value(&self.value, None))
    }
}

/// Every import, newest first.
pub fn list(design: &Path) -> Vec<Listed<Import>> {
    listed(design, "imports", |dir, name| {
        let bytes = std::fs::read(dir.join("report.json"))
            .map_err(|error| format!("Cannot read import report \"{name}\": {error}"))?;
        serde_json::from_slice(&bytes)
            .map_err(|_| format!("Import report \"{name}\" has an unexpected format."))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_import_lists_what_to_look_at() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, body: &str| {
            let dir = folder.path().join(".protodactyl/imports").join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("report.json"), body).unwrap();
        };
        let body = json!({"screen": "home", "source": "web", "adapter": null, "created": "2026-01-01T10:00:00Z",
            "containers": [{"node": "a", "confidence": "low", "note": "guessed"}, {"node": "b", "confidence": "high", "note": null}],
            "generatedIds": [{"id": "text-1", "nativeType": "span", "text": "Hi", "bounds": null}],
            "tokens": {"matched": 2, "unmatched": [{"node": "a", "field": "fill", "value": "#fff"}], "inferred": []},
            "candidates": [], "notes": []});
        write("20260101T000000Z-home", &body.to_string());
        write("20260102T000000Z-home", "{}");
        let found = list(folder.path());
        assert_eq!(
            found[0].read,
            Err("Import report \"20260102T000000Z-home\" has an unexpected format.".into())
        );
        let import = found[1].read.as_ref().unwrap();
        assert_eq!(
            import.unsure().map(|one| &one.node).collect::<Vec<_>>(),
            ["a"]
        );
        assert_eq!(import.generated_ids[0].origin(), "span \"Hi\"");
        assert_eq!(import.tokens.unmatched[0].text(), "fill: #fff");
    }
}
