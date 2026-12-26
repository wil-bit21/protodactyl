import { findNode } from "./state-overrides";
import { collectIds } from "./tools/ids";

type Raw = Record<string, any>;

function clone<T>(value: T): T {
  return value === undefined ? value : (JSON.parse(JSON.stringify(value)) as T);
}

function setPath(node: Raw, key: string, value: unknown): void {
  const parts = key.split(".");
  let current: any = node;
  for (let at = 0; at < parts.length - 1; at += 1) {
    let next = current[parts[at]];
    if (next === null || next === undefined) {
      if (value === null || Array.isArray(current)) return;
      next = {};
      current[parts[at]] = next;
    }
    if (typeof next !== "object") return;
    current = next;
  }
  const leaf = parts[parts.length - 1];
  if (value === null && !Array.isArray(current)) delete current[leaf];
  else current[leaf] = clone(value);
}

function parentOf(node: Raw, id: string): Raw | null {
  for (const child of Array.isArray(node.children) ? node.children : []) {
    if (child?.id === id) return node;
    const found = parentOf(child, id);
    if (found) return found;
  }
  return null;
}

function applyOverride(root: Raw, override: Raw): void {
  const op = override.op ?? "set";
  if (op === "set") {
    const node = findNode(root, override.target);
    if (!node) return;
    for (const [key, value] of Object.entries(override.set ?? {})) setPath(node, key, value);
  } else if (op === "add") {
    const parent = findNode(root, override.target);
    if (!parent || !override.node) return;
    if (!Array.isArray(parent.children)) parent.children = [];
    const index = typeof override.index === "number" ? Math.min(override.index, parent.children.length) : parent.children.length;
    parent.children.splice(index, 0, clone(override.node));
  } else if (op === "remove") {
    const parent = parentOf(root, override.target);
    if (parent) parent.children = parent.children.filter((child: Raw) => child.id !== override.target);
  } else if (op === "replace") {
    const parent = parentOf(root, override.target);
    if (!parent || !override.node) return;
    parent.children = parent.children.map((child: Raw) => (child.id === override.target ? clone(override.node) : child));
  }
}

export function resolveStateTree(file: Raw | null | undefined, state: string): Raw | null {
  const found = file?.states?.[state];
  if (!file?.root || !found || typeof found !== "object") return null;
  const tree = clone(file.root) as Raw;
  for (const override of Array.isArray(found.overrides) ? found.overrides : []) applyOverride(tree, override);
  return tree;
}

export function stateNodeOf(file: Raw | null | undefined, state: string, id: string): Raw | null {
  return findNode(resolveStateTree(file, state), id);
}

export function shownTree(file: Raw | null | undefined, state: string | null): Raw | null {
  const base = file && typeof file === "object" && file.root ? (file.root as Raw) : null;
  return state === null ? base : (resolveStateTree(file, state) ?? base);
}

export function idsOfScreen(file: Raw | null | undefined): Set<string> {
  const ids = collectIds(file?.root);
  for (const state of Object.values<Raw>(file?.states ?? {})) {
    for (const override of Array.isArray(state?.overrides) ? state.overrides : []) {
      for (const id of collectIds(override?.node)) ids.add(id);
    }
  }
  return ids;
}
