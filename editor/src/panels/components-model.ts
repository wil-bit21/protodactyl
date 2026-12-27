import { signal } from "@preact/signals";
import type { Op } from "../api";
import type { Plan, View } from "../ops";
import { CHANGED_BY_ANOTHER } from "../refusal";
import { componentPath, findBaseNode } from "../component-target";

type Raw = Record<string, any>;

export const SCHEMA = "protodactyl/1";
export const NEW_COMPONENT_ID = "new-component";
export const PROP_TYPES = ["text", "boolean", "number", "icon", "color"];

export interface ComponentFocus {
  component: string | null;
  node: string | null;
  cell: number;
}

export const componentFocus = signal<ComponentFocus>({ component: null, node: null, cell: 0 });

export function focusNode(component: string, node: string | null, cell = 0): void {
  componentFocus.value = { component, node, cell };
}

export function componentIds(files: Record<string, unknown> | undefined): string[] {
  return Object.keys(files ?? {})
    .map((path) => /^components\/(.+)\.json$/.exec(path)?.[1])
    .filter((id): id is string => id !== undefined)
    .sort();
}

export function slugOf(text: string): string {
  return text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

export function parseValues(text: string): unknown[] {
  return text
    .split(",")
    .map((entry) => entry.trim())
    .filter((entry) => entry !== "")
    .map((entry) => {
      if (entry === "true") return true;
      if (entry === "false") return false;
      const number = Number(entry);
      return Number.isFinite(number) ? number : entry;
    });
}

export function parseDefault(type: string, text: string): unknown {
  const trimmed = text.trim();
  if (type === "boolean") return trimmed === "true";
  if (type === "number") return trimmed === "" ? 0 : Number(trimmed);
  if (type === "icon") return trimmed === "" ? null : trimmed;
  if (type === "color") return trimmed === "" ? "{color.primary}" : trimmed;
  return text;
}

export function baseIdOf(id: string, baseRoot: string): { cell: number; node: string } | null {
  const match = /^v(\d+)(?:\.(.+))?$/.exec(id);
  if (!match) return null;
  return { cell: Number(match[1]), node: match[2] ?? baseRoot };
}

export function uniqueId(view: View, wanted: string): string {
  const taken = (id: string) => view.file(`components/${id}.json`) != null;
  if (!taken(wanted)) return wanted;
  for (let suffix = 2; ; suffix += 1) {
    const candidate = `${wanted}-${suffix}`;
    if (!taken(candidate)) return candidate;
  }
}

export function emptyComponent(id: string): Raw {
  return { schema: SCHEMA, id, base: { id, type: "frame", size: { w: 160, h: 48 } } };
}

export function planNewComponent(): Plan {
  return (view) => {
    const id = uniqueId(view, NEW_COMPONENT_ID);
    return { batch: [{ op: "component.add", component: emptyComponent(id) }], label: `add component ${id}` };
  };
}

function locate(root: Raw | undefined, id: string): { node: Raw; parent: Raw; index: number } | null {
  if (!root || typeof root !== "object") return null;
  const children: Raw[] = Array.isArray(root.children) ? root.children : [];
  for (let index = 0; index < children.length; index += 1) {
    if (children[index].id === id) return { node: children[index], parent: root, index };
    const found = locate(children[index], id);
    if (found) return found;
  }
  return null;
}

export function planNewFromSelection(screen: string, nodeId: string): Plan {
  let seen: string | null = null;
  return (view) => {
    const file = view.file(`screens/${screen}.json`);
    const failed = { refused: CHANGED_BY_ANOTHER, label: `make component from ${nodeId}` };
    if (!file || typeof file !== "object") return failed;
    if (file.root?.id === nodeId) return { refused: "The screen's root cannot become a component.", label: failed.label };
    const found = locate(file.root, nodeId);
    if (!found) return failed;
    const { node, parent, index } = found;
    const wanted = (typeof node.name === "string" ? slugOf(node.name) : "") || slugOf(String(node.id));
    const id = uniqueId(view, wanted || NEW_COMPONENT_ID);
    const label = `make component ${id} from ${nodeId}`;
    const signature = JSON.stringify(node);
    if (seen === null) seen = signature;
    else if (seen !== signature) return { refused: CHANGED_BY_ANOTHER, label };
    const batch: Op[] = [
      { op: "component.add", component: { schema: SCHEMA, id, base: { ...structuredClone(node), id } } },
      { op: "node.rm", screen, id: nodeId },
      { op: "node.add", screen, parent: String(parent.id), index, node: { id: nodeId, type: "instance", component: id } },
    ];
    return { batch, label };
  };
}

function mapPlan(id: string, label: string, noun: "variants" | "props", name: string, build: (current: Raw | undefined, exists: boolean) => { set: Record<string, unknown> } | { refused: string }): Plan {
  return (view) => {
    const file = view.file(`components/${id}.json`);
    if (!file || typeof file !== "object") return { refused: CHANGED_BY_ANOTHER, label };
    const map = file[noun] && typeof file[noun] === "object" ? (file[noun] as Raw) : undefined;
    const outcome = build(map, map !== undefined && name in map);
    if ("refused" in outcome) return { refused: outcome.refused, label };
    return { batch: [{ op: "component.set", id, set: outcome.set }], label };
  };
}

function addEntry(id: string, noun: "variants" | "props", singular: string, name: string, value: unknown): Plan {
  const label = `add ${singular} ${name} to ${id}`;
  let existedAtFirst: boolean | null = null;
  return mapPlan(id, label, noun, name, (_map, exists) => {
    if (existedAtFirst === null) existedAtFirst = exists;
    if (exists) return { refused: existedAtFirst ? `A ${singular} named ${name} already exists.` : CHANGED_BY_ANOTHER };
    return { set: { [`${noun}.${name}`]: value } };
  });
}

function removeEntry(id: string, noun: "variants" | "props", singular: string, name: string): Plan {
  const label = `remove ${singular} ${name} from ${id}`;
  let seen: string | null = null;
  return mapPlan(id, label, noun, name, (map, exists) => {
    if (!map || !exists) return { refused: CHANGED_BY_ANOTHER };
    const signature = JSON.stringify(map[name]);
    if (seen === null) seen = signature;
    else if (seen !== signature) return { refused: CHANGED_BY_ANOTHER };
    return { set: { [noun]: Object.fromEntries(Object.entries(map).filter(([key]) => key !== name)) } };
  });
}

export function planAddVariant(id: string, name: string, values: unknown[]): Plan {
  return addEntry(id, "variants", "variant", name, values);
}

export function planRemoveVariant(id: string, name: string): Plan {
  return removeEntry(id, "variants", "variant", name);
}

export function planAddProp(id: string, name: string, type: string, value: unknown): Plan {
  return addEntry(id, "props", "prop", name, { type, default: value });
}

export function planRemoveProp(id: string, name: string): Plan {
  return removeEntry(id, "props", "prop", name);
}

export function removeComponentBatch(id: string): { batch: Op[]; label: string } {
  return { batch: [{ op: "component.rm", id }], label: `remove component ${id}` };
}

export function previewKey(view: View, id: string, mode: string | null): string {
  const seen = new Set<string>();
  const parts: string[] = [];
  const visit = (name: string) => {
    if (seen.has(name)) return;
    seen.add(name);
    const text = JSON.stringify(view.file(componentPath(name)) ?? null);
    parts.push(text);
    for (const match of text.matchAll(/"component":"([^"]+)"/g)) visit(match[1]);
  };
  visit(id);
  parts.push(JSON.stringify(view.file("tokens.json") ?? null), mode ?? "");
  return parts.join("\u0001");
}

export function baseOf(view: View, id: string): Raw | null {
  const base = view.file(`components/${id}.json`)?.base;
  return base && typeof base === "object" ? base : null;
}

export function hasNode(view: View, id: string, node: string): boolean {
  return findBaseNode(baseOf(view, id), node) !== null;
}
