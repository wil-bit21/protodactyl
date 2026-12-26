import { createContext } from "preact";
import { type ChangeSpec, type EditTarget } from "../../edit-target";
import { type SendResult } from "../../ops";
import { type LayoutNode } from "../geometry";

export type Raw = Record<string, any>;

export interface FieldError {
  message: string;
  hint: string | null;
  path: string | null;
  section?: string;
  anchor?: string;
}

export interface SectionError {
  error: FieldError;
  field: string;
  anchor?: string;
}

export interface ComponentDoc {
  props?: Record<string, { type?: string; default?: unknown }>;
  variants?: Record<string, unknown[]>;
}

export interface PanelContext {
  node: LayoutNode;
  raw: Raw;
  target: EditTarget;
  tokens: Record<string, unknown> | undefined;
  mode: string | null;
  errors: Record<string, FieldError>;
  setError: (field: string, error: FieldError | null) => void;
  live: () => Raw;
  sectionErrors: Record<string, SectionError>;
  clearSection: (section: string) => void;
  touch: () => void;
  commit: (field: string, changes: ChangeSpec, label?: string, section?: string) => Promise<boolean>;
  insets?: number[];
  rows: Set<string>;
}

export const Panel = createContext<PanelContext>(null as unknown as PanelContext);

const LIST_ELEMENT = /^(effects|fill\.stops)\.(\d+)(?:\.|$)/;

export function anchorOf(node: Raw | null | undefined, field: string): string | undefined {
  const match = LIST_ELEMENT.exec(field);
  if (!match) return undefined;
  let list: unknown = node;
  for (const part of match[1].split(".")) list = (list as Raw | undefined)?.[part];
  const element = Array.isArray(list) ? list[Number(match[2])] : undefined;
  return JSON.stringify(element ?? null);
}

interface Failure {
  error: FieldError;
  field: string | null;
}

function fieldOfDiagnostic(field: unknown): string | null {
  if (typeof field !== "string" || field === "") return null;
  return field.replace(/\[(\d+)\]/g, ".$1");
}

export function failureOf(result: Extract<SendResult, { ok: false }>, committed: string): Failure {
  const details = "details" in result ? (result.details as Raw | null) : null;
  const diagnostics: Raw[] = details && Array.isArray(details.diagnostics) ? details.diagnostics.filter((entry: unknown) => typeof entry === "object" && entry !== null) : [];
  const own = diagnostics.find((entry) => fieldOfDiagnostic(entry.details?.field) === committed);
  const diagnostic = own ?? diagnostics.find((entry) => typeof entry.message === "string") ?? diagnostics[0];
  const topHint = "hint" in result && result.hint ? result.hint : null;
  if (diagnostic && typeof diagnostic.message === "string") {
    const hint = typeof diagnostic.hint === "string" && diagnostic.hint ? diagnostic.hint : topHint;
    return { error: { message: diagnostic.message, hint, path: null }, field: fieldOfDiagnostic(diagnostic.details?.field) };
  }
  let path: string | null = null;
  if (details && typeof details === "object") {
    if (typeof details.node === "string") path = String(details.node);
    else if (typeof diagnostic?.at === "string") path = diagnostic.at;
    else if (typeof details.path === "string") path = details.path;
  }
  return { error: { message: result.message, hint: topHint, path }, field: null };
}
