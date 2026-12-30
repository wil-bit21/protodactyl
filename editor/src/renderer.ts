import { getFileBytes } from "./api";
import type { Box, PlayApi, PlayFrame } from "./panels/player";
import { notify } from "./store";

export interface WasmRenderResult {
  readonly width: number;
  readonly height: number;
  readonly rgba: Uint8ClampedArray;
  free(): void;
}

export interface WasmSession {
  add_asset(path: string, bytes: Uint8Array): void;
  remove_asset(path: string): void;
  missing_assets_in(screens: string[]): string[];
  update(filesJson: string): void;
  update_files(filesJson: string): void;
  apply(opsJson: string): Record<string, string | null>;
  missing_assets(): string[];
  layout(screen: string, state?: string | null, mode?: string | null, device?: string | null): unknown;
  render(
    screen: string,
    state: string | null | undefined,
    mode: string | null | undefined,
    device: string | null | undefined,
    scale: number,
    frame: boolean,
  ): WasmRenderResult;
  render_component?(id: string, mode: string | null | undefined, scale: number, all: boolean): WasmRenderResult;
  component_layout?(id: string, mode: string | null | undefined, all: boolean): unknown;
  warnings?(): string[];
  play?(castJson: string, now: number): void;
  play_frame?(now: number): unknown;
  play_raster?(id: number): WasmRenderResult | undefined;
  play_rects?(screen: string, ids: string[]): unknown;
  play_press?(screen: string, id: string, x: number, y: number, now: number): void;
  play_release?(now: number): void;
  play_grab?(x: number, y: number, dx: number, dy: number): boolean;
  play_drag?(dx: number, dy: number, now: number): void;
  play_let_go?(vx: number, vy: number, now: number): void;
  play_wheel?(x: number, y: number, dx: number, dy: number, now: number): boolean;
  play_close?(): void;
}

export interface WasmModule {
  init(): Promise<void>;
  Session: new (filesJson: string) => WasmSession;
}

export interface WasmError {
  code: string;
  message: string;
  hint: string | null;
}

export interface RenderImage {
  width: number;
  height: number;
  rgba: Uint8ClampedArray;
}

export interface RenderRequest {
  screen: string;
  state?: string | null;
  mode?: string | null;
  device?: string | null;
  scale?: number;
  frame?: boolean;
}

export type LayoutRequest = Pick<RenderRequest, "screen" | "state" | "mode" | "device">;

export interface ComponentRequest {
  id: string;
  mode?: string | null;
  scale?: number;
  all?: boolean;
}

export type ComponentLayoutRequest = Pick<ComponentRequest, "id" | "mode" | "all">;

export interface RendererDeps {
  load: () => Promise<WasmModule>;
  fetchAsset: (path: string) => Promise<Uint8Array>;
  assetTimeoutMs?: number;
  report?: (error: unknown) => void;
}

export interface Renderer {
  sync(files: Record<string, unknown>, rev: string | null, fileRevs?: Record<string, string>): Promise<void>;
  apply(ops: Record<string, unknown>[]): Record<string, string | null>;
  restore(paths: string[], files: Record<string, string | null>): void;
  commit(changed: string[], fileRevs: Record<string, string>): void;
  idle(): Promise<void>;
  render(request: RenderRequest): RenderImage;
  layout(request: LayoutRequest): unknown;
  renderComponent?(request: ComponentRequest): RenderImage;
  componentLayout?(request: ComponentLayoutRequest): unknown;
  warnings?(): string[];
  player?: PlayApi;
  refreshAsset(path: string): Promise<void>;
  removeAsset(path: string): void;
  ready(): boolean;
}

export function isWasmError(value: unknown): value is WasmError {
  return typeof value === "object" && value !== null && "code" in value && "message" in value;
}

export const ASSET_TIMEOUT_MS = 10000;

const ASSET_FREE_KEYS = /^(text|name|visible|opacity|layout|size|position|constraints|radius|gap|padding|align|role|label|description|id|x|y|w|h)(\.|$)/;
const ASSET_FREE_OPS = new Set(["node.mv", "node.rm", "node.unset", "annotation.add", "annotation.rm", "flow.link", "flow.unlink", "flow.start", "token.rm"]);

export function mayNeedAssets(ops: Record<string, unknown>[]): boolean {
  return ops.some((op) => {
    const name = String(op.op ?? "");
    if (ASSET_FREE_OPS.has(name)) return false;
    if (name === "node.set" && typeof op.set === "object" && op.set !== null) {
      return Object.keys(op.set).some((key) => !ASSET_FREE_KEYS.test(key));
    }
    return true;
  });
}

function withTimeout<T>(work: Promise<T>, ms: number): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("asset fetch timed out")), ms);
    work.then(
      (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      (error: unknown) => {
        clearTimeout(timer);
        reject(error);
      },
    );
  });
}

export function createRenderer(deps: RendererDeps): Renderer {
  const timeout = deps.assetTimeoutMs ?? ASSET_TIMEOUT_MS;
  let session: WasmSession | null = null;
  let loading: Promise<WasmModule> | null = null;
  let syncedRev: string | null | undefined;
  let queue: Promise<void> = Promise.resolve();

  let lastRevs: Record<string, string> | null = null;
  let outstanding = new Set<string>();
  const serialised = new Map<string, { rev: string; json: string }>();

  const fetchPaths = async (active: WasmSession, paths: Iterable<string>, failed: Set<string>) => {
    for (const path of paths) {
      try {
        active.add_asset(path, await withTimeout(deps.fetchAsset(path), timeout));
      } catch {
        failed.add(path);
      }
    }
  };

  const WHOLE_PROJECT = /^(protodactyl\.json|tokens\.json|components\/)/;

  const changedPaths = (fileRevs: Record<string, string>): string[] | null => {
    if (!lastRevs) return null;
    const previous = lastRevs;
    const paths = new Set([...Object.keys(fileRevs), ...Object.keys(previous)]);
    return [...paths].filter((path) => fileRevs[path] !== previous[path]);
  };

  const jsonOf = (key: string, files: Record<string, unknown>, fileRevs: Record<string, string>): string => {
    const revision = fileRevs[key];
    const cached = serialised.get(key);
    if (revision !== undefined && cached && cached.rev === revision) return cached.json;
    const json = JSON.stringify(files[key]) ?? "null";
    if (revision !== undefined) serialised.set(key, { rev: revision, json });
    else serialised.delete(key);
    return json;
  };

  const serialiseSome = (files: Record<string, unknown>, fileRevs: Record<string, string>, paths: string[]): string => {
    const parts = paths.map((path) => {
      if (!(path in files)) {
        serialised.delete(path);
        return `${JSON.stringify(path)}:null`;
      }
      return `${JSON.stringify(path)}:${jsonOf(path, files, fileRevs)}`;
    });
    return `{${parts.join(",")}}`;
  };

  const serialise = (files: Record<string, unknown>, fileRevs: Record<string, string> | undefined): string => {
    if (!fileRevs) {
      serialised.clear();
      return JSON.stringify(files);
    }
    const parts: string[] = [];
    const seen = new Set<string>();
    for (const key of Object.keys(files)) {
      seen.add(key);
      parts.push(`${JSON.stringify(key)}:${jsonOf(key, files, fileRevs)}`);
    }
    for (const key of [...serialised.keys()]) if (!seen.has(key)) serialised.delete(key);
    return `{${parts.join(",")}}`;
  };

  const fetchMissing = async (active: WasmSession, changed: string[] | null) => {
    const failed = new Set<string>();
    const whole = changed === null || changed.some((path) => WHOLE_PROJECT.test(path));
    if (whole) {
      await fetchPaths(active, active.missing_assets(), failed);
      outstanding = failed;
      return;
    }
    const screens = changed
      .map((path) => path.match(/^screens\/(.+)\.json$/)?.[1])
      .filter((id): id is string => id !== undefined);
    const wanted = new Set<string>(outstanding);
    if (screens.length) for (const path of active.missing_assets_in(screens)) wanted.add(path);
    await fetchPaths(active, wanted, failed);
    outstanding = failed;
  };

  const doSync = async (files: Record<string, unknown>, rev: string | null, fileRevs?: Record<string, string>) => {
    loading ??= deps.load();
    let mod: WasmModule;
    try {
      mod = await loading;
    } catch (error) {
      loading = null;
      throw error;
    }
    const changed = fileRevs ? changedPaths(fileRevs) : null;
    if (!session) {
      await mod.init();
      session = new mod.Session(serialise(files, fileRevs));
    } else if (fileRevs && changed) {
      if (changed.length && rev !== syncedRev) {
        try {
          session.update_files(serialiseSome(files, fileRevs, changed));
        } catch (error) {
          deps.report?.(error);
          session.update(serialise(files, fileRevs));
        }
      }
    } else if (rev === null || rev !== syncedRev) {
      session.update(serialise(files, fileRevs));
    }
    syncedRev = rev;
    lastRevs = fileRevs ? { ...fileRevs } : null;
    await fetchMissing(session, changed);
  };

  const active = (): WasmSession => {
    if (!session) throw new Error("renderer is not ready");
    return session;
  };

  const player: PlayApi = {
    play(cast, now) {
      const target = active();
      if (!target.play) throw new Error("this renderer cannot play motion");
      target.play(JSON.stringify(cast), now);
    },
    frame: (now) => (session?.play_frame?.(now) as PlayFrame | null | undefined) ?? null,
    raster(id) {
      const result = session?.play_raster?.(id);
      if (!result) return null;
      try {
        return { width: result.width, height: result.height, rgba: result.rgba };
      } finally {
        result.free();
      }
    },
    rects: (screen, ids) => (session?.play_rects?.(screen, ids) as Record<string, Box> | undefined) ?? {},
    press: (screen, id, x, y, now) => session?.play_press?.(screen, id, x, y, now),
    release: (now) => session?.play_release?.(now),
    grab: (x, y, dx, dy) => session?.play_grab?.(x, y, dx, dy) ?? false,
    drag: (dx, dy, now) => session?.play_drag?.(dx, dy, now),
    letGo: (vx, vy, now) => session?.play_let_go?.(vx, vy, now),
    wheel: (x, y, dx, dy, now) => session?.play_wheel?.(x, y, dx, dy, now) ?? false,
    close: () => session?.play_close?.(),
  };

  return {
    player,
    sync(files, rev, fileRevs) {
      const run = queue.then(() => doSync(files, rev, fileRevs));
      queue = run.catch(() => undefined);
      return run;
    },
    render(request) {
      const result = active().render(
        request.screen,
        request.state,
        request.mode,
        request.device,
        request.scale ?? 1,
        request.frame ?? false,
      );
      try {
        return { width: result.width, height: result.height, rgba: result.rgba };
      } finally {
        result.free();
      }
    },
    layout(request) {
      return active().layout(request.screen, request.state, request.mode, request.device);
    },
    renderComponent(request) {
      const target = active();
      if (!target.render_component) throw new Error("this renderer cannot draw components");
      const result = target.render_component(request.id, request.mode, request.scale ?? 1, request.all ?? false);
      try {
        return { width: result.width, height: result.height, rgba: result.rgba };
      } finally {
        result.free();
      }
    },
    componentLayout(request) {
      const target = active();
      if (!target.component_layout) throw new Error("this renderer cannot lay out components");
      return target.component_layout(request.id, request.mode, request.all ?? false);
    },
    warnings() {
      return session?.warnings?.() ?? [];
    },
    apply(ops) {
      const target = active();
      const changed = target.apply(JSON.stringify(ops));
      if (mayNeedAssets(ops)) {
        const paths = Object.keys(changed);
        const run = queue.then(() => fetchMissing(target, paths));
        queue = run.catch(() => undefined);
      }
      return changed;
    },
    restore(paths, files) {
      if (!paths.length) return;
      const parts = paths.map((path) => `${JSON.stringify(path)}:${files[path] ?? "null"}`);
      active().update_files(`{${parts.join(",")}}`);
    },
    commit(changed, fileRevs) {
      if (!lastRevs) return;
      for (const path of changed) {
        if (fileRevs[path] !== undefined) lastRevs[path] = fileRevs[path];
        else delete lastRevs[path];
      }
      syncedRev = null;
    },
    idle() {
      return queue;
    },
    async refreshAsset(path) {
      const target = active();
      target.add_asset(path, await withTimeout(deps.fetchAsset(path), timeout));
    },
    removeAsset(path) {
      session?.remove_asset(path);
    },
    ready() {
      return session !== null;
    },
  };
}

async function loadWasm(): Promise<WasmModule> {
  const [glue, url] = await Promise.all([import("./wasm/protodactyl_render.js"), import("./wasm/protodactyl_render_bg.wasm?url")]);
  return {
    init: async () => {
      await glue.default({ module_or_path: url.default });
    },
    Session: glue.Session as unknown as WasmModule["Session"],
  };
}

export const renderer: Renderer = createRenderer({
  load: loadWasm,
  fetchAsset: getFileBytes,
  report: (error) => {
    console.error("incremental renderer update failed, used a full update", error);
    notify(`preview update fell back to a full update: ${isWasmError(error) ? error.message : String(error)}`, "warn");
  },
});
