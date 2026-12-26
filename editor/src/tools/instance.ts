import { actionAvailable, isPlainTarget, NOT_AVAILABLE_HERE, type EditTarget } from "../edit-target";
import { getApiJson } from "../api";
import { view as senderView } from "../ops";
import { selection } from "../store";
import { EDIT_THE_COMPONENT, findRaw, isContainerType, parentOfRaw, type Point } from "./drop";
import { planAddIcon, planAddImage, planAddInstance, planInsertSnippet, type Created } from "./plans";
import { perform, rawRoot, selectCreated } from "./select";
import { pendingComponent, setTool, showAlert } from "./tool-state";

export interface SnippetChoice {
  name: string;
  description: string;
  fallback: string;
  choices: string[];
}

export interface SnippetInfo {
  name: string;
  description: string;
  params: string[];
  choices: SnippetChoice[];
}

export function choicesOf(defs: unknown): SnippetChoice[] {
  if (!defs || typeof defs !== "object") return [];
  return Object.entries(defs as Record<string, Record<string, unknown> | null>).flatMap(([name, def]) => {
    if (def?.kind !== "choice" || !Array.isArray(def.choices)) return [];
    return [{ name, description: String(def.description ?? ""), fallback: String(def.default ?? ""), choices: def.choices.map(String) }];
  });
}

export async function listSnippets(signal?: AbortSignal): Promise<SnippetInfo[]> {
  const body = await getApiJson<unknown>("/api/snippets", signal);
  if (!Array.isArray(body)) throw new Error("the snippet list is not a list");
  return body.flatMap((entry) => {
    const item = entry as Partial<SnippetInfo> | null;
    if (!item || typeof item.name !== "string") return [];
    return [{ name: item.name, description: typeof item.description === "string" ? item.description : "", params: Array.isArray(item.params) ? item.params.map(String) : [], choices: choicesOf((entry as { paramDefs?: unknown }).paramDefs) }];
  });
}

function leafPaths(tokens: unknown): Set<string> {
  const paths = new Set<string>();
  const walk = (node: unknown, prefix: string) => {
    if (!node || typeof node !== "object" || Array.isArray(node)) return;
    const record = node as Record<string, unknown>;
    if ("$value" in record) {
      paths.add(prefix);
      return;
    }
    for (const [key, value] of Object.entries(record)) {
      if (key.startsWith("$")) continue;
      walk(value, prefix ? `${prefix}.${key}` : key);
    }
  };
  walk(tokens, "");
  return paths;
}

export function addedTokenPaths(before: unknown, after: unknown): string[] {
  const known = leafPaths(before);
  return [...leafPaths(after)].filter((path) => !known.has(path));
}

export function insertParent(screen: string, selected: string | null): string | { refused: string } {
  const root = rawRoot(screen);
  if (!root) return { refused: "Select a screen first" };
  if (!selected) return root.id;
  const node = findRaw(root, selected);
  if (!node) return selected.includes(".") ? { refused: `This node is inside an instance: ${EDIT_THE_COMPONENT}` } : root.id;
  if (isContainerType(node)) return node.id;
  return parentOfRaw(root, selected)?.id ?? root.id;
}

interface InsertContext {
  screen: string;
  target: EditTarget;
  parent: string;
}

export function contextFor(kind: "plain" | "add"): InsertContext | null {
  const current = selection.value;
  if (!current.screen) return null;
  const parent = insertParent(current.screen, current.node);
  if (typeof parent !== "string") {
    showAlert("canvas", { message: parent.refused });
    return null;
  }
  const target: EditTarget = { screen: current.screen, node: parent, state: current.state };
  if (kind === "plain" ? !isPlainTarget(target) : !actionAvailable(target, "add")) {
    showAlert("canvas", { message: NOT_AVAILABLE_HERE });
    return null;
  }
  return { screen: current.screen, target, parent };
}

export async function placeInstance(target: EditTarget, at: Point): Promise<void> {
  const component = pendingComponent.value;
  if (!component) return;
  const created: Created = { id: null };
  const result = await perform("canvas", planAddInstance(target, { parent: target.node, at, component, created }));
  if (result.ok) selectCreated(target.screen, created.id);
  else setTool("select");
}

export async function insertSnippet(snippet: string, params?: Record<string, unknown>): Promise<void> {
  const context = contextFor("plain");
  if (!context) return;
  const created: Created = { id: null };
  const tokensBefore = senderView().file("tokens.json");
  const result = await perform("canvas", planInsertSnippet(context.target, { parent: context.parent, snippet, params, created }));
  if (!result.ok) return;
  const added = addedTokenPaths(tokensBefore, senderView().file("tokens.json"));
  if (added.length) showAlert("canvas", { kind: "note", message: `Added tokens: ${added.join(", ")}` });
  selectCreated(context.screen, created.id);
}

export async function insertIcon(name: string): Promise<void> {
  const context = contextFor("add");
  if (!context) return;
  const created: Created = { id: null };
  const result = await perform("canvas", planAddIcon(context.target, { parent: context.parent, name, created }));
  if (result.ok) selectCreated(context.screen, created.id);
}

export async function insertImage(): Promise<void> {
  const context = contextFor("add");
  if (!context) return;
  const created: Created = { id: null };
  const result = await perform("canvas", planAddImage(context.target, { parent: context.parent, created }));
  if (result.ok) selectCreated(context.screen, created.id);
}

export function pickComponent(id: string): void {
  pendingComponent.value = id;
  setTool("instance");
}
