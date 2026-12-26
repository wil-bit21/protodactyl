import { describe, expect, it, vi } from "vitest";
import type { Op, OpsResult } from "../../src/api";
import { CHANGED_BY_ANOTHER } from "../../src/refusal";
import { createSender, type GestureEntry, type Plan, type SenderDeps } from "../../src/ops";

const PATH = "screens/login.json";

function harness(initial: Record<string, any>) {
  let file: Record<string, any> = initial;
  let rev = "l1";
  const session: Record<string, string> = { [PATH]: JSON.stringify(file) };
  const subscribers = new Set<() => void>();
  const held: { resolve: (value: OpsResult) => void; reject: (error: unknown) => void; batch: Op[] }[] = [];
  const state = { files: { [PATH]: file } as Record<string, unknown> };
  const renderer = {
    ready: () => true,
    apply: vi.fn((ops: Op[]) => {
      const doc = JSON.parse(session[PATH]);
      for (const op of ops as { set?: Record<string, unknown> }[]) Object.assign(doc.root, op.set ?? {});
      session[PATH] = JSON.stringify(doc);
      return { [PATH]: session[PATH] };
    }),
    restore: vi.fn((paths: string[], files: Record<string, string | null>) => {
      for (const path of paths) session[path] = files[path] as string;
    }),
    commit: vi.fn(),
    idle: vi.fn(async () => {}),
  };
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
    record: vi.fn((_entry: GestureEntry) => {}),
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
  return { deps, sender, held, session, load, tick };
}

const root = (extra: Record<string, unknown> = {}) => ({ root: { id: "card", ...extra } });

const setText: Plan = (view) => {
  const node = view.node("login", "card");
  if (!node) return { refused: "gone" };
  return { batch: [{ op: "node.set", screen: "login", id: "card", set: { text: `${node.text}!` } }], label: "add a mark" };
};

const reply = { projectRev: "p9", fileRevs: { [PATH]: "l9" } };

describe("a plan queued behind an undo", () => {
  it("does not post on the stale view when the undo's reload fails", async () => {
    const h = harness(root({ text: "a" }));
    vi.mocked(h.deps.reload).mockResolvedValue(false);
    const undone = h.sender.exclusive(() => h.sender.absorb(reply));
    const planned = h.sender.sendPlan(setText);
    await h.tick();
    await undone;
    expect(h.held).toHaveLength(0);
    expect(await planned).toMatchObject({ ok: false, conflict: true });
    expect(h.deps.notify).toHaveBeenCalledWith(expect.stringContaining(CHANGED_BY_ANOTHER), "error");
    expect(JSON.parse(h.session[PATH]).root.text).toBe("a");
  });

  it("is re-planned on the reloaded file and posted when the reload succeeds", async () => {
    const h = harness(root({ text: "a" }));
    const undone = h.sender.exclusive(async () => {
      h.load(root({ text: "b" }), "l9");
      await h.sender.absorb(reply);
    });
    const planned = h.sender.sendPlan(setText);
    await h.tick();
    await undone;
    expect(h.held).toHaveLength(1);
    expect(h.held[0].batch).toEqual([{ op: "node.set", screen: "login", id: "card", set: { text: "b!" } }]);
    h.held[0].resolve({ projectRev: "p10", changed: [PATH], fileRevs: { [PATH]: "l10" } } as unknown as OpsResult);
    expect(await planned).toMatchObject({ ok: true });
  });

  it("leaves a plain send queued behind it to post", async () => {
    const h = harness(root({ text: "a" }));
    vi.mocked(h.deps.reload).mockResolvedValue(false);
    const undone = h.sender.exclusive(() => h.sender.absorb(reply));
    const sent = h.sender.send([{ op: "node.set", screen: "login", id: "card", set: { text: "z" } }], "set text");
    await h.tick();
    await undone;
    expect(h.held).toHaveLength(1);
    h.held[0].resolve({ projectRev: "p10", changed: [PATH], fileRevs: { [PATH]: "l10" } } as unknown as OpsResult);
    expect(await sent).toMatchObject({ ok: true });
  });
});
