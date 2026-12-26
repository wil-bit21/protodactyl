import { signal } from "@preact/signals";
import { getApiJson } from "../api";
import { loadSettled, navigate, openComponent, openScreen, openTokens, project, projectRev, select } from "../store";

export interface Problem {
  severity: "error" | "warning";
  code: string;
  file: string;
  at: string | null;
  message: string;
  hint: string | null;
}

export interface ProblemsState {
  status: "idle" | "ready" | "failed";
  items: Problem[];
  message: string | null;
}

export type Place =
  | { kind: "screen"; screen: string; node: string | null }
  | { kind: "component"; id: string }
  | { kind: "tokens"; path: string | null }
  | { kind: "flows" };

export type Fetcher = (signal?: AbortSignal) => Promise<unknown>;

export const FAILED_MESSAGE = "couldn't check the project";

const IDLE: ProblemsState = { status: "idle", items: [], message: null };

export const problemsState = signal<ProblemsState>(IDLE);
export const problemsOpen = signal(false);

let latest = 0;
let inFlight: AbortController | null = null;
let stopWatching: (() => void) | null = null;

export function countsOf(items: Problem[]): { errors: number; warnings: number } {
  return {
    errors: items.filter((item) => item.severity === "error").length,
    warnings: items.filter((item) => item.severity === "warning").length,
  };
}

export function summaryOf(state: ProblemsState): string {
  if (state.status === "idle") return "checking";
  if (state.status === "failed") return "problems unknown";
  const { errors, warnings } = countsOf(state.items);
  const parts = [];
  if (errors) parts.push(`${errors} ${errors === 1 ? "error" : "errors"}`);
  if (warnings) parts.push(`${warnings} ${warnings === 1 ? "warning" : "warnings"}`);
  return parts.length ? parts.join(", ") : "no problems";
}

function asText(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

export function parseProblems(body: unknown): Problem[] | null {
  if (typeof body !== "object" || body === null) return null;
  const record = body as { diagnostics?: unknown; data?: unknown };
  const inner = record.diagnostics === undefined && typeof record.data === "object" && record.data !== null ? (record.data as { diagnostics?: unknown }) : record;
  if (!Array.isArray(inner.diagnostics)) return null;
  const items: Problem[] = [];
  for (const entry of inner.diagnostics) {
    if (typeof entry !== "object" || entry === null) continue;
    const item = entry as Record<string, unknown>;
    const severity = item.severity;
    if (severity !== "error" && severity !== "warning") continue;
    const code = asText(item.code);
    const file = asText(item.file);
    const message = asText(item.message);
    if (code === null || file === null || message === null) continue;
    items.push({ severity, code, file, at: asText(item.at), message, hint: asText(item.hint) });
  }
  return items;
}

export async function refreshProblems(fetcher: Fetcher = (signal) => getApiJson("/api/validate", signal)): Promise<void> {
  const mine = ++latest;
  inFlight?.abort();
  const controller = new AbortController();
  inFlight = controller;
  let body: unknown;
  try {
    body = await fetcher(controller.signal);
  } catch (error) {
    if (mine !== latest) return;
    if (error instanceof DOMException && error.name === "AbortError") return;
    problemsState.value = { status: "failed", items: [], message: FAILED_MESSAGE };
    return;
  }
  if (mine !== latest) return;
  const items = parseProblems(body);
  problemsState.value = items ? { status: "ready", items, message: null } : { status: "failed", items: [], message: FAILED_MESSAGE };
}

export function startProblems(fetcher?: Fetcher): () => void {
  stopWatching?.();
  let stopped = false;
  const stop = projectRev.subscribe((rev) => {
    if (rev !== null) {
      void refreshProblems(fetcher);
      return;
    }
    void loadSettled().then(() => {
      if (!stopped && projectRev.value === null) void refreshProblems(fetcher);
    });
  });
  const off = () => {
    stopped = true;
    stop();
    if (stopWatching === off) stopWatching = null;
  };
  stopWatching = off;
  return off;
}

export function resetProblems(): void {
  stopWatching?.();
  stopWatching = null;
  latest += 1;
  inFlight?.abort();
  inFlight = null;
  problemsState.value = IDLE;
  problemsOpen.value = false;
}

function hasNode(node: any, id: string): boolean {
  if (!node || typeof node !== "object") return false;
  if (node.id === id) return true;
  return Array.isArray(node.children) && node.children.some((child: unknown) => hasNode(child, id));
}

function nodeOf(screen: string, at: string | null): string | null {
  if (!at) return null;
  const doc = project.value?.files?.[`screens/${screen}.json`] as { root?: unknown } | undefined;
  const tail = at.includes("/") ? at.slice(at.indexOf("/") + 1) : at;
  const id = tail.split(/[.[]/)[0];
  if (!id) return null;
  return doc && hasNode(doc.root, id) ? id : null;
}

export function locate(problem: Problem): Place | null {
  const current = project.value;
  const screen = /^screens\/([^/]+)\.json$/.exec(problem.file);
  if (screen) {
    if (!current?.screens[screen[1]]) return null;
    return { kind: "screen", screen: screen[1], node: nodeOf(screen[1], problem.at) };
  }
  const component = /^components\/([^/]+)\.json$/.exec(problem.file);
  if (component) return current?.components[component[1]] ? { kind: "component", id: component[1] } : null;
  if (problem.file === "tokens.json") return { kind: "tokens", path: problem.at };
  if (problem.file === "flows.json") return { kind: "flows" };
  return null;
}

export function goTo(problem: Problem): boolean {
  const place = locate(problem);
  if (!place) return false;
  if (place.kind === "screen") {
    openScreen(place.screen);
    if (place.node) select({ node: place.node });
  } else if (place.kind === "component") {
    openComponent(place.id);
  } else if (place.kind === "tokens") {
    openTokens(place.path);
  } else {
    navigate({ view: "flows" });
  }
  problemsOpen.value = false;
  return true;
}
