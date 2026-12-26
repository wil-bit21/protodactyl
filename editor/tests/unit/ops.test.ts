import { describe, expect, it, vi } from "vitest";
import { ApiError, type Op, type OpsResult } from "../../src/api";
import { createSender, expectRevFor, primaryPath, type GestureEntry, type SenderDeps } from "../../src/ops";

const nodeSet: Op = { op: "node.set", screen: "login", id: "title", set: { text: "Hi" } };

function conflict(): ApiError {
  return new ApiError(409, { code: "REV_CONFLICT", message: "changed on disk", details: { current: { projectRev: "p9" } } });
}

function invalid(): ApiError {
  return new ApiError(400, { code: "VALIDATION_FAILED", message: "node title has no such field" });
}

function locked(): ApiError {
  return new ApiError(503, { code: "IO", message: "another process is writing to this project (waited 2000 ms)", details: { reason: "write_locked" } });
}

interface Held {
  resolve: (value: OpsResult) => void;
  reject: (error: unknown) => void;
  batch: Op[];
}

function pathOfBatch(batch: Op[]): string {
  const op = batch[0] as { screen?: string };
  return `screens/${op.screen ?? "login"}.json`;
}

function okReply(path: string, rev: string, seq: number, projectRev = `p-${rev}`): OpsResult {
  return {
    projectRev,
    changed: [path],
    fileRevs: { [path]: rev },
    inverse: [{ op: "screen.put", screen: {} }],
    historySeq: 999,
    label: "misleading",
    after: { [path]: "misleading" },
    via: "ops",
    undo: { seq, label: "x", forward: [], inverse: [{ op: "screen.put", screen: {} }], after: { [path]: rev }, extra: { n: seq } },
  };
}

function harness(overrides: Partial<SenderDeps> = {}) {
  const log: string[] = [];
  let base: Record<string, unknown> = { "screens/login.json": "A", "screens/home.json": "H" };
  const revs: Record<string, string> = { "screens/login.json": "l1", "screens/home.json": "h1", "tokens.json": "t1", "flows.json": "f1", "components/button.json": "c1" };
  const loaded: Record<string, string> = { ...revs };
  let projectRev = "p1";
  const session: Record<string, string | null> = {};
  const resetSession = () => {
    for (const key of Object.keys(session)) delete session[key];
    for (const [path, value] of Object.entries(base)) session[path] = JSON.stringify(value);
  };
  resetSession();
  const subscribers = new Set<() => void>();
  const applied: Op[][] = [];
  const held: Held[] = [];
  const restored: { paths: string[]; files: Record<string, string | null> }[] = [];
  const committed: { changed: string[]; fileRevs: Record<string, string> }[] = [];
  const recorded: GestureEntry[] = [];

  const renderer = {
    ready: () => true,
    apply: vi.fn((ops: Op[]) => {
      applied.push(ops);
      const out: Record<string, string | null> = {};
      for (const op of ops as { screen?: string; add?: string; fail?: string; requires?: string }[]) {
        const path = `screens/${op.screen ?? "login"}.json`;
        if (op.fail) throw { code: "NODE_NOT_FOUND", message: op.fail, hint: null };
        if (op.requires && !(session[path] ?? "").includes(op.requires)) throw { code: "NODE_NOT_FOUND", message: `needs ${op.requires}`, hint: null };
        session[path] = `${session[path] ?? "null"}+${op.add ?? "?"}`;
        out[path] = session[path];
      }
      log.push(`apply:${ops.map((op) => (op as { add?: string }).add).join(",")}`);
      return out;
    }),
    restore: vi.fn((paths: string[], files: Record<string, string | null>) => {
      restored.push({ paths: [...paths], files: { ...files } });
      for (const path of paths) {
        if (files[path] === null || files[path] === undefined) delete session[path];
        else session[path] = files[path] as string;
      }
      log.push(`restore:${paths.join(",")}`);
    }),
    commit: vi.fn((changed: string[], fileRevs: Record<string, string>) => {
      committed.push({ changed: [...changed], fileRevs: { ...fileRevs } });
      log.push("commit");
    }),
    idle: vi.fn(async () => {}),
  };

  const loadBase = (next: Record<string, unknown>, nextRevs: Record<string, string> = {}, nextProjectRev = "p-load") => {
    base = next;
    Object.assign(revs, nextRevs);
    Object.assign(loaded, nextRevs);
    projectRev = nextProjectRev;
    for (const [path, value] of Object.entries(next)) {
      session[path] = JSON.stringify(value);
    }
    for (const callback of subscribers) callback();
  };

  const deps: SenderDeps = {
    renderer,
    post: vi.fn((batch: Op[]) => {
      log.push("post");
      return new Promise<OpsResult>((resolve, reject) => {
        held.push({ resolve, reject, batch });
      });
    }),
    reload: vi.fn(async () => {
      log.push("reload");
      return true;
    }),
    fileRev: (path) => revs[path] ?? null,
    loadedRev: (path) => loaded[path] ?? null,
    projectRev: () => projectRev,
    baseFiles: () => base,
    adopt: vi.fn((next?: Record<string, string>) => {
      Object.assign(revs, next);
    }),
    preview: vi.fn(),
    record: vi.fn((entry: GestureEntry) => {
      recorded.push(entry);
    }),
    notify: vi.fn(),
    sleep: vi.fn(async () => {}),
    subscribe: (callback) => {
      subscribers.add(callback);
      return () => subscribers.delete(callback);
    },
    ...overrides,
  };
  const sender = createSender(deps);
  const tick = async (times = 1) => {
    for (let index = 0; index < times * 40; index += 1) await Promise.resolve();
  };
  const answer = async (index: number, how: "ok" | Error | OpsResult, rev?: string, seq?: number) => {
    const entry = held[index];
    if (!entry) throw new Error(`no post number ${index}`);
    if (how === "ok") entry.resolve(okReply(pathOfBatch(entry.batch), rev ?? `r${index}`, seq ?? index + 1));
    else if (how instanceof Error) entry.reject(how);
    else entry.resolve(how);
    await tick();
  };
  return { deps, log, revs, session, held, applied, restored, committed, recorded, loadBase, tick, answer, resetSession, ...sender, renderer };
}

const g = (add: string, screen = "login", extra: Record<string, unknown> = {}): Op => ({ op: "node.set", screen, id: "title", set: { text: add }, add, ...extra });

describe("primary file", () => {
  it("names the one file a batch writes, or none", () => {
    const cases: [Op[], string | null][] = [
      [[nodeSet], "screens/login.json"],
      [[{ op: "state.add", screen: "home", state: "empty" }], "screens/home.json"],
      [[{ op: "annotation.add", screen: "home", target: "x", text: "t" }], "screens/home.json"],
      [[{ op: "snippet.insert", screen: "home", parent: "root", snippet: "s" }], "screens/home.json"],
      [[{ op: "screen.set", screen: "home", set: {} }], "screens/home.json"],
      [[{ op: "screen.put", screen: { id: "home" } }], "screens/home.json"],
      [[{ op: "token.set", path: "space.md", value: 4 }], "tokens.json"],
      [[{ op: "token.rm", path: "space.md" }], "tokens.json"],
      [[{ op: "tokens.put", tokens: {} }], "tokens.json"],
      [[{ op: "component.set", id: "button", set: {} }], "components/button.json"],
      [[{ op: "component.rm", id: "button" }], "components/button.json"],
      [[{ op: "component.add", component: { id: "chip" } }], "components/chip.json"],
      [[{ op: "component.put", component: { id: "chip" } }], "components/chip.json"],
      [[{ op: "flow.link", from: {}, on: "tap", action: "navigate" }], "flows.json"],
      [[{ op: "flow.unlink", from: {}, on: "tap" }], "flows.json"],
      [[{ op: "flow.start", screen: "home" }], "flows.json"],
      [[{ op: "flows.put", flows: {} }], "flows.json"],
      [[{ op: "screen.add", id: "x" }], null],
      [[{ op: "screen.rm", id: "x" }], null],
      [[{ op: "screen.rename", id: "x", to: "y" }], null],
      [[{ op: "token.rename", from: "a", to: "b" }], null],
      [[{ op: "manifest.set", set: {} }], null],
      [[{ op: "device.add", device: {} }], null],
      [[nodeSet, { op: "token.set", path: "a", value: 1 }], null],
      [[nodeSet, { op: "node.set", screen: "home", id: "x", set: {} }], null],
      [[nodeSet, { op: "annotation.add", screen: "login", target: "x", text: "t" }], "screens/login.json"],
      [[], null],
    ];
    for (const [batch, expected] of cases) expect(primaryPath(batch), JSON.stringify(batch)).toBe(expected);
  });

  it("expects the file revision, the project revision when the file is new or unknown, or nothing", () => {
    const revs: Record<string, string> = { "screens/login.json": "l1" };
    const lookup = { fileRev: (path: string) => revs[path] ?? null, projectRev: () => "p1" };
    expect(expectRevFor([nodeSet], lookup)).toEqual({ file: "l1", path: "screens/login.json" });
    expect(expectRevFor([{ op: "component.add", component: { id: "chip" } }], lookup)).toEqual({ project: "p1" });
    expect(expectRevFor([{ op: "screen.add", id: "x" }], lookup)).toEqual({ project: "p1" });
    expect(expectRevFor([nodeSet], { fileRev: () => null, projectRev: () => null })).toBeNull();
  });
});

describe("send", () => {
  it("previews at once, posts with the file revision, adopts the reply and records the entry", async () => {
    const h = harness();
    const promise = h.send([g("g1")], "change text");
    expect(h.session["screens/login.json"]).toBe('"A"+g1');
    await h.tick();
    expect(h.deps.post).toHaveBeenCalledWith([g("g1")], { file: "l1", path: "screens/login.json" }, "change text");
    await h.answer(0, "ok", "l2", 7);
    const result = await promise;
    expect(result).toMatchObject({ ok: true, projectRev: "p-l2", entry: { label: "change text", body: { seq: 7, extra: { n: 7 } } } });
    expect((result as { entry: { body: unknown } }).entry.body).toBe(h.recorded[0].body);
    expect(h.recorded).toHaveLength(1);
    expect(h.deps.record).toHaveBeenCalledWith(h.recorded[0]);
    expect(h.deps.adopt).toHaveBeenCalledWith({ "screens/login.json": "l2" });
    expect(h.committed).toEqual([{ changed: ["screens/login.json"], fileRevs: { "screens/login.json": "l2" } }]);
  });

  it("records no entry when the server wrote nothing and sends nothing for an empty batch", async () => {
    const h = harness();
    const promise = h.send([g("g1")], "noop");
    await h.tick();
    await h.answer(0, { projectRev: "p9", changed: [], fileRevs: {}, historySeq: null, inverse: [], after: {}, undo: null });
    expect(await promise).toMatchObject({ ok: true, entry: null });
    expect(h.recorded).toEqual([]);
    const before = h.held.length;
    expect(await h.send([], "nothing")).toMatchObject({ ok: true, entry: null });
    expect(h.held.length).toBe(before);
  });

  it("cuts the label to 80 characters for the toast, the request and the entry", async () => {
    const h = harness();
    const long = "é".repeat(100);
    const promise = h.send([g("g1")], long);
    await h.tick();
    expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls[0][2]).toBe("é".repeat(80));
    await h.answer(0, invalid());
    await promise;
    expect(h.deps.notify).toHaveBeenCalledWith(`couldn't apply "${"é".repeat(80)}": node title has no such field`, "error");
  });

  it("sends one gesture at a time, the second with the revision the first returned", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    const second = h.send([g("g2")], "two");
    await h.tick();
    expect(h.held).toHaveLength(1);
    await h.answer(0, "ok", "l2", 1);
    await first;
    await h.tick();
    expect(h.held).toHaveLength(2);
    expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls.map((call) => call[1])).toEqual([
      { file: "l1", path: "screens/login.json" },
      { file: "l2", path: "screens/login.json" },
    ]);
    await h.answer(1, "ok", "l3", 2);
    await second;
  });

  it("a project-level gesture right after an own write carries the project revision of that write", async () => {
    const h = harness();
    const first = h.send([g("g1")], "edit");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    await first;
    const second = h.send([{ op: "screen.add", id: "x" }], "add");
    await h.tick();
    expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls[1][1]).toEqual({ project: "p-l2" });
    await h.answer(1, "ok", "s2", 2);
    expect(await second).toMatchObject({ ok: true });
    expect(h.deps.reload).not.toHaveBeenCalled();
  });

  it("takes the project revision of a newer load over the adopted one", async () => {
    const h = harness();
    const first = h.send([g("g1")], "edit");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    await first;
    h.loadBase({ "screens/login.json": "A+g1", "screens/home.json": "H" }, { "screens/login.json": "l2" }, "p-newer");
    const second = h.send([{ op: "screen.add", id: "x" }], "add");
    await h.tick();
    expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls[1][1]).toEqual({ project: "p-newer" });
    await h.answer(1, "ok", "s2", 2);
    await second;
  });

  it("skips the preview when the renderer has no session yet", async () => {
    const h = harness();
    h.renderer.ready = () => false;
    h.deps.reload = vi.fn(async () => {
      h.loadBase({ "screens/login.json": "A2", "screens/home.json": "H" }, { "screens/login.json": "l2" });
      return true;
    });
    const promise = h.send([g("g1")], "x");
    await h.tick();
    expect(h.renderer.apply).not.toHaveBeenCalled();
    await h.answer(0, "ok", "l2", 1);
    expect(await promise).toMatchObject({ ok: true });
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
  });
});

describe("rollback and the pending list", () => {
  it("a refused second gesture rolls back to the confirmed first one, not to the files the store holds", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    const second = h.send([g("g2")], "two");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    await first;
    await h.tick();
    expect(h.session["screens/login.json"]).toBe('"A"+g1+g2');
    await h.answer(1, invalid());
    const result = await second;
    expect(result).toMatchObject({ ok: false, conflict: false, message: "node title has no such field" });
    expect(h.session["screens/login.json"]).toBe('"A"+g1');
    expect(h.deps.notify).toHaveBeenCalledWith('couldn\'t apply "two": node title has no such field', "error");
  });

  it("a refused first gesture keeps the preview of the one queued behind it, and a later confirmation keeps it", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    const second = h.send([g("g2")], "two");
    await h.tick();
    await h.answer(0, invalid());
    await first;
    expect(h.session["screens/login.json"]).toBe('"A"+g2');
    await h.tick();
    await h.answer(1, "ok", "l3", 2);
    await second;
    expect(h.session["screens/login.json"]).toBe('"A"+g2');
    expect(h.committed).toHaveLength(1);
  });

  it("a conflict on the first of two queued gestures shows both after the replay and sends them in order", async () => {
    const h = harness();
    h.deps.reload = vi.fn(async () => {
      h.loadBase({ "screens/login.json": "A2", "screens/home.json": "H" }, { "screens/login.json": "l5" });
      return true;
    });
    const first = h.send([g("g1")], "one");
    const second = h.send([g("g2")], "two");
    await h.tick();
    await h.answer(0, conflict());
    await h.tick();
    expect(h.held).toHaveLength(2);
    expect(h.session["screens/login.json"]).toBe('"A2"+g1+g2');
    expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls[1][1]).toEqual({ file: "l5", path: "screens/login.json" });
    await h.answer(1, "ok", "l6", 1);
    await first;
    await h.tick();
    expect(h.held).toHaveLength(3);
    expect(h.held.map((entry) => (entry.batch[0] as { add: string }).add)).toEqual(["g1", "g1", "g2"]);
    await h.answer(2, "ok", "l7", 2);
    await second;
    expect(h.session["screens/login.json"]).toBe('"A2"+g1+g2');
  });

  it("an agent's change arriving while a gesture is in flight keeps both the agent's file and the pending preview", async () => {
    const h = harness();
    const first = h.send([g("g1", "home")], "one");
    const second = h.send([g("g2", "login")], "two");
    await h.tick();
    h.loadBase({ "screens/login.json": "AGENT", "screens/home.json": "H" }, { "screens/login.json": "l9" });
    await h.tick();
    expect(h.session["screens/login.json"]).toBe('"AGENT"+g2');
    expect(h.session["screens/home.json"]).toBe('"H"+g1');
    await h.answer(0, "ok", "h2", 1);
    await first;
    await h.tick();
    await h.answer(1, "ok", "l10", 2);
    await second;
    expect(h.session["screens/login.json"]).toBe('"AGENT"+g2');
  });

  it("does not apply an in-flight gesture twice when the load that follows already holds it", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    await h.tick();
    h.loadBase({ "screens/login.json": "A+g1-by-server", "screens/home.json": "H" }, { "screens/login.json": "l2" });
    await h.tick();
    expect(h.session["screens/login.json"]).toBe('"A+g1-by-server"');
    await h.answer(0, "ok", "l2", 1);
    await first;
    expect(h.session["screens/login.json"]).toBe('"A+g1-by-server"');
  });

  it("when the local apply throws but the server accepts, the server's files are taken and the revision is not marked as shown", async () => {
    const h = harness();
    h.deps.reload = vi.fn(async () => {
      h.loadBase({ "screens/login.json": "SERVER", "screens/home.json": "H" }, { "screens/login.json": "l2" });
      return true;
    });
    const promise = h.send([g("g1", "login", { fail: "no such node" })], "one");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    expect(await promise).toMatchObject({ ok: true });
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
    expect(h.committed).toEqual([]);
    expect(h.session["screens/login.json"]).toBe('"SERVER"');
  });

  it("a pending gesture that no longer applies after a rebuild is dropped with a message and the ones after it still go", async () => {
    const h = harness();
    h.loadBase({ "screens/login.json": "KEEP", "screens/home.json": "H" });
    const first = h.send([g("g1", "home")], "one");
    const second = h.send([g("g2", "login", { requires: "KEEP" })], "two");
    const third = h.send([g("g3", "login")], "three");
    await h.tick();
    expect(h.session["screens/login.json"]).toBe('"KEEP"+g2+g3');
    h.loadBase({ "screens/login.json": "OTHER", "screens/home.json": "H" }, { "screens/login.json": "l9" });
    await h.tick();
    expect(h.session["screens/login.json"]).toBe('"OTHER"+g3');
    await h.answer(0, "ok", "h2", 1);
    await first;
    await h.tick();
    expect(await second).toMatchObject({ ok: false, conflict: false, message: "needs KEEP" });
    expect(h.deps.notify).toHaveBeenCalledWith('couldn\'t apply "two": needs KEEP', "error");
    expect(h.held).toHaveLength(2);
    expect((h.held[1].batch[0] as { add: string }).add).toBe("g3");
    await h.answer(1, "ok", "l10", 2);
    expect(await third).toMatchObject({ ok: true });
    expect(h.session["screens/login.json"]).toBe('"OTHER"+g3');
  });
});

describe("conflicts", () => {
  it("reloads, rebuilds and sends once more with the new revision, and a lost race is treated the same way", async () => {
    for (const error of [conflict(), new ApiError(409, { code: "REV_CONFLICT", message: "project changed", details: { path: "project", current: { projectRev: "p3" } } })]) {
      const h = harness();
      h.deps.reload = vi.fn(async () => {
        h.loadBase({ "screens/login.json": "A5", "screens/home.json": "H" }, { "screens/login.json": "l5" });
        return true;
      });
      const promise = h.send([g("g1")], "x");
      await h.tick();
      await h.answer(0, error);
      await h.tick();
      expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls[1][1]).toEqual({ file: "l5", path: "screens/login.json" });
      expect(h.session["screens/login.json"]).toBe('"A5"+g1');
      await h.answer(1, "ok", "l6", 1);
      expect(await promise).toMatchObject({ ok: true });
      expect(h.deps.notify).not.toHaveBeenCalled();
    }
  });

  it("when the reload still shows the revision that conflicted, waits and reloads again before replaying", async () => {
    const h = harness();
    let calls = 0;
    h.deps.reload = vi.fn(async () => {
      calls += 1;
      if (calls === 3) h.loadBase({ "screens/login.json": "A5", "screens/home.json": "H" }, { "screens/login.json": "l5" });
      return true;
    });
    const promise = h.send([g("g1")], "x");
    await h.tick();
    await h.answer(0, conflict());
    await h.tick();
    expect(h.deps.reload).toHaveBeenCalledTimes(3);
    expect(h.deps.sleep).toHaveBeenCalledTimes(2);
    expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls[1][1]).toEqual({ file: "l5", path: "screens/login.json" });
    expect(h.session["screens/login.json"]).toBe('"A5"+g1');
    await h.answer(1, "ok", "l6", 1);
    expect(await promise).toMatchObject({ ok: true });
  });

  it("does not wait when the first reload already shows another revision of the file, whatever the project revision", async () => {
    const h = harness();
    h.deps.reload = vi.fn(async () => {
      h.loadBase({ "screens/login.json": "A5", "screens/home.json": "H" }, { "screens/login.json": "l7" }, "p-further-on");
      return true;
    });
    const promise = h.send([g("g1")], "x");
    await h.tick();
    await h.answer(0, conflict());
    await h.tick();
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
    expect(h.deps.sleep).not.toHaveBeenCalled();
    expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls[1][1]).toEqual({ file: "l7", path: "screens/login.json" });
    await h.answer(1, "ok", "l8", 1);
    expect(await promise).toMatchObject({ ok: true });
  });

  it("stops waiting for the reload to catch up after a few tries and replays on what it has", async () => {
    const h = harness();
    h.deps.reload = vi.fn(async () => true);
    const promise = h.send([g("g1")], "x");
    await h.tick();
    await h.answer(0, conflict());
    await h.tick(3);
    expect((h.deps.reload as ReturnType<typeof vi.fn>).mock.calls.length).toBe(7);
    expect(h.held).toHaveLength(2);
    await h.answer(1, "ok", "l6", 1);
    expect(await promise).toMatchObject({ ok: true });
  });

  it("gives up after one replay, reports a conflict and shows the confirmed files", async () => {
    const h = harness();
    h.deps.reload = vi.fn(async () => {
      h.loadBase({ "screens/login.json": "A", "screens/home.json": "H" }, { "screens/login.json": "l9" });
      return true;
    });
    const promise = h.send([g("g1")], "change text");
    await h.tick();
    await h.answer(0, conflict());
    await h.tick();
    await h.answer(1, conflict());
    const result = await promise;
    expect(result).toMatchObject({ ok: false, conflict: true, currentRev: "p9" });
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
    expect(h.session["screens/login.json"]).toBe('"A"');
    expect(h.deps.notify).toHaveBeenCalledWith('couldn\'t apply "change text": changed on disk', "error");
  });

  it("drops the batch with a message when the replay fails validation", async () => {
    const h = harness();
    const promise = h.send([g("g1")], "change text");
    await h.tick();
    await h.answer(0, conflict());
    await h.tick();
    await h.answer(1, invalid());
    expect(await promise).toMatchObject({ ok: false, conflict: false, message: "node title has no such field" });
    expect(h.recorded).toEqual([]);
  });

  it("reports a failed reload instead of sending on stale revisions", async () => {
    const h = harness({ reload: vi.fn(async () => false) });
    const promise = h.send([g("g1")], "change text");
    await h.tick();
    await h.answer(0, conflict());
    expect(await promise).toMatchObject({ ok: false, conflict: true });
    expect(h.held).toHaveLength(1);
    expect(h.session["screens/login.json"]).toBe('"A"');
  });
});

describe("a project another process is writing to", () => {
  it("waits a moment, keeps the preview and tries once more", async () => {
    const h = harness();
    const promise = h.send([g("g1")], "x");
    await h.tick();
    await h.answer(0, locked());
    await h.tick();
    expect(h.deps.sleep).toHaveBeenCalledTimes(1);
    expect(h.session["screens/login.json"]).toBe('"A"+g1');
    await h.answer(1, "ok", "l2", 1);
    expect(await promise).toMatchObject({ ok: true });
    expect(h.deps.reload).not.toHaveBeenCalled();
  });

  it("shows the server's message and rolls back when the second try fails too", async () => {
    const h = harness();
    const promise = h.send([g("g1")], "x");
    await h.tick();
    await h.answer(0, locked());
    await h.tick();
    await h.answer(1, locked());
    expect(await promise).toMatchObject({ ok: false, conflict: false });
    expect(h.session["screens/login.json"]).toBe('"A"');
    expect(h.deps.notify).toHaveBeenCalledWith('couldn\'t apply "x": another process is writing to this project (waited 2000 ms)', "error");
  });
});

describe("an unreachable server", () => {
  it("stops the queue, shows the confirmed files and says so once", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    const second = h.send([g("g2")], "two");
    await h.tick();
    await h.answer(0, new TypeError("Failed to fetch"));
    expect(await first).toMatchObject({ ok: false, conflict: false });
    expect(await second).toMatchObject({ ok: false, conflict: false });
    expect(h.held).toHaveLength(1);
    expect(h.session["screens/login.json"]).toBe('"A"');
    expect(h.deps.notify).toHaveBeenCalledTimes(1);
    const third = h.send([g("g3")], "three");
    await h.tick();
    expect(h.held).toHaveLength(2);
    await h.answer(1, "ok", "l2", 1);
    expect(await third).toMatchObject({ ok: true });
  });
});

describe("preview", () => {
  it("twenty previews then one send make one POST, one log entry and the final state", async () => {
    const h = harness();
    for (let index = 0; index < 20; index += 1) h.preview([g(`d${index}`)]);
    expect(h.session["screens/login.json"]).toBe('"A"+d19');
    expect(h.held).toHaveLength(0);
    const promise = h.send([g("final")], "drag");
    expect(h.session["screens/login.json"]).toBe('"A"+final');
    await h.tick();
    expect(h.held).toHaveLength(1);
    await h.answer(0, "ok", "l2", 1);
    await promise;
    expect(h.held).toHaveLength(1);
    expect(h.recorded).toHaveLength(1);
    expect(h.session["screens/login.json"]).toBe('"A"+final');
  });

  it("each preview starts from the confirmed files plus the pending gestures, not from the last preview", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    await h.tick();
    h.preview([g("d1")]);
    h.preview([g("d2")]);
    expect(h.session["screens/login.json"]).toBe('"A"+g1+d2');
    h.cancelPreview();
    expect(h.session["screens/login.json"]).toBe('"A"+g1');
    await h.answer(0, "ok", "l2", 1);
    await first;
    expect(h.session["screens/login.json"]).toBe('"A"+g1');
  });

  it("cancel restores exactly the confirmed files when nothing is pending, and nothing is sent or logged", () => {
    const h = harness();
    h.preview([g("d1", "home")]);
    h.preview([g("d2", "login")]);
    expect(h.session["screens/home.json"]).toBe('"H"');
    expect(h.session["screens/login.json"]).toBe('"A"+d2');
    h.cancelPreview();
    expect(h.session).toEqual({ "screens/login.json": '"A"', "screens/home.json": '"H"' });
    expect(h.deps.post).not.toHaveBeenCalled();
    expect(h.recorded).toEqual([]);
  });

  it("a preview that does not apply leaves the session as it was", () => {
    const h = harness();
    h.preview([g("d1")]);
    h.preview([g("d2", "login", { fail: "nope" })]);
    expect(h.session["screens/login.json"]).toBe('"A"');
  });
});

describe("a reply that comes after a load of a newer write", () => {
  it("does not take its older revision over the loaded one, and the next gesture goes out on the loaded one", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    await h.tick();
    h.loadBase({ "screens/login.json": "AGENT", "screens/home.json": "H" }, { "screens/login.json": "l9" }, "p9");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    await first;
    expect(h.revs["screens/login.json"]).toBe("l9");
    expect(h.session["screens/login.json"]).toBe('"AGENT"');
    const second = h.send([g("g2")], "two");
    await h.tick();
    expect(vi.mocked(h.deps.post).mock.calls[1][1]).toEqual({ file: "l9", path: "screens/login.json" });
    await h.answer(1, "ok", "l10", 2);
    await second;
  });

  it("loads again when the newer load shows the very revision the gesture was sent on", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    await h.tick();
    expect(h.deps.reload).not.toHaveBeenCalled();
    h.loadBase({ "screens/login.json": "A", "screens/home.json": "H" }, { "screens/login.json": "l1" }, "p9");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    await first;
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
  });

  it("loads nothing when no load came in between", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    await first;
    expect(h.deps.reload).not.toHaveBeenCalled();
    expect(h.revs["screens/login.json"]).toBe("l2");
  });
});

describe("an echo that beats the rebuild", () => {
  it("a reply that arrives before the rebuild does not store the stale local result as confirmed", async () => {
    const h = harness();
    let release: () => void = () => {};
    h.renderer.idle.mockImplementation(() => new Promise<void>((resolve) => (release = resolve)));
    const promise = h.send([g("g1")], "one");
    await h.tick();
    h.loadBase({ "screens/login.json": "A+g1-by-server", "screens/home.json": "H" }, { "screens/login.json": "l2" });
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    expect(await promise).toMatchObject({ ok: true });
    expect(h.committed).toEqual([]);
    release();
    await h.tick();
    expect(h.session["screens/login.json"]).toBe('"A+g1-by-server"');
  });
});

describe("a restore that fails", () => {
  it("says so once, takes a reload and does not loop", async () => {
    const h = harness();
    const first = h.send([g("g1")], "one");
    await h.tick();
    h.renderer.restore.mockImplementation(() => {
      throw { code: "BAD", message: "session is gone", hint: null };
    });
    h.loadBase({ "screens/login.json": "A2", "screens/home.json": "H" }, { "screens/login.json": "l9" });
    await h.tick();
    h.loadBase({ "screens/login.json": "A3", "screens/home.json": "H" }, { "screens/login.json": "l10" });
    await h.tick();
    expect(h.deps.notify).toHaveBeenCalledTimes(1);
    expect((h.deps.notify as ReturnType<typeof vi.fn>).mock.calls[0][0]).toContain("session is gone");
    expect((h.deps.notify as ReturnType<typeof vi.fn>).mock.calls[0][1]).toBe("error");
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
    await h.answer(0, "ok", "l11", 1);
    await first;
  });
});

describe("exclusive work and the queue", () => {
  it("waits for the gestures already sent, and a gesture made meanwhile waits for it", async () => {
    const h = harness();
    const order: string[] = [];
    const first = h.send([g("g1")], "one");
    await h.tick();
    let finish: () => void = () => {};
    const job = h.exclusive(async () => {
      order.push("job-start");
      await new Promise<void>((resolve) => (finish = resolve));
      order.push("job-end");
      return 5;
    });
    const second = h.send([g("g2")], "two");
    await h.tick();
    expect(order).toEqual([]);
    expect(h.held).toHaveLength(1);
    await h.answer(0, "ok", "l2", 1);
    await first;
    await h.tick();
    expect(order).toEqual(["job-start"]);
    expect(h.held).toHaveLength(1);
    expect(h.session["screens/login.json"]).toBe('"A"+g1+g2');
    finish();
    expect(await job).toBe(5);
    await h.tick();
    expect(h.held).toHaveLength(2);
    expect((h.deps.post as ReturnType<typeof vi.fn>).mock.calls[1][1]).toEqual({ file: "l2", path: "screens/login.json" });
    await h.answer(1, "ok", "l3", 2);
    await second;
  });

  it("a failing job does not stop the queue", async () => {
    const h = harness();
    await expect(h.exclusive(async () => Promise.reject(new Error("x")))).rejects.toThrow("x");
    const promise = h.send([g("g1")], "one");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    expect(await promise).toMatchObject({ ok: true });
  });

  it("absorbing a reply adopts its revisions, reloads and keeps the gestures queued behind it on top", async () => {
    const h = harness();
    h.deps.reload = vi.fn(async () => {
      h.loadBase({ "screens/login.json": "UNDONE", "screens/home.json": "H" }, { "screens/login.json": "l5" }, "p5");
      return true;
    });
    const job = h.exclusive(async () => {
      await h.absorb({ projectRev: "p5", fileRevs: { "screens/login.json": "l5" } });
    });
    const queued = h.send([g("g1", "home")], "one");
    await job;
    await h.tick();
    expect(h.deps.adopt).toHaveBeenCalledWith({ "screens/login.json": "l5" });
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
    expect(h.session["screens/login.json"]).toBe('"UNDONE"');
    expect(h.session["screens/home.json"]).toBe('"H"+g1');
    await h.tick();
    await h.answer(0, "ok", "h2", 1);
    await queued;
  });

  it("absorbing returns at once when the first reload shows any other revision of the changed file, even if an agent keeps writing", async () => {
    const h = harness();
    h.deps.reload = vi.fn(async () => {
      h.loadBase({ "screens/login.json": "AGENT" }, { "screens/login.json": "l99" }, "p-agent");
      return true;
    });
    await h.absorb({ projectRev: "p5", fileRevs: { "screens/login.json": "l5" } });
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
    expect(h.deps.sleep).not.toHaveBeenCalled();
  });

  it("absorbing waits while the reload still shows the revision from before the write, then goes on", async () => {
    const h = harness();
    let calls = 0;
    h.deps.reload = vi.fn(async () => {
      calls += 1;
      if (calls === 3) h.loadBase({ "screens/login.json": "UNDONE" }, { "screens/login.json": "l5" });
      return true;
    });
    await h.absorb({ projectRev: "p5", fileRevs: { "screens/login.json": "l5" } });
    expect(h.deps.reload).toHaveBeenCalledTimes(3);
    expect(h.deps.sleep).toHaveBeenCalledTimes(2);
  });

  it("absorbing does not wait for a file whose revision the write did not change", async () => {
    const h = harness();
    h.deps.reload = vi.fn(async () => true);
    await h.absorb({ projectRev: "p5", fileRevs: { "screens/login.json": "l1" } });
    expect(h.deps.reload).toHaveBeenCalledTimes(1);
    expect(h.deps.sleep).not.toHaveBeenCalled();
  });

  it("the fallback reload after an accepted write the preview did not predict waits for the file the same way", async () => {
    const h = harness();
    let calls = 0;
    h.deps.reload = vi.fn(async () => {
      calls += 1;
      if (calls === 2) h.loadBase({ "screens/login.json": "SERVER", "screens/home.json": "H" }, { "screens/login.json": "l2" });
      return true;
    });
    const promise = h.send([g("g1", "login", { fail: "no such node" })], "one");
    await h.tick();
    await h.answer(0, "ok", "l2", 1);
    expect(await promise).toMatchObject({ ok: true });
    expect(h.deps.reload).toHaveBeenCalledTimes(2);
    expect(h.session["screens/login.json"]).toBe('"SERVER"');
  });

  it("retries a busy project once after a pause and gives the second answer", async () => {
    const h = harness();
    const call = vi.fn().mockRejectedValueOnce(locked()).mockResolvedValueOnce("fine");
    expect(await h.retryLocked(call)).toBe("fine");
    expect(h.deps.sleep).toHaveBeenCalledTimes(1);
    const again = vi.fn().mockRejectedValue(locked());
    await expect(h.retryLocked(again)).rejects.toBeInstanceOf(ApiError);
    expect(again).toHaveBeenCalledTimes(2);
    const other = vi.fn().mockRejectedValue(invalid());
    await expect(h.retryLocked(other)).rejects.toBeInstanceOf(ApiError);
    expect(other).toHaveBeenCalledTimes(1);
  });
});

describe("refusal detail", () => {
  it("returns the hint and the details of a refusal so a form can show them under its field", async () => {
    const h = harness();
    const refusal = new ApiError(422, {
      code: "VALIDATION_FAILED",
      message: "change rejected: it would add 1 validation error(s)",
      hint: "screens/login.json title.fill: token is not a color",
      details: { diagnostics: [{ at: "title.fill", message: "token is not a color" }] },
    });
    const promise = h.send([g("g1")], "change fill of title");
    await h.tick();
    await h.answer(0, refusal);
    const result = await promise;
    expect(result).toEqual({
      ok: false,
      conflict: false,
      message: "change rejected: it would add 1 validation error(s)",
      code: "VALIDATION_FAILED",
      hint: "screens/login.json title.fill: token is not a color",
      details: { diagnostics: [{ at: "title.fill", message: "token is not a color" }] },
    });
  });
});
