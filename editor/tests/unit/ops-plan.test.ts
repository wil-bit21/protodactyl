import { describe, expect, it, vi } from "vitest";
import { ApiError, type Op, type OpsResult } from "../../src/api";
import { CHANGED_BY_ANOTHER, planOf, removeElement, setElementKey, toggleEdge } from "../../src/edit-target";
import { createSender, type GestureEntry, type Plan, type SenderDeps } from "../../src/ops";

const PATH = "screens/login.json";

function conflict(): ApiError {
  return new ApiError(409, { code: "REV_CONFLICT", message: "changed on disk", details: { current: { projectRev: "p9" } } });
}

function setIn(target: Record<string, any>, key: string, value: unknown) {
  const parts = key.split(".");
  let at: any = target;
  for (const part of parts.slice(0, -1)) {
    if (at[part] === undefined) at[part] = {};
    at = at[part];
  }
  at[parts[parts.length - 1]] = value;
}

function harness(initial: Record<string, any>) {
  let file: Record<string, any> = initial;
  let rev = "l1";
  const session: Record<string, string> = { [PATH]: JSON.stringify(file) };
  const subscribers = new Set<() => void>();
  const held: { resolve: (value: OpsResult) => void; reject: (error: unknown) => void; batch: Op[] }[] = [];
  const recorded: GestureEntry[] = [];
  const applyTo = (text: string, ops: Op[]): string => {
    const doc = JSON.parse(text);
    for (const op of ops as { id: string; set?: Record<string, unknown>; unset?: string[] }[]) {
      if (op.id !== doc.root.id) throw { code: "NODE_NOT_FOUND", message: `no node ${op.id}`, hint: null };
      for (const [key, value] of Object.entries(op.set ?? {})) setIn(doc.root, key, value);
    }
    return JSON.stringify(doc);
  };
  const flags = { ready: true };
  const renderer = {
    ready: () => flags.ready,
    apply: vi.fn((ops: Op[]) => {
      session[PATH] = applyTo(session[PATH], ops);
      return { [PATH]: session[PATH] };
    }),
    restore: vi.fn((paths: string[], files: Record<string, string | null>) => {
      for (const path of paths) session[path] = files[path] as string;
    }),
    commit: vi.fn(),
    idle: vi.fn(async () => {}),
    layout: vi.fn((): unknown => ({ root: null })),
  };
  const state = { files: { [PATH]: file } as Record<string, unknown> };
  const load = (next: Record<string, any>, nextRev: string) => {
    file = next;
    rev = nextRev;
    state.files = { [PATH]: file };
    session[PATH] = JSON.stringify(file);
    for (const callback of subscribers) callback();
  };
  const deps: SenderDeps = {
    renderer,
    post: vi.fn((batch: Op[]) => new Promise<OpsResult>((resolve, reject) => void held.push({ resolve, reject, batch }))),
    reload: vi.fn(async () => true),
    fileRev: () => rev,
    loadedRev: () => rev,
    projectRev: () => "p1",
    baseFiles: () => state.files,
    adopt: vi.fn(),
    preview: vi.fn(),
    record: vi.fn((entry: GestureEntry) => void recorded.push(entry)),
    notify: vi.fn(),
    sleep: vi.fn(async () => {}),
    subscribe: (callback) => {
      subscribers.add(callback);
      return () => subscribers.delete(callback);
    },
  };
  const sender = createSender(deps);
  const tick = async () => {
    for (let index = 0; index < 80; index += 1) await Promise.resolve();
  };
  const accept = async (index: number, nextRev: string, seq = index + 1) => {
    held[index].resolve({
      projectRev: `p-${nextRev}`,
      changed: [PATH],
      fileRevs: { [PATH]: nextRev },
      undo: { seq, label: "x", forward: [], inverse: [], after: { [PATH]: nextRev } },
    } as unknown as OpsResult);
    await tick();
  };
  return { deps, sender, held, session, recorded, load, tick, accept, renderer, flags };
}

const root = (extra: Record<string, unknown> = {}) => ({ root: { id: "card", ...extra } });

const toggle =
  (edge: string): Plan =>
  (view) => {
    const node = view.node("login", "card");
    if (!node) return { refused: "gone" };
    const order = ["top", "right", "bottom", "left"];
    const have: string[] = node.safeArea ?? [];
    const next = order.filter((name) => name === edge || have.includes(name));
    return { batch: [{ op: "node.set", screen: "login", id: "card", set: { safeArea: next } }], label: `turn on ${edge}` };
  };

describe("the file a view gives", () => {
  it("is parsed once for as long as its text stays the same, and again when it changes", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    const parse = vi.spyOn(JSON, "parse");
    try {
      const first = h.sender.view().file(PATH);
      for (let index = 0; index < 5; index += 1) expect(h.sender.view().file(PATH)).toBe(first);
      expect(parse).toHaveBeenCalledTimes(1);
      h.load(root({ safeArea: ["left"] }), "l2");
      parse.mockClear();
      expect(h.sender.view().file(PATH)).toEqual(root({ safeArea: ["left"] }));
      expect(parse).toHaveBeenCalledTimes(1);
      expect(h.sender.view().file("screens/none.json")).toBeNull();
    } finally {
      parse.mockRestore();
    }
  });
});

describe("planned gestures", () => {
  it("re-plans against the reloaded file after a conflict so the other writer's value survives", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    const result = h.sender.sendPlan(toggle("bottom"));
    await h.tick();
    expect(h.held[0].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top", "bottom"] } }]);
    h.load(root({ safeArea: ["top", "left"] }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    expect(h.held).toHaveLength(2);
    expect(h.held[1].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top", "bottom", "left"] } }]);
    await h.accept(1, "l3");
    expect(await result).toMatchObject({ ok: true });
    expect(h.recorded.map((entry) => entry.label)).toEqual(["turn on bottom"]);
  });

  it("a re-plan refusal resolves as a conflict, posts nothing more, rolls the local apply back and says so", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    const refusing: Plan = (view) => {
      const node = view.node("login", "card");
      if (node?.safeArea?.includes("left")) return { refused: "Changed by another writer. Your edit was not applied." };
      return { batch: [{ op: "node.set", screen: "login", id: "card", set: { marker: 1 } }], label: "mark" };
    };
    const result = h.sender.sendPlan(refusing);
    await h.tick();
    expect(JSON.parse(h.session[PATH]).root.marker).toBe(1);
    h.load(root({ safeArea: ["top", "left"] }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    expect(h.held).toHaveLength(1);
    expect(await result).toMatchObject({ ok: false, conflict: true, message: "Changed by another writer. Your edit was not applied." });
    expect(JSON.parse(h.session[PATH]).root.marker).toBeUndefined();
    expect(h.deps.notify).toHaveBeenCalledWith(expect.stringContaining("Changed by another writer"), "error");
    expect(h.recorded).toHaveLength(0);
  });

  it("a re-plan with an empty batch resolves ok, posts nothing more and records no undo entry", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    const already: Plan = (view) => {
      const have: string[] = view.node("login", "card")?.safeArea ?? [];
      return have.includes("left") ? { batch: [], label: "turn on left" } : { batch: [{ op: "node.set", screen: "login", id: "card", set: { safeArea: [...have, "left"] } }], label: "turn on left" };
    };
    const result = h.sender.sendPlan(already);
    await h.tick();
    h.load(root({ safeArea: ["top", "left"] }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    expect(h.held).toHaveLength(1);
    expect(await result).toMatchObject({ ok: true, entry: null });
    expect(h.recorded).toHaveLength(0);
  });

  it("plans a second gesture queued behind the first on a view that includes the first", async () => {
    const h = harness(root({}));
    const first = h.sender.sendPlan(toggle("top"));
    const second = h.sender.sendPlan(toggle("bottom"));
    await h.tick();
    expect(h.held[0].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top"] } }]);
    await h.accept(0, "l2");
    await first;
    expect(h.held[1].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top", "bottom"] } }]);
    await h.accept(1, "l3");
    expect(await second).toMatchObject({ ok: true });
  });

  it("re-plans a queued gesture when the one before it is refused", async () => {
    const h = harness(root({}));
    const first = h.sender.sendPlan(toggle("top"));
    const second = h.sender.sendPlan(toggle("bottom"));
    await h.tick();
    h.held[0].reject(new ApiError(400, { code: "VALIDATION_FAILED", message: "no" }));
    await h.tick();
    await first;
    expect(h.held[1].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["bottom"] } }]);
    await h.accept(1, "l2");
    expect(await second).toMatchObject({ ok: true });
  });

  it("a plain send replays the same batch after a conflict", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    const batch: Op[] = [{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top", "bottom"] } }];
    const result = h.sender.send(batch, "turn on bottom");
    await h.tick();
    h.load(root({ safeArea: ["top", "left"] }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    expect(h.held[1].batch).toEqual(batch);
    await h.accept(1, "l3");
    expect(await result).toMatchObject({ ok: true });
  });

  it("refuses at once when the plan refuses on the current view", async () => {
    const h = harness(root({}));
    const result = await h.sender.sendPlan(() => ({ refused: "gone", label: "edit card" }));
    expect(result).toMatchObject({ ok: false, conflict: true, message: "gone" });
    expect(h.held).toHaveLength(0);
  });

  it("a second conflict drops the gesture with the ruled sentence and the server's text as the hint, and posts no third time", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    const result = h.sender.sendPlan(toggle("bottom"));
    await h.tick();
    h.load(root({ safeArea: ["top", "left"] }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    h.load(root({ safeArea: ["top", "left", "right"] }), "l3");
    h.held[1].reject(conflict());
    await h.tick();
    expect(h.held).toHaveLength(2);
    expect(await result).toMatchObject({ ok: false, conflict: true, message: CHANGED_BY_ANOTHER, hint: "changed on disk" });
    expect(h.deps.notify).toHaveBeenCalledWith(expect.stringContaining("couldn't apply"), "error");
    expect(JSON.parse(h.session[PATH]).root.safeArea).toEqual(["top", "left", "right"]);
    expect(h.recorded).toHaveLength(0);
  });

  it("a plain send queued behind a re-planned plan still goes out unchanged, after it", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    const planned = h.sender.sendPlan(toggle("bottom"));
    const batch: Op[] = [{ op: "node.set", screen: "login", id: "card", set: { name: "mine" } }];
    const plain = h.sender.send(batch, "rename");
    await h.tick();
    h.load(root({ safeArea: ["top", "left"] }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    expect(h.held[1].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top", "bottom", "left"] } }]);
    await h.accept(1, "l3");
    await planned;
    expect(h.held[2].batch).toEqual(batch);
    await h.accept(2, "l4");
    expect(await plain).toMatchObject({ ok: true });
  });

  it("the real safe area plan merges what the reload brought", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    const result = h.sender.sendPlan(planOf({ screen: "login", node: "card", state: null }, toggleEdge("bottom", true), undefined, "safeArea"));
    await h.tick();
    expect(h.held[0].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top", "bottom"] } }]);
    h.load(root({ safeArea: ["top", "left"] }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    expect(h.held[1].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top", "bottom", "left"] } }]);
    await h.accept(1, "l3");
    expect(await result).toMatchObject({ ok: true });
    expect(h.recorded.map((entry) => entry.label)).toEqual(["change safe area of card"]);
  });

  it("re-plans after a conflict even when the renderer is not ready", async () => {
    const h = harness(root({ safeArea: ["top"] }));
    h.flags.ready = false;
    const result = h.sender.sendPlan(toggle("bottom"));
    await h.tick();
    h.load(root({ safeArea: ["top", "left"] }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    expect(h.held).toHaveLength(2);
    expect(h.held[1].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { safeArea: ["top", "bottom", "left"] } }]);
    await h.accept(1, "l3");
    expect(await result).toMatchObject({ ok: true });
  });
});

describe("a plan can lay out the files it sees, with a batch tried on them", () => {
  const mark = (value: unknown): Op => ({ op: "node.set", screen: "login", id: "card", set: { marker: value } });
  const rootOf = (h: ReturnType<typeof harness>) => JSON.parse(h.session[PATH]).root;

  it("leaves the renderer as it was, and does not see a preview", () => {
    const h = harness(root({}));
    const seen: unknown[] = [];
    h.renderer.layout.mockImplementation(() => {
      seen.push(rootOf(h).marker);
      return { root: { id: "card" } };
    });
    h.sender.preview([mark("dragged")]);
    const view = h.sender.view();
    expect(view.trial!({ screen: "login" }, (lay) => [lay([]), lay([mark("tried")])])).toEqual([{ id: "card" }, { id: "card" }]);
    expect(seen).toEqual([undefined, "tried"]);
    expect(rootOf(h).marker).toBe("dragged");
  });

  it("sees the reloaded file when the plan runs again after a conflict", async () => {
    const h = harness(root({ width: 364 }));
    h.renderer.layout.mockImplementation(() => ({ root: { id: "card", box: [0, 0, rootOf(h).width, 1] } }));
    const result = h.sender.sendPlan((view) => ({ batch: [mark(view.trial!({ screen: "login" }, (lay) => lay([mark("tried")]).box[2]))], label: "measure" }));
    await h.tick();
    expect(h.held[0].batch).toEqual([mark(364)]);
    h.load(root({ width: 200 }), "l2");
    h.held[0].reject(conflict());
    await h.tick();
    expect(h.held[1].batch).toEqual([mark(200)]);
    expect(rootOf(h).marker).toBe(200);
    await h.accept(1, "l3");
    expect(await result).toMatchObject({ ok: true });
  });

  it("gives nothing, and still restores, when the trial or the layout fails or the renderer is not ready", () => {
    const h = harness(root({}));
    const view = h.sender.view();
    const tryOut = (ops: Op[]) => view.trial!({ screen: "login" }, (lay) => lay(ops));
    expect(tryOut([{ op: "node.set", screen: "login", id: "gone", set: {} }])).toBeNull();
    h.renderer.layout.mockImplementation(() => {
      throw new Error("no layout");
    });
    expect(tryOut([mark("tried")])).toBeNull();
    expect(rootOf(h).marker).toBeUndefined();
    h.flags.ready = false;
    expect(tryOut([])).toBeNull();
  });

  it("a renderer that cannot be put back does not break the plan: it is reported once and the project is loaded again", () => {
    const h = harness(root({}));
    h.renderer.layout.mockImplementation(() => ({ root: { id: "card" } }));
    const restore = h.renderer.restore.getMockImplementation()!;
    let calls = 0;
    h.renderer.restore.mockImplementation((paths, files) => {
      calls += 1;
      if (calls > 1) throw new Error("gone");
      restore(paths, files);
    });
    expect(h.sender.view().trial!({ screen: "login" }, (lay) => lay([]))).toEqual({ id: "card" });
    expect(h.sender.view().trial!({ screen: "login" }, (lay) => lay([]))).toBeNull();
    expect(h.deps.notify).toHaveBeenCalledTimes(1);
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
  });

  it("the version of the files changes with an edit and with a load, not with a preview", async () => {
    const h = harness(root({}));
    const first = h.sender.view().version!();
    h.sender.preview([mark("dragged")]);
    expect(h.sender.view().version!()).toEqual(first);
    const result = h.sender.sendPlan(() => ({ batch: [mark("sent")], label: "mark" }));
    await h.tick();
    const second = h.sender.view().version!();
    expect(second).not.toEqual(first);
    await h.accept(0, "l2");
    await result;
    const third = h.sender.view().version!();
    expect(third).not.toEqual(second);
    expect(third).not.toEqual(first);
    h.load(root({ width: 1 }), "l3");
    expect(h.sender.view().version!()[0]).not.toBe(third[0]);
  });
});

describe("two edits of one effect before the echo", () => {
  const effect = { type: "drop-shadow", x: 0, y: 2, blur: 8, spread: 0, color: "#00000040" };
  const target = { screen: "login", node: "card", state: null };
  const edit = (key: string, value: unknown) => planOf(target, setElementKey("effects", 0, key, value), undefined, `effects.0.${key}`);

  it("both land, as two posts and two undo entries, whatever the file shows in between", async () => {
    const h = harness(root({ effects: [effect] }));
    const first = h.sender.sendPlan(edit("x", 5));
    const second = h.sender.sendPlan(edit("y", 7));
    await h.tick();
    expect(h.held[0].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "effects.0.x": 5 } }]);
    await h.accept(0, "l2", 1);
    await first;
    h.load(root({ effects: [{ ...effect, x: 5 }] }), "l2");
    await h.tick();
    expect(h.held).toHaveLength(2);
    expect(h.held[1].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { "effects.0.y": 7 } }]);
    await h.accept(1, "l3", 2);
    expect(await second).toMatchObject({ ok: true });
    expect(h.recorded).toHaveLength(2);
  });

  it("a removal queued after an edit of the same effect is not refused either", async () => {
    const h = harness(root({ effects: [effect, { type: "layer-blur", radius: 4 }] }));
    const first = h.sender.sendPlan(edit("blur", 3));
    const second = h.sender.sendPlan(planOf(target, removeElement("effects", 0), undefined, "effects.0"));
    await h.tick();
    await h.accept(0, "l2", 1);
    await first;
    h.load(root({ effects: [{ ...effect, blur: 3 }, { type: "layer-blur", radius: 4 }] }), "l2");
    await h.tick();
    expect(h.held[1].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { effects: [{ type: "layer-blur", radius: 4 }] } }]);
    await h.accept(1, "l3", 2);
    expect(await second).toMatchObject({ ok: true });
  });

  it("still refuses when another writer changed the effect between the two edits", async () => {
    const h = harness(root({ effects: [effect] }));
    const first = h.sender.sendPlan(edit("x", 5));
    const second = h.sender.sendPlan(edit("y", 7));
    await h.tick();
    h.load(root({ effects: [{ ...effect, x: 5, blur: 20 }] }), "l2");
    await h.accept(0, "l2", 1);
    await first;
    await h.tick();
    expect(h.held).toHaveLength(1);
    expect(await second).toMatchObject({ ok: false, conflict: true, message: CHANGED_BY_ANOTHER });
    expect(h.recorded).toHaveLength(1);
  });
});
