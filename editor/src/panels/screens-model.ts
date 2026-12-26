import type { ActivityEntry } from "../store";

export interface ScreenRow {
  screen: string;
  state: string | null;
}

export interface CurrentRow {
  screen: string | null;
  state: string | null;
}

export function screenRows(screens: Record<string, { states?: Record<string, unknown> }>): ScreenRow[] {
  const rows: ScreenRow[] = [];
  for (const id of Object.keys(screens).sort()) {
    rows.push({ screen: id, state: null });
    for (const state of Object.keys(screens[id]?.states ?? {}).sort()) rows.push({ screen: id, state });
  }
  return rows;
}

export function stepRow(rows: ScreenRow[], current: CurrentRow, delta: 1 | -1): ScreenRow | null {
  if (!rows.length) return null;
  const index = rows.findIndex((row) => row.screen === current.screen && row.state === current.state);
  if (index === -1) return rows[0];
  return rows[Math.min(rows.length - 1, Math.max(0, index + delta))];
}

const hashes = new WeakMap<object, string>();

function fnv(text: string): string {
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash.toString(16);
}

function hashOf(value: unknown): string {
  if (typeof value !== "object" || value === null) return fnv(JSON.stringify(value) ?? "");
  const known = hashes.get(value);
  if (known) return known;
  const made = fnv(JSON.stringify(value));
  hashes.set(value, made);
  return made;
}

export function thumbnailKey(input: {
  files: Record<string, unknown>;
  screen: string;
  state: string | null;
  assetRev: number;
}): string {
  const parts = [input.screen, input.state ?? "", String(input.assetRev)];
  for (const path of Object.keys(input.files).sort()) {
    if (path === `screens/${input.screen}.json` || path === "tokens.json" || path === "protodactyl.json" || path.startsWith("components/")) {
      parts.push(`${path}:${hashOf(input.files[path])}`);
    }
  }
  return parts.join("|");
}

export function latestActivityScreen(activity: ActivityEntry[]): string | null {
  const latest = activity[0];
  if (!latest) return null;
  const node = latest.nodes.find((entry) => entry.ids.length);
  if (node) return node.screen;
  for (const file of latest.files) {
    const match = /^screens\/(.+)\.json$/.exec(file);
    if (match) return match[1];
  }
  return null;
}
