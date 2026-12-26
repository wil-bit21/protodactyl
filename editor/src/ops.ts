import { ApiError, postOps, type ExpectRev, type Op, type OpsResult, type StepBody } from "./api";
import type { LayoutNode, LayoutResult } from "./panels/geometry";
import { renderer as defaultRenderer, type LayoutRequest, type Renderer } from "./renderer";
import { CHANGED_BY_ANOTHER } from "./refusal";
import { markPreview } from "./session";
import { adoptFileRevs, dismissError, fileRevFor, loadedRevFor, loadProject, notify, project, projectRev, type StatusLevel } from "./store";

export interface GestureEntry {
  label: string;
  body: StepBody;
}

export type SendResult =
  | { ok: true; projectRev: string | null; changed: string[]; fileRevs: Record<string, string>; entry: GestureEntry | null }
  | { ok: false; conflict: true; currentRev: string | null; message: string; hint?: string | null }
  | { ok: false; conflict: false; message: string; code: string | null; hint: string | null; details: unknown };

export interface View {
  file: (path: string) => any;
  node: (screen: string, id: string) => Record<string, any> | null;
  trial?: <T>(request: LayoutRequest, run: (lay: (tried: Op[]) => LayoutNode) => T) => T | null;
  version?: () => unknown[];
}

export type PlanOutcome = { batch: Op[]; label: string } | { refused: string; label?: string };

export type Plan = (view: View) => PlanOutcome;

export interface SenderDeps {
  renderer: Pick<Renderer, "ready" | "apply" | "restore" | "commit" | "idle"> & Partial<Pick<Renderer, "layout">>;
  post: (ops: Op[], expectRev: ExpectRev, label: string) => Promise<OpsResult>;
  reload: () => Promise<boolean>;
  fileRev: (path: string) => string | null;
  loadedRev: (path: string) => string | null;
  projectRev: () => string | null;
  baseFiles: () => Record<string, unknown>;
  adopt: (revs: Record<string, string> | undefined) => void;
  preview: () => void;
  record: (entry: GestureEntry) => void;
  acted?: () => void;
  notify: (message: string, level: StatusLevel) => void;
  sleep: (ms: number) => Promise<void>;
  subscribe: (callback: () => void) => () => void;
}

export interface Sender {
  send: (batch: Op[], label: string) => Promise<SendResult>;
  sendPlan: (plan: Plan) => Promise<SendResult>;
  view: () => View;
  preview: (batch: Op[]) => void;
  cancelPreview: () => void;
  exclusive: <T>(task: () => Promise<T>) => Promise<T>;
  absorb: (reply: Pick<OpsResult, "projectRev" | "fileRevs">) => Promise<void>;
  retryLocked: <T>(call: () => Promise<T>) => Promise<T>;
}

export const LABEL_LIMIT = 80;
export const LOCK_RETRY_MS = 300;
export const CATCH_UP_TRIES = 6;
export const CATCH_UP_MS = 150;

const recordListeners = new Set<(entry: GestureEntry) => void>();

export function onRecorded(listener: (entry: GestureEntry) => void): () => void {
  recordListeners.add(listener);
  return () => recordListeners.delete(listener);
}

const SCREEN_OPS = new Set([
  "screen.set",
  "state.add",
  "state.set",
  "state.rm",
  "state.override",
  "node.add",
  "node.set",
  "node.unset",
  "node.mv",
  "node.rm",
  "node.dup",
  "snippet.insert",
  "annotation.add",
  "annotation.rm",
]);

const TOKEN_OPS = new Set(["token.set", "token.rm", "tokens.put"]);
const FLOW_OPS = new Set(["flow.link", "flow.unlink", "flow.start", "flows.put"]);

function str(value: unknown): string | null {
  return typeof value === "string" && value ? value : null;
}

function idOf(value: unknown): string | null {
  return typeof value === "object" && value !== null ? str((value as { id?: unknown }).id) : null;
}

function pathOf(op: Op): string | null {
  const name = String(op.op ?? "");
  if (SCREEN_OPS.has(name)) {
    const id = str(op.screen);
    return id ? `screens/${id}.json` : null;
  }
  if (name === "screen.put") {
    const id = idOf(op.screen);
    return id ? `screens/${id}.json` : null;
  }
  if (TOKEN_OPS.has(name)) return "tokens.json";
  if (FLOW_OPS.has(name)) return "flows.json";
  if (name === "component.set" || name === "component.rm") {
    const id = str(op.id);
    return id ? `components/${id}.json` : null;
  }
  if (name === "component.add" || name === "component.put") {
    const id = idOf(op.component);
    return id ? `components/${id}.json` : null;
  }
  return null;
}

export function primaryPath(batch: Op[]): string | null {
  if (!batch.length) return null;
  const first = pathOf(batch[0]);
  if (first === null) return null;
  return batch.every((op) => pathOf(op) === first) ? first : null;
}

export function expectRevFor(batch: Op[], lookup: Pick<SenderDeps, "fileRev" | "projectRev">): ExpectRev {
  const path = primaryPath(batch);
  const file = path ? lookup.fileRev(path) : null;
  if (path && file) return { file, path };
  const rev = lookup.projectRev();
  return rev ? { project: rev } : null;
}

export function messageOf(error: unknown): string {
  if (error instanceof ApiError) return error.body?.message ?? error.message;
  if (typeof error === "object" && error !== null && "message" in error) return String((error as { message: unknown }).message);
  return String(error);
}

export function codeOf(error: unknown): string | null {
  return error instanceof ApiError ? (error.body?.code ?? null) : null;
}

export function hintOf(error: unknown): string | null {
  const hint = error instanceof ApiError ? error.body?.hint : undefined;
  return hint ? hint : null;
}

export function detailsOf(error: unknown): unknown {
  return error instanceof ApiError ? (error.body?.details ?? null) : null;
}

export function isConflict(error: unknown): error is ApiError {
  return error instanceof ApiError && error.status === 409;
}

export function isWriteLocked(error: unknown): boolean {
  if (!(error instanceof ApiError) || error.status !== 503) return false;
  const details = error.body?.details as { reason?: unknown } | undefined;
  return details?.reason === "write_locked";
}

export function hasFiles(error: unknown): boolean {
  if (!(error instanceof ApiError)) return false;
  const details = error.body?.details as { files?: unknown } | undefined;
  return Array.isArray(details?.files) && details.files.length > 0;
}

export function currentRevOf(error: ApiError): string | null {
  const details = error.body?.details as { current?: { projectRev?: unknown } } | undefined;
  const rev = details?.current?.projectRev;
  return typeof rev === "string" ? rev : null;
}

interface Entry {
  batch: Op[];
  label: string;
  state: "queued" | "sending" | "replaying";
  plan: Plan | null;
  conflict: boolean;
  noop: boolean;
  dropped: string | null;
  silent: boolean;
  included: boolean;
  result: Record<string, string | null> | null;
  revsAtSend: Record<string, string | null>;
  loadedAtSend: Record<string, string | null>;
  baseAtSend: Record<string, unknown> | null;
}

function cutLabel(label: string): string {
  const characters = Array.from(label);
  return characters.length > LABEL_LIMIT ? characters.slice(0, LABEL_LIMIT).join("") : label;
}

const PARSED_TEXTS = 3;

export function createSender(deps: SenderDeps): Sender {
  let tail: Promise<unknown> = Promise.resolve();
  const pending: Entry[] = [];
  let drag: { batch: Op[]; result: Record<string, string | null> | null } | null = null;
  let base: Record<string, unknown> | null = null;
  const baseText = new Map<string, string | null>();
  const overlay = new Map<string, string | null>();
  const parsed = new Map<string, { text: string; value: any }[]>();
  let adoptedProjectRev: string | null = null;
  let halted = false;
  let restoreReported = false;
  let confirmations = 0;

  const syncBase = () => {
    const current = deps.baseFiles();
    if (current === base) return;
    base = current;
    baseText.clear();
    overlay.clear();
    adoptedProjectRev = null;
  };

  const confirmedText = (path: string): string | null => {
    if (overlay.has(path)) return overlay.get(path) ?? null;
    if (baseText.has(path)) return baseText.get(path) ?? null;
    const text = base && path in base ? (JSON.stringify(base[path]) ?? null) : null;
    baseText.set(path, text);
    return text;
  };

  const revsFor = (entry: Entry): Record<string, string | null> => {
    const paths = entry.result ? Object.keys(entry.result) : [primaryPath(entry.batch) ?? ""].filter(Boolean);
    return Object.fromEntries(paths.map((path) => [path, deps.fileRev(path)]));
  };

  const includedByLoad = (entry: Entry): boolean => Object.entries(entry.revsAtSend).some(([path, rev]) => deps.fileRev(path) !== rev);

  const loadedPast = (entry: Entry, path: string): boolean => {
    if (!(path in entry.revsAtSend)) return false;
    const loaded = deps.loadedRev(path);
    return loaded !== entry.loadedAtSend[path] && loaded !== entry.revsAtSend[path];
  };

  const textAt = (path: string, before: Entry | null): string | null => {
    syncBase();
    let found: string | null | undefined;
    for (const entry of pending) {
      if (entry === before) break;
      if (entry.dropped || entry.included || entry.noop) continue;
      const result = entry.result;
      if (result && path in result) found = result[path];
    }
    return found !== undefined ? found : confirmedText(path);
  };

  const restoreTo = (paths: Set<string>, text: (path: string) => string | null): boolean => {
    try {
      deps.renderer.restore([...paths], Object.fromEntries([...paths].map((path) => [path, text(path)])));
      restoreReported = false;
      return true;
    } catch (error) {
      if (!restoreReported) {
        restoreReported = true;
        deps.notify(`couldn't refresh the preview: ${messageOf(error)}`, "error");
        void deps.reload();
      }
      return false;
    }
  };

  const parsedFile = (path: string, text: string): any => {
    const kept = parsed.get(path) ?? [];
    const found = kept.find((entry) => entry.text === text);
    if (found) return found.value;
    let value: any = null;
    try {
      value = JSON.parse(text);
    } catch {
      value = null;
    }
    parsed.set(path, [{ text, value }, ...kept].slice(0, PARSED_TEXTS));
    return value;
  };

  const viewBefore = (before: Entry | null): View => {
    const file = (path: string) => {
      const text = textAt(path, before);
      return text === null ? null : parsedFile(path, text);
    };
    const find = (node: any, id: string): Record<string, any> | null => {
      if (!node || typeof node !== "object") return null;
      if (node.id === id) return node;
      for (const child of Array.isArray(node.children) ? node.children : []) {
        const found = find(child, id);
        if (found) return found;
      }
      return null;
    };
    const trial = <T>(request: LayoutRequest, run: (lay: (tried: Op[]) => LayoutNode) => T): T | null => {
      const { renderer } = deps;
      if (!renderer.layout || !renderer.ready()) return null;
      const held = (path: string) => (!before && drag?.result && path in drag.result ? drag.result[path] : textAt(path, before));
      const paths = new Set([`screens/${request.screen}.json`, ...(before ? [] : Object.keys(drag?.result ?? {}))]);
      if (!restoreTo(paths, (path) => textAt(path, before))) return null;
      try {
        return run((tried) => {
          if (tried.length) for (const path of Object.keys(renderer.apply(tried))) paths.add(path);
          return (renderer.layout!(request) as LayoutResult).root;
        });
      } catch {
        return null;
      } finally {
        restoreTo(paths, held);
      }
    };
    const version = () => {
      syncBase();
      const results: unknown[] = [];
      for (const entry of pending) {
        if (entry === before) break;
        if (!entry.dropped && !entry.included && !entry.noop) results.push(entry.result);
      }
      return [base, confirmations, ...results];
    };
    return { file, node: (screen, id) => find(file(`screens/${screen}.json`)?.root, id), trial, version };
  };

  const replan = (entry: Entry) => {
    if (!entry.plan) return;
    const outcome = entry.plan(viewBefore(entry));
    if ("refused" in outcome) {
      entry.dropped = outcome.refused;
      entry.conflict = true;
      entry.noop = false;
      entry.result = null;
      return;
    }
    entry.batch = outcome.batch;
    entry.label = cutLabel(outcome.label);
    entry.noop = outcome.batch.length === 0;
    if (entry.noop) entry.result = null;
  };

  const tryApply = (batch: Op[]): Record<string, string | null> | null => {
    if (!deps.renderer.ready()) return null;
    try {
      return deps.renderer.apply(batch);
    } catch {
      return null;
    }
  };

  const rebuild = (extra: string[] = []) => {
    syncBase();
    if (!deps.renderer.ready()) {
      for (const entry of pending) {
        if (!entry.dropped && entry.plan && entry.state !== "sending") replan(entry);
      }
      return;
    }
    const paths = new Set(extra);
    for (const entry of pending) for (const path of Object.keys(entry.result ?? {})) paths.add(path);
    for (const path of Object.keys(drag?.result ?? {})) paths.add(path);
    if (paths.size && !restoreTo(paths, confirmedText)) return;
    for (const entry of pending) {
      if (entry.dropped) continue;
      if (entry.plan && entry.state !== "sending") {
        replan(entry);
        if (entry.dropped || entry.noop) continue;
      }
      entry.included = false;
      if (entry.state === "sending" && includedByLoad(entry)) {
        entry.included = true;
        continue;
      }
      try {
        entry.result = deps.renderer.apply(entry.batch);
      } catch (error) {
        entry.result = null;
        if (entry.state !== "sending") entry.dropped = messageOf(error);
      }
    }
    if (drag) drag.result = tryApply(drag.batch);
    deps.preview();
  };

  deps.subscribe(() => {
    syncBase();
    void Promise.resolve()
      .then(() => deps.renderer.idle())
      .then(() => {
        if (pending.length || drag) rebuild();
      });
  });

  const reloadPast = async (stale: Record<string, string | null | undefined>): Promise<boolean> => {
    const watched = Object.entries(stale).filter((pair): pair is [string, string] => typeof pair[1] === "string");
    for (let attempt = 0; ; attempt += 1) {
      if (!(await deps.reload())) return false;
      const behind = watched.some(([path, rev]) => deps.loadedRev(path) === rev);
      if (!behind || attempt >= CATCH_UP_TRIES) return true;
      await deps.sleep(CATCH_UP_MS);
    }
  };

  const staleBefore = (known: (path: string) => string | null | undefined, written: Record<string, string> | undefined) =>
    Object.fromEntries(
      Object.entries(written ?? {})
        .filter(([path, rev]) => known(path) !== rev)
        .map(([path]) => [path, known(path)]),
    );

  const retryLocked = async <T>(call: () => Promise<T>): Promise<T> => {
    try {
      return await call();
    } catch (error) {
      if (!isWriteLocked(error)) throw error;
      await deps.sleep(LOCK_RETRY_MS);
      return call();
    }
  };

  const postOnce = (batch: Op[], label: string): Promise<OpsResult> => {
    const lookup = () => {
      syncBase();
      return { fileRev: deps.fileRev, projectRev: () => adoptedProjectRev ?? deps.projectRev() };
    };
    return retryLocked(() => deps.post(batch, expectRevFor(batch, lookup()), label));
  };

  const remove = (entry: Entry) => {
    const index = pending.indexOf(entry);
    if (index >= 0) pending.splice(index, 1);
  };

  const succeed = async (entry: Entry, reply: OpsResult): Promise<SendResult> => {
    syncBase();
    remove(entry);
    const fileRevs = reply.fileRevs ?? {};
    const changed = reply.changed ?? [];
    if (!entry.included) entry.included = includedByLoad(entry);
    const stale = staleBefore((path) => entry.revsAtSend[path], reply.fileRevs);
    const newer = Object.keys(fileRevs).filter((path) => loadedPast(entry, path));
    deps.adopt(newer.length ? Object.fromEntries(Object.entries(fileRevs).filter(([path]) => !newer.includes(path))) : reply.fileRevs);
    if (reply.projectRev && !newer.length) adoptedProjectRev = reply.projectRev;
    const unsure = !entry.included && base !== entry.baseAtSend;
    if (!entry.included) {
      const result = entry.result;
      const shown = result ? changed.filter((path) => path in result) : [];
      if (result && shown.length === changed.length) {
        for (const path of shown) overlay.set(path, result[path]);
        confirmations += 1;
        deps.renderer.commit(shown, fileRevs);
        if (unsure) void deps.reload();
      } else {
        if (await reloadPast(stale)) {
          syncBase();
          await deps.renderer.idle();
          rebuild();
        }
      }
    }
    const entryLog: GestureEntry | null = reply.undo && typeof reply.undo === "object" ? { label: entry.label, body: reply.undo } : null;
    if (entryLog) deps.record(entryLog);
    return { ok: true, projectRev: reply.projectRev, changed, fileRevs, entry: entryLog };
  };

  const failure = (entry: Entry, message: string, error: unknown): SendResult => {
    if (!entry.silent) deps.notify(`couldn't apply "${entry.label}": ${message}`, "error");
    if (entry.conflict) return { ok: false, conflict: true, currentRev: null, message };
    if (isConflict(error) && entry.plan) return { ok: false, conflict: true, currentRev: currentRevOf(error), message: CHANGED_BY_ANOTHER, hint: message };
    if (isConflict(error)) return { ok: false, conflict: true, currentRev: currentRevOf(error), message };
    return { ok: false, conflict: false, message, code: codeOf(error), hint: hintOf(error), details: detailsOf(error) };
  };

  const process = async (entry: Entry): Promise<SendResult> => {
    let replayed = false;
    for (;;) {
      if (entry.dropped) {
        remove(entry);
        return failure(entry, entry.dropped, null);
      }
      if (entry.noop) {
        remove(entry);
        return { ok: true, projectRev: deps.projectRev(), changed: [], fileRevs: {}, entry: null };
      }
      entry.state = "sending";
      syncBase();
      entry.revsAtSend = revsFor(entry);
      entry.loadedAtSend = Object.fromEntries(Object.keys(entry.revsAtSend).map((path) => [path, deps.loadedRev(path)]));
      entry.baseAtSend = base;
      try {
        return await succeed(entry, await postOnce(entry.batch, entry.label));
      } catch (error) {
        entry.state = "replaying";
        if (isConflict(error) && !replayed) {
          replayed = true;
          if (await reloadPast(entry.revsAtSend)) {
            syncBase();
            await deps.renderer.idle();
            rebuild();
            continue;
          }
        }
        const touched = Object.keys(entry.result ?? {});
        remove(entry);
        if (!(error instanceof ApiError)) {
          halted = true;
          for (const other of pending) {
            other.dropped = "the server is unreachable";
            other.silent = true;
          }
        }
        rebuild(touched);
        return failure(entry, messageOf(error), error);
      }
    }
  };

  const dropDrag = () => {
    if (!drag) return;
    const touched = Object.keys(drag.result ?? {});
    drag = null;
    rebuild(touched);
  };

  const enqueue = (entry: Entry): Promise<SendResult> => {
    if (halted) entry.dropped = "the server is unreachable";
    pending.push(entry);
    if (!halted) {
      entry.result = tryApply(entry.batch);
      deps.preview();
      void deps.renderer.idle().then(deps.preview);
    }
    const run = tail.then(() => process(entry));
    tail = run.catch(() => undefined);
    return run;
  };

  const blank = (batch: Op[], label: string, plan: Plan | null): Entry => ({
    batch,
    label,
    state: "queued",
    plan,
    conflict: false,
    noop: false,
    dropped: null,
    silent: halted,
    included: false,
    result: null,
    revsAtSend: {},
    loadedAtSend: {},
    baseAtSend: null,
  });

  return {
    send(batch, rawLabel) {
      const label = cutLabel(rawLabel);
      if (!batch.length) {
        return Promise.resolve({ ok: true, projectRev: deps.projectRev(), changed: [], fileRevs: {}, entry: null });
      }
      deps.acted?.();
      if (!pending.length) halted = false;
      syncBase();
      dropDrag();
      return enqueue(blank(batch, label, null));
    },
    sendPlan(plan) {
      deps.acted?.();
      if (!pending.length) halted = false;
      syncBase();
      dropDrag();
      const outcome = plan(viewBefore(null));
      if ("refused" in outcome) {
        const label = cutLabel(outcome.label ?? "edit");
        if (!halted) deps.notify(`couldn't apply "${label}": ${outcome.refused}`, "error");
        return Promise.resolve({ ok: false, conflict: true, currentRev: null, message: outcome.refused });
      }
      if (!outcome.batch.length) {
        return Promise.resolve({ ok: true, projectRev: deps.projectRev(), changed: [], fileRevs: {}, entry: null });
      }
      return enqueue(blank(outcome.batch, cutLabel(outcome.label), plan));
    },
    view() {
      syncBase();
      return viewBefore(null);
    },
    preview(batch) {
      if (!deps.renderer.ready()) return;
      drag = { batch, result: drag?.result ?? null };
      rebuild();
    },
    cancelPreview() {
      dropDrag();
    },
    exclusive(task) {
      const run = tail.then(task);
      tail = run.catch(() => undefined);
      return run;
    },
    async absorb(reply) {
      syncBase();
      const stale = staleBefore(deps.loadedRev, reply.fileRevs);
      deps.adopt(reply.fileRevs);
      if (reply.projectRev) adoptedProjectRev = reply.projectRev;
      if (await reloadPast(stale)) {
        syncBase();
        await deps.renderer.idle();
        rebuild();
      } else {
        for (const entry of pending) {
          if (entry.plan && entry.state === "queued" && !entry.dropped) {
            entry.dropped = CHANGED_BY_ANOTHER;
            entry.conflict = true;
          }
        }
        rebuild();
      }
    },
    retryLocked,
  };
}

const instance = createSender({
  renderer: defaultRenderer,
  post: postOps,
  reload: loadProject,
  fileRev: fileRevFor,
  loadedRev: loadedRevFor,
  projectRev: () => projectRev.value,
  baseFiles: () => project.value?.files ?? {},
  adopt: adoptFileRevs,
  preview: () => markPreview(),
  record: (entry) => {
    for (const listener of recordListeners) listener(entry);
  },
  acted: dismissError,
  notify,
  sleep: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
  subscribe: (callback) => {
    let first = true;
    return project.subscribe(() => {
      if (first) {
        first = false;
        return;
      }
      callback();
    });
  },
});

export const send = instance.send;
export const sendPlan = instance.sendPlan;
export const view = instance.view;
export const preview = instance.preview;
export const cancelPreview = instance.cancelPreview;
export const exclusive = instance.exclusive;
export const absorb = instance.absorb;
export const retryLocked = instance.retryLocked;

if ((globalThis as { __PROTODACTYL_PERF__?: boolean }).__PROTODACTYL_PERF__) {
  (globalThis as { __PROTODACTYL_OPS__?: Sender }).__PROTODACTYL_OPS__ = instance;
}
