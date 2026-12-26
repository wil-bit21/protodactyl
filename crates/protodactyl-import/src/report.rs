use protodactyl_model::to_canonical_bytes;
use serde::Serialize;
use serde_json::Value;

use crate::styles::SHADOW_NOTE;
use crate::tokens::Collision;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContainerNote {
    pub node: String,
    pub layout: Value,
    pub confidence: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedId {
    pub id: String,
    pub native_type: String,
    pub text: Option<String>,
    pub bounds: Option<[f64; 4]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TagAlias {
    pub tag: String,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnmatchedUse {
    pub node: String,
    pub field: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InferredUse {
    pub path: String,
    pub value: Value,
    pub uses: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct TokenReport {
    pub matched: usize,
    pub unmatched: Vec<UnmatchedUse>,
    pub inferred: Vec<InferredUse>,
    pub collisions: Vec<Collision>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub signature: String,
    pub count: usize,
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MissingFont {
    pub family: Option<String>,
    pub nodes: Vec<String>,
    pub cut: Vec<String>,
}

fn counted(nodes: usize) -> String {
    format!("{nodes} text node{}", if nodes == 1 { "" } else { "s" })
}

pub fn font_note(fonts: &[MissingFont]) -> Option<String> {
    if fonts.is_empty() {
        return None;
    }
    let named: Vec<&str> = fonts.iter().filter_map(|f| f.family.as_deref()).collect();
    let group = |f: &MissingFont| {
        let name = f.family.as_deref().unwrap_or("no font family recorded");
        let count = counted(f.nodes.len());
        format!("{name} ({count}: {})", f.nodes.join(", "))
    };
    let groups: Vec<String> = fonts.iter().map(group).collect();
    let mut note = if named.is_empty() {
        "font not recorded: the capture has no font family for some text. ".to_string()
    } else {
        "font not available: the project does not have a font this text uses. ".to_string()
    };
    if !named.is_empty() && named.len() < fonts.len() {
        note.push_str("Some more text has no font family in the capture. ");
    }
    note.push_str(&format!(
        "It is laid out with a substitute font and may differ in size from the app, so compare may report size errors. Affected: {}. ",
        groups.join("; ")
    ));
    let cut: Vec<&str> = fonts
        .iter()
        .flat_map(|f| f.cut.iter().map(String::as_str))
        .collect();
    if !cut.is_empty() {
        note.push_str(&format!(
            "These labels do not fit and are cut short, which compare does not report: {}. ",
            cut.join(", ")
        ));
    }
    let mut cures = Vec::new();
    if let Some(first) = named.first() {
        cures.push(format!(
            "To fix: add each missing font to `fonts` in design/protodactyl.json, for example {{\"family\": \"{first}\", \"files\": [\"assets/fonts/<file>.ttf\"]}}, copy the font file there, then import again with --replace"
        ));
    }
    if named.len() < fonts.len() {
        cures.push("Declaring a font cannot fix text without a recorded family: set a font family on it in the app and capture again, or set the text style by hand on these nodes after the import".to_string());
    }
    note.push_str(&cures.join(". "));
    Some(note)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub screen: String,
    pub source: String,
    pub adapter: Option<String>,
    pub created: String,
    pub containers: Vec<ContainerNote>,
    pub generated_ids: Vec<GeneratedId>,
    pub tag_aliases: Vec<TagAlias>,
    pub tokens: TokenReport,
    pub sampled: Vec<String>,
    pub shadows: Vec<String>,
    pub candidates: Vec<Candidate>,
    pub assets: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing_fonts: Vec<MissingFont>,
    pub notes: Vec<String>,
}

pub fn cell(text: &str) -> String {
    let flat = text.replace(['\n', '\r'], " ");
    let mut out = String::new();
    for (i, c) in flat.chars().enumerate() {
        let special = matches!(c, '\\' | '|' | '`' | '<' | '>' | '[' | ']' | '*' | '_')
            || (i == 0 && matches!(c, '#' | '-' | '+'));
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn section(out: &mut String, title: &str) {
    out.push_str(&format!("\n## {title}\n\n"));
}

pub fn render_import_report(report: &ImportReport) -> (Vec<u8>, String) {
    let json = to_canonical_bytes(report);
    let mut md = format!("# Import report: {}\n\n", cell(&report.screen));
    md.push_str(&format!("- Source: {}\n", cell(&report.source)));
    if let Some(adapter) = &report.adapter {
        md.push_str(&format!("- Adapter: {}\n", cell(adapter)));
    }
    md.push_str(&format!("- Created: {}\n", cell(&report.created)));

    section(&mut md, "Low-confidence containers");
    let low: Vec<_> = report
        .containers
        .iter()
        .filter(|c| c.confidence == "low")
        .collect();
    if low.is_empty() {
        md.push_str("None.\n");
    }
    for c in low {
        md.push_str(&format!(
            "- {} (low confidence): {}\n",
            cell(&c.node),
            cell(c.note.as_deref().unwrap_or("no note"))
        ));
    }

    section(&mut md, "Generated ids");
    if report.generated_ids.is_empty() {
        md.push_str("None.\n");
    } else {
        md.push_str("| id | native type | text | bounds |\n| --- | --- | --- | --- |\n");
        for g in &report.generated_ids {
            let bounds = g.bounds.map_or(String::new(), |b| {
                format!("{}, {}, {}, {}", b[0], b[1], b[2], b[3])
            });
            md.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                cell(&g.id),
                cell(&g.native_type),
                cell(g.text.as_deref().unwrap_or("")),
                cell(&bounds)
            ));
        }
    }

    if !report.tag_aliases.is_empty() {
        section(&mut md, "Tag aliases");
        for a in &report.tag_aliases {
            md.push_str(&format!("- {} -> {}\n", cell(&a.tag), cell(&a.id)));
        }
    }

    section(&mut md, "Tokens");
    md.push_str(&format!("- Matched: {}\n", report.tokens.matched));
    md.push_str(&format!("- Unmatched: {}\n", report.tokens.unmatched.len()));
    for u in &report.tokens.unmatched {
        md.push_str(&format!(
            "  - {} {}: {}\n",
            cell(&u.node),
            cell(&u.field),
            cell(&u.value)
        ));
    }
    if !report.tokens.collisions.is_empty() {
        md.push_str(&format!(
            "- Collisions: {}\n",
            report.tokens.collisions.len()
        ));
        for k in &report.tokens.collisions {
            md.push_str(&format!(
                "  - {} became {}\n",
                cell(&k.wanted),
                cell(&k.assigned)
            ));
        }
    }
    md.push_str(&format!("- Inferred: {}\n", report.tokens.inferred.len()));
    for i in &report.tokens.inferred {
        md.push_str(&format!(
            "  - {} = {} ({} uses)\n",
            cell(&i.path),
            cell(&i.value.to_string()),
            i.uses
        ));
    }

    if !report.sampled.is_empty() {
        section(&mut md, "Sampled styles");
        for id in &report.sampled {
            md.push_str(&format!("- {}\n", cell(id)));
        }
    }

    if !report.shadows.is_empty() {
        section(&mut md, "Shadows");
        for id in &report.shadows {
            md.push_str(&format!("- {}: {SHADOW_NOTE}\n", cell(id)));
        }
    }

    section(&mut md, "Component candidates");
    if report.candidates.is_empty() {
        md.push_str("None.\n");
    }
    for c in &report.candidates {
        md.push_str(&format!(
            "- {} x{}: {}\n",
            cell(&c.signature),
            c.count,
            cell(&c.nodes.join(", "))
        ));
    }

    if !report.assets.is_empty() {
        section(&mut md, "Assets");
        for a in &report.assets {
            md.push_str(&format!("- {}\n", cell(a)));
        }
    }

    section(&mut md, "Notes");
    for n in &report.notes {
        md.push_str(&format!("- {}\n", cell(n)));
    }
    (json, md)
}
