import type { Box, LayoutNode } from "../panels/geometry";

export const EDIT_THE_COMPONENT = "edit the component, or detach the instance";

export interface RawNode {
  id: string;
  type?: string;
  component?: string;
  layout?: { mode?: string; align?: string };
  constraints?: { h?: string; v?: string } | null;
  position?: { x?: number; y?: number; absolute?: boolean };
  scroll?: unknown;
  children?: RawNode[];
  [key: string]: any;
}

export interface Point {
  x: number;
  y: number;
}

export interface Line {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export type DropAnchor = { before: string } | { end: true };

export type DropResult =
  | { kind: "reorder"; parent: string; anchor: DropAnchor; index: number; line: Line | null; container: Box }
  | { kind: "free"; parent: string; x: number; y: number; container: Box }
  | { kind: "refused"; reason: string; node?: string };

export interface DropInput {
  raw: RawNode;
  layout: LayoutNode;
  dragged: string;
  point: Point;
  grab: Point;
  free: boolean;
}

export function instanceRefusal(id: string): string {
  return `Cannot drop into the instance "${id}": ${EDIT_THE_COMPONENT}`;
}

export function findRaw(root: RawNode | null | undefined, id: string): RawNode | null {
  if (!root) return null;
  if (root.id === id) return root;
  for (const child of root.children ?? []) {
    const found = findRaw(child, id);
    if (found) return found;
  }
  return null;
}

export function parentOfRaw(root: RawNode | null | undefined, id: string): RawNode | null {
  if (!root) return null;
  for (const child of root.children ?? []) {
    if (child.id === id) return root;
    const found = parentOfRaw(child, id);
    if (found) return found;
  }
  return null;
}

export function modeOf(node: RawNode): string {
  return node.layout?.mode ?? "row";
}

export function isContainerType(node: RawNode): boolean {
  return node.type === "frame" || node.type === "group";
}

export function refuseTarget(root: RawNode, dragged: string, parent: string): string | null {
  if (root.id === dragged) return "the root node cannot be moved";
  const holder = findRaw(root, parent);
  if (!holder) return parent.includes(".") ? instanceRefusal(parent.split(".")[0]) : null;
  if (holder.type === "instance") return instanceRefusal(parent);
  const moving = findRaw(root, dragged);
  if (moving && findRaw(moving, parent)) return `cannot move "${dragged}" into itself or one of its descendants`;
  return null;
}

function inside(box: Box, point: Point): boolean {
  return point.x >= box[0] && point.x < box[0] + box[2] && point.y >= box[1] && point.y < box[1] + box[3];
}

function centreOf(box: Box): Point {
  return { x: box[0] + box[2] / 2, y: box[1] + box[3] / 2 };
}

function indexRaw(root: RawNode): Map<string, RawNode> {
  const map = new Map<string, RawNode>();
  const walk = (node: RawNode) => {
    map.set(node.id, node);
    for (const child of node.children ?? []) walk(child);
  };
  walk(root);
  return map;
}

function chainAt(layout: LayoutNode, point: Point, skip: string, index: Map<string, RawNode>): LayoutNode[] {
  if (layout.id === skip || !inside(layout.box, point)) return [];
  const chain = [layout];
  let node = layout;
  for (;;) {
    const raw = index.get(node.id);
    if (!raw || raw.type === "instance") break;
    let next: LayoutNode | null = null;
    for (let at = node.children.length - 1; at >= 0; at -= 1) {
      const child = node.children[at];
      if (child.id !== skip && inside(child.box, point)) {
        next = child;
        break;
      }
    }
    if (!next) break;
    chain.push(next);
    node = next;
  }
  return chain;
}

interface Entry {
  id: string;
  box: Box;
}

function nearestEntry(entries: Entry[], point: Point): Entry | null {
  let best: Entry | null = null;
  let distance = Infinity;
  for (const entry of entries) {
    const centre = centreOf(entry.box);
    const gap = Math.hypot(centre.x - point.x, centre.y - point.y);
    if (gap < distance) {
      distance = gap;
      best = entry;
    }
  }
  return best;
}

function lineBefore(mode: string, container: Box, entry: Entry): Line {
  if (mode === "column") return { x1: container[0], y1: entry.box[1], x2: container[0] + container[2], y2: entry.box[1] };
  if (mode === "row") return { x1: entry.box[0], y1: container[1], x2: entry.box[0], y2: container[1] + container[3] };
  return { x1: entry.box[0], y1: entry.box[1], x2: entry.box[0], y2: entry.box[1] + entry.box[3] };
}

function lineAfter(mode: string, container: Box, entry: Entry): Line {
  if (mode === "column") return { x1: container[0], y1: entry.box[1] + entry.box[3], x2: container[0] + container[2], y2: entry.box[1] + entry.box[3] };
  if (mode === "row") return { x1: entry.box[0] + entry.box[2], y1: container[1], x2: entry.box[0] + entry.box[2], y2: container[1] + container[3] };
  return { x1: entry.box[0] + entry.box[2], y1: entry.box[1], x2: entry.box[0] + entry.box[2], y2: entry.box[1] + entry.box[3] };
}

function reorderIn(container: LayoutNode, holder: RawNode, dragged: string, point: Point, forced?: DropAnchor): DropResult {
  const mode = modeOf(holder);
  const kids = (holder.children ?? []).filter((child) => child.id !== dragged);
  const boxes = new Map(container.children.map((child) => [child.id, child.box] as const));
  const entries: Entry[] = kids.flatMap((kid) => {
    const box = boxes.get(kid.id);
    return box ? [{ id: kid.id, box }] : [];
  });
  let anchor: DropAnchor = { end: true };
  let line: Line | null = null;
  if (forced) {
    anchor = forced;
    const entry = "before" in forced ? entries.find((candidate) => candidate.id === forced.before) : entries.at(-1);
    if (entry) line = "before" in forced ? lineBefore(mode, container.box, entry) : lineAfter(mode, container.box, entry);
  } else if (mode === "column" || mode === "row") {
    const key = mode === "column" ? "y" : "x";
    const before = entries.find((entry) => centreOf(entry.box)[key] > point[key]);
    if (before) {
      anchor = { before: before.id };
      line = lineBefore(mode, container.box, before);
    } else if (entries.length) {
      line = lineAfter(mode, container.box, entries[entries.length - 1]);
    }
  } else {
    const hit = entries.find((entry) => inside(entry.box, point)) ?? nearestEntry(entries, point);
    if (hit) {
      const first = point.x < centreOf(hit.box).x;
      const next = kids[kids.findIndex((kid) => kid.id === hit.id) + 1];
      if (first) {
        anchor = { before: hit.id };
        line = lineBefore(mode, container.box, hit);
      } else {
        if (next) anchor = { before: next.id };
        line = lineAfter(mode, container.box, hit);
      }
    }
  }
  const index = "before" in anchor ? kids.findIndex((kid) => kid.id === anchor.before) : kids.length;
  return { kind: "reorder", parent: holder.id, anchor, index: index < 0 ? kids.length : index, line, container: container.box };
}

function placeIn(container: LayoutNode, holder: RawNode, input: DropInput): DropResult {
  const scroll = container.scroll;
  return {
    kind: "free",
    parent: holder.id,
    x: input.point.x - input.grab.x - container.box[0] + (scroll?.x ?? 0),
    y: input.point.y - input.grab.y - container.box[1] + (scroll?.y ?? 0),
    container: container.box,
  };
}

export interface ContainerHit {
  container: LayoutNode;
  holder: RawNode;
}

export function containerAt(raw: RawNode, layout: LayoutNode, point: Point): ContainerHit | null {
  const index = indexRaw(raw);
  const chain = chainAt(layout, point, "", index);
  for (let at = chain.length - 1; at >= 0; at -= 1) {
    const holder = index.get(chain[at].id);
    if (holder && isContainerType(holder)) return { container: chain[at], holder };
  }
  return null;
}

export function dropTarget(input: DropInput): DropResult {
  const index = indexRaw(input.raw);
  const chain = chainAt(input.layout, input.point, input.dragged, index);
  const last = chain.at(-1);
  if (!last) return { kind: "refused", reason: "Drop inside the screen" };
  const lastRaw = index.get(last.id);
  if (!lastRaw) return { kind: "refused", reason: instanceRefusal(last.id.split(".")[0]), node: last.id.split(".")[0] };
  let container = last;
  let holder = lastRaw;
  if (lastRaw.type === "instance" || !isContainerType(lastRaw)) {
    const up = chain.at(-2);
    const upRaw = up ? index.get(up.id) : undefined;
    if (!up || !upRaw) return { kind: "refused", reason: instanceRefusal(lastRaw.id), node: lastRaw.id };
    container = up;
    holder = upRaw;
    if (lastRaw.type === "instance" && !input.free && modeOf(holder) !== "none") {
      const axis = modeOf(holder) === "row" ? 0 : 1;
      const t = (input.point[axis === 0 ? "x" : "y"] - last.box[axis]) / (last.box[axis + 2] || 1);
      if (t < 0.25) return reorderIn(container, holder, input.dragged, input.point, { before: lastRaw.id });
      if (t > 0.75) {
        const kids = (holder.children ?? []).filter((child) => child.id !== input.dragged);
        const next = kids[kids.findIndex((kid) => kid.id === lastRaw.id) + 1];
        return reorderIn(container, holder, input.dragged, input.point, next ? { before: next.id } : { end: true });
      }
      return { kind: "refused", reason: instanceRefusal(lastRaw.id), node: lastRaw.id };
    }
  }
  if (input.free || modeOf(holder) === "none") return placeIn(container, holder, input);
  return reorderIn(container, holder, input.dragged, input.point);
}
