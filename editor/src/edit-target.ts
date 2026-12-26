import type { Op } from "./api";
import {
  BACKGROUND_BLUR,
  BACKGROUND_BLUR_RADIUS,
  BLACK,
  DEFAULT_FILL,
  FILL_ANGLE,
  LAYER_BLUR,
  LAYER_BLUR_RADIUS,
  SHADOW_BLUR,
  SHADOW_COLOR,
  SHADOW_SPREAD,
  SHADOW_X,
  SEED_LIMIT,
  SHADOW_Y,
  STROKE_WIDTH,
  WHITE,
} from "./defaults";
import type { Plan, PlanOutcome, View } from "./ops";
import { CHANGED_BY_ANOTHER } from "./refusal";
import { EDGES, SOURCE_PHOTO_PREFIX, SOURCE_PLACEHOLDER_PREFIX } from "./panels/properties/choices";

export interface EditTarget {
  screen: string;
  node: string;
  state: string | null;
  component?: string | null;
}

export type FieldChange =
  | { kind: "set"; field: string; value: unknown; verb?: "reset" }
  | { kind: "unset"; field: string; verb?: "remove" };

export interface EditPlan {
  batch: Op[];
  label: string;
}

const NOUNS: Record<string, string> = {
  "layout.mode": "layout mode",
  "layout.gap": "gap",
  "layout.padding": "padding",
  "layout.align": "alignment",
  "layout.justify": "justify",
  "layout.columns": "columns",
  "layout.rows": "rows",
  "size.w": "width",
  "size.h": "height",
  "size.minW": "min width",
  "size.maxW": "max width",
  "size.minH": "min height",
  "size.maxH": "max height",
  "position.x": "x",
  "position.y": "y",
  "position.absolute": "absolute position",
  "constraints.h": "horizontal constraint",
  "constraints.v": "vertical constraint",
  "stroke.color": "stroke color",
  "stroke.width": "stroke width",
  "stroke.align": "stroke alignment",
  "stroke.dash": "stroke dash",
  "fill.angle": "angle",
  "fill.src": "image source",
  "fill.fit": "image fit",
  "fill.seed": "placeholder seed",
  "fill.label": "placeholder label",
  "fill.style": "placeholder style",
  src: "source",
  fit: "image fit",
  style: "text style",
  align: "text alignment",
  maxLines: "max lines",
  overflow: "text overflow",
  visible: "visibility",
  layout: "layout",
  size: "size",
  position: "position",
  constraints: "constraints",
  fill: "fill",
  stroke: "stroke",
  radius: "radius",
  effects: "effects",
  text: "text",
  opacity: "opacity",
  clip: "clip",
  name: "name",
  role: "role",
  notes: "notes",
  textDecoration: "text decoration",
  scroll: "scroll",
  "scroll.axis": "scroll axis",
  "scroll.x": "scroll x",
  "scroll.y": "scroll y",
  safeArea: "safe area",
  compare: "compare options",
  "compare.ignore": "compare setting",
  "compare.position": "position tolerance",
  "compare.size": "size tolerance",
  "compare.colorDeltaE": "color tolerance",
  "compare.fontSize": "font size tolerance",
  imported: "imported mark",
  platform: "platform",
};

export function fieldNoun(field: string): string {
  const parts = field.split(".");
  if (parts[0] === "variant" && parts[1]) return `${parts[1]} variant`;
  if (parts[0] === "props" && parts[1]) return `${parts[1]} prop`;
  return NOUNS[parts.slice(0, 2).join(".")] ?? NOUNS[parts[0]] ?? field;
}

const RESET_VALUES: Record<string, unknown> = {
  "position.x": 0,
  "position.y": 0,
  "constraints.h": "left",
  "constraints.v": "top",
  "fill.angle": FILL_ANGLE,
  "stroke.color": BLACK,
  "stroke.width": STROKE_WIDTH,
  "scroll.x": 0,
  "scroll.y": 0,
};

const INDEXED_RESET_VALUES: [RegExp, unknown][] = [
  [/^layout\.padding\.[0-3]$/, 0],
  [/^radius\.[0-3]$/, 0],
  [/^effects\.\d+\.x$/, SHADOW_X],
  [/^effects\.\d+\.y$/, SHADOW_Y],
  [/^effects\.\d+\.blur$/, SHADOW_BLUR],
  [/^effects\.\d+\.spread$/, SHADOW_SPREAD],
  [/^effects\.\d+\.color$/, SHADOW_COLOR],
];

function resetValueOf(field: string): unknown {
  if (field in RESET_VALUES) return RESET_VALUES[field];
  return INDEXED_RESET_VALUES.find(([pattern]) => pattern.test(field))?.[1];
}

export function resetChanges(field: string, to?: unknown): FieldChange[] {
  const value = to !== undefined ? to : resetValueOf(field);
  if (value === undefined) return [{ kind: "unset", field }];
  return [{ kind: "set", field, value, verb: "reset" }];
}

export function removeChanges(field: string): FieldChange[] {
  return [{ kind: "unset", field, verb: "remove" }];
}

function verbOf(changes: FieldChange[], hasSets: boolean): string {
  const first = changes[0];
  if (!first) return "change";
  if (first.kind === "set") return first.verb ?? "change";
  return hasSets ? "change" : (first.verb ?? "reset");
}

export type NodeAction =
  | { kind: "add"; parent: string; index?: number; node: Record<string, unknown> }
  | { kind: "remove"; id: string; cascade?: boolean }
  | { kind: "move"; id: string; parent: string; index?: number }
  | { kind: "dup"; id: string; newId: string };

export interface EditRoute {
  claims: (target: EditTarget) => boolean;
  node: (view: View, target: EditTarget) => Record<string, any> | null;
  plan: (view: View, target: EditTarget, changes: FieldChange[], label: string) => PlanOutcome;
  actions?: NodeAction["kind"][];
  action?: (view: View, target: EditTarget, action: NodeAction, label: string) => PlanOutcome;
}

export const NOT_AVAILABLE_HERE = "This change is not available here. Select the base screen to make it.";

const routes: EditRoute[] = [];

export function registerEditRoute(route: EditRoute): () => void {
  routes.push(route);
  return () => {
    const at = routes.indexOf(route);
    if (at !== -1) routes.splice(at, 1);
  };
}

export function isPlainTarget(target: EditTarget): boolean {
  return target.state === null && !target.component;
}

export function routeFor(target: EditTarget): EditRoute | null {
  if (isPlainTarget(target)) return null;
  return routes.find((route) => route.claims(target)) ?? null;
}

export function editable(target: EditTarget): boolean {
  return isPlainTarget(target) || routeFor(target) !== null;
}

export function nodeFor(view: View, target: EditTarget): Record<string, any> | null {
  const route = routeFor(target);
  return route ? route.node(view, target) : view.node(target.screen, target.node);
}

export function labelFor(target: EditTarget, changes: FieldChange[], named?: string): string {
  const hasSets = changes.some((change) => change.kind === "set");
  const first = changes[0];
  return named ?? `${verbOf(changes, hasSets)} ${first ? fieldNoun(first.field) : "node"} of ${target.node}`;
}

export function previewBatch(view: View, target: EditTarget, changes: FieldChange[]): Op[] {
  const route = routeFor(target);
  if (!route) return planEdit(target, changes).batch;
  const outcome = route.plan(view, target, changes, labelFor(target, changes));
  return "batch" in outcome ? outcome.batch : [];
}

export function actionAvailable(target: EditTarget, kind: NodeAction["kind"]): boolean {
  if (isPlainTarget(target)) return true;
  return routeFor(target)?.actions?.includes(kind) === true;
}

export function nodeActionOps(screen: string, action: NodeAction): Op[] {
  if (action.kind === "add") {
    const op: Op = { op: "node.add", screen, parent: action.parent, node: action.node };
    if (action.index !== undefined) op.index = action.index;
    return [op];
  }
  if (action.kind === "remove") {
    const op: Op = { op: "node.rm", screen, id: action.id };
    if (action.cascade === true) op.cascade = true;
    return [op];
  }
  if (action.kind === "move") {
    const op: Op = { op: "node.mv", screen, id: action.id, parent: action.parent };
    if (action.index !== undefined) op.index = action.index;
    return [op];
  }
  return [{ op: "node.dup", screen, id: action.id, newId: action.newId }];
}

export function planNodeAction(target: EditTarget, build: (view: View) => NodeAction | { refused: string }, label: string): Plan {
  return (view) => {
    const action = build(view);
    if ("refused" in action) return { refused: action.refused, label };
    if (isPlainTarget(target)) return { batch: nodeActionOps(target.screen, action), label };
    const route = routeFor(target);
    if (route?.action) return route.action(view, target, action, label);
    return { refused: NOT_AVAILABLE_HERE, label };
  };
}

export function planEdit(target: EditTarget, changes: FieldChange[], named?: string): EditPlan {
  const sets: Record<string, unknown> = {};
  const unsets: string[] = [];
  for (const change of changes) {
    if (change.kind === "set") sets[change.field] = change.value;
    else unsets.push(change.field);
  }
  const hasSets = Object.keys(sets).length > 0;
  const label = labelFor(target, changes, named);
  if (!isPlainTarget(target)) return { batch: [], label };
  const batch: Op[] = [];
  if (hasSets) batch.push({ op: "node.set", screen: target.screen, id: target.node, set: sets });
  if (unsets.length) batch.push({ op: "node.unset", screen: target.screen, id: target.node, keys: unsets });
  return { batch, label };
}

export function setField(target: EditTarget, field: string, value: unknown): EditPlan {
  return planEdit(target, [{ kind: "set", field, value }]);
}

export function unsetField(target: EditTarget, field: string): EditPlan {
  return planEdit(target, [{ kind: "unset", field }]);
}

export function resetField(target: EditTarget, field: string, to?: unknown): EditPlan {
  return planEdit(target, resetChanges(field, to));
}

export function removeField(target: EditTarget, field: string): EditPlan {
  return planEdit(target, removeChanges(field));
}

type Raw = Record<string, any>;

interface Refusal {
  refused: string;
}

type NodeChanges = (node: Raw) => FieldChange[] | Refusal;

export type ChangeSpec = FieldChange[] | NodeChanges;

export { CHANGED_BY_ANOTHER };

const refuse = (): Refusal => ({ refused: CHANGED_BY_ANOTHER });

export function isPlanned(spec: ChangeSpec): spec is NodeChanges {
  return typeof spec === "function";
}

export function resolveSpec(spec: ChangeSpec, node: Raw | null): FieldChange[] | Refusal {
  if (!isPlanned(spec)) return spec;
  return node ? spec(node) : refuse();
}

export function planOf(target: EditTarget, spec: ChangeSpec, named?: string, field?: string): Plan {
  const fallback = named ?? `change ${field ? fieldNoun(field) : "node"} of ${target.node}`;
  return (view) => {
    const label = fallback;
    const node = nodeFor(view, target);
    if (!node) return { refused: CHANGED_BY_ANOTHER, label };
    const changes = resolveSpec(spec, node);
    if ("refused" in changes) return { refused: changes.refused, label };
    const route = routeFor(target);
    if (route) return route.plan(view, target, changes, labelFor(target, changes, named));
    return planEdit(target, changes, named);
  };
}

function tailOf(node: Raw, field: string): any {
  let value: any = node;
  for (const part of field.split(".")) value = value?.[part];
  return value;
}

export function toggleEdge(edge: string, on: boolean): NodeChanges {
  return (node) => {
    const current: string[] = Array.isArray(node.safeArea) ? node.safeArea.filter((entry: unknown) => typeof entry === "string") : [];
    const order = EDGES.map(([name]) => name);
    const next = order.filter((name) => (name === edge ? on : current.includes(name)));
    if (next.join(",") === current.join(",")) return [];
    return next.length ? [{ kind: "set", field: "safeArea", value: next }] : removeChanges("safeArea");
  };
}

export function clearCompare(key: string): NodeChanges {
  return (node) => {
    const compare: Raw | undefined = node.compare;
    if (!compare || compare[key] === undefined) return [];
    const rest = Object.keys(compare).filter((name) => name !== key && compare[name] !== undefined && !(name === "ignore" && compare[name] === false));
    return rest.length ? [{ kind: "unset", field: `compare.${key}` }] : removeChanges("compare");
  };
}

export function setScrollAxis(axis: string): NodeChanges {
  return (node) => (node.scroll ? [{ kind: "set", field: "scroll.axis", value: axis }] : [{ kind: "set", field: "scroll", value: { axis } }]);
}

export function setPositionKey(key: "x" | "y" | "absolute", value: unknown): NodeChanges {
  return (node) => (node.position ? [{ kind: "set", field: `position.${key}`, value }] : [{ kind: "set", field: "position", value: { x: 0, y: 0, [key]: value } }]);
}

export function setConstraint(axis: "h" | "v", value: string): NodeChanges {
  return (node) =>
    node.constraints
      ? [{ kind: "set", field: `constraints.${axis}`, value }]
      : [{ kind: "set", field: "constraints", value: axis === "h" ? { h: value, v: "top" } : { h: "left", v: value } }];
}

export function resetConstraint(axis: "h" | "v"): NodeChanges {
  return (node) => (node.constraints ? resetChanges(`constraints.${axis}`) : []);
}

export function addStroke(): NodeChanges {
  return (node) => (node.stroke ? [] : [{ kind: "set", field: "stroke", value: { color: BLACK, width: STROKE_WIDTH } }]);
}

function sidesFrom(value: unknown): unknown[] {
  if (Array.isArray(value) && value.length === 4) return value;
  if (value === undefined || value === null) return [0, 0, 0, 0];
  return [value, value, value, value];
}

export function setSide(field: "layout.padding" | "radius", index: number, value: unknown, verb?: "reset"): NodeChanges {
  return (node) => {
    const current = tailOf(node, field);
    const change = (key: string, next: unknown): FieldChange => (verb ? { kind: "set", field: key, value: next, verb } : { kind: "set", field: key, value: next });
    if (Array.isArray(current) && current.length === 4) return [change(`${field}.${index}`, value)];
    const next = sidesFrom(current).slice();
    next[index] = value;
    return [change(field, next)];
  };
}

export function setLinkedSides(field: "layout.padding" | "radius", value: unknown, explicit: boolean): NodeChanges {
  return (node) => {
    if (!explicit) {
      const sides = sidesFrom(tailOf(node, field));
      const first = JSON.stringify(sides[0]);
      if (!sides.every((side) => JSON.stringify(side) === first)) return refuse();
    }
    return [{ kind: "set", field, value: field === "radius" ? value : [value, value, value, value] }];
  };
}

export function setSolidColor(value: string): NodeChanges {
  return (node) => (typeof node.fill === "string" ? [{ kind: "set", field: "fill", value }] : refuse());
}

export function seedFor(node: Raw): string {
  const named = typeof node.name === "string" ? node.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, SEED_LIMIT).replace(/-+$/, "") : "";
  if (named) return named;
  return String(node.id ?? "").slice(0, SEED_LIMIT);
}

function paintOf(node: Raw, type: string): Raw | null {
  const fill = node.fill;
  return fill && typeof fill === "object" && !Array.isArray(fill) && fill.type === type ? fill : null;
}

function paintSeed(node: Raw): string {
  const placeholder = paintOf(node, "placeholder");
  if (placeholder && typeof placeholder.seed === "string" && placeholder.seed) return placeholder.seed;
  const image = paintOf(node, "image");
  if (image && typeof image.src === "string" && image.src.startsWith(SOURCE_PLACEHOLDER_PREFIX) && image.src.length > SOURCE_PLACEHOLDER_PREFIX.length) {
    return image.src.slice(SOURCE_PLACEHOLDER_PREFIX.length);
  }
  return seedFor(node);
}

export function changeFillKind(kind: string): NodeChanges {
  let seen: string | null = null;
  return (node) => {
    const fill = node.fill;
    const signature = JSON.stringify(fill ?? null);
    if (seen === null) seen = signature;
    else if (seen !== signature) return refuse();
    const stops = (): Raw[] => (fill && Array.isArray(fill.stops) ? fill.stops : []);
    const first = (): string => {
      if (typeof fill === "string") return fill;
      if (fill && Array.isArray(fill.stops) && typeof fill.stops[0]?.color === "string") return fill.stops[0].color;
      return DEFAULT_FILL;
    };
    if (kind === "none") return [{ kind: "unset", field: "fill", verb: "remove" }];
    if (kind === "solid") return [{ kind: "set", field: "fill", value: first() }];
    if (kind === "placeholder") return paintOf(node, "placeholder") ? [] : [{ kind: "set", field: "fill", value: { type: "placeholder", seed: paintSeed(node) } }];
    if (kind === "image") return paintOf(node, "image") ? [] : [{ kind: "set", field: "fill", value: { type: "image", src: `${SOURCE_PLACEHOLDER_PREFIX}${paintSeed(node)}` } }];
    const list = stops().length >= 2 ? stops() : [{ at: 0, color: first() }, { at: 1, color: WHITE }];
    if (kind === "linear") {
      return [{ kind: "set", field: "fill", value: { type: "linear", angle: fill && typeof fill.angle === "number" ? fill.angle : FILL_ANGLE, stops: list } }];
    }
    return [{ kind: "set", field: "fill", value: { type: "radial", stops: list } }];
  };
}

export function setPaintKey(type: "placeholder" | "image", key: string, value: unknown, verb?: "reset"): NodeChanges {
  return (node) => {
    if (!paintOf(node, type)) return refuse();
    const field = `fill.${key}`;
    return [verb ? { kind: "set", field, value, verb } : { kind: "set", field, value }];
  };
}

export function unsetPaintKey(type: "placeholder" | "image", key: string): NodeChanges {
  return (node) => {
    const paint = paintOf(node, type);
    if (!paint) return refuse();
    return paint[key] === undefined ? [] : [{ kind: "unset", field: `fill.${key}` }];
  };
}

export function setSource(field: "src" | "fill.src", value: string): NodeChanges {
  if (field === "fill.src") return setPaintKey("image", "src", value);
  return () => [{ kind: "set", field, value }];
}

function sourceOf(node: Raw, field: "src" | "fill.src"): unknown {
  if (field === "src") return node.src;
  const paint = paintOf(node, "image");
  return paint ? paint.src : undefined;
}

export function setPlaceholderSeed(field: "src" | "fill.src", seed: string): NodeChanges {
  return (node) => {
    const current = sourceOf(node, field);
    if (typeof current !== "string" || !current.startsWith(SOURCE_PLACEHOLDER_PREFIX)) return refuse();
    return [{ kind: "set", field, value: `${SOURCE_PLACEHOLDER_PREFIX}${seed}` }];
  };
}

export function setAssetPath(field: "src" | "fill.src", value: string, seen: string): NodeChanges {
  return (node) => {
    if (field === "fill.src" && !paintOf(node, "image")) return refuse();
    const current = sourceOf(node, field);
    if (typeof current === "string" && current.startsWith(SOURCE_PHOTO_PREFIX) && current !== seen) return refuse();
    return [{ kind: "set", field, value }];
  };
}

export function switchSourceToPlaceholder(field: "src" | "fill.src"): NodeChanges {
  let seen: string | null = null;
  return (node) => {
    const paint = paintOf(node, "image");
    if (field === "fill.src" && !paint) return refuse();
    const current = field === "src" ? node.src : paint?.src;
    const signature = JSON.stringify(current ?? null);
    if (seen === null) seen = signature;
    else if (seen !== signature) return refuse();
    return [{ kind: "set", field, value: `${SOURCE_PLACEHOLDER_PREFIX}${seedFor(node)}` }];
  };
}

function sameExcept(a: unknown, b: unknown, key: string | null): boolean {
  if (typeof a === "object" && a !== null && typeof b === "object" && b !== null) {
    const names = new Set([...Object.keys(a), ...Object.keys(b)]);
    for (const name of names) {
      if (name === key) continue;
      if (JSON.stringify((a as Raw)[name]) !== JSON.stringify((b as Raw)[name])) return false;
    }
    return true;
  }
  return JSON.stringify(a) === JSON.stringify(b);
}

function listAt(node: Raw, list: string): unknown[] | null {
  const value = tailOf(node, list);
  return Array.isArray(value) ? value : null;
}

function editElement(list: string, index: number, key: string | null, build: (element: any, items: unknown[]) => FieldChange[]): NodeChanges {
  let seen: { element: unknown } | null = null;
  return (node) => {
    const items = listAt(node, list);
    if (!items || index >= items.length) return refuse();
    if (seen === null) seen = { element: items[index] };
    else if (!sameExcept(items[index], seen.element, key)) return refuse();
    return build(items[index], items);
  };
}

export function setElementKey(list: string, index: number, key: string, value: unknown, verb?: "reset"): NodeChanges {
  const field = `${list}.${index}.${key}`;
  return editElement(list, index, key, () => [verb ? { kind: "set", field, value, verb } : { kind: "set", field, value }]);
}

export function removeElement(list: string, index: number): NodeChanges {
  return editElement(list, index, null, (_, items) => {
    const rest = items.filter((_entry, at) => at !== index);
    return rest.length ? [{ kind: "set", field: list, value: rest }] : [{ kind: "unset", field: list }];
  });
}

export function replaceElement(list: string, index: number, key: string | null, next: (element: any) => unknown): NodeChanges {
  return editElement(list, index, key, (element) => [{ kind: "set", field: `${list}.${index}`, value: next(element) }]);
}

export function resetElementKey(list: string, index: number, key: string, to?: unknown): NodeChanges {
  return editElement(list, index, key, () => resetChanges(`${list}.${index}.${key}`, to));
}

export function spliceElement(list: string, index: number, entries: unknown[]): NodeChanges {
  return editElement(list, index, null, (_element, items) => [{ kind: "set", field: list, value: [...items.slice(0, index), ...entries, ...items.slice(index + 1)] }]);
}

export function appendElement(list: string, entry: unknown): NodeChanges {
  return (node) => {
    const items = listAt(node, list);
    if (!items) return list === "effects" ? [{ kind: "set", field: list, value: [entry] }] : refuse();
    return [{ kind: "set", field: list, value: [...items, entry] }];
  };
}

export function newEffect(type: string, carry?: Raw): Raw {
  if (type === LAYER_BLUR) return { type, radius: carry?.radius ?? LAYER_BLUR_RADIUS };
  if (type === BACKGROUND_BLUR) return { type, radius: carry?.radius ?? BACKGROUND_BLUR_RADIUS };
  return {
    type,
    x: carry?.x ?? SHADOW_X,
    y: carry?.y ?? SHADOW_Y,
    blur: carry?.blur ?? SHADOW_BLUR,
    spread: carry?.spread ?? SHADOW_SPREAD,
    color: carry?.color ?? SHADOW_COLOR,
  };
}
