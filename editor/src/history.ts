import { computed, signal } from "@preact/signals";
import { ApiError, postRedo, postUndo, type OpsResult, type StepBody } from "./api";
import {
  absorb,
  currentRevOf,
  exclusive,
  hasFiles,
  isWriteLocked,
  messageOf,
  onRecorded,
  retryLocked,
  type GestureEntry,
  type Sender,
} from "./ops";
import { followRename } from "./selection-follow";
import { dismissError, notify as defaultNotify, type StatusLevel } from "./store";
import { typingTarget } from "./typing";

export const HISTORY_LIMIT = 200;

export type StepResult =
  | { ok: true; label: string; via: string | undefined }
  | { ok: false; reason: "nothing" | "refused" | "raced" | "busy" | "failed" | "unreachable"; message: string; hint?: string };

export interface HistoryDeps {
  sender: Pick<Sender, "exclusive" | "absorb" | "retryLocked">;
  undo: (body: StepBody) => Promise<OpsResult>;
  redo: (body: StepBody) => Promise<OpsResult>;
  notify: (message: string, level: StatusLevel) => void;
  acted?: () => void;
  follow?: () => () => void;
}

type Way = "undo" | "redo";

function hintOf(error: unknown): string | undefined {
  const hint = error instanceof ApiError ? error.body?.hint : undefined;
  return hint ? hint : undefined;
}

function sentence(text: string): string {
  return text ? text[0].toUpperCase() + text.slice(1) : text;
}

export function createHistory(deps: HistoryDeps) {
  const undoStack = signal<GestureEntry[]>([]);
  const redoStack = signal<GestureEntry[]>([]);
  const canUndo = computed(() => undoStack.value.length > 0);
  const canRedo = computed(() => redoStack.value.length > 0);
  const undoLabel = computed(() => undoStack.value.at(-1)?.label ?? null);
  const redoLabel = computed(() => redoStack.value.at(-1)?.label ?? null);

  const record = (entry: GestureEntry) => {
    undoStack.value = [...undoStack.value, entry].slice(-HISTORY_LIMIT);
    redoStack.value = [];
  };

  const reset = () => {
    undoStack.value = [];
    redoStack.value = [];
  };

  const refuse = async (way: Way, entry: GestureEntry, error: unknown): Promise<StepResult> => {
    const message = messageOf(error);
    const hint = hintOf(error);
    const tail = hint ? `. ${sentence(hint)}` : "";
    const wording = way === "undo" ? "undoing" : "redoing";
    if (error instanceof ApiError && error.status === 409) {
      if (hasFiles(error)) {
        deps.notify(`${message}${tail}`, "error");
        return { ok: false, reason: "refused", message, ...(hint ? { hint } : {}) };
      }
      deps.notify(`the project changed while ${wording} "${entry.label}", press ${way} again`, "warn");
      await deps.sender.absorb({ projectRev: currentRevOf(error) });
      return { ok: false, reason: "raced", message };
    }
    if (!(error instanceof ApiError)) {
      deps.notify(`couldn't ${way} "${entry.label}": the server is unreachable`, "error");
      return { ok: false, reason: "unreachable", message: "the server is unreachable" };
    }
    deps.notify(`couldn't ${way} "${entry.label}": ${message}${tail}`, "error");
    return { ok: false, reason: isWriteLocked(error) ? "busy" : "failed", message, ...(hint ? { hint } : {}) };
  };

  const run = async (way: Way): Promise<StepResult> => {
    const entry = way === "undo" ? undoStack.value.at(-1) : redoStack.value.at(-1);
    if (!entry) {
      const message = `Nothing to ${way}`;
      deps.notify(message, "info");
      return { ok: false, reason: "nothing", message };
    }
    let reply: OpsResult;
    try {
      reply = await deps.sender.retryLocked(() => (way === "undo" ? deps.undo(entry.body) : deps.redo(entry.body)));
    } catch (error) {
      return refuse(way, entry, error);
    }
    const opposite = way === "undo" ? reply.redo : reply.undo;
    const source = way === "undo" ? undoStack : redoStack;
    const target = way === "undo" ? redoStack : undoStack;
    source.value = source.value.slice(0, -1);
    if (opposite && typeof opposite === "object") {
      target.value = [...target.value, { label: entry.label, body: opposite }].slice(-HISTORY_LIMIT);
    }
    const followed = deps.follow?.();
    await deps.sender.absorb(reply);
    followed?.();
    const shown = `${way === "undo" ? "Undo" : "Redo"}: ${entry.label}`;
    if (opposite && typeof opposite === "object") deps.notify(shown, "info");
    else deps.notify(`${shown} (it cannot be ${way === "undo" ? "redone" : "undone"})`, "warn");
    return { ok: true, label: entry.label, via: reply.via };
  };

  const step = (way: Way): Promise<StepResult> => {
    deps.acted?.();
    return deps.sender.exclusive(() => run(way));
  };

  return {
    undoStack,
    redoStack,
    canUndo,
    canRedo,
    undoLabel,
    redoLabel,
    record,
    reset,
    undo: (): Promise<StepResult> => step("undo"),
    redo: (): Promise<StepResult> => step("redo"),
  };
}

const instance = createHistory({
  sender: { exclusive, absorb, retryLocked },
  undo: postUndo,
  redo: postRedo,
  notify: defaultNotify,
  acted: dismissError,
  follow: followRename,
});

onRecorded(instance.record);

export const undoStack = instance.undoStack;
export const redoStack = instance.redoStack;
export const canUndo = instance.canUndo;
export const canRedo = instance.canRedo;
export const undoLabel = instance.undoLabel;
export const redoLabel = instance.redoLabel;
export const undo = instance.undo;
export const redo = instance.redo;

export interface KeyActions {
  undo: () => unknown;
  redo: () => unknown;
}

function emptyField(target: EventTarget | null): boolean {
  return (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) && target.value === "";
}

export function handleHistoryKey(event: KeyboardEvent, actions: KeyActions = { undo, redo }): boolean {
  if (event.altKey || event.repeat || !(event.ctrlKey || event.metaKey)) return false;
  if (typingTarget(event.target) && !emptyField(event.target)) return false;
  const typed = event.key.toLowerCase();
  const letter = /^[a-z]$/.test(typed) ? typed : event.code.startsWith("Key") ? event.code.slice(3).toLowerCase() : typed;
  let way: Way | null = null;
  if (letter === "z") way = event.shiftKey ? "redo" : "undo";
  else if (letter === "y" && event.ctrlKey && !event.metaKey && !event.shiftKey) way = "redo";
  if (!way) return false;
  event.preventDefault();
  void actions[way]();
  return true;
}

export function installHistoryKeys(target: Window | Document = window, actions?: KeyActions): () => void {
  const listener = (event: Event) => {
    handleHistoryKey(event as KeyboardEvent, actions);
  };
  target.addEventListener("keydown", listener);
  return () => target.removeEventListener("keydown", listener);
}
