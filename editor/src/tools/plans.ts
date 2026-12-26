import type { Op } from "../api";
import { DEFAULT_FILL, WHITE } from "../defaults";
import {
  isPlainTarget,
  NOT_AVAILABLE_HERE,
  planNodeAction,
  planOf,
  seedFor,
  type ChangeSpec,
  type EditTarget,
  type FieldChange,
} from "../edit-target";
import type { Plan, PlanOutcome, View } from "../ops";
import { CHANGED_BY_ANOTHER } from "../refusal";
import {
  EDIT_THE_COMPONENT,
  findRaw,
  instanceRefusal,
  isContainerType,
  modeOf,
  parentOfRaw,
  refuseTarget,
  type DropAnchor,
  type Point,
  type RawNode,
} from "./drop";
import { findNode, type Box, type LayoutNode } from "../panels/geometry";
import type { LayoutRequest } from "../renderer";
import { dropField } from "../state-overrides";
import { idsOfScreen, shownTree, stateNodeOf } from "../state-tree";
import { anchorOf, anchorValue, fitAxis, limitsOf, percentOf, pinOf, roundFor, shareOf, stretchInset, type Axis } from "./axis";
import { copyId, nextFreeId } from "./ids";

export const AUTO_LAYOUT_PLACES_THIS = "Auto layout places this node. Hold Ctrl to move it freely, or drag it to reorder.";

export const RENAME_IN_BASE = "An id is the same in every state. Select the base screen to change it.";

const BOUND_TEXT =/^\{props\.([A-Za-z0-9_-]+)\}$/;

function rootOf(view: View, target: EditTarget): RawNode | null {
  return shownTree(view.file(`screens/${target.screen}.json`), target.state) as RawNode | null;
}

function takenIds(view: View, target: EditTarget): Set<string> {
  return idsOfScreen(view.file(`screens/${target.screen}.json`));
}

function round(value: number): number {
  return Math.round(value);
}

function combine(view: View, parts: Plan[], label: string): PlanOutcome {
  const batch: Op[] = [];
  for (const part of parts) {
    const outcome = part(view);
    if ("refused" in outcome) return { refused: outcome.refused, label };
    batch.push(...outcome.batch);
  }
  return { batch, label };
}

type NodeChanges = (node: Record<string, any>) => FieldChange[];

export interface Created {
  id: string | null;
}

export interface Placement {
  from: Box;
  to: Point;
  parent: [number, number];
  fromParent: [number, number];
}

const AXES: Axis[] = ["x", "y"];

function numberAt(node: Record<string, any>, field: string, key: string): number {
  const value = node[field]?.[key];
  return typeof value === "number" ? value : 0;
}

type Sizes = Partial<Record<"w" | "h", number>>;

function sizeChanges(node: Record<string, any>, sizes: Sizes): FieldChange[] {
  if (sizes.w === undefined && sizes.h === undefined) return [];
  if (!node.size || typeof node.size !== "object") return [{ kind: "set", field: "size", value: { ...sizes } }];
  const changes: FieldChange[] = [];
  if (sizes.w !== undefined) changes.push({ kind: "set", field: "size.w", value: sizes.w });
  if (sizes.h !== undefined) changes.push({ kind: "set", field: "size.h", value: sizes.h });
  return changes;
}

type Pair = [number, number];

interface Kept {
  own: Pair;
  left: Pair | null;
  room: Pair;
  write: [boolean, boolean];
  extra: number;
  reflows: boolean;
  closed: boolean;
}

const HALF_PIXEL = 0.5;
const LAYOUT_STEP = 0.02;
const WIDE_OPEN = -10000;

function differs(a: number, b: number): boolean {
  return Math.abs(a - b) > HALF_PIXEL;
}

function holdsWords(node: Record<string, any>): boolean {
  return node.type === "text" || node.type === "instance" || (Array.isArray(node.children) && node.children.some(holdsWords));
}

function holdsWrap(node: Record<string, any>): boolean {
  return node.layout?.mode === "wrap" || (Array.isArray(node.children) && node.children.some(holdsWrap));
}

function holdsLines(node: Record<string, any>): boolean {
  return holdsWords(node) || holdsWrap(node);
}

function sizeToWrite(node: Record<string, any>, axis: Axis, kept: Kept): number {
  if (axis === "y") return Math.max(1, round(kept.own[1]));
  const width = kept.own[0];
  if (node.type === "text") return Math.max(1, Math.ceil(width)) + kept.extra;
  if (holdsLines(node) && round(width) < width) return Math.ceil(width * 100 + 1) / 100 + kept.extra;
  return Math.max(1, round(width)) + kept.extra;
}

function followsPointer(node: Record<string, any>, axis: Axis): boolean {
  return pinOf(node, axis) === "fill";
}

function hugsItsWidth(node: Record<string, any>): boolean {
  const width = node.size?.w;
  const hugs = width === undefined || width === null || width === "hug";
  return hugs && anchorOf(node, "x") !== "stretch" && (holdsWords(node) || (Array.isArray(node.children) && node.children.length > 0));
}

function roomAt(node: Record<string, any>, x: number, span: number): number {
  const anchor = anchorOf(node, "x");
  if (anchor === "center") return span;
  return anchor === "scale" ? span * (1 - x / 100) : span - x;
}

function hugsAnew(node: Record<string, any>, kept: Kept, x: number): boolean {
  const room = roomAt(node, x, kept.room[0]);
  if (kept.left && Math.abs(room - roomAt(node, numberAt(node, "position", "x"), kept.left[0])) < LAYOUT_STEP) return false;
  return kept.write[0] || holdsWrap(node) || room < kept.own[0] - LAYOUT_STEP;
}

function movedTo(changes: FieldChange[]): number | null {
  for (const change of changes) {
    if (change.kind !== "set") continue;
    if (change.field === "position.x") return change.value as number;
    if (change.field === "position") return (change.value as Point).x;
  }
  return null;
}

function slideChanges(kept: Kept, place: Placement): NodeChanges {
  return (node) => {
    const moved = deltaChanges(place)(node);
    const x = movedTo(moved) ?? numberAt(node, "position", "x");
    if (!hugsAnew(node, kept, x)) return moved;
    const width = sizeToWrite(node, "x", kept);
    const sizes: Sizes = { w: anchorOf(node, "x") === "scale" ? shareOf(width, kept.room[0], true) : width };
    if (kept.reflows) sizes.h = anchorOf(node, "y") === "scale" ? shareOf(kept.own[1], kept.room[1]) : sizeToWrite(node, "y", kept);
    return [...moved, ...sizeChanges(node, sizes)];
  };
}

type Landing = Point | "open" | null;

function keptChanges(kept: Kept, placed: boolean, landing: Landing): NodeChanges {
  return (node) => {
    const open = landing === "open";
    const to = open ? { x: 0, y: 0 } : landing;
    const hugging = to !== null && hugsItsWidth(node);
    const positions: Partial<Record<Axis, number>> = {};
    const sizes: Sizes = {};
    for (const axis of AXES) {
      const anchor = anchorOf(node, axis);
      const at = axis === "x" ? 0 : 1;
      const key = axis === "x" ? "w" : "h";
      const span = kept.room[at];
      const size = sizeToWrite(node, axis, kept);
      const wordy = axis === "x" && holdsLines(node);
      const landed = to ? roundFor(anchor, anchorValue(anchor, axis === "x" ? to.x : to.y, kept.own[at], span)) : null;
      const spot = open && hugging && axis === "x" ? WIDE_OPEN : landed;
      const reaches = spot !== null && followsPointer(node, axis) && Math.abs(span - spot - kept.own[at]) <= (wordy ? LAYOUT_STEP : HALF_PIXEL);
      const reflowed = kept.reflows && positions.x !== undefined && hugsAnew(node, kept, positions.x);
      const write = hugging && !open && axis === "x" ? hugsAnew(node, kept, spot!) : (kept.write[at] || reflowed) && (open || !reaches);
      if (placed && anchor === "stretch") {
        if (write) positions[axis] = Math.floor((span - (wordy ? size : kept.own[at])) * 50) / 100;
        else if (to) positions[axis] = numberAt(node, "position", axis);
        continue;
      }
      if (spot !== null) positions[axis] = spot;
      const next = placed && anchor === "scale" ? shareOf(wordy ? size : kept.own[at], span, wordy) : size;
      if (write && next !== node.size?.[key]) sizes[key] = next;
    }
    const moved = to ? placeChanges(positions.x ?? 0, positions.y ?? 0)(node) : positionChanges(node, positions);
    return [...moved, ...sizeChanges(node, sizes)];
  };
}

function positionChanges(node: Record<string, any>, values: Partial<Record<Axis, number>>): FieldChange[] {
  if (values.x === undefined && values.y === undefined) return [];
  if (!node.position || typeof node.position !== "object") return [{ kind: "set", field: "position", value: { x: values.x ?? 0, y: values.y ?? 0 } }];
  const changes: FieldChange[] = [];
  if (values.x !== undefined) changes.push({ kind: "set", field: "position.x", value: values.x });
  if (values.y !== undefined) changes.push({ kind: "set", field: "position.y", value: values.y });
  return changes;
}

function deltaChanges(place: Placement): NodeChanges {
  return (node) => {
    const values: Partial<Record<Axis, number>> = {};
    for (const axis of AXES) {
      const anchor = anchorOf(node, axis);
      if (pinOf(node, axis)) continue;
      const at = axis === "x" ? 0 : 1;
      const to = axis === "x" ? place.to.x : place.to.y;
      const size = place.from[at + 2];
      const delta = anchorValue(anchor, to, size, place.parent[at]) - anchorValue(anchor, place.from[at], size, place.fromParent[at]);
      const next = roundFor(anchor, numberAt(node, "position", axis) + delta);
      if (next !== numberAt(node, "position", axis)) values[axis] = next;
    }
    return positionChanges(node, values);
  };
}

function placeChanges(x: number, y: number): NodeChanges {
  return (node) => {
    const position = node.position;
    if (!position || typeof position !== "object") return [{ kind: "set", field: "position", value: { x, y, absolute: true } }];
    const changes: FieldChange[] = [];
    if (position.x !== x) changes.push({ kind: "set", field: "position.x", value: x });
    if (position.y !== y) changes.push({ kind: "set", field: "position.y", value: y });
    if (position.absolute !== true) changes.push({ kind: "set", field: "position.absolute", value: true });
    return changes;
  };
}

export function isPlaced(holder: RawNode, node: Record<string, any>): boolean {
  return modeOf(holder) === "none" || node.position?.absolute === true;
}

export interface MoveRequest {
  id: string;
  parent: string;
  anchor: DropAnchor | null;
  place?: Placement;
  shown?: LayoutRequest;
  memo?: Memo;
}

export interface Memo {
  version?: unknown[];
  found?: Map<string, unknown>;
}

function remembered<T>(memo: Memo | undefined, view: View, key: string, measure: () => T): T {
  const version = view.version?.();
  if (!memo || !version) return measure();
  const known = memo.version;
  if (!memo.found || !known || known.length !== version.length || known.some((part, index) => part !== version[index])) {
    memo.version = version;
    memo.found = new Map();
  }
  if (!memo.found.has(key)) memo.found.set(key, measure());
  return memo.found.get(key) as T;
}

export function FRAME_TOO_SMALL(id: string): string {
  return `The frame "${id}" has no room for this layer, so it would disappear. Make the frame larger first.`;
}

export function NOT_ON_SCREEN(id: string): string {
  return `The size of "${id}" on screen could not be measured, so it was not moved. Check that it is shown, then try again.`;
}

function hiddenOnPath(root: RawNode, id: string): string[] {
  if (!findRaw(root, id)) return [];
  const own = root.visible === false ? [root.id] : [];
  if (root.id === id) return own;
  return [...own, ...(root.children ?? []).flatMap((child) => hiddenOnPath(child, id))];
}

function sizeIn(layout: LayoutNode | null, id: string): Pair | null {
  const box = findNode(layout, id)?.box;
  return box ? [box[2], box[3]] : null;
}

function hugsAlong(root: RawNode, holder: RawNode, axis: Axis): boolean {
  const mode = modeOf(holder);
  if (mode === "grid" || (mode === "column") !== (axis === "y")) return false;
  const size = holder.size?.[axis === "x" ? "w" : "h"];
  if (size !== undefined && size !== null && size !== "hug") return false;
  const outer = parentOfRaw(root, holder.id);
  if (!outer) return false;
  if (isPlaced(outer, holder)) return anchorOf(holder, axis) !== "stretch";
  const across = (modeOf(outer) === "column") === (axis === "x");
  return !(across && outer.layout?.align === "stretch");
}

function keepsFill(root: RawNode, node: Record<string, any>, holder: RawNode, axis: Axis): boolean {
  return node.size?.[axis === "x" ? "w" : "h"] === "fill" && !hugsAlong(root, holder, axis);
}

function takesItsLines(node: Record<string, any>): boolean {
  const height = node.size?.h;
  return typeof height !== "number" && height !== "fill" && holdsLines(node);
}

function trySizes(view: View, shown: LayoutRequest, root: RawNode, node: Record<string, any>, request: MoveRequest, placed: boolean, batchFor: (kept: Kept) => Op[]): Kept | null {
  if (!view.trial) return null;
  const reveal = (id: string): Op[] => hiddenOnPath(root, id).map((hidden) => ({ op: "node.set", screen: shown.screen, id: hidden, set: { visible: true } }));
  return view.trial(shown, (lay) => {
    const before = remembered(request.memo, view, `own place of ${request.id}`, () => lay(reveal(request.id)));
    const own = sizeIn(before, request.id);
    const from = parentOfRaw(root, request.id);
    const holder = findRaw(root, request.parent);
    if (!own || !from || !holder) return null;
    const flows = !placed && !isPlaced(from, node);
    const refills = AXES.map((axis) => flows && keepsFill(root, node, holder, axis));
    const left = isPlaced(from, node) ? sizeIn(before, from.id) : null;
    const pointed = (axis: Axis) => request.place !== undefined && followsPointer(node, axis);
    const kept: Kept = { own, left, room: request.place?.parent ?? own, write: [pointed("x"), pointed("y")], extra: 0, reflows: false, closed: false };
    const settle = (next: Kept) => batchFor(next).filter((op) => op.op !== "node.mv");
    let widened = false;
    let tree = lay([...reveal(request.id), ...reveal(request.parent), ...batchFor(kept)]);
    for (;;) {
      const arrived = sizeIn(tree, request.id);
      const room = sizeIn(tree, request.parent);
      if (!arrived || !room) return null;
      kept.room = room;
      const free = (at: 0 | 1) => !kept.write[at] && (refills[at] || (at === 1 && refills[0] && !kept.write[0] && takesItsLines(node)));
      const lost = (at: 0 | 1) => own[at] > 0 && (arrived[at] <= 0 || (!free(at) && differs(arrived[at], own[at])));
      if (lost(0) && !kept.write[0]) kept.write[0] = true;
      else if (lost(1) && kept.write[0] && !widened && arrived[1] > own[1] && holdsWords(node) && !kept.write[1]) {
        widened = true;
        kept.extra = 1;
      } else if (lost(1) && !kept.write[1]) {
        kept.extra = 0;
        kept.write[1] = true;
      } else {
        const share = (at: 0 | 1) => placed && kept.write[at] && anchorOf(node, AXES[at]) === "scale" && room[at] < 1;
        kept.closed = ([0, 1] as const).some((at) => own[at] > 0 && (arrived[at] <= 0 || (lost(at) && share(at))));
        if (request.place && !kept.write[0] && !kept.write[1] && hugsItsWidth(node) && holdsWrap(node)) {
          const fixed = sizeIn(lay(settle({ ...kept, write: [true, false] })), request.id);
          kept.reflows = !!fixed && differs(fixed[1], own[1]);
        }
        return kept;
      }
      tree = lay(settle(kept));
    }
  });
}

function expectSizes(node: Record<string, any>, place: Placement): Kept {
  const own: Pair = [place.from[2], place.from[3]];
  const write = AXES.map((axis, at) => {
    const anchor = anchorOf(node, axis);
    const current = node.size?.[axis === "x" ? "w" : "h"];
    const span = place.parent[at];
    if (anchor === "stretch") return differs(span - 2 * numberAt(node, "position", axis), own[at]);
    if (current === "fill") return followsPointer(node, axis) || differs(span, own[at]);
    return anchor === "scale" && current !== undefined && current !== "hug" && (typeof current !== "number" || differs((current * span) / 100, own[at]));
  }) as [boolean, boolean];
  return { own, left: null, room: place.parent, write, extra: 0, reflows: false, closed: false };
}

function heldByFrame(node: Record<string, any>): boolean {
  return AXES.some((axis) => anchorOf(node, axis) !== "start");
}

function needsItsParent(node: Record<string, any>): boolean {
  const hasContent = node.type === "text" || node.type === "instance" || node.type === "icon" || (Array.isArray(node.children) && node.children.length > 0);
  return (["w", "h"] as const).some((key) => {
    const size = node.size?.[key];
    return size === "fill" || (typeof size !== "number" && !hasContent);
  });
}

export function planMove(target: EditTarget, request: MoveRequest): Plan {
  let seenParent: string | null = null;
  const own: EditTarget = { ...target, node: request.id };
  return (view) => {
    const plain = `move ${request.id}`;
    const root = rootOf(view, target);
    const node = findRaw(root, request.id);
    const holder = findRaw(root, request.parent);
    const from = parentOfRaw(root, request.id);
    if (!root || !node || !holder || !from) return { refused: CHANGED_BY_ANOTHER, label: plain };
    if (seenParent === null) seenParent = from.id;
    else if (seenParent !== from.id) return { refused: CHANGED_BY_ANOTHER, label: plain };
    const refusal = refuseTarget(root, request.id, request.parent);
    if (refusal) return { refused: refusal, label: plain };
    const reparent = from.id !== request.parent;
    const label = reparent ? `move ${request.id} into ${request.parent}` : plain;
    const kids = (holder.children ?? []).filter((child) => child.id !== request.id);
    let index: number | undefined;
    let moves = reparent;
    if (request.anchor) {
      if ("before" in request.anchor) {
        const before = request.anchor.before;
        const at = kids.findIndex((child) => child.id === before);
        if (at < 0) return { refused: CHANGED_BY_ANOTHER, label };
        index = at;
      }
      const current = (from.children ?? []).findIndex((child) => child.id === request.id);
      moves = reparent || (index ?? kids.length) !== current;
    }
    const parts: Plan[] = [];
    if (moves) {
      parts.push(
        planNodeAction(
          target,
          () => (index === undefined ? { kind: "move", id: request.id, parent: request.parent } : { kind: "move", id: request.id, parent: request.parent, index }),
          label,
        ),
      );
    }
    const place = request.place;
    const wasPlaced = isPlaced(from, node);
    const willBePlaced = place !== undefined || isPlaced(holder, node);
    const slides = !moves && wasPlaced === willBePlaced;
    if (slides && !place) return combine(view, parts, label);
    if (slides && place && !(request.shown && hugsItsWidth(node))) return combine(view, [planOf(own, deltaChanges(place), label, "position")], label);
    const withSizes = (kept: Kept, to: Landing) => combine(view, [...parts, planOf(own, keptChanges(kept, willBePlaced, to), label, "position")], label);
    const plainMove = combine(view, parts, label);
    if ("refused" in plainMove) return plainMove;
    const { shown } = request;
    const tried = (kept: Kept) => {
      const outcome = withSizes(kept, place ? "open" : null);
      return "batch" in outcome ? outcome.batch : plainMove.batch;
    };
    const spot = ["grid", "wrap"].includes(modeOf(holder)) ? index : null;
    const measured = shown ? remembered(request.memo, view, JSON.stringify([request.id, request.parent, spot, !!place]), () => trySizes(view, shown, root, node, request, willBePlaced, tried)) : null;
    if (slides && place) return combine(view, [planOf(own, measured ? slideChanges(measured, place) : deltaChanges(place), label, "position")], label);
    if (measured?.closed) return { refused: FRAME_TOO_SMALL(request.parent), label };
    if (measured) return withSizes(measured, place?.to ?? null);
    if (place) return withSizes(expectSizes(node, place), place.to);
    if (shown && (needsItsParent(node) || (wasPlaced !== willBePlaced && heldByFrame(node)))) return { refused: NOT_ON_SCREEN(request.id), label };
    return plainMove;
  };
}

interface AddSpec {
  base: string;
  parent: string;
  at?: Point;
  verb: string;
  label?: string;
  created?: Created;
  node: (id: string, placed: Point | null) => Record<string, unknown>;
}

function withPlace(node: Record<string, unknown>, placed: Point | null): Record<string, unknown> {
  return placed ? { ...node, position: { x: placed.x, y: placed.y, absolute: true } } : node;
}

function container(root: RawNode | null, parent: string, verb: string): { holder: RawNode } | { refusal: PlanOutcome } {
  const holder = findRaw(root, parent);
  if (!holder) return { refusal: { refused: CHANGED_BY_ANOTHER, label: verb } };
  if (holder.type === "instance") return { refusal: { refused: instanceRefusal(parent), label: verb } };
  if (!isContainerType(holder)) return { refusal: { refused: `node "${parent}" cannot hold children`, label: verb } };
  return { holder };
}

export function addPlan(target: EditTarget, spec: AddSpec): Plan {
  return (view) => {
    const root = rootOf(view, target);
    const found = container(root, spec.parent, spec.verb);
    if ("refusal" in found) return found.refusal;
    const holder = found.holder;
    const id = nextFreeId(takenIds(view, target), spec.base);
    if (spec.created) spec.created.id = id;
    const placed = modeOf(holder) === "none" && spec.at ? { x: round(spec.at.x), y: round(spec.at.y) } : null;
    const node = spec.node(id, placed);
    return planNodeAction(target, () => ({ kind: "add", parent: spec.parent, node }), spec.label ?? `${spec.verb} ${id}`)(view);
  };
}

export type DrawType = "frame" | "rect" | "ellipse";

export interface DrawRequest {
  type: DrawType;
  parent: string;
  box: { x: number; y: number; w: number; h: number };
  created?: Created;
}

export function planDraw(target: EditTarget, request: DrawRequest): Plan {
  const { type, box } = request;
  return addPlan(target, {
    base: type,
    parent: request.parent,
    at: { x: box.x, y: box.y },
    verb: "draw",
    created: request.created,
    node: (id, placed) => withPlace({ id, type, size: { w: round(box.w), h: round(box.h) }, fill: type === "frame" ? WHITE : DEFAULT_FILL }, placed),
  });
}

export function planAddText(target: EditTarget, request: { parent: string; at?: Point; text: string; created?: Created }): Plan {
  return addPlan(target, {
    base: "text",
    parent: request.parent,
    at: request.at,
    verb: "add",
    created: request.created,
    node: (id, placed) => withPlace({ id, type: "text", text: request.text }, placed),
  });
}

export function planAddInstance(target: EditTarget, request: { parent: string; at?: Point; component: string; created?: Created }): Plan {
  return addPlan(target, {
    base: request.component,
    parent: request.parent,
    at: request.at,
    verb: "place",
    created: request.created,
    node: (id, placed) => withPlace({ id, type: "instance", component: request.component }, placed),
  });
}

export function planAddIcon(target: EditTarget, request: { parent: string; at?: Point; name: string; created?: Created }): Plan {
  return addPlan(target, {
    base: "icon",
    parent: request.parent,
    at: request.at,
    verb: "add",
    created: request.created,
    node: (id, placed) => withPlace({ id, type: "icon", src: request.name, size: { w: 24, h: 24 } }, placed),
  });
}

export function planAddImage(target: EditTarget, request: { parent: string; at?: Point; created?: Created }): Plan {
  return addPlan(target, {
    base: "image",
    parent: request.parent,
    at: request.at,
    verb: "add",
    created: request.created,
    node: (id, placed) => withPlace({ id, type: "image", src: `placeholder:${seedFor({ id })}`, size: { w: "fill", h: 200 } }, placed),
  });
}

export function planInsertSnippet(target: EditTarget, request: { parent: string; snippet: string; params?: Record<string, unknown>; created?: Created }): Plan {
  return (view) => {
    const verb = "insert";
    if (!isPlainTarget(target)) return { refused: NOT_AVAILABLE_HERE, label: verb };
    const root = rootOf(view, target);
    const found = container(root, request.parent, verb);
    if ("refusal" in found) return found.refusal;
    const id = nextFreeId(takenIds(view, target), request.snippet);
    if (request.created) request.created.id = id;
    const op: Op = { op: "snippet.insert", screen: target.screen, parent: request.parent, snippet: request.snippet, id };
    if (request.params && Object.keys(request.params).length) op.params = request.params;
    return { batch: [op], label: `${verb} ${id}` };
  };
}

export function planDelete(target: EditTarget, options: { cascade: boolean }): Plan {
  const id = target.node;
  return planNodeAction(
    target,
    (view) => {
      const root = rootOf(view, target);
      if (!findRaw(root, id)) return { refused: id.includes(".") ? EDIT_THE_COMPONENT : CHANGED_BY_ANOTHER };
      if (root?.id === id) return { refused: "the root node cannot be removed" };
      return options.cascade ? { kind: "remove", id, cascade: true } : { kind: "remove", id };
    },
    `delete ${id}`,
  );
}

const COPY_OFFSET = 8;

function besideOriginal(root: RawNode | null, id: string, parentSize?: [number, number]): FieldChange[] {
  const node = findRaw(root, id);
  const parent = parentOfRaw(root, id);
  if (!node || !parent || (modeOf(parent) !== "none" && node.position?.absolute !== true)) return [];
  const places = (parent.children ?? []).map((child) => `${numberAt(child, "position", "x")},${numberAt(child, "position", "y")}`);
  for (let step = 1; step <= places.length; step += 1) {
    const changes = nudgeChanges(step * COPY_OFFSET, step * COPY_OFFSET, parentSize)(node);
    if ("refused" in changes || !changes.length) return [];
    const whole = changes.find((change) => change.field === "position");
    const at = (axis: Axis): unknown => {
      if (whole?.kind === "set") return (whole.value as Record<string, unknown>)[axis];
      const change = changes.find((entry) => entry.field === `position.${axis}`);
      return change?.kind === "set" ? change.value : numberAt(node, "position", axis);
    };
    if (!places.includes(`${at("x")},${at("y")}`)) return changes;
  }
  return [];
}

export function planDuplicate(target: EditTarget, parentSize?: [number, number]): Plan {
  const plan = duplicateOf(target);
  return (view) => {
    const outcome = plan(view);
    if ("refused" in outcome || !isPlainTarget(target)) return outcome;
    const newId = outcome.batch.find((op) => op.op === "node.dup")?.newId;
    const set: Record<string, unknown> = {};
    for (const change of besideOriginal(rootOf(view, target), target.node, parentSize)) if (change.kind === "set") set[change.field] = change.value;
    if (typeof newId !== "string" || !Object.keys(set).length) return outcome;
    return { ...outcome, batch: [...outcome.batch, { op: "node.set", screen: target.screen, id: newId, set }] };
  };
}

function duplicateOf(target: EditTarget): Plan {
  const id = target.node;
  return planNodeAction(
    target,
    (view) => {
      const root = rootOf(view, target);
      if (!findRaw(root, id)) return { refused: id.includes(".") ? EDIT_THE_COMPONENT : CHANGED_BY_ANOTHER };
      if (root?.id === id) return { refused: "the root node cannot be duplicated" };
      return { kind: "dup", id, newId: copyId(takenIds(view, target), id) };
    },
    `duplicate ${id}`,
  );
}

export function planRename(target: EditTarget, name: string): Plan {
  const spec: ChangeSpec = (node) => {
    if (name) return node.name === name ? [] : [{ kind: "set", field: "name", value: name }];
    return node.name === undefined ? [] : [{ kind: "unset", field: "name" }];
  };
  return planOf(target, spec, `rename ${target.node}`, "name");
}

export function planText(target: EditTarget, text: string): Plan {
  const spec: ChangeSpec = (node) => (node.text === text ? [] : [{ kind: "set", field: "text", value: text }]);
  return planOf(target, spec, `edit text of ${target.node}`, "text");
}

export function planSetId(target: EditTarget, id: string): Plan {
  const label = `change id of ${target.node}`;
  if (target.state !== null) return () => ({ refused: RENAME_IN_BASE, label });
  const spec: ChangeSpec = () => (id === target.node ? [] : [{ kind: "set", field: "id", value: id }]);
  return planOf(target, spec, label, "id");
}

function hiddenBelowState(view: View, target: EditTarget): boolean {
  if (target.state === null || target.component) return false;
  const file = view.file(`screens/${target.screen}.json`);
  const overrides = file?.states?.[target.state]?.overrides;
  const { next } = dropField(Array.isArray(overrides) ? overrides : [], target.node, "visible", view.node(target.screen, target.node));
  const without = { ...file, states: { [target.state]: { overrides: next } } };
  return stateNodeOf(without, target.state, target.node)?.visible === false;
}

export function planVisible(target: EditTarget, visible: boolean): Plan {
  const named = `${visible ? "show" : "hide"} ${target.node}`;
  return (view) => {
    const spec: ChangeSpec = (node) => {
      if (!visible) return node.visible === false ? [] : [{ kind: "set", field: "visible", value: false }];
      if (node.visible === undefined) return [];
      if (node.visible === false && hiddenBelowState(view, target)) return [{ kind: "set", field: "visible", value: true }];
      return [{ kind: "unset", field: "visible" }];
    };
    return planOf(target, spec, named, "visible")(view);
  };
}

export interface ResizeRequest {
  from: Box;
  to: Box;
  parent: [number, number];
  shown?: LayoutRequest;
  memo?: Memo;
}

function resizeChanges(request: ResizeRequest, free: boolean): NodeChanges {
  return (node) => {
    const { from, to, parent } = request;
    const sizes: Sizes = {};
    const positions: Partial<Record<Axis, number>> = {};
    for (const axis of AXES) {
      const anchor = free ? anchorOf(node, axis) : "start";
      const at = axis === "x" ? 0 : 1;
      const key = axis === "x" ? "w" : "h";
      const grown = to[at + 2] - from[at + 2];
      const limits = limitsOf(node);
      if (anchor === "stretch") {
        if (grown !== 0) {
          const was = numberAt(node, "position", axis);
          const next = stretchInset(axis, was, grown, parent[at], limits);
          if (next !== was) positions[axis] = next;
        }
        continue;
      }
      let trimmed = 0;
      if (grown !== 0) {
        const current = node.size?.[key];
        const stored = typeof current !== "number" ? null : anchor === "scale" ? (current * parent[at]) / 100 : current;
        const before = stored === null ? from[at + 2] : fitAxis(axis, stored, limits);
        const value = fitAxis(axis, before + grown, limits);
        trimmed = grown - (value - before);
        const next = anchor === "scale" ? shareOf(value, parent[at]) : round(value);
        if (next !== current) sizes[key] = next;
      }
      if (free) {
        const start = to[at] === from[at] ? to[at] : to[at] + trimmed;
        const delta = anchorValue(anchor, start, to[at + 2] - trimmed, parent[at]) - anchorValue(anchor, from[at], from[at + 2], parent[at]);
        const was = numberAt(node, "position", axis);
        const next = roundFor(anchor, was + delta);
        if (next !== was) positions[axis] = next;
      }
    }
    const changes: FieldChange[] = [];
    changes.push(...sizeChanges(node, sizes));
    if (positions.x !== undefined || positions.y !== undefined) {
      if (node.position && typeof node.position === "object") {
        if (positions.x !== undefined) changes.push({ kind: "set", field: "position.x", value: positions.x });
        if (positions.y !== undefined) changes.push({ kind: "set", field: "position.y", value: positions.y });
      } else {
        changes.push({ kind: "set", field: "position", value: { x: positions.x ?? 0, y: positions.y ?? 0, absolute: true } });
      }
    }
    return changes;
  };
}

export function planResize(target: EditTarget, request: ResizeRequest): Plan {
  return (view) => {
    const root = rootOf(view, target);
    const node = findRaw(root, target.node);
    const parent = parentOfRaw(root, target.node);
    const free = !!node && !!parent && (modeOf(parent) === "none" || node.position?.absolute === true);
    const label = `resize ${target.node}`;
    let now = request;
    const constrained: Record<string, any> = node ?? {};
    const byFrame = (axis: Axis) => anchorOf(constrained, axis) === "stretch" || anchorOf(constrained, axis) === "scale";
    const { shown } = request;
    if (free && parent && shown && view.trial && AXES.some(byFrame)) {
      const room = remembered(request.memo, view, `room of ${parent.id}`, () => view.trial!(shown, (lay) => sizeIn(lay([]), parent.id)));
      if (room) now = { ...request, parent: room };
      const dragged = (axis: Axis) => request.to[axis === "x" ? 2 : 3] !== request.from[axis === "x" ? 2 : 3];
      if (room && AXES.some((axis) => byFrame(axis) && dragged(axis) && room[axis === "x" ? 0 : 1] < 1)) return { refused: FRAME_TOO_SMALL(parent.id), label };
    }
    return planOf(target, resizeChanges(now, free), label, "size")(view);
  };
}

function nudgeChanges(dx: number, dy: number, parent?: [number, number]): NodeChanges {
  return (node) => {
    const values: Partial<Record<Axis, number>> = {};
    for (const axis of AXES) {
      const step = axis === "x" ? dx : dy;
      if (step === 0) continue;
      const anchor = anchorOf(node, axis);
      if (pinOf(node, axis)) continue;
      const moved = anchor === "end" ? -step : anchor === "scale" ? percentOf(step, parent?.[axis === "x" ? 0 : 1] ?? 100) : step;
      values[axis] = roundFor(anchor, numberAt(node, "position", axis) + moved);
    }
    return positionChanges(node, values);
  };
}

export interface NudgeSeen {
  box: Box;
  shown: LayoutRequest;
}

export function planNudge(target: EditTarget, dx: number, dy: number, parentSize?: [number, number], seen?: NudgeSeen): Plan {
  const label = `nudge ${target.node}`;
  return (view) => {
    const root = rootOf(view, target);
    const node = findRaw(root, target.node);
    const parent = parentOfRaw(root, target.node);
    if (!node || !parent) return { refused: CHANGED_BY_ANOTHER, label };
    if (modeOf(parent) !== "none" && node.position?.absolute !== true) return { refused: AUTO_LAYOUT_PLACES_THIS, label };
    if (seen && parentSize && dx !== 0 && hugsItsWidth(node)) {
      const [x, y] = seen.box;
      const place: Placement = { from: seen.box, to: { x: x + dx, y: y + dy }, parent: parentSize, fromParent: parentSize };
      const outcome = planMove(target, { id: target.node, parent: parent.id, anchor: null, place, shown: seen.shown })(view);
      return { ...outcome, label };
    }
    return planOf(target, nudgeChanges(dx, dy, parentSize), label, "position")(view);
  };
}

export interface InstanceChild {
  owner: RawNode;
  path: string[];
}

export function instanceChildOf(root: RawNode | null, id: string): InstanceChild | null {
  for (let at = id.indexOf("."); at >= 0; at = id.indexOf(".", at + 1)) {
    const owner = findRaw(root, id.slice(0, at));
    if (owner?.type === "instance") return { owner, path: id.slice(at + 1).split(".") };
  }
  return null;
}

function componentChild(view: View, owner: RawNode, path: string[]): RawNode | null {
  const component = typeof owner.component === "string" ? view.file(`components/${owner.component}.json`) : null;
  let node: RawNode | null = component && typeof component === "object" ? (component.base as RawNode | null) : null;
  for (const segment of path) {
    if (!node || node.type === "instance") return null;
    node = (node.children ?? []).find((child) => child.id === segment) ?? null;
  }
  return node;
}

export function boundProp(view: View, root: RawNode | null, id: string): { owner: RawNode; prop: string; child: string; align?: unknown } | "refused" | null {
  const found = instanceChildOf(root, id);
  if (!found) return null;
  const child = componentChild(view, found.owner, found.path);
  const bound = child && child.type === "text" && typeof child.text === "string" ? BOUND_TEXT.exec(child.text) : null;
  if (!bound) return "refused";
  return { owner: found.owner, prop: bound[1], child: found.path[found.path.length - 1], align: child?.align };
}

export function planPropText(target: EditTarget, text: string): Plan {
  let wasBound = false;
  const gone = (label: string): PlanOutcome => ({ refused: wasBound ? CHANGED_BY_ANOTHER : EDIT_THE_COMPONENT, label });
  return (view) => {
    const label = `edit ${target.node}`;
    const root = rootOf(view, target);
    const found = instanceChildOf(root, target.node);
    if (!found) return { refused: CHANGED_BY_ANOTHER, label };
    const bound = boundProp(view, root, target.node);
    if (bound === "refused" || bound === null) return gone(label);
    wasBound = true;
    const own: EditTarget = { ...target, node: bound.owner.id };
    return planOf(own, [{ kind: "set", field: `props.${bound.prop}`, value: text }], `edit ${bound.child} of ${bound.owner.id}`, `props.${bound.prop}`)(view);
  };
}
