use std::str::FromStr;

use std::collections::BTreeMap;

use protodactyl_model::{ErrorCode, ProtodactylError, Target, TokenType, Tokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportTarget {
    Flutter,
    Compose,
    Rn,
    Web,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenHolder {
    Colors,
    Typography,
    Spacing,
    Radius,
    Dimens,
    Shadows,
}

pub(crate) struct TokenName {
    pub(crate) holder: TokenHolder,
    pub(crate) member: String,
    pub(crate) css_base: String,
}

impl From<Target> for ExportTarget {
    fn from(target: Target) -> Self {
        match target {
            Target::Flutter => Self::Flutter,
            Target::Compose => Self::Compose,
            Target::Rn => Self::Rn,
            Target::Web => Self::Web,
        }
    }
}

impl From<ExportTarget> for Target {
    fn from(target: ExportTarget) -> Self {
        match target {
            ExportTarget::Flutter => Self::Flutter,
            ExportTarget::Compose => Self::Compose,
            ExportTarget::Rn => Self::Rn,
            ExportTarget::Web => Self::Web,
        }
    }
}

impl FromStr for ExportTarget {
    type Err = ProtodactylError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "flutter" => Ok(Self::Flutter),
            "compose" => Ok(Self::Compose),
            "rn" => Ok(Self::Rn),
            "web" => Ok(Self::Web),
            _ => Err(ProtodactylError::new(
                ErrorCode::InvalidValue,
                format!("unknown export target {value:?}"),
            )),
        }
    }
}

pub fn export_name(target: ExportTarget, path: &str, kind: TokenType) -> String {
    export_name_with_modes(target, path, kind, &[])
}

pub fn export_name_with_modes(
    target: ExportTarget,
    path: &str,
    kind: TokenType,
    modes: &[String],
) -> String {
    let name = token_name(target, path, kind, modes);
    match target {
        ExportTarget::Flutter | ExportTarget::Compose => {
            format!("{}.{}", name.holder.kotlin_or_dart(), name.member)
        }
        ExportTarget::Rn => format!("{}.{}", name.holder.rn(), name.member),
        ExportTarget::Web => match name.holder {
            TokenHolder::Typography => format!(".{}", name.css_base),
            _ => format!("var(--{})", name.css_base),
        },
    }
}

pub(crate) fn token_name(
    target: ExportTarget,
    path: &str,
    kind: TokenType,
    modes: &[String],
) -> TokenName {
    let first = path.split('.').next().unwrap_or_default();
    let holder = match kind {
        TokenType::Color => TokenHolder::Colors,
        TokenType::Typography => TokenHolder::Typography,
        TokenType::Shadow => TokenHolder::Shadows,
        TokenType::Dimension | TokenType::Number if first == "space" => TokenHolder::Spacing,
        TokenType::Dimension | TokenType::Number if first == "radius" => TokenHolder::Radius,
        TokenType::Dimension
        | TokenType::Number
        | TokenType::FontFamily
        | TokenType::FontWeight
        | TokenType::Duration => TokenHolder::Dimens,
    };
    let drop_first = matches!(
        (kind, first),
        (TokenType::Color, "color")
            | (TokenType::Typography, "type")
            | (TokenType::Dimension | TokenType::Number, "space" | "radius")
    );
    let mut member = member_name(path, drop_first);
    if matches!(target, ExportTarget::Flutter | ExportTarget::Compose) {
        if is_reserved(&member) {
            member.push_str("Token");
        }
        if holder == TokenHolder::Colors {
            while clashes_with_color_holder(&member, modes) {
                member.push_str("Token");
            }
        }
    }
    let css_base = match holder {
        TokenHolder::Typography => {
            let path = path.strip_prefix("type.").unwrap_or(path);
            format!("type-{}", path.replace('.', "-"))
        }
        _ => path.replace('.', "-"),
    };
    TokenName {
        holder,
        member,
        css_base,
    }
}

impl TokenHolder {
    fn kotlin_or_dart(self) -> &'static str {
        match self {
            Self::Colors => "AppColors",
            Self::Typography => "AppTypography",
            Self::Spacing => "AppSpacing",
            Self::Radius => "AppRadius",
            Self::Dimens => "AppDimens",
            Self::Shadows => "AppShadows",
        }
    }

    fn rn(self) -> &'static str {
        match self {
            Self::Colors => "colors",
            Self::Typography => "typography",
            Self::Spacing => "spacing",
            Self::Radius => "radius",
            Self::Dimens => "dimens",
            Self::Shadows => "shadows",
        }
    }
}

fn member_name(path: &str, skip_first: bool) -> String {
    let mut segments = path.split('.');
    if skip_first {
        segments.next();
    }
    let Some(first) = segments.next() else {
        return identifier(path);
    };
    let mut member = camel_segment(first);
    for segment in segments {
        let segment = camel_segment(segment);
        let mut chars = segment.chars();
        if let Some(initial) = chars.next() {
            member.push(initial.to_ascii_uppercase());
            member.extend(chars);
        }
    }
    if member.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        member.insert(0, 'v');
    }
    member
}

pub(crate) fn identifier(value: &str) -> String {
    let mut parts = value
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty());
    let Some(first) = parts.next() else {
        return "value".to_string();
    };
    let mut result = first.to_ascii_lowercase();
    for part in parts {
        let lower = part.to_ascii_lowercase();
        let mut chars = lower.chars();
        if let Some(initial) = chars.next() {
            result.push(initial.to_ascii_uppercase());
            result.extend(chars);
        }
    }
    if result.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        result.insert(0, 'v');
    }
    if is_reserved(&result) {
        result.push_str("Token");
    }
    result
}

fn camel_segment(segment: &str) -> String {
    let mut parts = segment.split('-').filter(|part| !part.is_empty());
    let Some(first) = parts.next() else {
        return String::new();
    };
    let mut result = first.to_string();
    for part in parts {
        let mut chars = part.chars();
        if let Some(initial) = chars.next() {
            result.push(initial.to_ascii_uppercase());
            result.extend(chars);
        }
    }
    result
}

fn clashes_with_color_holder(member: &str, modes: &[String]) -> bool {
    const HOLDER_MEMBERS: &[&str] = &[
        "values",
        "copyWith",
        "lerp",
        "hashCode",
        "toString",
        "runtimeType",
        "noSuchMethod",
        "type",
    ];
    HOLDER_MEMBERS.contains(&member) || modes.iter().any(|mode| identifier(mode) == member)
}

fn is_reserved(value: &str) -> bool {
    const RESERVED: &[&str] = &[
        "abstract",
        "actual",
        "annotation",
        "as",
        "assert",
        "async",
        "await",
        "break",
        "by",
        "case",
        "catch",
        "class",
        "companion",
        "const",
        "constructor",
        "continue",
        "covariant",
        "crossinline",
        "data",
        "default",
        "deferred",
        "delegate",
        "do",
        "dynamic",
        "else",
        "enum",
        "export",
        "extends",
        "external",
        "factory",
        "false",
        "field",
        "file",
        "final",
        "finally",
        "for",
        "fun",
        "get",
        "if",
        "implements",
        "import",
        "in",
        "infix",
        "init",
        "inline",
        "inner",
        "interface",
        "is",
        "late",
        "lateinit",
        "library",
        "noinline",
        "native",
        "new",
        "null",
        "object",
        "of",
        "on",
        "open",
        "operator",
        "out",
        "override",
        "package",
        "part",
        "param",
        "private",
        "property",
        "protected",
        "public",
        "receiver",
        "reified",
        "required",
        "rethrow",
        "return",
        "sealed",
        "set",
        "setparam",
        "show",
        "static",
        "super",
        "suspend",
        "switch",
        "sync",
        "tailrec",
        "this",
        "throw",
        "true",
        "try",
        "typealias",
        "typeof",
        "typedef",
        "val",
        "var",
        "vararg",
        "void",
        "when",
        "while",
        "where",
        "with",
        "yield",
    ];
    RESERVED.contains(&value)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameCollision {
    pub target: ExportTarget,
    pub identifier: String,
    pub first: String,
    pub second: String,
    pub scope: String,
}

impl NameCollision {
    pub fn message(&self) -> String {
        format!(
            "tokens {:?} and {:?} both export as {:?} in {} for {}",
            self.first,
            self.second,
            self.identifier,
            self.scope,
            target_label(self.target)
        )
    }
}

pub fn target_label(target: ExportTarget) -> &'static str {
    match target {
        ExportTarget::Flutter => "flutter",
        ExportTarget::Compose => "compose",
        ExportTarget::Rn => "rn",
        ExportTarget::Web => "web",
    }
}

pub fn name_collisions(target: ExportTarget, tokens: &Tokens) -> Vec<NameCollision> {
    let mut seen: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut families: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut found = Vec::new();
    for (path, token) in tokens.entries() {
        let name = token_name(target, path, token.kind, &tokens.modes);
        let (scope, member_id) = if target == ExportTarget::Web {
            ("css variables".to_string(), name.css_base.clone())
        } else {
            let scope = if target == ExportTarget::Rn {
                name.holder.rn()
            } else {
                name.holder.kotlin_or_dart()
            };
            (scope.to_string(), name.member.clone())
        };
        match seen.get(&(scope.clone(), member_id.clone())) {
            Some(first) => found.push(NameCollision {
                target,
                identifier: member_id,
                first: first.clone(),
                second: path.clone(),
                scope,
            }),
            None => {
                seen.insert((scope, member_id), path.clone());
            }
        }
        if target == ExportTarget::Compose && token.kind == TokenType::Typography {
            let first_mode = tokens.modes.first().map(String::as_str);
            let family = tokens.resolve(path, first_mode).ok().and_then(|value| {
                value
                    .get("fontFamily")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            });
            if let Some(family) = family {
                let id = identifier(&family);
                match families.get(&id) {
                    Some((other, first)) if *other != family => found.push(NameCollision {
                        target,
                        identifier: id,
                        first: first.clone(),
                        second: path.clone(),
                        scope: "AppFonts".to_string(),
                    }),
                    Some(_) => {}
                    None => {
                        families.insert(id, (family, path.clone()));
                    }
                }
            }
        }
    }
    found
}
