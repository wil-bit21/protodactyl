import { h, render } from "preact";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type Op, type OpsResult, type StepBody } from "../../src/api";
import { HISTORY_LIMIT, createHistory, handleHistoryKey, installHistoryKeys } from "../../src/history";
import { createSender, type GestureEntry } from "../../src/ops";
import { Activity } from "../../src/shell/Activity";
import { StatusBar } from "../../src/shell/StatusBar";
import { notify, recorded, resetStore, status } from "../../src/store";

const setTitle = (text: string): Op => ({ op: "node.set", screen: "login", id: "title", set: { text } });

function bodyOf(seq: number, tag = "") {
  return {
    seq,
    label: `edit ${seq}`,
    forward: [setTitle(`f${seq}${tag}`)],
    inverse: [{ op: "screen.put", screen: { id: "login", marker: `i${seq}${tag}` } }],
    after: { "screens/login.json": `r${seq}${tag}` },
    extra: { kept: [seq, tag] },
  };
}

function entry(seq: number, tag = ""): GestureEntry {
  return { label: `edit ${seq}`, body: bodyOf(seq, tag) };
}

function reply(extra: Partial<OpsResult> = {}): OpsResult {
  return {
    projectRev: "p9",
    changed: ["screens/login.json"],
    fileRevs: { "screens/login.json": "r9" },
    inverse: [setTitle("misleading-inverse")],
    historySeq: 999,
    label: "misleading label",
    after: { "screens/login.json": "misleading-after" },
    via: "history",
    ...extra,
  };
}

const undone = (seq: number, extra: Partial<OpsResult> = {}) => reply({ redo: bodyOf(seq, "-redo"), ...extra });
const redone = (seq: number, extra: Partial<OpsResult> = {}) => reply({ undo: bodyOf(seq, "-undo"), ...extra });

function refusal(): ApiError {
  return new ApiError(409, {
    code: "REV_CONFLICT",
    message: 'can\'t undo: screens/login.json changed since "edit 2"',
    hint: "another writer changed the same part of the design; make the opposite change by hand",
    details: { files: ["screens/login.json"], current: { projectRev: "p7" } },
  });
}

function lostRace(): ApiError {
  return new ApiError(409, { code: "REV_CONFLICT", message: "the project changed", details: { path: "project", current: { projectRev: "p9" } } });
}

function locked(): ApiError {
  return new ApiError(503, { code: "IO", message: "another process is writing to this project (waited 5000 ms)", details: { reason: "write_locked" } });
}

function rig() {
  const undoCalls: StepBody[] = [];
  const redoCalls: StepBody[] = [];
  const answers: { undo: (OpsResult | Error)[]; redo: (OpsResult | Error)[] } = { undo: [], redo: [] };
  const held: { resolve: (value: OpsResult) => void; batch: Op[] }[] = [];
  let loadedRev = "l1";
  const reload = vi.fn(async () => {
    loadedRev = "r9";
    return true;
  });
  const notify = vi.fn();
  const sleep = vi.fn(async () => {});
  let history!: ReturnType<typeof createHistory>;
  const sender = createSender({
    renderer: { ready: () => false, apply: vi.fn(() => ({})), restore: vi.fn(), commit: vi.fn(), idle: vi.fn(async () => {}) },
    post: vi.fn((batch: Op[]) => new Promise<OpsResult>((resolve) => held.push({ resolve, batch }))),
    reload,
    fileRev: () => loadedRev,
    loadedRev: () => loadedRev,
    projectRev: () => "p9",
    baseFiles: () => ({}),
    adopt: vi.fn(),
    preview: vi.fn(),
    record: (recorded) => history.record(recorded),
    notify,
    sleep,
    subscribe: () => () => {},
  });
  const next = (list: (OpsResult | Error)[]) => {
    const value = list.length > 1 ? list.shift()! : list[0];
    if (value === undefined) throw new Error("no answer prepared");
    return value instanceof Error ? Promise.reject(value) : Promise.resolve(value);
  };
  history = createHistory({
    sender,
    undo: (body) => {
      undoCalls.push(body);
      return next(answers.undo);
    },
    redo: (body) => {
      redoCalls.push(body);
      return next(answers.redo);
    },
    notify,
  });
  const tick = async () => {
    for (let index = 0; index < 60; index += 1) await Promise.resolve();
  };
  return { history, sender, undoCalls, redoCalls, answers, held, reload, notify, sleep, tick };
}

function fill(h: ReturnType<typeof rig>, count: number) {
  for (let seq = 1; seq <= count; seq += 1) h.history.record(entry(seq));
}

describe("the stacks", () => {
  it("undo_redo_stack_rules", async () => {
    const h = rig();
    expect(h.history.canUndo.value).toBe(false);
    expect(h.history.canRedo.value).toBe(false);
    fill(h, 2);
    expect(h.history.canUndo.value).toBe(true);
    expect(h.history.undoLabel.value).toBe("edit 2");
    expect(h.history.redoLabel.value).toBeNull();
    h.answers.undo = [undone(2)];
    expect(await h.history.undo()).toMatchObject({ ok: true, label: "edit 2" });
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1]);
    expect(h.history.redoStack.value.map((item) => item.body.seq)).toEqual([2]);
    expect(h.history.undoLabel.value).toBe("edit 1");
    expect(h.history.redoLabel.value).toBe("edit 2");
    h.answers.redo = [redone(2)];
    expect(await h.history.redo()).toMatchObject({ ok: true, label: "edit 2" });
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1, 2]);
    expect(h.history.redoStack.value).toEqual([]);
    expect(h.history.canRedo.value).toBe(false);
  });

  it("new_edit_clears_redo", async () => {
    const h = rig();
    fill(h, 2);
    h.answers.undo = [undone(2)];
    await h.history.undo();
    expect(h.history.canRedo.value).toBe(true);
    h.history.record(entry(7));
    expect(h.history.canRedo.value).toBe(false);
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1, 7]);
  });

  it("a gesture confirmed through the sender joins the stack and clears the redo stack", async () => {
    const h = rig();
    fill(h, 1);
    h.answers.undo = [undone(1)];
    await h.history.undo();
    const sent = h.sender.send([setTitle("new")], "change title");
    await h.tick();
    h.held[0].resolve(reply({ via: "ops", undo: bodyOf(9) }));
    await sent;
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([9]);
    expect(h.history.canRedo.value).toBe(false);
  });

  it("keeps the newest 200 entries", () => {
    const h = rig();
    fill(h, HISTORY_LIMIT + 5);
    expect(h.history.undoStack.value).toHaveLength(200);
    expect(h.history.undoStack.value[0].body.seq).toBe(6);
    expect(h.history.undoStack.value[199].body.seq).toBe(205);
  });

  it("does nothing, and says so, when there is nothing to undo or redo", async () => {
    const h = rig();
    expect(await h.history.undo()).toMatchObject({ ok: false, reason: "nothing" });
    expect(await h.history.redo()).toMatchObject({ ok: false, reason: "nothing" });
    expect(h.undoCalls).toHaveLength(0);
    expect(h.notify).toHaveBeenCalledWith("Nothing to undo", "info");
    expect(h.notify).toHaveBeenCalledWith("Nothing to redo", "info");
  });

  it("reset empties both stacks", async () => {
    const h = rig();
    fill(h, 2);
    h.answers.undo = [undone(2)];
    await h.history.undo();
    h.history.reset();
    expect(h.history.undoStack.value).toEqual([]);
    expect(h.history.redoStack.value).toEqual([]);
  });
});

describe("what the server answered", () => {
  it("sends the stored object as it is and stores the reply's opposite body, whichever path the server took", async () => {
    for (const via of ["history", "inverse", "narrowed"]) {
      const h = rig();
      const first = entry(2);
      h.history.record(first);
      const toRedo = bodyOf(via === "history" ? 2 : 8, `-redo-${via}`);
      h.answers.undo = [reply({ via, redo: toRedo })];
      expect(await h.history.undo()).toEqual({ ok: true, label: "edit 2", via });
      expect(h.undoCalls[0]).toBe(first.body);
      expect(h.history.redoStack.value).toHaveLength(1);
      expect(h.history.redoStack.value[0].body).toBe(toRedo);
      const toUndo = bodyOf(via === "history" ? 2 : 9, `-undo-${via}`);
      h.answers.redo = [reply({ via: via === "history" ? "history" : "forward", undo: toUndo })];
      expect(await h.history.redo()).toMatchObject({ ok: true, label: "edit 2" });
      expect(h.redoCalls[0]).toBe(toRedo);
      expect(JSON.stringify(h.redoCalls[0])).toBe(JSON.stringify(toRedo));
      expect(h.history.undoStack.value[0].body).toBe(toUndo);
      expect(h.history.redoStack.value).toEqual([]);
      expect(h.notify).toHaveBeenCalledWith("Undo: edit 2", "info");
      expect(h.notify).toHaveBeenCalledWith("Redo: edit 2", "info");
    }
  });

  it("never reads the reply's inverse, after, historySeq or label to build a step", async () => {
    const h = rig();
    h.history.record(entry(2));
    h.answers.undo = [undone(2)];
    await h.history.undo();
    h.answers.redo = [redone(2)];
    await h.history.redo();
    const sent = JSON.stringify([h.undoCalls, h.redoCalls]);
    expect(sent).not.toContain("misleading");
    expect(sent).not.toContain("999");
    expect(JSON.stringify([h.history.undoStack.value, h.history.redoStack.value])).not.toContain("misleading");
  });

  it("undo, redo, undo, redo send each reply's object back unchanged", async () => {
    const h = rig();
    h.history.record(entry(4));
    const objects: object[] = [];
    for (let round = 0; round < 2; round += 1) {
      const redoBody = bodyOf(4, `-redo${round}`);
      const undoBody = bodyOf(4, `-undo${round}`);
      h.answers.undo = [reply({ redo: redoBody })];
      h.answers.redo = [reply({ undo: undoBody })];
      await h.history.undo();
      await h.history.redo();
      objects.push(redoBody, undoBody);
    }
    expect(h.undoCalls[1]).toBe(objects[1]);
    expect(h.redoCalls[0]).toBe(objects[0]);
    expect(h.redoCalls[1]).toBe(objects[2]);
  });

  it("a narrowed step that had nothing left to do moves the entry and shows no error", async () => {
    const h = rig();
    h.history.record(entry(2));
    const toRedo = bodyOf(2, "-noop");
    h.answers.undo = [reply({ via: "narrowed", changed: [], fileRevs: {}, redo: toRedo })];
    expect(await h.history.undo()).toMatchObject({ ok: true, via: "narrowed" });
    expect(h.history.redoStack.value[0].body).toBe(toRedo);
    expect(h.history.undoStack.value).toEqual([]);
    h.answers.redo = [reply({ via: "narrowed", changed: [], fileRevs: {}, undo: bodyOf(2, "-again") })];
    expect(await h.history.redo()).toMatchObject({ ok: true, via: "narrowed" });
    expect(h.history.undoStack.value).toHaveLength(1);
    expect(h.notify).not.toHaveBeenCalledWith(expect.anything(), "error");
  });

  it("a reply without the opposite body is not guessed at: the entry leaves its stack, nothing is built, and the status says it cannot be redone", async () => {
    const h = rig();
    fill(h, 2);
    h.answers.undo = [reply({ redo: null })];
    const result = await h.history.undo();
    expect(result).toMatchObject({ ok: true, label: "edit 2" });
    expect(h.history.redoStack.value).toEqual([]);
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1]);
    expect(h.notify).toHaveBeenCalledWith('Undo: edit 2 (it cannot be redone)', "warn");
    h.answers.undo = [undone(1)];
    await h.history.undo();
    h.answers.redo = [reply({ undo: undefined })];
    await h.history.redo();
    expect(h.history.undoStack.value).toEqual([]);
    expect(h.notify).toHaveBeenCalledWith('Redo: edit 1 (it cannot be undone)', "warn");
  });

  it("a reply goes through the sender's bookkeeping before the stacks move", async () => {
    const h = rig();
    h.history.record(entry(2));
    h.answers.undo = [undone(2)];
    await h.history.undo();
    expect(h.reload).toHaveBeenCalledTimes(1);
  });

  it("a lost race (409 without files): reloads, keeps both stacks and offers the same step again", async () => {
    const h = rig();
    fill(h, 2);
    h.answers.undo = [lostRace()];
    const result = await h.history.undo();
    expect(result).toMatchObject({ ok: false, reason: "raced" });
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1, 2]);
    expect(h.history.redoStack.value).toEqual([]);
    expect(h.reload).toHaveBeenCalledTimes(1);
    expect(h.notify).toHaveBeenCalledWith('the project changed while undoing "edit 2", press undo again', "warn");
    h.answers.undo = [undone(2)];
    expect(await h.history.undo()).toMatchObject({ ok: true, label: "edit 2" });
    expect(h.undoCalls).toHaveLength(2);
    expect(h.undoCalls[1].seq).toBe(2);
  });

  it("a real refusal (409 with files): shows the server's message and changes nothing", async () => {
    const h = rig();
    fill(h, 2);
    h.answers.undo = [refusal()];
    const result = await h.history.undo();
    expect(result).toEqual({
      ok: false,
      reason: "refused",
      message: 'can\'t undo: screens/login.json changed since "edit 2"',
      hint: "another writer changed the same part of the design; make the opposite change by hand",
    });
    expect(h.notify).toHaveBeenCalledWith(
      'can\'t undo: screens/login.json changed since "edit 2". Another writer changed the same part of the design; make the opposite change by hand',
      "error",
    );
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1, 2]);
    expect(h.history.redoStack.value).toEqual([]);
    expect(h.reload).not.toHaveBeenCalled();
  });

  it("a redo that is refused for validation shows the message and leaves the stacks", async () => {
    const h = rig();
    fill(h, 2);
    h.answers.undo = [undone(2)];
    await h.history.undo();
    h.answers.redo = [new ApiError(400, { code: "VALIDATION_FAILED", message: "node title has no such field" })];
    const result = await h.history.redo();
    expect(result).toMatchObject({ ok: false, reason: "failed", message: "node title has no such field" });
    expect(h.notify).toHaveBeenCalledWith('couldn\'t redo "edit 2": node title has no such field', "error");
    expect(h.history.redoStack.value.map((item) => item.body.seq)).toEqual([2]);
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1]);
  });

  it("a busy project: retries once after a pause and then succeeds", async () => {
    const h = rig();
    h.history.record(entry(2));
    h.answers.undo = [locked(), undone(2)];
    expect(await h.history.undo()).toMatchObject({ ok: true });
    expect(h.sleep).toHaveBeenCalledTimes(1);
    expect(h.undoCalls).toHaveLength(2);
    expect(h.undoCalls[0]).toEqual(h.undoCalls[1]);
  });

  it("a busy project that stays busy: shows the message and leaves the stacks", async () => {
    const h = rig();
    fill(h, 2);
    h.answers.undo = [locked()];
    const result = await h.history.undo();
    expect(result).toMatchObject({ ok: false, reason: "busy" });
    expect(h.undoCalls).toHaveLength(2);
    expect(h.notify).toHaveBeenCalledWith('couldn\'t undo "edit 2": another process is writing to this project (waited 5000 ms)', "error");
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1, 2]);
    expect(h.history.redoStack.value).toEqual([]);
  });

  it("an unreachable server: says so and leaves the stacks", async () => {
    const h = rig();
    fill(h, 2);
    h.answers.undo = [new TypeError("Failed to fetch")];
    const result = await h.history.undo();
    expect(result).toMatchObject({ ok: false, reason: "unreachable" });
    expect(h.notify).toHaveBeenCalledWith('couldn\'t undo "edit 2": the server is unreachable', "error");
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1, 2]);
  });
});

describe("the queue", () => {
  it("an undo asked for while a gesture is still pending acts on that gesture, after it was confirmed", async () => {
    const h = rig();
    fill(h, 1);
    const sent = h.sender.send([setTitle("mine")], "mine");
    await h.tick();
    expect(h.held).toHaveLength(1);
    h.answers.undo = [undone(9)];
    const undoneRun = h.history.undo();
    await h.tick();
    expect(h.undoCalls).toHaveLength(0);
    const mine = { ...bodyOf(9), label: "mine", forward: [setTitle("mine")], inverse: [setTitle("before")] };
    h.held[0].resolve(reply({ via: "ops", undo: mine }));
    await sent;
    expect(await undoneRun).toMatchObject({ ok: true, label: "mine" });
    expect(h.undoCalls).toHaveLength(1);
    expect(h.undoCalls[0]).toEqual(mine);
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1]);
  });

  it("a gesture made while an undo is in flight is sent only after it", async () => {
    const h = rig();
    fill(h, 1);
    let finish: (value: OpsResult) => void = () => {};
    h.answers.undo = [];
    const slow = new Promise<OpsResult>((resolve) => (finish = resolve));
    const started = vi.fn();
    const probe = createHistory({
      sender: h.sender,
      undo: (body) => {
        started(body);
        return slow;
      },
      redo: () => Promise.reject(new Error("unused")),
      notify: h.notify,
    });
    probe.record(entry(1));
    const undoRun = probe.undo();
    const sent = h.sender.send([setTitle("later")], "later");
    await h.tick();
    expect(started).toHaveBeenCalledTimes(1);
    expect(h.held).toHaveLength(0);
    finish(undone(1));
    await undoRun;
    await h.tick();
    expect(h.held).toHaveLength(1);
    h.held[0].resolve(reply({ via: "ops", undo: bodyOf(12) }));
    await sent;
  });

  it("two undos in a row take two entries, one after the other", async () => {
    const h = rig();
    fill(h, 3);
    h.answers.undo = [undone(3), undone(2)];
    const first = h.history.undo();
    const second = h.history.undo();
    await Promise.all([first, second]);
    expect(h.undoCalls.map((call) => call.seq)).toEqual([3, 2]);
    expect(h.history.undoStack.value.map((item) => item.body.seq)).toEqual([1]);
    expect(h.history.redoStack.value.map((item) => item.body.seq)).toEqual([3, 2]);
  });
});

describe("the keys", () => {
  function key(init: KeyboardEventInit, target?: Element): KeyboardEvent {
    const event = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
    if (target) Object.defineProperty(event, "target", { value: target });
    return event;
  }

  it("Ctrl+Z and Cmd+Z undo, Ctrl+Shift+Z and Ctrl+Y redo, and the key is taken", () => {
    const calls: string[] = [];
    const actions = { undo: () => calls.push("undo"), redo: () => calls.push("redo") };
    for (const init of [{ key: "z", code: "KeyZ", ctrlKey: true }, { key: "z", code: "KeyZ", metaKey: true }, { key: "Z", code: "KeyZ", ctrlKey: true }, { key: "я", code: "KeyZ", ctrlKey: true }]) {
      const event = key(init);
      expect(handleHistoryKey(event, actions)).toBe(true);
      expect(event.defaultPrevented).toBe(true);
    }
    for (const init of [{ key: "Z", code: "KeyZ", ctrlKey: true, shiftKey: true }, { key: "z", code: "KeyZ", metaKey: true, shiftKey: true }, { key: "y", code: "KeyY", ctrlKey: true }, { key: "н", code: "KeyY", ctrlKey: true }]) {
      expect(handleHistoryKey(key(init), actions)).toBe(true);
    }
    expect(calls).toEqual(["undo", "undo", "undo", "undo", "redo", "redo", "redo", "redo"]);
  });

  it("leaves the key to a text field, and ignores other keys and held-down repeats", () => {
    const actions = { undo: vi.fn(), redo: vi.fn() };
    const input = document.createElement("input");
    input.value = "draft";
    const area = document.createElement("textarea");
    area.value = "draft";
    const editable = document.createElement("div");
    Object.defineProperty(editable, "isContentEditable", { value: true });
    for (const target of [input, area, editable]) {
      const event = key({ key: "z", code: "KeyZ", ctrlKey: true }, target);
      expect(handleHistoryKey(event, actions)).toBe(false);
      expect(event.defaultPrevented).toBe(false);
    }
    for (const init of [{ key: "z", code: "KeyZ" }, { key: "x", code: "KeyX", ctrlKey: true }, { key: "z", code: "KeyZ", ctrlKey: true, altKey: true }, { key: "y", code: "KeyY", metaKey: true }, { key: "z", code: "KeyZ", ctrlKey: true, repeat: true }]) {
      expect(handleHistoryKey(key(init), actions)).toBe(false);
    }
    expect(actions.undo).not.toHaveBeenCalled();
    expect(actions.redo).not.toHaveBeenCalled();
  });

  it("the letter typed decides on layouts whose key positions differ: QWERTZ, AZERTY, Caps Lock, Shift", () => {
    const calls: string[] = [];
    const actions = { undo: () => calls.push("undo"), redo: () => calls.push("redo") };
    const cases: [KeyboardEventInit, string | null][] = [
      [{ key: "z", code: "KeyY", ctrlKey: true }, "undo"],
      [{ key: "y", code: "KeyZ", ctrlKey: true }, "redo"],
      [{ key: "z", code: "KeyW", ctrlKey: true }, "undo"],
      [{ key: "w", code: "KeyZ", ctrlKey: true }, null],
      [{ key: "я", code: "KeyZ", ctrlKey: true }, "undo"],
      [{ key: "н", code: "KeyY", ctrlKey: true }, "redo"],
      [{ key: "ζ", code: "KeyZ", ctrlKey: true }, "undo"],
      [{ key: "Z", code: "KeyZ", ctrlKey: true }, "undo"],
      [{ key: "Z", code: "KeyY", ctrlKey: true, shiftKey: true }, "redo"],
      [{ key: "Z", code: "KeyZ", metaKey: true, shiftKey: true }, "redo"],
      [{ key: "z", code: "KeyY", metaKey: true }, "undo"],
      [{ key: "Y", code: "KeyZ", ctrlKey: true }, "redo"],
    ];
    for (const [init, expected] of cases) {
      const before = calls.length;
      const taken = handleHistoryKey(key(init), actions);
      expect([JSON.stringify(init), taken ? calls[before] : null]).toEqual([JSON.stringify(init), expected]);
    }
  });

  it("an empty text field does not swallow the key, a field with text does", () => {
    const actions = { undo: vi.fn(), redo: vi.fn() };
    const empty = document.createElement("input");
    expect(handleHistoryKey(key({ key: "z", code: "KeyZ", ctrlKey: true }, empty), actions)).toBe(true);
    const filled = document.createElement("input");
    filled.value = "x";
    expect(handleHistoryKey(key({ key: "z", code: "KeyZ", ctrlKey: true }, filled), actions)).toBe(false);
    expect(actions.undo).toHaveBeenCalledTimes(1);
  });

  it("installs on a window and stops when asked", () => {
    const calls: string[] = [];
    const stop = installHistoryKeys(window, { undo: () => calls.push("undo"), redo: () => calls.push("redo") });
    window.dispatchEvent(key({ key: "z", code: "KeyZ", ctrlKey: true }));
    stop();
    window.dispatchEvent(key({ key: "z", code: "KeyZ", ctrlKey: true }));
    expect(calls).toEqual(["undo"]);
  });
});

describe("what the person sees", () => {
  it("the activity list shows who, what, when and which entries were undone", () => {
    resetStore();
    recorded.value = [
      { seq: 2, label: "add note on title", source: "editor", atMs: Date.now() - 2000, files: ["screens/login.json"], undone: true },
      { seq: 1, label: "node set login/title", source: "cli", atMs: Date.now() - 90000, files: ["screens/login.json"], undone: false },
    ];
    const host = document.createElement("div");
    render(h(Activity, { now: Date.now() }), host);
    const rows = [...host.querySelectorAll('[data-testid="activity-row"]')];
    expect(rows.map((row) => row.querySelector(".who")?.textContent)).toEqual(["you", "agent"]);
    expect(rows.map((row) => row.querySelector(".what")?.textContent)).toEqual(["add note on title", "node set login/title"]);
    expect(rows[0].classList.contains("undone")).toBe(true);
    expect(rows[0].textContent).toContain("undone");
    expect(rows[1].classList.contains("undone")).toBe(false);
    expect(rows[1].querySelector(".when")?.textContent).toBe("2m ago");
    render(null, host);
    resetStore();
  });

  it("the status message is announced and carries an age only when it came from an activity row", () => {
    resetStore();
    notify("Undo: change fill", "info");
    const host = document.createElement("div");
    render(h(StatusBar, {}), host);
    const line = host.querySelector('[data-testid="last-activity"]');
    expect(line?.getAttribute("role")).toBe("status");
    expect(line?.textContent).toBe("Undo: change fill");
    status.value = { live: true, message: "you: add note", level: "info", at: Date.now() - 5000 };
    render(h(StatusBar, {}), host);
    expect(host.querySelector('[data-testid="last-activity"]')?.textContent).toMatch(/^you: add note [45]s ago$/);
    status.value = { live: true, message: "boom", level: "error" };
    render(h(StatusBar, {}), host);
    expect(host.querySelector('[data-testid="status-error"]')?.getAttribute("role")).toBe("alert");
    render(null, host);
    resetStore();
  });

  it("the activity list has an accessible name", () => {
    resetStore();
    const host = document.createElement("div");
    render(h(Activity, { now: Date.now() }), host);
    const list = host.querySelector('[data-testid="activity-list"]');
    expect(list?.getAttribute("aria-label")).toBe("Recent activity");
    expect(list?.getAttribute("role")).toBe("list");
    render(null, host);
  });

  it("a refused redo shows the hint as well", async () => {
    const h = rig();
    fill(h, 1);
    h.answers.undo = [undone(1)];
    await h.history.undo();
    h.answers.redo = [new ApiError(409, { code: "REV_CONFLICT", message: 'can\'t redo: screens/login.json changed since "edit 1"', hint: "do it by hand", details: { files: ["screens/login.json"] } })];
    const result = await h.history.redo();
    expect(result).toMatchObject({ ok: false, reason: "refused", hint: "do it by hand" });
    expect(h.notify).toHaveBeenCalledWith('can\'t redo: screens/login.json changed since "edit 1". Do it by hand', "error");
    expect(h.history.redoStack.value.map((item) => item.body.seq)).toEqual([1]);
  });

  it("the status bar shows the label of what was undone, even before the echo adds an activity row", () => {
    resetStore();
    notify("Undo: change fill of title", "info");
    const host = document.createElement("div");
    render(h(StatusBar, {}), host);
    expect(host.querySelector('[data-testid="last-activity"]')?.textContent).toBe("Undo: change fill of title");
    notify("can't undo: screens/login.json changed since \"x\"", "error");
    render(h(StatusBar, {}), host);
    expect(host.querySelector('[data-testid="status-error"]')?.textContent).toContain("can't undo");
    render(null, host);
    resetStore();
  });
});
