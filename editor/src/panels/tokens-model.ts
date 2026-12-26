import type { Op } from "../api";
import { SHADOW_BLUR, SHADOW_COLOR, SHADOW_SPREAD, SHADOW_X, SHADOW_Y } from "../defaults";
import type { Plan } from "../ops";
import { CHANGED_BY_ANOTHER } from "../refusal";

type Raw = Record<string, any>;

export const TOKEN_KINDS = ["color", "dimension", "number", "typography", "fontFamily", "fontWeight", "duration", "shadow"];

const NUMBER_KINDS = new Set(["dimension", "number", "duration"]);
const JSON_KINDS = new Set(["typography", "shadow"]);
const ALIAS = /^\{([a-z0-9]+(?:-[a-z0-9]+)*(?:\.[a-z0-9]+(?:-[a-z0-9]+)*)*)\}$/;

export interface TokenRow {
  path: string;
  group: string;
  name: string;
  kind: string;
  values: Record<string, unknown>;
  single: boolean;
}

export interface TokenGroup {
  path: string;
  name: string;
  depth: number;
  count: number;
}

export interface TokenTable {
  modes: string[];
  rows: TokenRow[];
  groups: TokenGroup[];
}

function isObject(value: unknown): value is Raw {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function modesOfFile(file: unknown): string[] {
  const modes = isObject(file) ? file.$modes : undefined;
  return Array.isArray(modes) ? modes.filter((mode): mode is string => typeof mode === "string") : [];
}

export function readTokens(file: unknown): TokenTable {
  const modes = modesOfFile(file);
  const rows: TokenRow[] = [];
  const groups: TokenGroup[] = [];
  const walk = (node: Raw, path: string, inherited: string, depth: number): number => {
    const slot = groups.length;
    if (path) groups.push({ path, name: path.split(".").pop() ?? path, depth: depth - 1, count: 0 });
    const own = typeof node.$type === "string" ? node.$type : inherited;
    let count = 0;
    for (const [key, child] of Object.entries(node)) {
      if (key.startsWith("$") || !isObject(child)) continue;
      const childPath = path ? `${path}.${key}` : key;
      if ("$value" in child) {
        const kind = typeof child.$type === "string" ? child.$type : own;
        const raw = child.$value;
        const perMode = modes.length > 0 && isObject(raw) && Object.keys(raw).length > 0 && Object.keys(raw).every((name) => modes.includes(name));
        const values: Record<string, unknown> = {};
        if (!modes.length) values[""] = raw;
        else for (const mode of modes) values[mode] = perMode ? (raw as Raw)[mode] : raw;
        rows.push({ path: childPath, group: path, name: key, kind, values, single: modes.length > 0 && !perMode });
        count += 1;
      } else {
        count += walk(child, childPath, own, depth + 1);
      }
    }
    if (path) groups[slot].count = count;
    return count;
  };
  if (isObject(file)) walk(file, "", "", 0);
  return { modes, rows, groups };
}

function leafAt(file: unknown, path: string): Raw | null {
  let node: unknown = file;
  for (const part of path.split(".")) {
    if (!isObject(node) || part.startsWith("$")) return null;
    node = node[part];
  }
  return isObject(node) && "$value" in node ? node : null;
}

export function hasToken(file: unknown, path: string): boolean {
  return leafAt(file, path) !== null;
}

export function aliasOf(value: unknown): string | null {
  if (typeof value !== "string") return null;
  return ALIAS.exec(value)?.[1] ?? null;
}

export function layerCount(value: unknown): number {
  if (Array.isArray(value)) return value.length;
  return isObject(value) ? 1 : 0;
}

export function cellEditText(_kind: string, value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return JSON.stringify(value, null, 2) ?? "";
}

export type Parsed = { value: unknown } | { error: string };

export function parseCell(kind: string, text: string): Parsed {
  const trimmed = text.trim();
  if (!trimmed) return { error: "Enter a value." };
  if (aliasOf(trimmed)) return { value: trimmed };
  if (NUMBER_KINDS.has(kind)) {
    const number = Number(trimmed);
    return Number.isFinite(number) ? { value: number } : { error: "Enter a number or a reference like {space.md}." };
  }
  if (kind === "fontWeight") {
    const number = Number(trimmed);
    return Number.isFinite(number) ? { value: number } : { value: trimmed };
  }
  if (JSON_KINDS.has(kind)) {
    try {
      return { value: JSON.parse(trimmed) };
    } catch {
      return { error: "This is not valid JSON." };
    }
  }
  return { value: trimmed };
}

export interface Gesture {
  batch: Op[];
  label: string;
}

export function setCell(path: string, mode: string | null, value: unknown): Gesture {
  const op: Op = { op: "token.set", path, value };
  if (mode) op.mode = mode;
  return { batch: [op], label: mode ? `change ${path} in ${mode}` : `change ${path}` };
}

export function planCell(path: string, mode: string | null, value: unknown): Plan {
  const gesture = setCell(path, mode, value);
  return (view) =>
    hasToken(view.file("tokens.json"), path) ? { batch: gesture.batch, label: gesture.label } : { refused: CHANGED_BY_ANOTHER, label: gesture.label };
}

export function renameBatch(from: string, to: string): Gesture {
  return { batch: [{ op: "token.rename", from, to }], label: `rename token ${from} to ${to}` };
}

export function removeBatch(path: string): Gesture {
  return { batch: [{ op: "token.rm", path }], label: `remove token ${path}` };
}

export function planAddToken(path: string, kind: string, value: unknown): Plan {
  const label = `add token ${path}`;
  let existedAtFirst: boolean | null = null;
  return (view) => {
    const exists = hasToken(view.file("tokens.json"), path);
    if (existedAtFirst === null) existedAtFirst = exists;
    if (exists) return { refused: existedAtFirst ? `A token named ${path} already exists.` : CHANGED_BY_ANOTHER, label };
    return { batch: [{ op: "token.set", path, value, type: kind }], label };
  };
}

export function newShadowLayer(): Raw {
  return { color: SHADOW_COLOR, offsetX: SHADOW_X, offsetY: SHADOW_Y, blur: SHADOW_BLUR, spread: SHADOW_SPREAD };
}

export function planAddLayer(path: string, mode: string): Plan {
  const label = `add shadow layer to ${path}`;
  let seen: string | null = null;
  return (view) => {
    const file = view.file("tokens.json");
    const leaf = leafAt(file, path);
    if (!leaf) return { refused: CHANGED_BY_ANOTHER, label };
    const modes = modesOfFile(file);
    const raw = leaf.$value;
    const perMode = modes.length > 0 && isObject(raw) && Object.keys(raw).length > 0 && Object.keys(raw).every((name) => modes.includes(name));
    const current = perMode ? raw[mode] : raw;
    const signature = JSON.stringify(current ?? null);
    if (seen === null) seen = signature;
    else if (seen !== signature) return { refused: CHANGED_BY_ANOTHER, label };
    if (!isObject(current) && !Array.isArray(current)) return { refused: "This shadow points at another token. Change that token instead.", label };
    const layers = Array.isArray(current) ? current : [current];
    const op: Op = { op: "token.set", path, value: [...layers, newShadowLayer()] };
    if (mode) op.mode = mode;
    return { batch: [op], label };
  };
}
