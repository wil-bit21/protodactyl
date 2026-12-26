use std::collections::{BTreeMap, BTreeSet};

use protodactyl_compare::ciede2000;
use protodactyl_model::{
    Color, ColorValue, Dim, ErrorCode, Padding, ProtodactylError, TextStyleValue, Token, TokenRef,
    TokenType, TokenValue, Tokens, Tolerances, Typography,
};
use serde_json::{Value, json};

use crate::analyse::{Analysis, node_at};
use crate::clean::CleanNode;

const NUMBER_TOLERANCE: f64 = 0.5;
const EPS: f64 = 1e-9;
const LARGE_SURFACE: f64 = 0.25;
const PILL: f64 = 999.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenMode {
    Match,
    Infer,
    None,
}

pub fn default_token_mode(tokens: &Tokens) -> TokenMode {
    if tokens.entries().is_empty() {
        TokenMode::Infer
    } else {
        TokenMode::Match
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Fill,
    TextColor,
    StrokeColor,
    Radius,
    Gap,
    Padding,
    Typography,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UseEntry {
    pub node: Vec<usize>,
    pub slot: Slot,
    pub value: String,
    pub token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TokenUse {
    pub matched: Vec<UseEntry>,
    pub unmatched: Vec<UseEntry>,
}

impl TokenUse {
    fn record(&mut self, node: &[usize], slot: Slot, value: String, token: Option<String>) {
        let entry = UseEntry {
            node: node.to_vec(),
            slot,
            value,
            token,
        };
        if entry.token.is_some() {
            self.matched.push(entry);
        } else {
            self.unmatched.push(entry);
        }
    }
}

fn token_ref(path: &str) -> Option<TokenRef> {
    TokenRef::parse(&format!("{{{path}}}")).ok()
}

fn num_text(v: f64) -> String {
    format!("{v}")
}

struct Catalog {
    colors: Vec<(String, Color)>,
    space: Vec<(String, f64)>,
    radius: Vec<(String, f64)>,
    typography: Vec<(String, Typography)>,
}

fn group_of(all: &[(String, f64)], prefixes: &[&str]) -> Vec<(String, f64)> {
    let grouped: Vec<(String, f64)> = all
        .iter()
        .filter(|(p, _)| prefixes.contains(&p.split('.').next().unwrap_or("")))
        .cloned()
        .collect();
    grouped
}

fn catalog(tokens: &Tokens, mode: &str) -> Catalog {
    let mut colors = Vec::new();
    let mut numbers = Vec::new();
    let mut typography = Vec::new();
    for (path, token) in tokens.entries() {
        let Ok(value) = tokens.resolve(path, Some(mode)) else {
            continue;
        };
        match token.kind {
            TokenType::Color => {
                if let Some(c) = value.as_str().and_then(|s| Color::parse_hex(s).ok()) {
                    colors.push((path.clone(), c));
                }
            }
            TokenType::Dimension | TokenType::Number => {
                if let Some(n) = value.as_f64() {
                    numbers.push((path.clone(), n));
                }
            }
            TokenType::Typography => {
                if let Ok(t) = serde_json::from_value::<Typography>(value) {
                    typography.push((path.clone(), t));
                }
            }
            _ => {}
        }
    }
    Catalog {
        space: group_of(&numbers, &["space", "spacing", "gap", "size"]),
        radius: group_of(&numbers, &["radius", "radii", "corner", "rounded"]),
        colors,
        typography,
    }
}

fn closest<T>(items: &[(String, T)], distance: impl Fn(&T) -> Option<f64>) -> Option<String> {
    let mut best: Option<(&str, f64)> = None;
    for (path, item) in items {
        if let Some(d) = distance(item)
            && best.is_none_or(|(_, b)| d < b - EPS)
        {
            best = Some((path, d));
        }
    }
    best.map(|(p, _)| p.to_string())
}

fn color_distance(a: Color, b: Color, tol: f64) -> Option<f64> {
    if a.a != b.a {
        return None;
    }
    let d = ciede2000(a, b);
    (d <= tol + EPS).then_some(d)
}

fn family_of(raw: &str) -> String {
    raw.split(',')
        .next()
        .unwrap_or(raw)
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim()
        .to_lowercase()
}

fn typo_distance(actual: &Typography, token: &Typography, tol: f64) -> Option<f64> {
    let fam = |t: &Typography| t.font_family.as_deref().map(family_of);
    if fam(actual) != fam(token) {
        return None;
    }
    if actual.font_weight.unwrap_or(400) != token.font_weight.unwrap_or(400) {
        return None;
    }
    let (a, b) = (actual.font_size?, token.font_size?);
    let size = (a - b).abs();
    if size > tol + EPS {
        return None;
    }
    let line = match (actual.line_height, token.line_height) {
        (Some(x), Some(y)) => {
            let d = (x - y).abs();
            if d > tol + EPS {
                return None;
            }
            d
        }
        _ => 0.0,
    };
    Some(size + line)
}

fn role_rank(path: &str, kind: Slot) -> u8 {
    let path = path.to_lowercase();
    let role = path.rsplit('.').find_map(|name| {
        let starts = |names: &[&str]| names.iter().any(|p| name.starts_with(p));
        if starts(&["surface", "background", "bg", "page", "canvas"]) {
            Some(true)
        } else if starts(&["on-", "on_", "text", "foreground", "fg"]) {
            Some(false)
        } else {
            None
        }
    });
    let surface = role == Some(true);
    let on = role == Some(false);
    match kind {
        Slot::Fill if surface => 0,
        Slot::Fill if on => 2,
        Slot::TextColor if on => 0,
        Slot::TextColor if surface => 2,
        _ => 1,
    }
}

fn closest_color(cat: &Catalog, c: Color, tol: f64, kind: Slot) -> Option<(String, f64)> {
    let mut best: Option<(&str, f64, u8)> = None;
    for (path, token) in &cat.colors {
        let Some(d) = color_distance(c, *token, tol) else {
            continue;
        };
        let rank = role_rank(path, kind);
        let better = match best {
            None => true,
            Some((_, bd, br)) => d < bd - EPS || ((d - bd).abs() <= EPS && rank < br),
        };
        if better {
            best = Some((path, d, rank));
        }
    }
    best.map(|(p, d, _)| (p.to_string(), d))
}

fn nearest_fill_ancestor(
    styles: &BTreeMap<Vec<usize>, crate::styles::NodeStyle>,
    path: &[usize],
) -> Option<Vec<usize>> {
    (0..path.len()).rev().find_map(|n| {
        let p = &path[..n];
        matches!(
            styles.get(p).and_then(|s| s.fill.as_ref()),
            Some(ColorValue::Hex(_))
        )
        .then(|| p.to_vec())
    })
}

fn unbound_fills(
    styles: &BTreeMap<Vec<usize>, crate::styles::NodeStyle>,
    cat: &Catalog,
    tol: f64,
) -> BTreeSet<Vec<usize>> {
    let mut bound: BTreeMap<Vec<usize>, (Color, String, f64)> = BTreeMap::new();
    for (path, style) in styles {
        if let Some(ColorValue::Hex(c)) = &style.fill
            && let Some((token, d)) = closest_color(cat, *c, tol, Slot::Fill)
        {
            bound.insert(path.clone(), (*c, token, d));
        }
    }
    let mut out = BTreeSet::new();
    for (path, (c, token, d)) in &bound {
        let Some(parent) = nearest_fill_ancestor(styles, path) else {
            continue;
        };
        let Some((pc, ptoken, pd)) = bound.get(&parent) else {
            continue;
        };
        if pc != c && ptoken == token {
            if *d >= *pd - EPS {
                out.insert(path.clone());
            } else {
                out.insert(parent);
            }
        }
    }
    out
}

fn match_color(
    slot: &mut Option<ColorValue>,
    kind: Slot,
    node: &[usize],
    cat: &Catalog,
    tol: f64,
    out: &mut TokenUse,
    skip: bool,
) {
    let Some(ColorValue::Hex(c)) = slot.clone() else {
        return;
    };
    if skip {
        out.record(node, kind, c.to_hex(), None);
        return;
    }
    let found = closest_color(cat, c, tol, kind).map(|(p, _)| p);
    match found.as_deref().and_then(token_ref) {
        Some(r) => {
            out.record(node, kind, c.to_hex(), Some(r.path().to_string()));
            *slot = Some(ColorValue::Token(r));
        }
        None => out.record(node, kind, c.to_hex(), None),
    }
}

fn match_dim(
    dim: &mut Dim,
    kind: Slot,
    node: &[usize],
    nums: &[(String, f64)],
    out: &mut TokenUse,
) {
    let Dim::Px(v) = *dim else {
        return;
    };
    if v <= 0.0 || (kind == Slot::Radius && v >= PILL) {
        return;
    }
    let found = closest(nums, |n| {
        let d = (n - v).abs();
        (d <= NUMBER_TOLERANCE + EPS).then_some(d)
    });
    match found.as_deref().and_then(token_ref) {
        Some(r) => {
            out.record(node, kind, num_text(v), Some(r.path().to_string()));
            *dim = Dim::Token(r);
        }
        None => out.record(node, kind, num_text(v), None),
    }
}

pub fn match_tokens(
    analysis: &mut Analysis,
    tokens: &Tokens,
    mode: &str,
    tol: &Tolerances,
) -> TokenUse {
    let cat = catalog(tokens, mode);
    let mut out = TokenUse::default();
    let unbound = unbound_fills(&analysis.styles, &cat, tol.color_delta_e);
    for (path, style) in analysis.styles.iter_mut() {
        match_color(
            &mut style.fill,
            Slot::Fill,
            path,
            &cat,
            tol.color_delta_e,
            &mut out,
            unbound.contains(path),
        );
        match_color(
            &mut style.text_color,
            Slot::TextColor,
            path,
            &cat,
            tol.color_delta_e,
            &mut out,
            false,
        );
        if let Some(stroke) = style.stroke.as_mut() {
            let mut color = Some(stroke.color.clone());
            match_color(
                &mut color,
                Slot::StrokeColor,
                path,
                &cat,
                tol.color_delta_e,
                &mut out,
                false,
            );
            if let Some(c) = color {
                stroke.color = c;
            }
        }
        if let Some(radius) = style.radius.as_mut() {
            match_dim(radius, Slot::Radius, path, &cat.radius, &mut out);
        }
        if let Some(TextStyleValue::Inline(t)) = style.typography.clone() {
            let found = closest(&cat.typography, |c| typo_distance(&t, c, tol.font_size));
            let label = describe_typography(&t);
            match found.as_deref().and_then(token_ref) {
                Some(r) => {
                    out.record(path, Slot::Typography, label, Some(r.path().to_string()));
                    style.typography = Some(TextStyleValue::Token(r));
                }
                None => out.record(path, Slot::Typography, label, None),
            }
        }
    }
    for container in analysis.containers.iter_mut() {
        let path = container.path.clone();
        if let Some(gap) = container.layout.gap.as_mut() {
            if let (true, Dim::Px(v)) = (analysis.fit.gaps.contains_key(&path), &*gap) {
                out.record(&path, Slot::Gap, num_text(*v), None);
            } else {
                match_dim(gap, Slot::Gap, &path, &cat.space, &mut out);
            }
        }
        match container.layout.padding.as_mut() {
            Some(Padding::All(d)) => match_dim(d, Slot::Padding, &path, &cat.space, &mut out),
            Some(Padding::Sides(sides)) => {
                for d in sides.iter_mut() {
                    match_dim(d, Slot::Padding, &path, &cat.space, &mut out);
                }
            }
            None => {}
        }
    }
    out
}

fn describe_typography(t: &Typography) -> String {
    format!(
        "{} {} {} {}",
        t.font_family.clone().unwrap_or_default(),
        t.font_size.map(num_text).unwrap_or_default(),
        t.font_weight.map(|w| w.to_string()).unwrap_or_default(),
        t.line_height.map(num_text).unwrap_or_default()
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Color,
    Space,
    Radius,
    Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ctx {
    Surface,
    Text,
    Primary,
    OnPrimary,
    Label,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InferredToken {
    pub path: String,
    pub kind: TokenType,
    pub value: Value,
    pub sources: Vec<String>,
    pub uses: usize,
    pub group: Group,
    pub ctx: Option<Ctx>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Collision {
    pub wanted: String,
    pub assigned: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct InferredTokens {
    pub tokens: Vec<InferredToken>,
    pub collisions: Vec<Collision>,
}

fn avoid_existing(inferred: &mut InferredTokens, existing: &Tokens) {
    let nested = |outer: &str, inner: &str| {
        inner.len() > outer.len()
            && inner.starts_with(outer)
            && inner.as_bytes()[outer.len()] == b'.'
    };
    let mut taken: BTreeSet<String> = existing.entries().keys().cloned().collect();
    let clash = |taken: &BTreeSet<String>, p: &str| {
        taken.iter().any(|t| t == p || nested(t, p) || nested(p, t))
    };
    for token in &mut inferred.tokens {
        let wanted = token.path.clone();
        let mut n = 2;
        let mut candidate = wanted.clone();
        while clash(&taken, &candidate) {
            candidate = format!("{wanted}-{n}");
            n += 1;
        }
        if candidate != wanted {
            inferred.collisions.push(Collision {
                wanted,
                assigned: candidate.clone(),
            });
            token.path = candidate.clone();
        }
        taken.insert(candidate);
    }
}

impl InferredTokens {
    pub fn write_into(&self, tokens: &mut Tokens) -> protodactyl_model::Result<()> {
        if let Some(t) = self.tokens.iter().find(|t| tokens.get(&t.path).is_some()) {
            return Err(ProtodactylError::new(
                ErrorCode::DuplicateId,
                format!("token {:?} already exists", t.path),
            )
            .with_hint("infer tokens against the project's existing tokens"));
        }
        let mut staged = tokens.clone();
        for t in &self.tokens {
            staged.set(
                &t.path,
                Token {
                    kind: t.kind,
                    value: TokenValue::Single(t.value.clone()),
                },
            )?;
        }
        *tokens = staged;
        Ok(())
    }
}

type Rgba = [u8; 4];
type TypoKey = (String, Option<i64>, Option<u16>, Option<i64>);

fn rgba(c: Color) -> Rgba {
    [c.r, c.g, c.b, c.a]
}

fn color_of(k: Rgba) -> Color {
    Color {
        r: k[0],
        g: k[1],
        b: k[2],
        a: k[3],
    }
}

fn milli(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

fn typo_key(t: &Typography) -> TypoKey {
    (
        t.font_family.clone().unwrap_or_default(),
        t.font_size.map(milli),
        t.font_weight,
        t.line_height.map(milli),
    )
}

fn typo_text(k: &TypoKey) -> String {
    format!("{}|{:?}|{:?}|{:?}", k.0, k.1, k.2, k.3)
}

fn number_json(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 9e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

#[derive(Default)]
struct Pool {
    colors: BTreeMap<Rgba, usize>,
    surface: BTreeMap<Rgba, usize>,
    text: BTreeMap<Rgba, usize>,
    text_any: BTreeMap<Rgba, usize>,
    primary_button: BTreeMap<Rgba, usize>,
    primary_fallback: BTreeMap<Rgba, usize>,
    on_button: BTreeMap<Rgba, usize>,
    on_fallback: BTreeMap<Rgba, usize>,
    space: BTreeMap<i64, usize>,
    radius: BTreeMap<i64, usize>,
    typos: BTreeMap<TypoKey, (usize, usize)>,
    adjacent: BTreeSet<(Rgba, Rgba)>,
}

fn bump<K: Ord>(map: &mut BTreeMap<K, usize>, key: K) {
    *map.entry(key).or_insert(0) += 1;
}

fn is_large(node: &CleanNode, viewport: [f64; 2]) -> bool {
    if node.path.is_empty() {
        return true;
    }
    let area = viewport[0] * viewport[1];
    node.element
        .bounds
        .is_some_and(|b| area > 0.0 && b[2] * b[3] >= LARGE_SURFACE * area)
}

#[derive(Clone, Copy, Default)]
struct Supplier {
    button: bool,
    fallback: bool,
}

fn observe_node(
    node: &CleanNode,
    a: &Analysis,
    pool: &mut Pool,
    mut supplier: Supplier,
    mut backdrop: Option<Rgba>,
) {
    if let Some(style) = a.styles.get(&node.path) {
        if let Some(ColorValue::Hex(c)) = &style.fill {
            let key = rgba(*c);
            if let Some(behind) = backdrop
                && behind != key
            {
                pool.adjacent.insert((behind, key));
                pool.adjacent.insert((key, behind));
            }
            backdrop = Some(key);
        }
        if style.fill.is_some() {
            supplier.button |= style.button;
            supplier.fallback |= style.fallback_primary;
        }
        if let Some(ColorValue::Hex(c)) = &style.fill {
            bump(&mut pool.colors, rgba(*c));
            if is_large(node, a.viewport) {
                bump(&mut pool.surface, rgba(*c));
            }
            if style.button {
                bump(&mut pool.primary_button, rgba(*c));
            }
            if style.fallback_primary {
                bump(&mut pool.primary_fallback, rgba(*c));
            }
        }
        if let Some(ColorValue::Hex(c)) = &style.text_color {
            bump(&mut pool.colors, rgba(*c));
            bump(&mut pool.text_any, rgba(*c));
            if style.in_interactive {
                if supplier.button {
                    bump(&mut pool.on_button, rgba(*c));
                }
                if supplier.fallback {
                    bump(&mut pool.on_fallback, rgba(*c));
                }
            } else {
                bump(&mut pool.text, rgba(*c));
            }
        }
        if let Some(stroke) = &style.stroke
            && let ColorValue::Hex(c) = &stroke.color
        {
            bump(&mut pool.colors, rgba(*c));
        }
        if let Some(Dim::Px(v)) = style.radius
            && v > 0.0
            && v < PILL
        {
            bump(&mut pool.radius, milli(v));
        }
        if let Some(TextStyleValue::Inline(t)) = &style.typography {
            let entry = pool.typos.entry(typo_key(t)).or_insert((0, 0));
            entry.0 += 1;
            if style.in_interactive {
                entry.1 += 1;
            }
        }
    }
    for child in &node.children {
        observe_node(child, a, pool, supplier, backdrop);
    }
}

fn observe(a: &Analysis, pool: &mut Pool) {
    observe_node(&a.tree.root, a, pool, Supplier::default(), None);
    let mut add = |d: &Dim| {
        if let Dim::Px(v) = d
            && *v > 0.0
        {
            bump(&mut pool.space, milli(*v));
        }
    };
    for c in &a.containers {
        if let Some([was, _]) = a.fit.gaps.get(&c.path) {
            add(&Dim::Px(*was));
        } else if let Some(g) = &c.layout.gap {
            add(g);
        }
        match &c.layout.padding {
            Some(Padding::All(d)) => add(d),
            Some(Padding::Sides(s)) => s.iter().for_each(&mut add),
            None => {}
        }
    }
}

struct ColorCluster {
    members: Vec<Rgba>,
    count: usize,
}

fn cluster_colors(
    counts: &BTreeMap<Rgba, usize>,
    tol: f64,
    adjacent: &BTreeSet<(Rgba, Rgba)>,
) -> Vec<ColorCluster> {
    let mut order: Vec<(Rgba, usize)> = counts.iter().map(|(k, v)| (*k, *v)).collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut clusters: Vec<ColorCluster> = Vec::new();
    for (key, count) in order {
        let color = color_of(key);
        let home = clusters.iter_mut().find(|c| {
            color_distance(color_of(c.members[0]), color, tol).is_some()
                && !c.members.iter().any(|m| adjacent.contains(&(*m, key)))
        });
        match home {
            Some(c) => {
                c.members.push(key);
                c.count += count;
            }
            None => clusters.push(ColorCluster {
                members: vec![key],
                count,
            }),
        }
    }
    clusters
}

fn weight(cluster: &ColorCluster, map: &BTreeMap<Rgba, usize>) -> usize {
    cluster
        .members
        .iter()
        .map(|m| map.get(m).copied().unwrap_or(0))
        .sum()
}

fn pick_role(
    clusters: &[ColorCluster],
    map: &BTreeMap<Rgba, usize>,
    exclude: Option<usize>,
) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;
    for (i, c) in clusters.iter().enumerate() {
        if Some(i) == exclude {
            continue;
        }
        let w = weight(c, map);
        if w > 0 && best.is_none_or(|(_, bw)| w > bw) {
            best = Some((i, w));
        }
    }
    best.map(|(i, _)| i)
}

fn color_token(path: String, cluster: &ColorCluster, ctx: Option<Ctx>) -> InferredToken {
    InferredToken {
        path,
        kind: TokenType::Color,
        value: json!(color_of(cluster.members[0]).to_hex()),
        sources: cluster
            .members
            .iter()
            .map(|m| color_of(*m).to_hex())
            .collect(),
        uses: cluster.count,
        group: Group::Color,
        ctx,
    }
}

fn color_tokens(pool: &Pool, tol: f64) -> Vec<InferredToken> {
    let clusters = cluster_colors(&pool.colors, tol, &pool.adjacent);
    let text_map = if pool.text.is_empty() {
        &pool.text_any
    } else {
        &pool.text
    };
    let surface = pick_role(&clusters, &pool.surface, None);
    let text = pick_role(&clusters, text_map, None);
    let muted = pick_role(&clusters, text_map, text);
    let (primary_map, on_map) = if pool.primary_button.is_empty() {
        (&pool.primary_fallback, &pool.on_fallback)
    } else {
        (&pool.primary_button, &pool.on_button)
    };
    let primary = pick_role(&clusters, primary_map, None);
    let on_primary = primary.and_then(|_| pick_role(&clusters, on_map, None));
    let roles = [
        ("color.surface", surface, Ctx::Surface),
        ("color.text", text, Ctx::Text),
        ("color.text-muted", muted, Ctx::Text),
        ("color.primary", primary, Ctx::Primary),
        ("color.on-primary", on_primary, Ctx::OnPrimary),
    ];
    let mut out = Vec::new();
    let mut claimed = BTreeSet::new();
    for (name, cluster, ctx) in roles {
        if let Some(i) = cluster {
            claimed.insert(i);
            out.push(color_token(name.to_string(), &clusters[i], Some(ctx)));
        }
    }
    let mut rest: Vec<usize> = (0..clusters.len())
        .filter(|i| !claimed.contains(i))
        .collect();
    rest.sort_by(|a, b| clusters[*b].count.cmp(&clusters[*a].count).then(a.cmp(b)));
    for (n, i) in rest.into_iter().enumerate() {
        out.push(color_token(format!("color.c{}", n + 1), &clusters[i], None));
    }
    out
}

fn number_tokens(
    counts: &BTreeMap<i64, usize>,
    prefix: &str,
    letter: &str,
    group: Group,
) -> Vec<InferredToken> {
    let mut clusters: Vec<Vec<(i64, usize)>> = Vec::new();
    for (k, c) in counts {
        match clusters.last_mut() {
            Some(last) if k - last[0].0 <= 500 => last.push((*k, *c)),
            _ => clusters.push(vec![(*k, *c)]),
        }
    }
    clusters
        .into_iter()
        .enumerate()
        .map(|(i, members)| {
            let mut value = members[0];
            for m in &members {
                if m.1 > value.1 {
                    value = *m;
                }
            }
            InferredToken {
                path: format!("{prefix}.{letter}{}", i + 1),
                kind: TokenType::Dimension,
                value: number_json(value.0 as f64 / 1000.0),
                sources: members
                    .iter()
                    .map(|m| num_text(m.0 as f64 / 1000.0))
                    .collect(),
                uses: members.iter().map(|m| m.1).sum(),
                group,
                ctx: None,
            }
        })
        .collect()
}

fn typo_token(path: String, key: &TypoKey, uses: usize, ctx: Option<Ctx>) -> InferredToken {
    let mut map = serde_json::Map::new();
    if !key.0.is_empty() {
        map.insert("fontFamily".to_string(), json!(key.0));
    }
    if let Some(v) = key.1 {
        map.insert("fontSize".to_string(), number_json(v as f64 / 1000.0));
    }
    if let Some(v) = key.2 {
        map.insert("fontWeight".to_string(), json!(v));
    }
    if let Some(v) = key.3 {
        map.insert("lineHeight".to_string(), number_json(v as f64 / 1000.0));
    }
    InferredToken {
        path,
        kind: TokenType::Typography,
        value: Value::Object(map),
        sources: vec![typo_text(key)],
        uses,
        group: Group::Type,
        ctx,
    }
}

fn typography_tokens(pool: &Pool) -> Vec<InferredToken> {
    let mut combos: Vec<(&TypoKey, usize, usize)> =
        pool.typos.iter().map(|(k, (n, i))| (k, *n, *i)).collect();
    combos.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let mut out = Vec::new();
    let Some(body) = combos.first().copied() else {
        return out;
    };
    let mut named: BTreeSet<&TypoKey> = BTreeSet::new();
    named.insert(body.0);
    out.push(typo_token("type.body".to_string(), body.0, body.1, None));
    let size_of = |k: &TypoKey| k.1.unwrap_or(0);
    let mut headline: Option<(&TypoKey, usize)> = None;
    for (k, n, _) in &combos {
        if *k != body.0 && headline.is_none_or(|(h, _)| size_of(k) > size_of(h)) {
            headline = Some((k, *n));
        }
    }
    if let Some((k, n)) = headline
        && size_of(k) > size_of(body.0)
    {
        named.insert(k);
        out.push(typo_token("type.headline".to_string(), k, n, None));
    }
    let mut label: Option<(&TypoKey, usize, usize)> = None;
    for (k, n, i) in &combos {
        if *i > 0 && label.is_none_or(|(_, _, bi)| *i > bi) {
            label = Some((k, *n, *i));
        }
    }
    if let Some((k, n, _)) = label
        && !named.contains(k)
    {
        named.insert(k);
        out.push(typo_token("type.label".to_string(), k, n, Some(Ctx::Label)));
    }
    let mut count = 0;
    for (k, n, _) in &combos {
        if !named.contains(*k) {
            count += 1;
            out.push(typo_token(format!("type.t{count}"), k, *n, None));
        }
    }
    out
}

pub fn infer_tokens(analyses: &[&Analysis], existing: &Tokens, tol: &Tolerances) -> InferredTokens {
    let mut pool = Pool::default();
    for a in analyses {
        observe(a, &mut pool);
    }
    let mut tokens = color_tokens(&pool, tol.color_delta_e);
    tokens.extend(number_tokens(&pool.space, "space", "s", Group::Space));
    tokens.extend(number_tokens(&pool.radius, "radius", "r", Group::Radius));
    tokens.extend(typography_tokens(&pool));
    let mut inferred = InferredTokens {
        tokens,
        collisions: Vec::new(),
    };
    avoid_existing(&mut inferred, existing);
    inferred
}

fn lookup(
    inferred: &InferredTokens,
    group: Group,
    source: &str,
    ctx: Option<Ctx>,
) -> Option<TokenRef> {
    let mut first: Option<&InferredToken> = None;
    for t in &inferred.tokens {
        if t.group != group || !t.sources.iter().any(|s| s == source) {
            continue;
        }
        if ctx.is_some() && t.ctx == ctx {
            return token_ref(&t.path);
        }
        first.get_or_insert(t);
    }
    first.and_then(|t| token_ref(&t.path))
}

fn apply_dim(dim: &mut Dim, group: Group, inferred: &InferredTokens) {
    if let Dim::Px(v) = *dim
        && let Some(r) = lookup(inferred, group, &num_text(v), None)
    {
        *dim = Dim::Token(r);
    }
}

fn apply_color(slot: &mut Option<ColorValue>, ctx: Option<Ctx>, inferred: &InferredTokens) {
    if let Some(ColorValue::Hex(c)) = slot
        && let Some(r) = lookup(inferred, Group::Color, &c.to_hex(), ctx)
    {
        *slot = Some(ColorValue::Token(r));
    }
}

pub fn apply_inferred(analysis: &mut Analysis, inferred: &InferredTokens) {
    let Analysis {
        tree,
        containers,
        styles,
        viewport,
        ..
    } = analysis;
    for (path, style) in styles.iter_mut() {
        let large = node_at(tree, path).is_some_and(|n| is_large(n, *viewport));
        let fill_ctx = if style.button || style.fallback_primary {
            Some(Ctx::Primary)
        } else if large {
            Some(Ctx::Surface)
        } else {
            None
        };
        apply_color(&mut style.fill, fill_ctx, inferred);
        let text_ctx = if style.in_interactive {
            Ctx::OnPrimary
        } else {
            Ctx::Text
        };
        apply_color(&mut style.text_color, Some(text_ctx), inferred);
        if let Some(stroke) = style.stroke.as_mut() {
            let mut color = Some(stroke.color.clone());
            apply_color(&mut color, None, inferred);
            if let Some(c) = color {
                stroke.color = c;
            }
        }
        if let Some(radius) = style.radius.as_mut() {
            apply_dim(radius, Group::Radius, inferred);
        }
        if let Some(TextStyleValue::Inline(t)) = style.typography.clone() {
            let ctx = style.in_interactive.then_some(Ctx::Label);
            if let Some(r) = lookup(inferred, Group::Type, &typo_text(&typo_key(&t)), ctx) {
                style.typography = Some(TextStyleValue::Token(r));
            }
        }
    }
    for container in containers.iter_mut() {
        if let Some(gap) = container.layout.gap.as_mut() {
            apply_dim(gap, Group::Space, inferred);
        }
        match container.layout.padding.as_mut() {
            Some(Padding::All(d)) => apply_dim(d, Group::Space, inferred),
            Some(Padding::Sides(sides)) => {
                for d in sides.iter_mut() {
                    apply_dim(d, Group::Space, inferred);
                }
            }
            None => {}
        }
    }
}
