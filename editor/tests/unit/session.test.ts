import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Renderer } from "../../src/renderer";
import { assetRev, markPreview, rendererError, rendererRev, startRendererSync } from "../../src/session";
import { ApiError } from "../../src/api";
import { handleMessage, project, resetStore } from "../../src/store";

function fakeRenderer(sync: Renderer["sync"]): Renderer {
  return { sync, render: vi.fn(), layout: vi.fn(), refreshAsset: vi.fn(), ready: () => true } as unknown as Renderer;
}

const base = {
  manifest: {},
  tokens: {},
  screens: {},
  components: {},
  flows: null,
  files: { "protodactyl.json": {} },
  reports: [],
  imports: [],
  skipped: { reports: 0, imports: 0 },
};

beforeEach(() => {
  resetStore();
  rendererRev.value = null;
  rendererError.value = null;
});

describe("renderer sync", () => {
  it("an asset changed message after a 404 leads to a fetch", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify({ ...base, projectRev: "r1" }))),
    );
    const refreshAsset = vi.fn(async () => {});
    const target = { ...fakeRenderer(async () => {}), refreshAsset } as unknown as Renderer;
    const stop = startRendererSync(target);
    await handleMessage({
      type: "changed",
      projectRev: "r1",
      files: [{ path: "assets/images/a.png", rev: "x", kind: "asset" }],
      nodes: [],
      source: "disk",
    });
    await vi.waitFor(() => expect(refreshAsset).toHaveBeenCalledWith("assets/images/a.png"));
    await vi.waitFor(() => expect(assetRev.value).toBeGreaterThan(0));
    stop();
    vi.unstubAllGlobals();
  });

  it("a deleted asset is removed from the renderer and the canvas is told to redraw", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify({ ...base, projectRev: "r1" }))),
    );
    const refreshAsset = vi.fn(async () => {
      throw new ApiError(404, null);
    });
    const removeAsset = vi.fn();
    const target = { ...fakeRenderer(async () => {}), refreshAsset, removeAsset } as unknown as Renderer;
    const before = assetRev.value;
    const stop = startRendererSync(target);
    await handleMessage({
      type: "changed",
      projectRev: "r1",
      files: [{ path: "assets/images/gone.png", rev: null, kind: "asset" }],
      nodes: [],
      source: "disk",
    });
    await vi.waitFor(() => expect(removeAsset).toHaveBeenCalledWith("assets/images/gone.png"));
    await vi.waitFor(() => expect(assetRev.value).toBeGreaterThan(before));
    stop();
    vi.unstubAllGlobals();
  });

  it("another failure does not remove the asset", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify({ ...base, projectRev: "r1" }))),
    );
    const refreshAsset = vi.fn(async () => {
      throw new ApiError(500, null);
    });
    const removeAsset = vi.fn();
    const target = { ...fakeRenderer(async () => {}), refreshAsset, removeAsset } as unknown as Renderer;
    const stop = startRendererSync(target);
    await handleMessage({
      type: "changed",
      projectRev: "r1",
      files: [{ path: "assets/images/a.png", rev: "x", kind: "asset" }],
      nodes: [],
      source: "disk",
    });
    await vi.waitFor(() => expect(refreshAsset).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(removeAsset).not.toHaveBeenCalled();
    stop();
    vi.unstubAllGlobals();
  });

  it("passes the per-file revisions to the renderer", async () => {
    const sync = vi.fn(async () => {});
    const stop = startRendererSync(fakeRenderer(sync));
    project.value = { ...base, projectRev: "r1", fileRevs: { "screens/a.json": "x" } };
    await vi.waitFor(() => expect(sync).toHaveBeenCalled());
    expect(sync).toHaveBeenCalledWith(base.files, "r1", { "screens/a.json": "x" });
    stop();
  });

  it("syncs the renderer whenever the project changes and publishes the revision", async () => {
    const sync = vi.fn(async () => {});
    const stop = startRendererSync(fakeRenderer(sync));
    expect(sync).not.toHaveBeenCalled();
    project.value = { ...base, projectRev: "r1" };
    await vi.waitFor(() => expect(rendererRev.value).toBe("r1"));
    project.value = { ...base, projectRev: "r2" };
    await vi.waitFor(() => expect(rendererRev.value).toBe("r2"));
    expect(sync).toHaveBeenCalledTimes(2);
    stop();
  });

  it("reports a wasm error object", async () => {
    const sync = vi.fn(async () => {
      throw { code: "PARSE", message: "bad", hint: null };
    });
    const stop = startRendererSync(fakeRenderer(sync));
    project.value = { ...base, projectRev: "r1" };
    await vi.waitFor(() => expect(rendererError.value).toBe("PARSE: bad"));
    stop();
  });
});

describe("preview", () => {
  it("markPreview gives the canvas a new revision to redraw without touching the real one", async () => {
    const stop = startRendererSync(fakeRenderer(async () => {}));
    project.value = { ...base, projectRev: "r1" };
    await vi.waitFor(() => expect(rendererRev.value).toBe("r1"));
    markPreview();
    const first = rendererRev.value;
    expect(first).not.toBe("r1");
    expect(first).not.toBeNull();
    markPreview();
    expect(rendererRev.value).not.toBe(first);
    project.value = { ...base, projectRev: "r2" };
    await vi.waitFor(() => expect(rendererRev.value).toBe("r2"));
    stop();
  });

  it("markPreview does nothing before the first sync", () => {
    markPreview();
    expect(rendererRev.value).toBeNull();
  });
});
