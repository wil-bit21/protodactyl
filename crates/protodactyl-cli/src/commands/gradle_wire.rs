use std::ops::Range;

pub(crate) const DEPENDENCY: &str =
    "testImplementation(\"dev.protodactyl:protodactyl-compose:0.1.0\")";
pub(crate) const MANIFEST: &str = "debugImplementation(\"androidx.compose.ui:ui-test-manifest\")";
pub(crate) const TEST_OPTIONS_LINE: &str =
    "android { testOptions { unitTests { isIncludeAndroidResources = true } } }";
pub(crate) const GROOVY_DEPENDENCY: &str =
    "testImplementation 'dev.protodactyl:protodactyl-compose:0.1.0'";
pub(crate) const GROOVY_MANIFEST: &str =
    "debugImplementation 'androidx.compose.ui:ui-test-manifest'";
pub(crate) const GROOVY_TEST_OPTIONS_LINE: &str =
    "android { testOptions { unitTests.includeAndroidResources = true } }";
pub(crate) const MAVEN_LOCAL_LINE: &str =
    "mavenLocal() inside dependencyResolutionManagement { repositories { } }";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Repo {
    IncludeBuild(String),
    MavenLocal,
}

impl Repo {
    pub(crate) fn line(&self) -> String {
        match self {
            Repo::IncludeBuild(path) => format!("includeBuild(\"{path}\")"),
            Repo::MavenLocal => MAVEN_LOCAL_LINE.to_string(),
        }
    }
}

struct Lines {
    items: Vec<String>,
    code: Vec<String>,
    depth: Vec<i32>,
    end_depth: Vec<i32>,
}

fn eol_of(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn strip_comments(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    let mut in_raw = false;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if in_raw {
            out.push(c);
            if c == '"' && next == Some('"') && chars.get(i + 2) == Some(&'"') {
                out.push_str("\"\"");
                in_raw = false;
                i += 2;
            }
        } else if in_string {
            out.push(c);
            if c == '\\' {
                if let Some(n) = next {
                    out.push(n);
                }
                i += 1;
            } else if c == '"' || c == '\n' {
                in_string = false;
            }
        } else if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                if chars[i] == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i += 2;
            out.push(' ');
            continue;
        } else if c == '"' && next == Some('"') && chars.get(i + 2) == Some(&'"') {
            out.push_str("\"\"\"");
            in_raw = true;
            i += 2;
        } else {
            if c == '"' {
                in_string = true;
            }
            out.push(c);
        }
        i += 1;
    }
    out
}

fn scan(text: &str) -> Lines {
    let code: Vec<String> = strip_comments(text)
        .split_inclusive('\n')
        .map(str::to_string)
        .collect();
    let items: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let mut depth = Vec::new();
    let mut end_depth = Vec::new();
    let mut level = 0i32;
    let mut in_block = false;
    let mut in_raw = false;
    for line in &items {
        depth.push(level);
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        let mut in_string = false;
        while i < chars.len() {
            let c = chars[i];
            let next = chars.get(i + 1).copied();
            if in_block {
                if c == '*' && next == Some('/') {
                    in_block = false;
                    i += 1;
                }
            } else if in_raw {
                if c == '"' && next == Some('"') && chars.get(i + 2) == Some(&'"') {
                    in_raw = false;
                    i += 2;
                }
            } else if in_string {
                if c == '\\' {
                    i += 1;
                } else if c == '"' {
                    in_string = false;
                }
            } else if c == '/' && next == Some('/') {
                break;
            } else if c == '/' && next == Some('*') {
                in_block = true;
                i += 1;
            } else if c == '"' && next == Some('"') && chars.get(i + 2) == Some(&'"') {
                in_raw = true;
                i += 2;
            } else if c == '"' {
                in_string = true;
            } else if c == '{' {
                level += 1;
            } else if c == '}' {
                level -= 1;
            }
            i += 1;
        }
        end_depth.push(level);
    }
    Lines {
        items,
        code,
        depth,
        end_depth,
    }
}

fn indent_of(line: &str) -> String {
    line.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

struct Block {
    header: usize,
    close: usize,
}

fn blocks(lines: &Lines, name: &str, depth: i32, within: Range<usize>) -> Option<Vec<Block>> {
    let header = format!("{name} {{");
    let mut found = Vec::new();
    for i in within {
        if lines.depth[i] != depth || lines.code[i].trim() != header {
            continue;
        }
        let close = (i + 1..lines.items.len()).find(|&j| lines.end_depth[j] <= depth)?;
        if lines.code[close].trim() != "}" || lines.end_depth[close] != depth {
            return None;
        }
        found.push(Block { header: i, close });
    }
    Some(found)
}

fn unique(lines: &Lines, name: &str, depth: i32, within: Range<usize>) -> Option<Block> {
    let mut found = blocks(lines, name, depth, within)?;
    if found.len() == 1 { found.pop() } else { None }
}

fn insert(lines: &mut Lines, block: &Block, add: &[&str], eol: &str, unit: &str) -> String {
    let header_indent = indent_of(&lines.items[block.header]);
    let inner = (block.header + 1..block.close)
        .map(|i| &lines.items[i])
        .find(|l| !l.trim().is_empty())
        .map(|l| indent_of(l))
        .filter(|i| i.len() > header_indent.len())
        .unwrap_or_else(|| format!("{header_indent}{unit}"));
    let mut out = Vec::new();
    for (i, line) in lines.items.iter().enumerate() {
        if i == block.close {
            for new in add {
                out.push(format!("{inner}{new}{eol}"));
            }
        }
        out.push(line.clone());
    }
    out.concat()
}

fn unit_of(lines: &Lines, block: &Block) -> String {
    let header_indent = indent_of(&lines.items[block.header]);
    (block.header + 1..block.close)
        .map(|i| &lines.items[i])
        .find(|l| !l.trim().is_empty())
        .map(|l| indent_of(l))
        .filter(|i| i.len() > header_indent.len())
        .map(|i| i[header_indent.len()..].to_string())
        .unwrap_or_else(|| "    ".to_string())
}

fn has_android_resources(text: &str) -> Option<bool> {
    let mut found = None;
    let code = strip_comments(text);
    for line in code.lines() {
        let line = line.trim();
        if line.contains("ncludeAndroidResources") {
            let value = line.rsplit('=').next().map(str::trim);
            match value {
                Some("true") => found = Some(true),
                _ => return Some(false),
            }
        }
    }
    found
}

pub(crate) fn wire_build(text: &str) -> Result<Option<String>, ()> {
    let eol = eol_of(text);
    let mut current = text.to_string();
    let mut changed = false;

    let code = strip_comments(&current);
    let has_dependency = code.contains("dev.protodactyl:protodactyl-compose");
    let has_manifest = code.contains("ui-test-manifest") || code.contains("ui.test.manifest");
    let mut add: Vec<&str> = Vec::new();
    if !has_dependency {
        add.push(DEPENDENCY);
    }
    if !has_manifest {
        add.push(MANIFEST);
    }
    if !add.is_empty() {
        let mut lines = scan(&current);
        let count = lines.items.len();
        let block = unique(&lines, "dependencies", 0, 0..count).ok_or(())?;
        let unit = unit_of(&lines, &block);
        current = insert(&mut lines, &block, &add, eol, &unit);
        changed = true;
    }

    match has_android_resources(&current) {
        Some(true) => {}
        Some(false) => return Err(()),
        None => {
            if strip_comments(&current).contains("testOptions") {
                return Err(());
            }
            let mut lines = scan(&current);
            let count = lines.items.len();
            let block = unique(&lines, "android", 0, 0..count).ok_or(())?;
            let unit = unit_of(&lines, &block);
            let nested = [
                "testOptions {".to_string(),
                format!("{unit}unitTests {{"),
                format!("{unit}{unit}isIncludeAndroidResources = true"),
                format!("{unit}}}"),
                "}".to_string(),
            ];
            let refs: Vec<&str> = nested.iter().map(String::as_str).collect();
            current = insert(&mut lines, &block, &refs, eol, &unit);
            changed = true;
        }
    }
    Ok(changed.then_some(current))
}

pub(crate) fn wire_settings(text: &str, repo: &Repo) -> Result<Option<String>, ()> {
    let eol = eol_of(text);
    match repo {
        Repo::IncludeBuild(path) => {
            let code = strip_comments(text);
            let present = code.lines().any(|line| {
                line.contains("includeBuild(")
                    && (line.contains(path.as_str())
                        || line.contains("protodactyl-compose")
                        || line.contains("adapters/compose"))
            });
            if present {
                return Ok(None);
            }
            let mut out = text.to_string();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(eol);
            }
            out.push_str(&format!("includeBuild(\"{path}\"){eol}"));
            Ok(Some(out))
        }
        Repo::MavenLocal => {
            let mut lines = scan(text);
            let count = lines.items.len();
            let outer = unique(&lines, "dependencyResolutionManagement", 0, 0..count).ok_or(())?;
            let inner =
                unique(&lines, "repositories", 1, outer.header + 1..outer.close).ok_or(())?;
            if (inner.header + 1..inner.close).any(|i| lines.code[i].trim() == "mavenLocal()") {
                return Ok(None);
            }
            let unit = unit_of(&lines, &inner);
            Ok(Some(insert(
                &mut lines,
                &inner,
                &["mavenLocal()"],
                eol,
                &unit,
            )))
        }
    }
}
