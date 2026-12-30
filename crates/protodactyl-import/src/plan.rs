use std::collections::BTreeMap;

use protodactyl_model::{
    Align, CompareOpts, Dim, EffectEntry, ErrorCode, IdSource, ImportedMark, Justify, Layout,
    LayoutMode, Node, NodeId, NodeKind, Padding, Paint, Position, Project, ProtodactylError,
    Radius, Result, Role, Size, SizeValue, TextAlign, TextOverflow, Token, TokenType, TokenValue,
    Tokens,
};
use protodactyl_ops::Op;
use protodactyl_render::{Image, encode_png};

use crate::analyse::Analysis;
use crate::assets::{clamped, crop, croppable, tagged_image_children};
use crate::candidates::find_candidates;
use crate::clean::CleanNode;
use crate::fit::NO_FAMILY;
use crate::ids::{Entry, Shape, assign, shape_of};
use crate::layout::{Confidence, InferredContainer};
use crate::report::{
    ContainerNote, GeneratedId, ImportReport, InferredUse, MissingFont, TagAlias, TokenReport,
    UnmatchedUse, font_note,
};
use crate::styles::NodeStyle;
use crate::tokens::{InferredTokens, Slot, TokenUse};

pub const BACKGROUND_NOTE: &str = "background images are not imported";
pub const ESTIMATED_NOTE: &str = "line height estimated: ";
pub const TAGGED_IMAGE_NOTE: &str = "image with tagged children not cropped";
const IMAGE_DIR: &str = "images/imported";

#[derive(Debug, Clone)]
pub struct ImportOpts {
    pub device: String,
    pub created: String,
    pub source: String,
    pub adapter: Option<String>,
    pub id_tag_prefix: String,
    pub token_use: TokenUse,
    pub inferred: Option<InferredTokens>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportPlan {
    pub ops: Vec<Op>,
    pub assets: BTreeMap<String, Vec<u8>>,
    pub report: ImportReport,
}

pub(crate) fn node_visual(style: &NodeStyle) -> bool {
    style.fill.is_some()
        || style.stroke.is_some()
        || style.radius.is_some()
        || !style.effects.is_empty()
}

pub(crate) fn is_text_wrapper(
    analysis: &Analysis,
    node: &CleanNode,
    image: Option<&Image>,
) -> bool {
    node.element.text.is_some() && shape_of(analysis, node, image) == Shape::Frame
}

fn blank(id: &str, kind: NodeKind) -> Result<Node> {
    Ok(Node {
        id: NodeId::new(id)?,
        r#type: kind,
        name: None,
        role: None,
        slot: None,
        visible: None,
        opacity: None,
        component: None,
        variant: BTreeMap::new(),
        props: BTreeMap::new(),
        src: None,
        text: None,
        style: None,
        text_align: None,
        max_lines: None,
        overflow: None,
        text_decoration: None,
        fit: None,
        layout: None,
        size: None,
        position: None,
        constraints: None,
        fill: None,
        stroke: None,
        radius: None,
        effects: Vec::new(),
        clip: None,
        scroll: None,
        safe_area: Vec::new(),
        motion: None,
        compare: None,
        notes: None,
        imported: None,
        id_source: None,
        platform: None,
        platform_set: BTreeMap::new(),
        children: Vec::new(),
    })
}

fn role_of(role: &str) -> Option<Role> {
    match role {
        "button" => Some(Role::Button),
        "textfield" => Some(Role::Textfield),
        "heading" => Some(Role::Heading),
        "image" => Some(Role::Image),
        "list" => Some(Role::List),
        "listitem" => Some(Role::Listitem),
        "switch" => Some(Role::Switch),
        "checkbox" => Some(Role::Checkbox),
        "tab" => Some(Role::Tab),
        "link" => Some(Role::Link),
        _ => None,
    }
}

fn slot_name(slot: Slot) -> &'static str {
    match slot {
        Slot::Fill => "fill",
        Slot::TextColor => "textColor",
        Slot::StrokeColor => "strokeColor",
        Slot::Radius => "radius",
        Slot::Gap => "gap",
        Slot::Padding => "padding",
        Slot::Typography => "typography",
    }
}

struct Builder<'a> {
    analysis: &'a Analysis,
    image: Option<&'a Image>,
    screen: &'a str,
    entries: BTreeMap<Vec<usize>, Entry>,
    containers: BTreeMap<Vec<usize>, &'a InferredContainer>,
    assets: BTreeMap<String, Vec<u8>>,
    sampled: Vec<String>,
    estimated: Vec<String>,
    shadows: Vec<String>,
    generated: Vec<GeneratedId>,
    asset_paths: Vec<String>,
}

impl Builder<'_> {
    fn note_generated(&mut self, entry_id: &str, node: &CleanNode, native: &str) {
        self.generated.push(GeneratedId {
            id: entry_id.to_string(),
            native_type: native.to_string(),
            text: node.element.text.clone(),
            bounds: node.element.bounds,
        });
    }

    fn apply_style(&mut self, n: &mut Node, style: &NodeStyle, fill: bool) {
        if fill {
            n.fill = style.fill.clone().map(Paint::Color);
        }
        n.stroke = style.stroke.clone();
        n.radius = style.radius.clone().map(Radius::All);
        n.effects = style
            .effects
            .iter()
            .cloned()
            .map(EffectEntry::Effect)
            .collect();
        n.opacity = style.opacity;
        if style.shadow_unknown {
            self.shadows.push(n.id.to_string());
        }
        if style.sampled {
            n.imported = Some(ImportedMark::Sampled);
            self.sampled.push(n.id.to_string());
        }
    }

    fn text_node(
        &mut self,
        id: &str,
        node: &CleanNode,
        style: &NodeStyle,
        generated: bool,
    ) -> Result<Node> {
        let mut t = blank(id, NodeKind::Text)?;
        t.text = node.element.text.clone();
        t.style = style.typography.clone();
        t.fill = style.text_color.clone().map(Paint::Color);
        if let Some(lines) = self.analysis.fit.max_lines.get(&node.path) {
            t.max_lines = Some(*lines);
            t.overflow = Some(TextOverflow::Ellipsis);
        }
        if generated {
            t.id_source = Some(IdSource::Generated);
        }
        Ok(t)
    }

    fn build(&mut self, node: &CleanNode, size: Size, position: Option<Position>) -> Result<Node> {
        let mut size = size;
        let entry = self.entries.get(&node.path).cloned().unwrap_or_default();
        let style = self
            .analysis
            .styles
            .get(&node.path)
            .cloned()
            .unwrap_or_default();
        let shape = shape_of(self.analysis, node, self.image);
        let role = role_of(&node.element.role);
        let mut built = match shape {
            Shape::Image => self.image_node(&entry.id, node, &style, &mut size)?,
            Shape::Text => {
                let mut t = self.text_node(&entry.id, node, &style, false)?;
                t.opacity = style.opacity;
                if style.line_height_estimated {
                    self.estimated.push(entry.id.clone());
                }
                if style.sampled {
                    t.imported = Some(ImportedMark::Sampled);
                    self.sampled.push(entry.id.clone());
                }
                t
            }
            Shape::Frame => self.frame_node(&entry, node, &style)?,
        };
        built.role = role;
        built.size = Some(size);
        built.position = position;
        if entry.generated {
            built.id_source = Some(IdSource::Generated);
            self.note_generated(&entry.id, node, &node.element.native_type);
        }
        Ok(built)
    }

    fn image_node(
        &mut self,
        id: &str,
        node: &CleanNode,
        style: &NodeStyle,
        size: &mut Size,
    ) -> Result<Node> {
        let mut n = blank(id, NodeKind::Image)?;
        let rect = croppable(node, self.image, self.analysis.density);
        if let (Some(rect), Some(image)) = (rect, self.image) {
            let name = format!("{}/{}.png", self.screen, id);
            let key = format!("assets/{IMAGE_DIR}/{name}");
            self.assets
                .insert(key.clone(), encode_png(&crop(image, rect)));
            self.asset_paths.push(key);
            n.src = Some(format!("{IMAGE_DIR}/{name}"));
            if clamped(node, rect, self.analysis.density) {
                size.w = Some(SizeValue::Px(f64::from(rect[2]) / self.analysis.density));
                size.h = Some(SizeValue::Px(f64::from(rect[3]) / self.analysis.density));
            }
        }
        self.apply_style(&mut n, style, false);
        Ok(n)
    }

    fn frame_node(&mut self, entry: &Entry, node: &CleanNode, style: &NodeStyle) -> Result<Node> {
        let mut n = blank(&entry.id, NodeKind::Frame)?;
        self.apply_style(&mut n, style, true);
        let mut children = Vec::new();
        let has_children = !node.children.is_empty();
        if has_children {
            let container = self.containers.get(&node.path).copied();
            if let Some(c) = container {
                n.layout = Some(c.layout.clone());
                n.scroll = c.scroll;
                children = self.children(node, c, entry)?;
            }
        }
        if let Some(inner_id) = &entry.inner {
            let mut inner = self.text_node(inner_id, node, style, true)?;
            self.note_generated(inner_id, node, "text");
            if style.line_height_estimated {
                self.estimated.push(inner_id.clone());
            }
            if style.sampled {
                inner.imported = Some(ImportedMark::Sampled);
                self.sampled.push(inner_id.clone());
            }
            if has_children {
                inner.size = Some(Size {
                    w: Some(SizeValue::Hug),
                    h: Some(SizeValue::Hug),
                    ..Size::default()
                });
                inner.position = Some(Position {
                    x: 0.0,
                    y: 0.0,
                    absolute: true,
                });
                children.insert(0, inner);
            } else {
                inner.size = Some(Size {
                    w: Some(SizeValue::Fill),
                    h: Some(SizeValue::Hug),
                    ..Size::default()
                });
                let centred = style.in_interactive;
                if centred {
                    inner.text_align = Some(TextAlign::Center);
                }
                let align = if centred { Align::Center } else { Align::Start };
                let justify = if centred {
                    Justify::Center
                } else {
                    Justify::Start
                };
                n.layout = Some(Layout {
                    mode: LayoutMode::Column,
                    gap: None,
                    padding: padding_of(node.element.style.padding),
                    align: Some(align),
                    justify: Some(justify),
                    columns: None,
                    rows: None,
                });
                children.push(inner);
            }
        }
        n.children = children;
        Ok(n)
    }

    fn children(
        &mut self,
        node: &CleanNode,
        container: &InferredContainer,
        entry: &Entry,
    ) -> Result<Vec<Node>> {
        let parent_bounds = node.element.bounds.unwrap_or([0.0; 4]);
        let mut out = Vec::new();
        let mut spacer_done = vec![false; container.spacers.len()];
        let mut place = |this: &mut Self, before: usize, out: &mut Vec<Node>| -> Result<()> {
            for (k, spacer) in container.spacers.iter().enumerate() {
                if spacer.before == before && !spacer_done[k] {
                    spacer_done[k] = true;
                    out.push(this.spacer(entry, k, &spacer.size)?);
                }
            }
            Ok(())
        };
        for &index in &container.order {
            place(self, index, &mut out)?;
            let Some(child) = node.children.get(index) else {
                continue;
            };
            let size = container
                .child_sizes
                .get(index)
                .cloned()
                .unwrap_or_default();
            let position = (container.layout.mode == LayoutMode::None).then(|| {
                let b = child.element.bounds.unwrap_or([0.0; 4]);
                Position {
                    x: b[0] - parent_bounds[0],
                    y: b[1] - parent_bounds[1],
                    absolute: false,
                }
            });
            let built = self.build(child, size, position)?;
            out.push(built);
        }
        for k in 0..container.spacers.len() {
            if !spacer_done[k] {
                out.push(self.spacer(entry, k, &container.spacers[k].size)?);
            }
        }
        Ok(out)
    }

    fn spacer(&mut self, entry: &Entry, k: usize, size: &Size) -> Result<Node> {
        let id = entry.spacers.get(k).cloned().unwrap_or_default();
        let mut s = blank(&id, NodeKind::Frame)?;
        s.size = Some(size.clone());
        s.compare = Some(CompareOpts {
            ignore: true,
            ..CompareOpts::default()
        });
        Ok(s)
    }
}

fn padding_of(padding: Option<[f64; 4]>) -> Option<Padding> {
    let p = padding?;
    if p.iter().all(|v| *v == 0.0) {
        return None;
    }
    Some(Padding::Sides(p.map(Dim::Px)))
}

fn missing_fonts(analysis: &Analysis, entries: &BTreeMap<Vec<usize>, Entry>) -> Vec<MissingFont> {
    let log = &analysis.fit;
    log.missing_fonts
        .iter()
        .map(|(family, paths)| {
            let named = |keep: &dyn Fn(&Vec<usize>) -> bool| {
                let mut ids: Vec<String> = paths
                    .iter()
                    .filter(|p| keep(p))
                    .map(|p| id_of(entries, p))
                    .collect();
                ids.sort();
                ids
            };
            MissingFont {
                family: (family != NO_FAMILY).then(|| family.clone()),
                nodes: named(&|_| true),
                cut: named(&|p| log.max_lines.contains_key(p)),
            }
        })
        .collect()
}

fn fit_notes(analysis: &Analysis, entries: &BTreeMap<Vec<usize>, Entry>) -> Vec<String> {
    let log = &analysis.fit;
    let mut notes = Vec::new();
    let wraps = [
        (
            &log.wrapped,
            "it breaks",
            "Its height was not fixed, so compare may report a size difference on it",
        ),
        (
            &log.widened,
            "it would break",
            "It keeps its captured height and is as wide as its label needs, so compare may report a size difference on it",
        ),
        (
            &log.clipped,
            "it would break",
            "It keeps its captured box, and its label is cut short to fit. If the app shows the whole label, remove maxLines from it",
        ),
    ];
    for (path, [drawn, captured]) in &log.taller {
        notes.push(format!(
            "text is taller: {} is drawn {drawn:.2} high but the capture gave its text {captured:.2}. Cause: the capture records no line height for it (CSS line-height: normal), so the import estimated one that is too large. Every line is kept and its height was not fixed, so compare may report a size difference on it. To fix: set the line height in the text style of this node",
            id_of(entries, path)
        ));
    }
    for (texts, breaks, outcome) in wraps {
        for (path, [drawn, captured]) in texts {
            notes.push(format!(
                "text wraps: {} needs {drawn:.2} here but the capture gave it {captured:.2}, so {breaks} into more lines than the app shows. Likely cause: letter-spacing, which the capture does not record, or a line the app cuts short. {outcome}",
                id_of(entries, path)
            ));
        }
    }
    if !log.fitted.is_empty() {
        notes.push(format!(
            "fitted: {} replaced after the inferred layout was checked against the captured boxes",
            if log.fitted.len() == 1 {
                "1 size was".to_string()
            } else {
                format!("{} sizes were", log.fitted.len())
            }
        ));
        for f in &log.fitted {
            notes.push(format!(
                "fitted: {} {} was {}, now {}",
                id_of(entries, &f.path),
                f.axis,
                f.was,
                f.now
            ));
        }
    }
    for (path, [was, now]) in &log.gaps {
        notes.push(format!(
            "fitted: {} gap was {was}, now {now}, because its items are drawn a little wider or narrower than captured",
            id_of(entries, path)
        ));
    }
    for ((path, side), [was, now]) in &log.paddings {
        notes.push(format!(
            "fitted: {} {side} padding was {was}, now {now}, because a label inside it needs more room in the substitute font",
            id_of(entries, path)
        ));
    }
    for ((path, k), [was, now]) in &log.spacers {
        let id = entries
            .get(path)
            .and_then(|e| e.spacers.get(*k).cloned())
            .unwrap_or_else(|| id_of(entries, path));
        notes.push(format!(
            "fitted: {id} width was {was}, now {now}, because a label beside it needs more room in the substitute font"
        ));
    }
    for g in &log.gave_up {
        match &g.path {
            Some(p) => notes.push(format!(
                "fit gave up at {}: {}",
                id_of(entries, p),
                g.reason
            )),
            None => notes.push(format!("fit gave up: {}", g.reason)),
        }
    }
    notes
}

fn id_of(entries: &BTreeMap<Vec<usize>, Entry>, path: &[usize]) -> String {
    let mut p = path;
    loop {
        if let Some(e) = entries.get(p) {
            return e.id.clone();
        }
        match p.split_last() {
            Some((_, rest)) => p = rest,
            None => return "root".to_string(),
        }
    }
}

pub fn import_screen(
    project: &Project,
    analysis: &Analysis,
    image: Option<&Image>,
    screen_id: &str,
    opts: &ImportOpts,
) -> Result<ImportPlan> {
    NodeId::new(screen_id)?;
    if project.screens.contains_key(screen_id) {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("screen {screen_id:?} already exists"),
        )
        .with_hint("choose another screen id"));
    }
    if project.manifest.device(&opts.device).is_none() {
        return Err(ProtodactylError::new(
            ErrorCode::DeviceNotFound,
            format!("device {:?} is not defined", opts.device),
        ));
    }
    let entries = assign(analysis, image, &opts.id_tag_prefix);
    let containers: BTreeMap<Vec<usize>, &InferredContainer> = analysis
        .containers
        .iter()
        .map(|c| (c.path.clone(), c))
        .collect();
    let mut builder = Builder {
        analysis,
        image,
        screen: screen_id,
        entries,
        containers,
        assets: BTreeMap::new(),
        sampled: Vec::new(),
        estimated: Vec::new(),
        shadows: Vec::new(),
        generated: Vec::new(),
        asset_paths: Vec::new(),
    };
    let root_size = Size {
        w: Some(SizeValue::Fill),
        h: Some(SizeValue::Fill),
        ..Size::default()
    };
    let root = builder.build(&analysis.tree.root, root_size, None)?;
    let candidates = find_candidates(&root);

    let tag_aliases = {
        let mut list = Vec::new();
        collect_aliases(&analysis.tree.root, &builder.entries, &mut list);
        list
    };
    let containers_report = analysis
        .containers
        .iter()
        .map(|c| ContainerNote {
            node: id_of(&builder.entries, &c.path),
            layout: serde_json::to_value(&c.layout).unwrap_or_default(),
            confidence: match c.confidence {
                Confidence::High => "high",
                Confidence::Low => "low",
            }
            .to_string(),
            note: c.note.clone(),
        })
        .collect();
    let mut unmatched: Vec<UnmatchedUse> = opts
        .token_use
        .unmatched
        .iter()
        .map(|u| UnmatchedUse {
            node: id_of(&builder.entries, &u.node),
            field: slot_name(u.slot).to_string(),
            value: u.value.clone(),
        })
        .collect();
    unmatched.sort_by(|a, b| (&a.node, &a.field, &a.value).cmp(&(&b.node, &b.field, &b.value)));
    let inferred = opts
        .inferred
        .as_ref()
        .map(|i| {
            i.tokens
                .iter()
                .map(|t| InferredUse {
                    path: t.path.clone(),
                    value: t.value.clone(),
                    uses: t.uses,
                })
                .collect()
        })
        .unwrap_or_default();
    let collisions = opts
        .inferred
        .as_ref()
        .map(|i| i.collisions.clone())
        .unwrap_or_default();
    let mut notes = vec![BACKGROUND_NOTE.to_string()];
    if has_tagged_image(&analysis.tree.root) {
        notes.push(TAGGED_IMAGE_NOTE.to_string());
    }
    notes.extend(
        builder
            .estimated
            .iter()
            .map(|id| format!("{ESTIMATED_NOTE}{id}")),
    );
    let missing_fonts = missing_fonts(analysis, &builder.entries);
    notes.extend(font_note(&missing_fonts));
    notes.extend(fit_notes(analysis, &builder.entries));
    let report = ImportReport {
        screen: screen_id.to_string(),
        source: opts.source.clone(),
        adapter: opts.adapter.clone(),
        created: opts.created.clone(),
        containers: containers_report,
        generated_ids: builder.generated,
        tag_aliases,
        tokens: TokenReport {
            matched: opts.token_use.matched.len(),
            unmatched,
            inferred,
            collisions,
        },
        sampled: builder.sampled,
        shadows: builder.shadows,
        candidates,
        assets: builder.asset_paths,
        missing_fonts,
        notes,
    };
    let ops = vec![Op::ScreenAdd {
        id: screen_id.to_string(),
        device: Some(opts.device.clone()),
        name: None,
        from: None,
        root: Some(root),
    }];
    Ok(ImportPlan {
        ops,
        assets: builder.assets,
        report,
    })
}

fn collect_aliases(
    node: &CleanNode,
    entries: &BTreeMap<Vec<usize>, Entry>,
    out: &mut Vec<TagAlias>,
) {
    if let Some(entry) = entries.get(&node.path) {
        if let Some(tag) = &entry.tag {
            out.push(TagAlias {
                tag: tag.clone(),
                id: entry.id.clone(),
            });
        }
        for child in &node.children {
            collect_aliases(child, entries, out);
        }
    }
}

pub fn token_ops(inferred: &InferredTokens, existing: &Tokens) -> Result<Vec<Op>> {
    if let Some(t) = inferred
        .tokens
        .iter()
        .find(|t| existing.get(&t.path).is_some())
    {
        return Err(ProtodactylError::new(
            ErrorCode::DuplicateId,
            format!("token {:?} already exists", t.path),
        )
        .with_hint("infer tokens against the project's existing tokens"));
    }
    let mut sorted: Vec<&crate::tokens::InferredToken> = inferred.tokens.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut staged = existing.clone();
    for t in &sorted {
        staged.set(
            &t.path,
            Token {
                kind: t.kind,
                value: TokenValue::Single(t.value.clone()),
            },
        )?;
    }
    Ok(sorted
        .into_iter()
        .map(|t| Op::TokenSet {
            path: t.path.clone(),
            value: t.value.clone(),
            mode: None,
            kind: Some::<TokenType>(t.kind),
        })
        .collect())
}

fn has_tagged_image(node: &CleanNode) -> bool {
    tagged_image_children(node) || node.children.iter().any(has_tagged_image)
}
