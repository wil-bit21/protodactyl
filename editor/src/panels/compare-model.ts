import { getFileJson } from "../api";
import type { Box } from "./geometry";

export type Severity = "error" | "warn" | "info";

export interface ReportSummary {
  errors: number;
  warnings: number;
  infos: number;
  matchedById: number;
  matchedByHeuristic: number;
  missing: number;
  matchRate: number;
  pass: boolean;
}

export interface Finding {
  severity: Severity;
  kind: string;
  node?: string;
  expected: unknown;
  actual: unknown;
  delta?: unknown;
  tokenExpected: string | null;
  tokenActual: string | null;
  hint: string;
}

export interface CompareReport {
  schema?: string;
  screen: string;
  state: string;
  target?: unknown;
  mode: string | null;
  device: string;
  created?: string;
  summary: ReportSummary;
  findings: Finding[];
  notes: string[];
}

export interface CaptureInfo {
  viewport?: { width: number; height: number; density: number };
  source?: string;
}

export interface FileDeps {
  json: (file: string) => Promise<unknown>;
}

export type Loaded<T> = ({ ok: true } & T) | { ok: false; message: string };

export const REPORTS_ROOT = ".protodactyl/reports";
export const IMPORTS_ROOT = ".protodactyl/imports";

export function reportFile(root: string, dir: string, file: string): string {
  return `${root}/${dir}/${file}`;
}

function plural(count: number, word: string): string {
  return count === 1 ? `${count} ${word}` : `${count} ${word}s`;
}

export function dateText(created: string): string {
  const date = new Date(created);
  if (Number.isNaN(date.getTime())) return created;
  const two = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())} ${two(date.getHours())}:${two(date.getMinutes())}`;
}

export function reportName(entry: { dir: string; screen: string | null; state: string | null; created: string | null }): string {
  const name = entry.screen ? (entry.state && entry.state !== "default" ? `${entry.screen}@${entry.state}` : entry.screen) : entry.dir;
  return entry.created ? `${name}  ${dateText(entry.created)}` : name;
}

export function summaryLine(summary: ReportSummary): string {
  return `${summary.pass ? "PASS" : "FAIL"} · ${plural(summary.errors, "error")} · ${plural(summary.warnings, "warning")} · match ${Math.round(summary.matchRate * 100)}% (${summary.matchedById} by id, ${summary.matchedByHeuristic} heuristic, ${summary.missing} missing)`;
}

export const SEVERITIES: { severity: Severity; title: string }[] = [
  { severity: "error", title: "Errors" },
  { severity: "warn", title: "Warnings" },
  { severity: "info", title: "Info" },
];

export interface FindingGroup {
  severity: Severity;
  title: string;
  items: { finding: Finding; index: number }[];
}

export function groupFindings(findings: Finding[]): FindingGroup[] {
  return SEVERITIES.map(({ severity, title }) => ({
    severity,
    title,
    items: findings.flatMap((finding, index) => (finding.severity === severity ? [{ finding, index }] : [])),
  })).filter((group) => group.items.length > 0);
}

export function findingValue(value: unknown, token: string | null | undefined): string {
  const text = value === null || value === undefined ? "" : typeof value === "string" ? value : JSON.stringify(value);
  return token ? `${text} (${token})` : text;
}

export function boxOnMockup(box: Box, mockupDensity: number): Box {
  return [box[0] * mockupDensity, box[1] * mockupDensity, box[2] * mockupDensity, box[3] * mockupDensity];
}

export function boxOnCapture(mockupPx: Box, mockupDensity: number, captureDensity: number): Box {
  const ratio = captureDensity / mockupDensity;
  return [mockupPx[0] * ratio, mockupPx[1] * ratio, mockupPx[2] * ratio, mockupPx[3] * ratio];
}

export function stateOf(report: { state: string }): string | null {
  return report.state && report.state !== "default" ? report.state : null;
}

function describe(error: unknown): string {
  if (error instanceof Error && error.message) return error.message;
  return String(error);
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isCompareReport(value: unknown): value is CompareReport {
  return (
    isObject(value) &&
    typeof value.screen === "string" &&
    isObject(value.summary) &&
    Array.isArray(value.findings) &&
    typeof value.device === "string"
  );
}

export function projectFiles(root: string, dir: string): FileDeps {
  return { json: (file) => getFileJson(reportFile(root, dir, file)) };
}

export async function loadReport(
  dir: string,
  deps: FileDeps = projectFiles(REPORTS_ROOT, dir),
): Promise<Loaded<{ report: CompareReport; capture: CaptureInfo | null }>> {
  let report: unknown;
  try {
    report = await deps.json("report.json");
  } catch (error) {
    return { ok: false, message: `Cannot read compare report "${dir}": ${describe(error)}` };
  }
  if (!isCompareReport(report)) {
    return { ok: false, message: `Compare report "${dir}" has an unexpected format.` };
  }
  let capture: CaptureInfo | null = null;
  try {
    const raw = await deps.json("capture.json");
    capture = isObject(raw) ? (raw as CaptureInfo) : null;
  } catch {
    capture = null;
  }
  return { ok: true, report, capture };
}

export interface ContainerNote {
  node: string;
  confidence: string;
  note: string | null;
  layout?: unknown;
}

export interface GeneratedId {
  id: string;
  nativeType: string;
  text: string | null;
  bounds: [number, number, number, number] | null;
}

export interface ImportReport {
  screen: string;
  source: string;
  adapter: string | null;
  created: string;
  containers: ContainerNote[];
  generatedIds: GeneratedId[];
  tagAliases: { tag: string; id: string }[];
  tokens: {
    matched: number;
    unmatched: { node: string; field: string; value: string }[];
    inferred: { path: string; value: unknown; uses: number }[];
    collisions: { wanted: string; assigned: string }[];
  };
  candidates: { signature: string; count: number; nodes: string[] }[];
  assets: string[];
  notes: string[];
}

function isImportReport(value: unknown): value is ImportReport {
  return (
    isObject(value) &&
    typeof value.screen === "string" &&
    Array.isArray(value.containers) &&
    Array.isArray(value.generatedIds) &&
    isObject(value.tokens) &&
    Array.isArray(value.candidates)
  );
}

export async function loadImportReport(
  dir: string,
  deps: FileDeps = projectFiles(IMPORTS_ROOT, dir),
): Promise<Loaded<{ report: ImportReport }>> {
  let report: unknown;
  try {
    report = await deps.json("report.json");
  } catch (error) {
    return { ok: false, message: `Cannot read import report "${dir}": ${describe(error)}` };
  }
  if (!isImportReport(report)) {
    return { ok: false, message: `Import report "${dir}" has an unexpected format.` };
  }
  return { ok: true, report };
}

export function lowConfidenceIds(report: ImportReport): string[] {
  return report.containers.filter((container) => container.confidence === "low").map((container) => container.node);
}

export interface ImportRows {
  low: { node: string; note: string | null }[];
  generated: { node: string; source: string }[];
  unmatched: { node: string; field: string; value: string }[];
  inferred: { path: string; value: string; uses: number }[];
  candidates: { signature: string; count: number; nodes: string[] }[];
}

export function importRows(report: ImportReport): ImportRows {
  return {
    low: report.containers
      .filter((container) => container.confidence === "low")
      .map((container) => ({ node: container.node, note: container.note })),
    generated: report.generatedIds.map((entry) => ({
      node: entry.id,
      source: [entry.nativeType, entry.text ? `"${entry.text}"` : ""].filter(Boolean).join(" "),
    })),
    unmatched: report.tokens.unmatched,
    inferred: report.tokens.inferred.map((entry) => ({ path: entry.path, value: findingValue(entry.value, null), uses: entry.uses })),
    candidates: report.candidates,
  };
}
