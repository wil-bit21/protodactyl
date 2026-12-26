import type { Op } from "./api";
import { type EditRoute, type EditTarget, type FieldChange, registerEditRoute } from "./edit-target";
import type { PlanOutcome, View } from "./ops";
import { CHANGED_BY_ANOTHER } from "./refusal";

type Raw = Record<string, any>;

export function componentPath(id: string): string {
  return `components/${id}.json`;
}

export function indexPathOf(base: Raw | null | undefined, id: string): string | null {
  if (!base || typeof base !== "object") return null;
  const walk = (node: Raw, path: string): string | null => {
    if (node.id === id) return path;
    const children: Raw[] = Array.isArray(node.children) ? node.children : [];
    for (let index = 0; index < children.length; index += 1) {
      const found = walk(children[index], `${path}.children.${index}`);
      if (found) return found;
    }
    return null;
  };
  return walk(base, "base");
}

export function findBaseNode(base: Raw | null | undefined, id: string): Raw | null {
  if (!base || typeof base !== "object") return null;
  if (base.id === id) return base;
  for (const child of Array.isArray(base.children) ? base.children : []) {
    const found = findBaseNode(child, id);
    if (found) return found;
  }
  return null;
}

const DEFAULT_ON_UNSET: [RegExp, unknown][] = [
  [/^stroke\.align$/, "inside"],
  [/^stroke\.dash$/, []],
  [/^effects$/, []],
  [/^safeArea$/, []],
  [/^position\.absolute$/, false],
  [/^scroll\.[xy]$/, 0],
  [/^compare\.ignore$/, false],
  [/^fill\.style$/, "photo"],
  [/^platformSet$/, {}],
];

const MAP_ENTRY = /^(variant|props)\.(.+)$/;

function tailOf(node: Raw, field: string): unknown {
  let value: any = node;
  for (const part of field.split(".")) value = value?.[part];
  return value;
}

function unsetEntry(path: string, node: Raw, field: string): { key: string; value: unknown } | null {
  const entry = MAP_ENTRY.exec(field);
  if (entry) {
    const map = node[entry[1]];
    if (!map || typeof map !== "object" || !(entry[2] in map)) return null;
    const rest = Object.fromEntries(Object.entries(map).filter(([name]) => name !== entry[2]));
    return { key: `${path}.${entry[1]}`, value: rest };
  }
  const fallback = DEFAULT_ON_UNSET.find(([pattern]) => pattern.test(field));
  const current = tailOf(node, field);
  if (fallback) {
    const empty = Array.isArray(fallback[1]) ? Array.isArray(current) && current.length === 0 : current === fallback[1];
    return current === undefined || empty ? null : { key: `${path}.${field}`, value: fallback[1] };
  }
  return current === undefined || current === null ? null : { key: `${path}.${field}`, value: null };
}

function planComponent(view: View, target: EditTarget, changes: FieldChange[], label: string): PlanOutcome {
  const id = target.component ?? "";
  const file = view.file(componentPath(id));
  const path = indexPathOf(file?.base, target.node);
  const node = findBaseNode(file?.base, target.node);
  if (!path || !node) return { refused: CHANGED_BY_ANOTHER, label };
  const set: Record<string, unknown> = {};
  for (const change of changes) {
    if (change.kind === "set") {
      set[`${path}.${change.field}`] = change.value;
      continue;
    }
    const entry = unsetEntry(path, node, change.field);
    if (entry) set[entry.key] = entry.value;
  }
  if (!Object.keys(set).length) return { batch: [], label };
  const batch: Op[] = [{ op: "component.set", id, set }];
  return { batch, label };
}

export const componentRoute: EditRoute = {
  claims: (target) => typeof target.component === "string" && target.component !== "",
  node: (view, target) => findBaseNode(view.file(componentPath(target.component ?? ""))?.base, target.node),
  plan: planComponent,
};

registerEditRoute(componentRoute);
