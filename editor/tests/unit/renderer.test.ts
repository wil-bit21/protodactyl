import { describe, expect, it, vi } from "vitest";
import { createRenderer, type WasmModule } from "../../src/renderer";

function fakeModule() {
  const calls: string[] = [];
  const added: string[] = [];
  let missing: string[] = ["assets/a.png", "assets/b.png"];
  class Session {
    constructor(public files: string) {
      calls.push("new");
    }
    add_asset(path: string) {
      added.push(path);
    }
    update() {
      calls.push("update");
    }
    missing_assets() {
      return missing.filter((path) => !added.includes(path));
    }
    layout() {
      calls.push("layout");
      return { nodes: [] };
    }
    render() {
      calls.push("render");
      return { width: 2, height: 1, rgba: new Uint8ClampedArray(8), free() {} };
    }
  }
  const mod = { Session, init: vi.fn(async () => {}) } as unknown as WasmModule;
  return { mod, calls, added, setMissing: (value: string[]) => (missing = value) };
}

function scopedModule() {
  const calls: string[] = [];
  const updates: string[] = [];
  const fileUpdates: string[] = [];
  const applied: string[] = [];
  const state: { failUpdateFiles: boolean } = { failUpdateFiles: false };
  const added: string[] = [];
  const needs: Record<string, string[]> = { a: [], b: [] };
  class Session {
    constructor(public files: string) {
      calls.push("new");
    }
    add_asset(path: string) {
      added.push(path);
    }
    update(files: string) {
      calls.push("update");
      updates.push(files);
    }
    update_files(files: string) {
      calls.push("update_files");
      if (state.failUpdateFiles) throw { code: "PARSE_ERROR", message: "bad", hint: null };
      fileUpdates.push(files);
    }
    apply(ops: string) {
      calls.push("apply");
      applied.push(ops);
      return { "screens/a.json": '{"v":"applied"}' };
    }
    missing_assets() {
      calls.push("missing_all");
      return Object.values(needs)
        .flat()
        .filter((path) => !added.includes(path));
    }
    missing_assets_in(screens: string[]) {
      calls.push(`missing_in:${screens.join(",")}`);
      return screens.flatMap((id) => needs[id] ?? []).filter((path) => !added.includes(path));
    }
    remove_asset() {}
    layout() {
      return {};
    }
    render() {
      return { width: 1, height: 1, rgba: new Uint8ClampedArray(4), free() {} };
    }
  }
  const mod = { Session, init: vi.fn(async () => {}) } as unknown as WasmModule;
  return { mod, calls, updates, fileUpdates, applied, state, added, needs };
}

describe("renderer incremental sync", () => {
  const revs = (extra: Record<string, string> = {}) => ({ "protodactyl.json": "m1", "screens/a.json": "a1", "screens/b.json": "b1", ...extra });
  const files = (a = "A") => ({ "protodactyl.json": { n: 1 }, "screens/a.json": { v: a }, "screens/b.json": { v: "B" } });

  it("looks for missing assets only in the screens that changed, and still fetches a needed one", async () => {
    const { mod, calls, added, needs } = scopedModule();
    const fetchAsset = vi.fn(async () => new Uint8Array([1]));
    const renderer = createRenderer({ load: async () => mod, fetchAsset });
    await renderer.sync(files(), "r1", revs());
    expect(calls.filter((c) => c === "missing_all")).toHaveLength(1);
    needs.a = ["assets/new.png"];
    await renderer.sync(files("A2"), "r2", revs({ "screens/a.json": "a2" }));
    expect(calls.filter((c) => c === "missing_all")).toHaveLength(1);
    expect(calls).toContain("missing_in:a");
    expect(calls.filter((c) => c.startsWith("missing_in:b"))).toEqual([]);
    expect(added).toEqual(["assets/new.png"]);
    expect(fetchAsset).toHaveBeenCalledWith("assets/new.png");
  });

  it("falls back to the whole project for the manifest, tokens, components and a first sync", async () => {
    const { mod, calls } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array([1]) });
    await renderer.sync(files(), "r1", revs());
    await renderer.sync(files(), "r2", revs({ "protodactyl.json": "m2" }));
    await renderer.sync(files(), "r3", revs({ "protodactyl.json": "m2", "tokens.json": "t1" }));
    await renderer.sync(files(), "r4", revs({ "protodactyl.json": "m2", "tokens.json": "t1", "components/c.json": "c1" }));
    expect(calls.filter((c) => c === "missing_all")).toHaveLength(4);
  });

  it("retries an asset that failed on a later sync even when its screen did not change", async () => {
    const { mod, calls, added, needs } = scopedModule();
    needs.a = ["assets/late.png"];
    let ok = false;
    const fetchAsset = vi.fn(async () => {
      if (!ok) throw new Error("404");
      return new Uint8Array([1]);
    });
    const renderer = createRenderer({ load: async () => mod, fetchAsset });
    await renderer.sync(files(), "r1", revs());
    expect(added).toEqual([]);
    ok = true;
    await renderer.sync(files("B2"), "r2", revs({ "screens/b.json": "b2" }));
    expect(calls).toContain("missing_in:b");
    expect(added).toEqual(["assets/late.png"]);
  });

  it("serialises only the files whose revision changed", async () => {
    const { mod, updates, fileUpdates } = scopedModule();
    const counts: Record<string, number> = {};
    const counted = (key: string, value: unknown) => ({
      toJSON() {
        counts[key] = (counts[key] ?? 0) + 1;
        return value;
      },
    });
    const build = (a: string) => ({
      "protodactyl.json": counted("m", { n: 1 }),
      "screens/a.json": counted("a", { v: a }),
      "screens/b.json": counted("b", { v: "B" }),
    });
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(build("A"), "r1", revs());
    expect(counts).toEqual({ m: 1, a: 1, b: 1 });
    await renderer.sync(build("A2"), "r2", revs({ "screens/a.json": "a2" }));
    expect(counts).toEqual({ m: 1, a: 2, b: 1 });
    expect(updates).toEqual([]);
    expect(fileUpdates.map((text) => JSON.parse(text))).toEqual([{ "screens/a.json": { v: "A2" } }]);
  });

  it("drops a removed file from the next update", async () => {
    const { mod, fileUpdates } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    const next = files();
    delete (next as Record<string, unknown>)["screens/b.json"];
    const nextRevs = revs();
    delete (nextRevs as Record<string, string>)["screens/b.json"];
    await renderer.sync(next, "r2", nextRevs);
    expect(JSON.parse(fileUpdates[0])).toEqual({ "screens/b.json": null });
  });

  it("updates only the files whose revision changed and never rebuilds the whole project", async () => {
    const { mod, calls, fileUpdates } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    await renderer.sync(files("A2"), "r2", revs({ "screens/a.json": "a2" }));
    await renderer.sync(files("A2"), "r3", revs({ "screens/a.json": "a2", "tokens.json": "t1" }));
    expect(calls.filter((c) => c === "update")).toHaveLength(0);
    expect(fileUpdates.map((text) => Object.keys(JSON.parse(text)))).toEqual([["screens/a.json"], ["tokens.json"]]);
  });

  it("does nothing to the session when only the project revision moved", async () => {
    const { mod, calls } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    await renderer.sync(files(), "r2", revs());
    expect(calls.filter((c) => c === "update" || c === "update_files")).toEqual([]);
  });

  it("falls back to a whole update when the per-file update fails", async () => {
    const { mod, calls, updates, state } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    state.failUpdateFiles = true;
    await renderer.sync(files("A2"), "r2", revs({ "screens/a.json": "a2" }));
    expect(calls.filter((c) => c === "update")).toHaveLength(1);
    expect(JSON.parse(updates[0])["screens/a.json"]).toEqual({ v: "A2" });
  });

  it("apply sends the ops to the session and returns the changed files", async () => {
    const { mod, applied } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    const ops = [{ op: "node.set", screen: "a", id: "x", set: { text: "hi" } }];
    expect(renderer.apply(ops)).toEqual({ "screens/a.json": '{"v":"applied"}' });
    expect(JSON.parse(applied[0])).toEqual(ops);
  });

  it("apply looks for assets only in the screens it touched", async () => {
    const { mod, calls, added, needs } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array([1]) });
    await renderer.sync(files(), "r1", revs());
    needs.a = ["assets/new.png"];
    renderer.apply([{ op: "node.set", screen: "a", id: "x", set: { src: "new.png" } }]);
    await renderer.idle();
    expect(calls).toContain("missing_in:a");
    expect(added).toEqual(["assets/new.png"]);
  });

  it("apply does not look for assets when the ops cannot add one", async () => {
    const { mod, calls } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array([1]) });
    await renderer.sync(files(), "r1", revs());
    renderer.apply([{ op: "node.set", screen: "a", id: "x", set: { text: "hi", "layout.gap": 4 } }]);
    renderer.apply([{ op: "node.mv", screen: "a", id: "x", parent: "root" }, { op: "annotation.add", screen: "a", target: "x", text: "t" }]);
    await renderer.idle();
    expect(calls.filter((c) => c.startsWith("missing_in"))).toEqual([]);
    renderer.apply([{ op: "node.set", screen: "a", id: "x", set: { fill: { type: "image", src: "x.png" } } }]);
    await renderer.idle();
    expect(calls).toContain("missing_in:a");
  });

  it("reports the first error when the per-file update fails and the whole update takes over", async () => {
    const { mod, state } = scopedModule();
    const report = vi.fn();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array(), report });
    await renderer.sync(files(), "r1", revs());
    state.failUpdateFiles = true;
    await renderer.sync(files("A2"), "r2", revs({ "screens/a.json": "a2" }));
    expect(report).toHaveBeenCalledTimes(1);
    expect(report.mock.calls[0][0]).toMatchObject({ code: "PARSE_ERROR" });
  });

  it("apply before the first sync is an error", () => {
    const { mod } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    expect(() => renderer.apply([])).toThrow();
  });

  it("commit records the confirmed revisions so the echo of an own write changes nothing", async () => {
    const { mod, fileUpdates } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    renderer.apply([{ op: "x" }]);
    renderer.commit(["screens/a.json"], { "screens/a.json": "a2" });
    await renderer.sync(files("applied"), "r2", revs({ "screens/a.json": "a2" }));
    expect(fileUpdates).toEqual([]);
  });

  it("a sync after a commit applies the file even when the project revision is the one synced before the commit", async () => {
    const { mod, fileUpdates } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    renderer.apply([{ op: "x" }]);
    renderer.commit(["screens/a.json"], { "screens/a.json": "a2" });
    await renderer.sync(files(), "r1", revs());
    expect(fileUpdates).toHaveLength(1);
  });

  it("commit of a removed file forgets its revision", async () => {
    const { mod, fileUpdates } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    renderer.commit(["screens/b.json"], {});
    const next = files() as Record<string, unknown>;
    delete next["screens/b.json"];
    const nextRevs = revs() as Record<string, string>;
    delete nextRevs["screens/b.json"];
    await renderer.sync(next, "r2", nextRevs);
    expect(fileUpdates).toEqual([]);
  });

  it("restore puts the confirmed content of the given files back and drops the ones that are gone", async () => {
    const { mod, fileUpdates } = scopedModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync(files(), "r1", revs());
    renderer.restore(["screens/a.json", "screens/new.json"], { "screens/a.json": '{"v":"A"}', "screens/new.json": null });
    expect(JSON.parse(fileUpdates[0])).toEqual({ "screens/a.json": { v: "A" }, "screens/new.json": null });
    renderer.restore([], {});
    expect(fileUpdates).toHaveLength(1);
  });
});

describe("renderer", () => {
  it("loads lazily, keeps one session and fetches each missing asset once", async () => {
    const { mod, calls, added } = fakeModule();
    const fetchAsset = vi.fn(async () => new Uint8Array([1]));
    const load = vi.fn(async () => mod);
    const renderer = createRenderer({ load, fetchAsset });
    expect(load).not.toHaveBeenCalled();
    const files = { "protodactyl.json": {} };
    await renderer.sync(files, "r1");
    await renderer.sync(files, "r1");
    expect(load).toHaveBeenCalledTimes(1);
    expect(calls.filter((c) => c === "new")).toHaveLength(1);
    expect(fetchAsset).toHaveBeenCalledTimes(2);
    expect(added.sort()).toEqual(["assets/a.png", "assets/b.png"]);
    await renderer.sync(files, "r2");
    expect(calls.filter((c) => c === "update")).toHaveLength(1);
    expect(fetchAsset).toHaveBeenCalledTimes(2);
  });

  it("retries a failed asset on the next sync", async () => {
    const { mod } = fakeModule();
    const fetchAsset = vi.fn(async () => {
      throw new Error("404");
    });
    const renderer = createRenderer({ load: async () => mod, fetchAsset });
    await renderer.sync({}, "r1");
    await renderer.sync({}, "r2");
    expect(fetchAsset).toHaveBeenCalledTimes(4);
  });

  it("a hung asset fetch times out and does not stall the queue", async () => {
    const { mod } = fakeModule();
    const fetchAsset = vi.fn(() => new Promise<Uint8Array>(() => {}));
    const renderer = createRenderer({ load: async () => mod, fetchAsset, assetTimeoutMs: 20 });
    await renderer.sync({}, "r1");
    await renderer.sync({}, "r2");
    expect(fetchAsset).toHaveBeenCalledTimes(4);
  });

  it("retries the wasm load after a failure", async () => {
    const { mod } = fakeModule();
    const load = vi.fn().mockRejectedValueOnce(new Error("net")).mockResolvedValue(mod);
    const renderer = createRenderer({ load, fetchAsset: async () => new Uint8Array() });
    await expect(renderer.sync({}, "r1")).rejects.toThrow("net");
    await renderer.sync({}, "r1");
    expect(load).toHaveBeenCalledTimes(2);
    expect(renderer.ready()).toBe(true);
  });

  it("a null revision never skips update", async () => {
    const { mod, calls } = fakeModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync({ a: 1 }, null);
    await renderer.sync({ a: 2 }, null);
    await renderer.sync({ a: 3 }, null);
    expect(calls.filter((c) => c === "update")).toHaveLength(2);
  });

  it("refreshAsset fetches and adds a file that was missing", async () => {
    const { mod, added } = fakeModule();
    let present = false;
    const fetchAsset = vi.fn(async () => {
      if (!present) throw new Error("404");
      return new Uint8Array([1]);
    });
    const renderer = createRenderer({ load: async () => mod, fetchAsset });
    await renderer.sync({}, "r1");
    expect(added).toEqual([]);
    present = true;
    await renderer.refreshAsset("assets/a.png");
    expect(added).toEqual(["assets/a.png"]);
  });

  it("removeAsset forwards to the session", async () => {
    const removed: string[] = [];
    const { mod } = fakeModule();
    (mod.Session as unknown as { prototype: Record<string, unknown> }).prototype.remove_asset = (path: string) => removed.push(path);
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    renderer.removeAsset("assets/before-ready.png");
    expect(removed).toEqual([]);
    await renderer.sync({}, "r1");
    renderer.removeAsset("assets/a.png");
    expect(removed).toEqual(["assets/a.png"]);
  });

  it("render and layout pass through and surface wasm error objects", async () => {
    const { mod, calls } = fakeModule();
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync({}, "r1");
    const image = renderer.render({ screen: "login", scale: 2, frame: true });
    expect(image.width).toBe(2);
    expect(renderer.layout({ screen: "login" })).toEqual({ nodes: [] });
    expect(calls).toContain("render");
    expect(() => createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() }).render({ screen: "x" })).toThrow();
  });

  it("renderComponent and componentLayout delegate to the session and free the result", async () => {
    const calls: unknown[][] = [];
    let freed = 0;
    class Session {
      add_asset() {}
      update() {}
      missing_assets() {
        return [];
      }
      render_component(...args: unknown[]) {
        calls.push(["render_component", ...args]);
        return { width: 3, height: 2, rgba: new Uint8ClampedArray(24), free: () => (freed += 1) };
      }
      component_layout(...args: unknown[]) {
        calls.push(["component_layout", ...args]);
        return { variants: [{ kind: "primary" }], layout: { root: {} } };
      }
    }
    const mod = { Session, init: vi.fn(async () => {}) } as unknown as WasmModule;
    const renderer = createRenderer({ load: async () => mod, fetchAsset: async () => new Uint8Array() });
    await renderer.sync({}, "r1");
    const image = renderer.renderComponent!({ id: "button", mode: "dark", scale: 2, all: true });
    expect(image).toEqual({ width: 3, height: 2, rgba: new Uint8ClampedArray(24) });
    expect(freed).toBe(1);
    expect(renderer.renderComponent!({ id: "button" }).width).toBe(3);
    expect(renderer.componentLayout!({ id: "button", mode: "dark", all: true })).toEqual({ variants: [{ kind: "primary" }], layout: { root: {} } });
    expect(calls).toEqual([
      ["render_component", "button", "dark", 2, true],
      ["render_component", "button", undefined, 1, false],
      ["component_layout", "button", "dark", true],
    ]);
  });
});
