import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { applyChanged, applyInvalid, dismissError, loadProject, notify,resetStore, status, statusHold, type ChangedMessage } from "../../src/store";

const PROJECT = {
  projectRev: "r2",
  manifest: { name: "Acme" },
  tokens: {},
  screens: { login: {} },
  components: {},
  flows: null,
  files: {},
  reports: [],
  imports: [],
  skipped: { reports: 0, imports: 0 },
};

function changed(path = "screens/login.json"): ChangedMessage {
  return {
    type: "changed",
    projectRev: "r2",
    files: [{ path, rev: "x", kind: "screen" }],
    nodes: [{ screen: "login", ids: ["title"] }],
    source: "disk",
  };
}

beforeEach(() => {
  resetStore();
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => new Response(JSON.stringify(PROJECT), { status: 200 })),
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
  resetStore();
});

describe("what the person just did", () => {
  const mixed = (): ChangedMessage => ({ ...changed(), source: "editor" });

  it("is not replaced by a change event that joined it with an agent's write and so has no label", async () => {
    notify("Redo: change text of title", "info");
    await applyChanged(mixed());
    expect(status.value.message).toBe("Redo: change text of title");
  });

  it("gives way to a labelled change, to an agent's change, and to the next unlabelled one after those", async () => {
    notify("Redo: change text of title", "info");
    await applyChanged({ ...mixed(), label: "redo change text of title" });
    expect(status.value.message).toBe("Redo: change text of title");
    await applyChanged(changed());
    expect(status.value.message).toBe("agent edited login/title");
    await applyChanged(mixed());
    expect(status.value.message).toBe("you edited login/title");
  });
});

describe("an error in the status line", () => {
  it("is still there after an agent's write arrives, and the activity line shows beside it", async () => {
    notify('couldn\'t apply "set text": node not found', "error");
    await applyChanged(changed());
    expect(status.value.level).toBe("error");
    expect(status.value.message).toContain("node not found");
    expect(statusHold.value.later?.message).toBe("agent edited login/title");
  });

  it("stays until it is dismissed, then the latest activity line takes its place", async () => {
    notify("boom", "error");
    await applyChanged(changed());
    dismissError();
    expect(status.value.level).toBe("info");
    expect(status.value.message).toBe("agent edited login/title");
    expect(statusHold.value.later).toBeUndefined();
  });

  it("dismissed with nothing after it leaves an empty line", () => {
    notify("boom", "error");
    dismissError();
    expect(status.value.message).toBeUndefined();
    expect(status.value.level).toBeUndefined();
  });

  it("does not go away with time", () => {
    vi.useFakeTimers();
    notify("boom", "error");
    vi.advanceTimersByTime(3600000);
    expect(status.value.message).toBe("boom");
    expect(statusHold.value.held).toBe(true);
  });

  it("is replaced by a newer refusal, which is held in its place", () => {
    notify("first", "error");
    notify("second", "error");
    expect(status.value.message).toBe("second");
    expect(statusHold.value).toEqual({ held: true });
  });

  it("survives a file turning invalid, which shows beside it and takes the line once the refusal is dismissed", () => {
    notify("boom", "error");
    applyInvalid({ type: "invalid", file: "screens/home.json", message: "expected a comma" });
    expect(status.value.message).toBe("boom");
    expect(statusHold.value.later?.message).toBe("screens/home.json is invalid: expected a comma");
    dismissError();
    expect(status.value).toMatchObject({ level: "error", message: "screens/home.json is invalid: expected a comma" });
  });

  it("does not bring back an invalid file that was repaired while the refusal was held", async () => {
    notify("boom", "error");
    applyInvalid({ type: "invalid", file: "screens/home.json", message: "expected a comma" });
    await applyChanged(changed("screens/home.json"));
    dismissError();
    expect(status.value.message).toBe("agent edited login/title");
    expect(status.value.level).toBe("info");
  });

  it("survives a project load that fails and then works", async () => {
    notify("boom", "error");
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        throw new Error("offline");
      }),
    );
    await loadProject();
    expect(status.value.message).toBe("boom");
    expect(statusHold.value.later?.message).toContain("cannot load project");
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify(PROJECT), { status: 200 })),
    );
    await loadProject();
    expect(status.value.message).toBe("boom");
    dismissError();
    expect(status.value.message).toBeUndefined();
  });

  it("does not hold a warning or an info line", () => {
    notify("heads up", "warn");
    notify("done", "info");
    expect(status.value.message).toBe("done");
    expect(statusHold.value.later).toBeUndefined();
  });
});

describe("resetStore", () => {
  it("lets go of a held error so the next message is not kept behind it", () => {
    notify("boom", "error");
    expect(statusHold.value.held).toBe(true);
    resetStore();
    expect(statusHold.value.held).toBe(false);
    notify("fine", "info");
    expect(status.value.message).toBe("fine");
    expect(statusHold.value.later).toBeUndefined();
  });
});
