export interface Manifest {
  name?: string;
  defaultDevice?: string;
  devices?: { id: string }[];
  [key: string]: unknown;
}

export interface ReportSummary {
  errors?: number;
  warnings?: number;
  infos?: number;
  [key: string]: unknown;
}

export interface ReportEntry {
  dir: string;
  screen: string | null;
  state: string | null;
  target: string | null;
  created: string | null;
  summary: ReportSummary | null;
}

export interface ImportEntry {
  dir: string;
  screen: string | null;
  created: string | null;
}

export interface ScreenDoc {
  id?: string;
  name?: string;
  device?: string;
  mode?: string;
  states?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface Project {
  projectRev: string | null;
  manifest: Manifest;
  tokens: Record<string, unknown>;
  screens: Record<string, ScreenDoc>;
  components: Record<string, unknown>;
  flows: unknown;
  files: Record<string, unknown>;
  fileRevs?: Record<string, string>;
  reports: ReportEntry[];
  imports: ImportEntry[];
  skipped: { reports: number; imports: number };
  folder?: string;
}

export interface HistoryListEntry {
  seq: number;
  label: string;
  source: string;
  atMs: number;
  files: string[];
}

export interface HistoryBody {
  undo: HistoryListEntry[];
  redo: HistoryListEntry[];
  undoTotal?: number;
  redoTotal?: number;
}

export interface ApiErrorBody {
  code: string;
  message: string;
  hint?: string;
  details?: unknown;
}

export class ApiError extends Error {
  constructor(
    public status: number,
    public body: ApiErrorBody | null,
  ) {
    super(body?.message ?? `request failed with status ${status}`);
  }
}

export type Op = Record<string, unknown>;

export type ExpectRev = { project: string } | { file: string; path: string } | null;

export interface OpsResult {
  projectRev: string | null;
  changed: string[];
  fileRevs?: Record<string, string>;
  inverse?: Op[];
  historySeq?: number | null;
  label?: string;
  after?: Record<string, string | null>;
  via?: string;
  undo?: StepBody | null;
  redo?: StepBody | null;
}

export interface StepBody {
  label: string;
  [field: string]: unknown;
}

async function failure(response: Response): Promise<ApiError> {
  let body: ApiErrorBody | null = null;
  try {
    const parsed = await response.json();
    body = parsed?.error ?? null;
  } catch {
    body = null;
  }
  return new ApiError(response.status, body);
}

export async function getProject(): Promise<Project> {
  const response = await fetch("/api/project", { credentials: "same-origin" });
  if (!response.ok) throw await failure(response);
  return (await response.json()) as Project;
}

export async function getContext(
  screen: string,
  query: { state?: string; target?: string; mode?: string } = {},
): Promise<unknown> {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value) params.set(key, value);
  }
  const suffix = params.size ? `?${params}` : "";
  const response = await fetch(`/api/context/${encodeURIComponent(screen)}${suffix}`, {
    credentials: "same-origin",
  });
  if (!response.ok) throw await failure(response);
  return response.json();
}

export async function postOps(ops: Op[], expectRev: ExpectRev = null, label?: string): Promise<OpsResult> {
  const response = await fetch("/api/ops", {
    method: "POST",
    credentials: "same-origin",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ ops, expectRev, label }),
  });
  if (!response.ok) throw await failure(response);
  const envelope = await response.json();
  return envelope.data as OpsResult;
}

async function postStep(path: "/api/undo" | "/api/redo", body: StepBody): Promise<OpsResult> {
  const response = await fetch(path, {
    method: "POST",
    credentials: "same-origin",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!response.ok) throw await failure(response);
  const envelope = await response.json();
  return envelope.data as OpsResult;
}

export function postUndo(body: StepBody): Promise<OpsResult> {
  return postStep("/api/undo", body);
}

export function postRedo(body: StepBody): Promise<OpsResult> {
  return postStep("/api/redo", body);
}

export async function getHistory(limit = 50): Promise<unknown> {
  const response = await fetch(`/api/history?limit=${limit}`, { credentials: "same-origin" });
  if (!response.ok) throw await failure(response);
  return response.json();
}

export interface IconHit {
  name: string;
  tags: string[];
  via?: "synonym" | "alias";
  svg?: string;
}

export async function getIcons(query: string, limit: number, signal?: AbortSignal): Promise<IconHit[]> {
  const params = new URLSearchParams({ q: query, limit: String(limit) });
  const response = await fetch(`/api/icons?${params}`, { credentials: "same-origin", signal });
  if (!response.ok) throw await failure(response);
  const body = await response.json();
  const results = body?.results;
  if (!Array.isArray(results)) throw new Error("the icon search returned no list");
  return results as IconHit[];
}

const drawings = new Map<string, Promise<string | null>>();

export function iconDrawing(name: string): Promise<string | null> {
  const known = drawings.get(name);
  if (known) return known;
  const asked = namedIcons([name]).then((found) => found[0]?.svg ?? null);
  drawings.set(name, asked);
  asked.catch(() => drawings.delete(name));
  return asked;
}

export async function namedIcons(names: string[], signal?: AbortSignal): Promise<IconHit[]> {
  const response = await fetch(`/api/icons?${new URLSearchParams({ names: names.join(",") })}`, { credentials: "same-origin", signal });
  if (!response.ok) throw await failure(response);
  const results = (await response.json())?.results;
  if (!Array.isArray(results)) throw new Error("the icon list returned no list");
  return results as IconHit[];
}

export interface PhotoHit {
  id: string;
  category: string;
  title: string;
  tags: string[];
  src: string;
  url: string;
  author: string | null;
  licence: string | null;
}

export interface PhotoPage {
  categories: { name: string; count: number }[];
  results: PhotoHit[];
}

export async function photos(query: { q: string; category: string }, signal?: AbortSignal): Promise<PhotoPage> {
  const params = new URLSearchParams();
  if (query.q) params.set("q", query.q);
  if (query.category) params.set("category", query.category);
  params.set("limit", "500");
  const response = await fetch(`/api/photos?${params}`, { credentials: "same-origin", signal });
  if (!response.ok) throw await failure(response);
  const body = await response.json();
  if (!Array.isArray(body?.results) || !Array.isArray(body?.categories)) throw new Error("the photo search returned no list");
  return body as PhotoPage;
}

export function fileUrl(path: string): string {
  return `/api/files/${path.split("/").map(encodeURIComponent).join("/")}`;
}

export async function getFileBytes(path: string): Promise<Uint8Array> {
  const response = await fetch(fileUrl(path), { credentials: "same-origin" });
  if (!response.ok) throw await failure(response);
  return new Uint8Array(await response.arrayBuffer());
}

export async function getApiJson<T = unknown>(path: string, signal?: AbortSignal): Promise<T> {
  const response = await fetch(path, { credentials: "same-origin", signal });
  if (!response.ok) throw await failure(response);
  return (await response.json()) as T;
}

export async function getFileJson<T = unknown>(path: string): Promise<T> {
  const response = await fetch(fileUrl(path), { credentials: "same-origin" });
  if (!response.ok) throw await failure(response);
  return (await response.json()) as T;
}
