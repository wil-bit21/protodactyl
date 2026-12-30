import { findRaw, instanceRefusal, isContainerType, parentOfRaw, refuseTarget, type DropAnchor, type RawNode } from "../tools/drop";
import type { LayoutNode } from "./geometry";

export interface Row {
  id: string;
  depth: number;
  node: LayoutNode;
  hasChildren: boolean;
  expanded: boolean;
  hidden: boolean;
}

function hiddenNode(raw: RawNode): LayoutNode {
  return {
    id: raw.id,
    type: typeof raw.type === "string" ? raw.type : "frame",
    box: [0, 0, 0, 0],
    size: { w: 0, h: 0 },
    resolved: {},
    tokens: {},
    hidden: true,
    children: (raw.children ?? []).map(hiddenNode),
  };
}

export function mergeHidden(node: LayoutNode, raw: RawNode | null | undefined): LayoutNode {
  if (!raw || raw.id !== node.id || raw.type === "instance" || !raw.children?.length) return node;
  const shown = new Map(node.children.map((child) => [child.id, child] as const));
  const children: LayoutNode[] = [];
  for (const entry of raw.children) {
    const child = shown.get(entry.id);
    children.push(child ? mergeHidden(child, entry) : hiddenNode(entry));
    shown.delete(entry.id);
  }
  children.push(...shown.values());
  return { ...node, children };
}

export function indexRawNames(root: RawNode | null | undefined): Map<string, RawNode> {
  const index = new Map<string, RawNode>();
  const walk = (node: RawNode) => {
    index.set(node.id, node);
    for (const child of node.children ?? []) walk(child);
  };
  if (root) walk(root);
  return index;
}

export type DropZone = "before" | "after" | "into";

export type RowDrop = { noop: true } | { refused: string; node?: string } | { parent: string; anchor: DropAnchor };

export function zoneFor(fraction: number, kind: "container" | "leaf"): DropZone {
  if (kind === "leaf") return fraction < 0.5 ? "before" : "after";
  if (fraction < 0.25) return "before";
  if (fraction > 0.75) return "after";
  return "into";
}

export function dropForRow(root: RawNode, dragged: string, targetId: string, zone: DropZone): RowDrop {
  if (targetId === dragged) return { noop: true };
  if (zone === "into") {
    const refusal = refuseTarget(root, dragged, targetId);
    return refusal ? { refused: refusal, node: targetId } : { parent: targetId, anchor: { end: true } };
  }
  const sibling = findRaw(root, targetId);
  const parent = parentOfRaw(root, targetId);
  if (!sibling || !parent) {
    if (targetId.includes(".")) return { refused: instanceRefusal(targetId.split(".")[0]), node: targetId.split(".")[0] };
    return { refused: "Drop inside the screen" };
  }
  const refusal = refuseTarget(root, dragged, parent.id);
  if (refusal) return { refused: refusal, node: parent.id };
  if (zone === "before") return { parent: parent.id, anchor: { before: targetId } };
  const kids = (parent.children ?? []).filter((child) => child.id !== dragged);
  const next = kids[kids.findIndex((child) => child.id === targetId) + 1];
  return { parent: parent.id, anchor: next ? { before: next.id } : { end: true } };
}

export function rowKind(raw: RawNode | undefined): "container" | "leaf" {
  return raw && (isContainerType(raw) || raw.type === "instance") ? "container" : "leaf";
}

export type NavKey = "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight";

export interface NavResult {
  select?: string;
  collapse?: string;
  expand?: string;
}

interface RawOverrideNode {
  id?: string;
  children?: RawOverrideNode[];
}

interface RawScreenStates {
  root?: RawOverrideNode;
  states?: Record<string, { overrides?: { op?: string; node?: RawOverrideNode }[] }>;
}

export function addedIds(screen: RawScreenStates | undefined, state: string | null): Set<string> {
  const ids = new Set<string>();
  if (!screen || !state) return ids;
  const base = new Set<string>();
  const index = (node: RawOverrideNode | undefined) => {
    if (!node) return;
    if (node.id) base.add(node.id);
    for (const child of node.children ?? []) index(child);
  };
  index(screen.root);
  const collect = (node: RawOverrideNode | undefined, skipBase: boolean) => {
    if (!node) return;
    if (node.id && !(skipBase && base.has(node.id))) ids.add(node.id);
    for (const child of node.children ?? []) collect(child, skipBase);
  };
  for (const entry of screen.states?.[state]?.overrides ?? []) {
    if (entry.op === "add") collect(entry.node, false);
    else if (entry.op === "replace") collect(entry.node, true);
  }
  return ids;
}

export function parentsOf(root: LayoutNode, id: string): string[] | null {
  if (root.id === id) return [];
  for (const child of root.children) {
    const found = parentsOf(child, id);
    if (found) return [root.id, ...found];
  }
  return null;
}

export function isInstanceChild(id: string): boolean {
  return id.includes(".");
}

export function visibleRows(root: LayoutNode, collapsed: ReadonlySet<string>): Row[] {
  const rows: Row[] = [];
  const walk = (node: LayoutNode, depth: number) => {
    const expanded = !collapsed.has(node.id);
    rows.push({ id: node.id, depth, node, hasChildren: node.children.length > 0, expanded, hidden: node.hidden === true });
    if (expanded) for (const child of node.children) walk(child, depth + 1);
  };
  walk(root, 0);
  return rows;
}

export function keyNavigate(rows: Row[], collapsed: ReadonlySet<string>, current: string | null, key: NavKey): NavResult {
  if (!rows.length) return {};
  const index = current === null ? -1 : rows.findIndex((row) => row.id === current);
  if (index === -1) return { select: rows[0].id };
  const row = rows[index];
  if (key === "ArrowDown") return { select: rows[Math.min(rows.length - 1, index + 1)].id };
  if (key === "ArrowUp") return { select: rows[Math.max(0, index - 1)].id };
  if (key === "ArrowRight") {
    if (!row.hasChildren) return {};
    if (collapsed.has(row.id)) return { expand: row.id };
    return { select: rows[index + 1].id };
  }
  if (row.hasChildren && !collapsed.has(row.id)) return { collapse: row.id };
  for (let back = index - 1; back >= 0; back -= 1) {
    if (rows[back].depth < row.depth) return { select: rows[back].id };
  }
  return {};
}
