import { computed, signal } from "@preact/signals";
import { ApiError, getHistory, getProject, type Project } from "./api";
import { mark } from "./perf";

export type ViewName = "screen" | "compare" | "flows" | "import" | "tokens" | "component";
export type StatusLevel = "info" | "warn" | "error" | "pass";

export interface Selection {
  screen: string | null;
  state: string | null;
  mode: string | null;
  device: string | null;
  node: string | null;
}

export interface Route extends Selection {
  view: ViewName;
  dir: string | null;
}

export interface ChangedFile {
  path: string;
  rev: string | null;
  kind: string;
}

export interface ChangedNodes {
  screen: string;
  ids: string[];
  truncated?: boolean;
}

export type StepKind = "write" | "undo" | "redo";

export interface ChangedMessage {
  type: "changed";
  projectRev: string | null;
  files: ChangedFile[];
  nodes: ChangedNodes[];
  source: "disk" | "editor";
  label?: string;
  seq?: number;
  kind?: StepKind;
  seqs?: number[];
  kinds?: StepKind[];
}

export interface HelloMessage {
  type: "hello";
  projectRev: string | null;
  invalid?: { file: string; message: string }[];
}

export interface InvalidMessage {
  type: "invalid";
  file: string;
  message: string;
}

export type ServerMessage = ChangedMessage | HelloMessage | InvalidMessage;

export interface ActivityEntry {
  id: number;
  time: number;
  source: "disk" | "editor";
  files: string[];
  nodes: ChangedNodes[];
  label?: string;
  seqs?: number[];
  kinds?: StepKind[];
}

export interface RecordedEntry {
  seq: number;
  label: string;
  source: "cli" | "editor";
  atMs: number;
  files: string[];
  undone: boolean;
}

export interface ActivityRow {
  id: string;
  time: number;
  who: "you" | "agent" | "disk";
  what: string;
  title: string;
  undone: boolean;
}

export interface Pulse {
  id: number;
  screen: string;
  ids: string[];
  at: number;
}

export interface Status {
  live: boolean;
  message?: string;
  level?: StatusLevel;
  authFailed?: boolean;
  at?: number;
}

export interface StatusHold {
  held: boolean;
  later?: { message?: string; level?: StatusLevel; at?: number };
}

export const AUTH_MESSAGE =
  "This page is no longer authorised, most likely because protodactyl serve was restarted, so open the new URL printed by protodactyl serve.";

export const ACTIVITY_LIMIT = 50;
export const PULSE_MS = 1200;

const EMPTY_SELECTION: Selection = { screen: null, state: null, mode: null, device: null, node: null };

export const project = signal<Project | null>(null);
export const projectRev = signal<string | null>(null);
export const selection = signal<Selection>({ ...EMPTY_SELECTION });
export const view = signal<ViewName>("screen");
export const viewDir = signal<string | null>(null);
export const activity = signal<ActivityEntry[]>([]);
export const recorded = signal<RecordedEntry[]>([]);
export const historyMark = signal(0);
export const activityRows = computed(() => mergeActivity(activity.value, recorded.value, historyMark.value));
export const pulses = signal<Pulse[]>([]);
export const status = signal<Status>({ live: false });
export const statusHold = signal<StatusHold>({ held: false });
export const invalidFiles = signal<Record<string, string>>({});
export const assetChanges = signal<{ seq: number; paths: string[] }>({ seq: 0, paths: [] });

let fetchSeq = 0;
let newestLoad: Promise<boolean> | null = null;
let nextId = 0;
let loadFailed = false;
let adopted: Record<string, string> = {};
let adoptedSeq = 0;
let historyEpoch = 0;
const pulseTimers = new Set<ReturnType<typeof setTimeout>>();

export function resetStore(): void {
  fetchSeq += 1;
  newestLoad = null;
  for (const timer of pulseTimers) clearTimeout(timer);
  pulseTimers.clear();
  project.value = null;
  projectRev.value = null;
  selection.value = { ...EMPTY_SELECTION };
  view.value = "screen";
  viewDir.value = null;
  activity.value = [];
  recorded.value = [];
  historyMark.value = 0;
  historyEpoch += 1;
  historyRunning = null;
  historyNext = null;
  pulses.value = [];
  status.value = { live: false };
  clearHold();
  invalidFiles.value = {};
  assetChanges.value = { seq: 0, paths: [] };
  loadFailed = false;
  adopted = {};
  adoptedSeq = 0;
}

export function fileRevFor(path: string): string | null {
  return adopted[path] ?? project.value?.fileRevs?.[path] ?? null;
}

export function loadedRevFor(path: string): string | null {
  return project.value?.fileRevs?.[path] ?? null;
}

export function adoptFileRevs(revs: Record<string, string> | undefined): void {
  if (!revs || !Object.keys(revs).length) return;
  adopted = { ...adopted, ...revs };
  adoptedSeq = fetchSeq;
}

const VIEWS: ViewName[] = ["screen", "compare", "flows", "import", "tokens", "component"];
const DIR_VIEWS: ViewName[] = ["compare", "import", "tokens", "component"];

function encStrict(value: string): string {
  return encodeURIComponent(value);
}

function enc(value: string): string {
  return encodeURIComponent(value).replace(/%40/g, "@");
}

function dec(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

export function parseHash(hash: string): Route {
  const route: Route = { view: "screen", ...EMPTY_SELECTION, dir: null };
  const body = hash.replace(/^#/, "");
  const [pathPart, queryPart = ""] = body.split("?", 2);
  const segments = pathPart.split("/").filter((segment) => segment.length > 0);
  const head = segments[0] as ViewName | undefined;
  if (!head || !VIEWS.includes(head)) return route;
  route.view = head;
  const raw = segments.slice(1).join("/");
  if (head === "screen" && raw) {
    const at = raw.indexOf("@");
    if (at === -1) {
      route.screen = dec(raw);
    } else {
      route.screen = dec(raw.slice(0, at)) || null;
      route.state = dec(raw.slice(at + 1)) || null;
    }
  } else if (DIR_VIEWS.includes(head) && raw) {
    route.dir = dec(raw);
  }
  const params = new URLSearchParams(queryPart);
  route.mode = params.get("mode");
  route.device = params.get("device");
  route.node = params.get("node");
  return route;
}

export function formatHash(route: Route): string {
  let path = `#/${route.view}`;
  if (route.view === "screen" && route.screen) {
    path += `/${encStrict(route.screen)}`;
    if (route.state) path += `@${encStrict(route.state)}`;
  } else if (DIR_VIEWS.includes(route.view) && route.dir) {
    path += `/${route.dir.split("/").map(enc).join("/")}`;
  }
  const params = new URLSearchParams();
  if (route.mode) params.set("mode", route.mode);
  if (route.device) params.set("device", route.device);
  if (route.node) params.set("node", route.node);
  const query = params.toString();
  return query ? `${path}?${query}` : path;
}

export function currentRoute(): Route {
  return { view: view.value, dir: viewDir.value, ...selection.value };
}

export function currentHash(): string {
  return formatHash(currentRoute());
}

export function applyHash(hash: string): void {
  const route = parseHash(hash);
  view.value = route.view;
  viewDir.value = route.dir;
  selection.value = {
    screen: route.screen,
    state: route.state,
    mode: route.mode,
    device: route.device,
    node: route.node,
  };
}

export function select(patch: Partial<Selection>): void {
  selection.value = { ...selection.value, ...patch };
}

export function openScreen(id: string | null): void {
  view.value = "screen";
  viewDir.value = null;
  select({ screen: id, state: null, node: null });
}

export function openComponent(id: string): void {
  view.value = "component";
  viewDir.value = id;
}

export function openTokens(path: string | null = null): void {
  view.value = "tokens";
  viewDir.value = path;
}

export function navigate(next: Partial<Route>): void {
  if (next.view) view.value = next.view;
  if (next.dir !== undefined) viewDir.value = next.dir;
  const { view: _view, dir: _dir, ...rest } = next;
  if (Object.keys(rest).length) select(rest);
}

export function startRouting(target: Window = window): () => void {
  const fromHash = () => {
    if (target.location.hash !== currentHash()) applyHash(target.location.hash);
  };
  fromHash();
  const toHash = () => {
    const hash = currentHash();
    if (target.location.hash !== hash) target.history.replaceState(null, "", hash);
  };
  const stopEffect = selection.subscribe(toHash);
  const stopView = view.subscribe(toHash);
  const stopDir = viewDir.subscribe(toHash);
  target.addEventListener("hashchange", fromHash);
  return () => {
    target.removeEventListener("hashchange", fromHash);
    stopEffect();
    stopView();
    stopDir();
  };
}

export function setLive(live: boolean): void {
  status.value = { ...status.value, live };
}

function clearHold(): void {
  statusHold.value = { held: false };
}

export function dismissError(): void {
  const { held, later } = statusHold.value;
  clearHold();
  if (!held) return;
  const current = status.value;
  status.value = later
    ? { live: current.live, message: later.message, level: later.level, at: later.at }
    : { live: current.live };
}

function setMessage(message: string | undefined, level?: StatusLevel, at?: number, hold = false): void {
  const current = status.value;
  if (current.authFailed) return;
  const refusal = hold && level === "error";
  if (statusHold.value.held && !refusal) {
    if (message !== undefined) statusHold.value = { held: true, later: { message, level, at } };
    else if (statusHold.value.later?.level === "error") statusHold.value = { held: true };
    return;
  }
  status.value = { live: current.live, message, level, at };
  statusHold.value = { held: refusal };
}

export function notify(message: string, level: StatusLevel = "info"): void {
  setMessage(message, level, undefined, true);
}

export function markAuthFailed(): void {
  status.value = { live: false, message: AUTH_MESSAGE, level: "error", authFailed: true };
}

function describeError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function refreshInvalidStatus(): void {
  const files = Object.keys(invalidFiles.value);
  if (files.length) {
    const extra = files.length > 1 ? ` (+${files.length - 1} more)` : "";
    setMessage(`${files[0]} is invalid: ${invalidFiles.value[files[0]]}${extra}`, "error");
  } else if (status.value.level === "error") {
    setMessage(undefined);
  }
}

export function loadProject(): Promise<boolean> {
  const run = loadLatest();
  newestLoad = run;
  return run;
}

export function loadSettled(): Promise<boolean> {
  return newestLoad ?? Promise.resolve(false);
}

async function loadLatest(): Promise<boolean> {
  const seq = ++fetchSeq;
  try {
    const loaded = await getProject();
    if (seq !== fetchSeq) return newestLoad ?? true;
    if (seq <= adoptedSeq && Object.entries(adopted).some(([path, rev]) => loaded.fileRevs?.[path] !== rev)) {
      return loadProject();
    }
    if (seq > adoptedSeq) adopted = {};
    project.value = loaded;
    projectRev.value = loaded.projectRev;
    if (loadFailed) {
      loadFailed = false;
      refreshInvalidStatus();
    }
    return true;
  } catch (error) {
    if (seq !== fetchSeq) return newestLoad ?? false;
    loadFailed = true;
    if (error instanceof ApiError && error.status === 403) markAuthFailed();
    else setMessage(`cannot load project: ${describeError(error)}`, "error");
    return false;
  }
}

function pulse(nodes: ChangedNodes[]): void {
  const at = Date.now();
  const fresh = nodes
    .filter((entry) => entry.ids.length)
    .map((entry) => ({ id: ++nextId, screen: entry.screen, ids: entry.ids, at }));
  if (!fresh.length) return;
  const gone = new Set(fresh.map((entry) => entry.id));
  pulses.value = [...pulses.value, ...fresh];
  const timer = setTimeout(() => {
    pulseTimers.delete(timer);
    pulses.value = pulses.value.filter((entry) => !gone.has(entry.id));
  }, PULSE_MS);
  pulseTimers.add(timer);
}

function actionText(label: string): string {
  if (label.startsWith("undo ")) return `Undo: ${label.slice(5)}`;
  if (label.startsWith("redo ")) return `Redo: ${label.slice(5)}`;
  return label;
}

function describeChange(message: ChangedMessage): string {
  if (message.source === "editor" && message.label) {
    const text = actionText(message.label);
    return text === message.label ? `you: ${text}` : text;
  }
  const who = message.source === "editor" ? "you" : "agent";
  const node = message.nodes.find((entry) => entry.ids.length);
  const target = node ? `${node.screen}/${node.ids[0]}` : (message.files[0]?.path ?? "project");
  return `${who} edited ${target}`;
}

function isVaguer(message: ChangedMessage): boolean {
  if (message.source !== "editor" || message.label) return false;
  const line = statusHold.value.held ? statusHold.value.later : status.value;
  return line?.message !== undefined && line.level !== "error" && line.at === undefined;
}

const keyOf = (entry: { seq: number; atMs: number }): string => `${entry.seq}:${entry.atMs}`;

function parseHistory(body: unknown): RecordedEntry[] | null {
  if (typeof body !== "object" || body === null) return null;
  const { undo, redo } = body as { undo?: unknown; redo?: unknown };
  if (!Array.isArray(undo) || !Array.isArray(redo)) return null;
  const read = (list: unknown[], undone: boolean): RecordedEntry[] =>
    list.flatMap((item) => {
      const entry = item as Partial<RecordedEntry>;
      if (typeof entry?.seq !== "number" || typeof entry.atMs !== "number" || typeof entry.label !== "string") return [];
      const source = entry.source === "cli" ? "cli" : "editor";
      const files = Array.isArray(entry.files) ? entry.files.filter((file): file is string => typeof file === "string") : [];
      return [{ seq: entry.seq, label: entry.label, source: source as RecordedEntry["source"], atMs: entry.atMs, files, undone }];
    });
  return [...read(undo, false), ...read(redo, true)];
}

async function fetchHistory(epoch: number): Promise<boolean> {
  const startedAt = nextId;
  let entries: RecordedEntry[] | null;
  try {
    entries = parseHistory(await getHistory());
  } catch {
    return false;
  }
  if (!entries || epoch !== historyEpoch) return false;
  historyMark.value = startedAt;
  recorded.value = entries;
  return true;
}

let historyRunning: Promise<boolean> | null = null;
let historyNext: Promise<boolean> | null = null;

export function loadHistory(): Promise<boolean> {
  if (!historyRunning) {
    const epoch = historyEpoch;
    const run: Promise<boolean> = fetchHistory(epoch).finally(() => {
      if (historyRunning === run) historyRunning = null;
    });
    historyRunning = run;
    return run;
  }
  if (!historyNext) {
    const next: Promise<boolean> = historyRunning.then(() => {
      historyNext = null;
      return loadHistory();
    });
    historyNext = next;
  }
  return historyNext;
}

function worded(label: string): string {
  if (label.startsWith("undo ")) return `Undo: ${label.slice(5)}`;
  if (label.startsWith("redo ")) return `Redo: ${label.slice(5)}`;
  return label;
}

function undoneSeqs(messages: ActivityEntry[], entries: RecordedEntry[], mark: number): Set<number> {
  const undone = new Set(entries.filter((entry) => entry.undone).map((entry) => entry.seq));
  const known = new Set(entries.map((entry) => entry.seq));
  for (const message of [...messages].sort((a, b) => a.id - b.id)) {
    if (message.id <= mark || !message.seqs || !message.kinds) continue;
    message.seqs.forEach((seq, index) => {
      if (!known.has(seq)) return;
      if (message.kinds?.[index] === "undo") undone.add(seq);
      else if (message.kinds?.[index] === "redo") undone.delete(seq);
    });
  }
  return undone;
}

export function mergeActivity(messages: ActivityEntry[], entries: RecordedEntry[], mark = 0): ActivityRow[] {
  const undone = undoneSeqs(messages, entries, mark);
  const known = new Set(entries.map((entry) => entry.seq));
  const rows: ActivityRow[] = entries.map((entry) => ({
    id: `r${keyOf(entry)}`,
    time: entry.atMs,
    who: entry.source === "editor" ? "you" : "agent",
    what: worded(entry.label),
    title: entry.files.join(", "),
    undone: undone.has(entry.seq),
  }));
  for (const entry of messages) {
    if (entry.seqs?.length && entry.seqs.every((seq) => known.has(seq))) continue;
    const node = entry.nodes.find((item) => item.ids.length);
    const where = node ? `${node.screen}/${node.ids.join(", ")}` : (entry.files[0] ?? "project");
    rows.push({
      id: `w${entry.id}`,
      time: entry.time,
      who: entry.source === "editor" ? "you" : "disk",
      what: entry.label ? worded(entry.label) : where,
      title: entry.files.join(", "),
      undone: false,
    });
  }
  return rows.sort((a, b) => b.time - a.time).slice(0, ACTIVITY_LIMIT);
}

export async function applyChanged(message: ChangedMessage): Promise<void> {
  mark("protodactyl:changed");
  const ok = await loadProject();
  if (!ok) return;
  const reloaded = new Set(message.files.map((file) => file.path));
  const remaining = Object.fromEntries(Object.entries(invalidFiles.value).filter(([file]) => !reloaded.has(file)));
  if (Object.keys(remaining).length !== Object.keys(invalidFiles.value).length) invalidFiles.value = remaining;
  const assets = message.files.filter((file) => file.kind === "asset").map((file) => file.path);
  if (assets.length) assetChanges.value = { seq: assetChanges.value.seq + 1, paths: assets };
  const entry: ActivityEntry = {
    id: ++nextId,
    time: Date.now(),
    source: message.source,
    files: message.files.map((file) => file.path),
    nodes: message.nodes.map((node) => ({ screen: node.screen, ids: node.ids })),
    label: message.label,
    seqs: message.seqs,
    kinds: message.kinds,
  };
  activity.value = [entry, ...activity.value].slice(0, ACTIVITY_LIMIT);
  pulse(message.nodes);
  if (Object.keys(invalidFiles.value).length) refreshInvalidStatus();
  else if (!isVaguer(message)) setMessage(describeChange(message), "info", entry.time);
  await loadHistory();
}

export function applyInvalid(message: InvalidMessage): void {
  invalidFiles.value = { ...invalidFiles.value, [message.file]: message.message };
  refreshInvalidStatus();
}

export async function handleMessage(message: unknown): Promise<void> {
  if (typeof message !== "object" || message === null) return;
  const typed = message as ServerMessage;
  if (typed.type === "hello") {
    if (Array.isArray(typed.invalid)) {
      invalidFiles.value = Object.fromEntries(typed.invalid.map((entry) => [entry.file, entry.message]));
    }
    if (await loadProject()) refreshInvalidStatus();
    void loadHistory();
  } else if (typed.type === "changed") {
    await applyChanged(typed);
  } else if (typed.type === "invalid") {
    applyInvalid(typed);
  }
}
