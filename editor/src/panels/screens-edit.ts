import { signal } from "@preact/signals";
import type { Op } from "../api";
import type { Plan } from "../ops";
import { CHANGED_BY_ANOTHER } from "../refusal";

type Raw = Record<string, any>;

export function nextFreeId(prefix: string, taken: (id: string) => boolean): string {
  let number = 1;
  while (taken(`${prefix}-${number}`)) number += 1;
  return `${prefix}-${number}`;
}

export function addScreenPlan(): Plan {
  return (view) => {
    const id = nextFreeId("screen", (candidate) => view.file(`screens/${candidate}.json`) != null);
    return { batch: [{ op: "screen.add", id }], label: `add screen ${id}` };
  };
}

export function addStatePlan(screen: string): Plan {
  return (view) => {
    const file = view.file(`screens/${screen}.json`) as Raw | null;
    if (!file) return { refused: CHANGED_BY_ANOTHER, label: `add state to ${screen}` };
    const states = (file.states ?? {}) as Raw;
    const state = nextFreeId("state", (candidate) => candidate in states);
    return { batch: [{ op: "state.add", screen, state }], label: `add state ${state} to ${screen}` };
  };
}

export function addStateOps(screen: string, state: string): Op[] {
  return [{ op: "state.add", screen, state }];
}

export function renameScreenOps(id: string, to: string): Op[] {
  return [{ op: "screen.rename", id, to }];
}

export function removeScreenOps(id: string, cascade: boolean): Op[] {
  return [cascade ? { op: "screen.rm", id, cascade: true } : { op: "screen.rm", id }];
}

export function removeStateOps(screen: string, state: string, cascade: boolean): Op[] {
  return [cascade ? { op: "state.rm", screen, state, cascade: true } : { op: "state.rm", screen, state }];
}

export function startRef(screen: string, state: string | null): string {
  return state === null ? screen : `${screen}@${state}`;
}

export function startOps(screen: string, state: string | null): Op[] {
  return [{ op: "flow.start", screen: startRef(screen, state) }];
}

export type ScreenField = "device" | "mode" | "notes" | "statusBar";

const FIELD_NOUNS: Record<ScreenField, string> = {
  device: "device",
  mode: "mode",
  notes: "notes",
  statusBar: "status bar",
};

export function setScreenOps(screen: string, field: ScreenField, value: unknown): Op[] {
  return [{ op: "screen.set", screen, set: { [field]: value } }];
}

export function setScreenLabel(screen: string, field: ScreenField): string {
  return `change ${FIELD_NOUNS[field]} of ${screen}`;
}

export type StatusBarEdit =
  | { kind: "style"; style: string | null }
  | { kind: "mode"; mode: string; style: string }
  | { kind: "per-mode"; on: boolean };

export const STATUS_BAR_STYLES: [string, string][] = [
  ["auto", "Auto"],
  ["light-content", "Light content"],
  ["dark-content", "Dark content"],
];

export function isPerMode(value: unknown): value is Record<string, string> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function nextStatusBar(current: unknown, edit: StatusBarEdit, modes: string[]): unknown {
  if (edit.kind === "style") return edit.style;
  const single = typeof current === "string" ? current : "auto";
  const expanded = (): Record<string, string> => Object.fromEntries(modes.map((mode) => [mode, single]));
  if (edit.kind === "mode") {
    const map = isPerMode(current) ? { ...current } : expanded();
    map[edit.mode] = edit.style;
    return map;
  }
  if (edit.on) return isPerMode(current) ? current : expanded();
  if (!isPerMode(current)) return current ?? null;
  const first = modes.map((mode) => current[mode]).find((style) => typeof style === "string");
  return first ?? Object.values(current)[0] ?? "auto";
}

export function statusBarPlan(screen: string, state: string | null, edit: StatusBarEdit, modes: string[]): Plan {
  const label = state === null ? `change status bar of ${screen}` : `change status bar of ${screen} in @${state}`;
  return (view) => {
    const file = view.file(`screens/${screen}.json`) as Raw | null;
    if (!file) return { refused: CHANGED_BY_ANOTHER, label };
    if (state === null) {
      const next = nextStatusBar(file.statusBar, edit, modes) ?? null;
      if (JSON.stringify(next) === JSON.stringify(file.statusBar ?? null)) return { batch: [], label };
      return { batch: [{ op: "screen.set", screen, set: { statusBar: next } }], label };
    }
    const entry = file.states?.[state] as Raw | undefined;
    if (!entry) return { refused: CHANGED_BY_ANOTHER, label };
    const next = nextStatusBar(entry.statusBar, edit, modes) ?? null;
    if (JSON.stringify(next) === JSON.stringify(entry.statusBar ?? null)) return { batch: [], label };
    const { statusBar: _dropped, ...rest } = entry;
    const written = next === null ? rest : { ...rest, statusBar: next };
    return { batch: [{ op: "screen.put", screen: { ...file, states: { ...file.states, [state]: written } } }], label };
  };
}

export const goneState = signal<{ screen: string; state: string; refused: boolean; never?: boolean } | null>(null);

function linkPhrase(link: Raw | undefined, index: number): string {
  if (!link) return `link ${index + 1}`;
  const from = typeof link.from === "string" ? link.from : "a node";
  return `the ${typeof link.on === "string" ? link.on : "tap"} link from ${from}`;
}

export function referencedText(
  kind: "screen" | "state",
  name: string,
  references: unknown,
  flows: Raw | null,
): { message: string; hint: string | null } | null {
  if (!Array.isArray(references) || !references.length) return null;
  const links = Array.isArray(flows?.links) ? (flows?.links as Raw[]) : [];
  const phrases: string[] = [];
  const seen = new Set<number>();
  let start = false;
  for (const reference of references) {
    const text = String(reference);
    const link = /links\[(\d+)\]/.exec(text);
    if (link) {
      const index = Number(link[1]);
      if (seen.has(index)) continue;
      seen.add(index);
      phrases.push(linkPhrase(links[index], index));
    } else if (/\bstart\b/.test(text)) {
      start = true;
    } else {
      phrases.push(text.replace(/^flows\.json\s*/, "") || text);
    }
  }
  if (start) phrases.push("the start screen");
  const label = kind === "screen" ? "Screen" : "State";
  const message = `${label} ${name} is still used by ${phrases.join(" and ")}.`;
  const removes: string[] = [];
  if (seen.size) removes.push(`${seen.size} link${seen.size === 1 ? "" : "s"}`);
  if (start) removes.push("the start screen setting");
  const hint = `Remove anyway will remove this ${kind}${removes.length ? ` and also ${removes.join(" and ")}` : ""}.`;
  return { message, hint };
}
