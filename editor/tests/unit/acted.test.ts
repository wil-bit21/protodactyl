import { describe, expect, it, vi } from "vitest";
import type { Op, OpsResult, StepBody } from "../../src/api";
import { createHistory } from "../../src/history";
import { createSender, type SenderDeps } from "../../src/ops";

const edit: Op[] = [{ op: "node.set", screen: "login", id: "title", set: { text: "x" } }];

function rig() {
  const calls: string[] = [];
  const answers: { resolve: (value: OpsResult) => void; reject: (error: unknown) => void }[] = [];
  const deps: SenderDeps = {
    renderer: { ready: () => false, apply: vi.fn(() => ({})), restore: vi.fn(), commit: vi.fn(), idle: vi.fn(async () => {}) },
    post: () => new Promise<OpsResult>((resolve, reject) => void answers.push({ resolve, reject })),
    reload: async () => true,
    fileRev: () => "l1",
    loadedRev: () => "l1",
    projectRev: () => "p1",
    baseFiles: () => ({}),
    adopt: vi.fn(),
    preview: vi.fn(),
    record: vi.fn(),
    acted: () => calls.push("acted"),
    notify: (message) => calls.push(message),
    sleep: async () => {},
    subscribe: () => () => {},
  };
  const sender = createSender(deps);
  const tick = async () => {
    for (let index = 0; index < 60; index += 1) await Promise.resolve();
  };
  return { sender, calls, answers, tick };
}

describe("a refusal in the status line gives way to the person's next change", () => {
  it("send tells the store the person acted, an empty batch does not", () => {
    const h = rig();
    void h.sender.send([], "nothing");
    expect(h.calls).toEqual([]);
    void h.sender.send(edit, "edit");
    expect(h.calls).toEqual(["acted"]);
  });

  it("a plan tells it before its own refusal is shown, so that refusal stays", async () => {
    const h = rig();
    await h.sender.sendPlan(() => ({ refused: "gone", label: "edit" }));
    expect(h.calls).toEqual(["acted", 'couldn\'t apply "edit": gone']);
  });

  it("an edit queued before a refusal does not count as an answer to it when it lands later", async () => {
    const h = rig();
    void h.sender.send(edit, "first");
    void h.sender.send(edit, "second");
    await h.tick();
    h.answers[0].reject({ message: "no" });
    await h.tick();
    expect(h.calls.slice(0, 2)).toEqual(["acted", "acted"]);
    expect(h.calls.lastIndexOf("acted")).toBeLessThan(h.calls.findIndex((entry) => entry.startsWith("couldn't apply")));
  });

  it("undo and redo tell it when the key is pressed", async () => {
    const calls: string[] = [];
    const history = createHistory({
      sender: { exclusive: (task) => task(), absorb: async () => {}, retryLocked: (call) => call() },
      undo: async (_body: StepBody) => ({}) as OpsResult,
      redo: async (_body: StepBody) => ({}) as OpsResult,
      notify: (message) => calls.push(message),
      acted: () => calls.push("acted"),
    });
    await history.undo();
    await history.redo();
    expect(calls).toEqual(["acted", "Nothing to undo", "acted", "Nothing to redo"]);
  });
});
