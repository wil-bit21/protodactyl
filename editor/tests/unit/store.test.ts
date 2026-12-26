import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  activity,
  activityRows,
  applyChanged,
  applyHash,
  adoptFileRevs,
  applyInvalid,
  currentHash,
  fileRevFor,
  formatHash,
  handleMessage,
  invalidFiles,
  loadHistory,
  loadProject,
  markAuthFailed,
  mergeActivity,
  notify,
  assetChanges,
  AUTH_MESSAGE,
  setLive,
  parseHash,
  project,
  projectRev,
  pulses,
  recorded,
  resetStore,
  selection,
  status,
  view,
  viewDir,
} from "../../src/store";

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

function stubFetch(body: unknown = PROJECT) {
  const fn = vi.fn(async (_url?: unknown) => new Response(JSON.stringify(body), { status: 200 }));
  vi.stubGlobal("fetch", fn);
  return fn;
}

beforeEach(() => {
  resetStore();
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("hash routes", () => {
  it("hash_route_round_trips", () => {
    const hashes = [
      "#/screen/login@error?mode=dark",
      "#/screen/login",
      "#/screen/home@default?mode=dark&device=pixel-8&node=title",
      "#/compare/20260101-login@default-web",
      "#/flows",
      "#/import/20260101-home",
      "#/screen/a%40b@s",
    ];
    for (const hash of hashes) {
      expect(formatHash(parseHash(hash))).toBe(hash);
    }
  });

  it("parses fields", () => {
    expect(parseHash("#/screen/login@error?mode=dark")).toEqual({
      view: "screen",
      screen: "login",
      state: "error",
      mode: "dark",
      device: null,
      node: null,
      dir: null,
    });
    expect(parseHash("#/compare/abc").dir).toBe("abc");
    expect(parseHash("").view).toBe("screen");
    expect(parseHash("#/nonsense/x").view).toBe("screen");
  });

  it("applies to selection and back", () => {
    applyHash("#/screen/login@error?mode=dark&node=submit");
    expect(selection.value).toEqual({
      screen: "login",
      state: "error",
      mode: "dark",
      device: null,
      node: "submit",
    });
    expect(view.value).toBe("screen");
    expect(currentHash()).toBe("#/screen/login@error?mode=dark&node=submit");
    applyHash("#/compare/dir1");
    expect(view.value).toBe("compare");
    expect(viewDir.value).toBe("dir1");
    expect(currentHash()).toBe("#/compare/dir1");
    applyHash("#/flows");
    expect(view.value).toBe("flows");
  });
});

describe("screen ids with at signs", () => {
  it("round trips a@b with state s", () => {
    const route = parseHash(formatHash({ ...parseHash("#/screen"), screen: "a@b", state: "s" }));
    expect(route.screen).toBe("a@b");
    expect(route.state).toBe("s");
    expect(formatHash(route)).toBe("#/screen/a%40b@s");
    applyHash("#/screen/a%40b@s");
    expect(currentHash()).toBe("#/screen/a%40b@s");
  });
});

describe("revisions, hello and auth", () => {
  it("hello replaces the invalid list with the server's current one", async () => {
    stubFetch();
    applyInvalid({ type: "invalid", file: "screens/old.json", message: "stale" });
    await handleMessage({
      type: "hello",
      projectRev: "r2",
      invalid: [{ file: "screens/home.json", message: "bad json" }],
    });
    expect(invalidFiles.value).toEqual({ "screens/home.json": "bad json" });
    expect(status.value.level).toBe("error");
    expect(status.value.message).toContain("screens/home.json");
    await handleMessage({ type: "hello", projectRev: "r2", invalid: [] });
    expect(invalidFiles.value).toEqual({});
    expect(status.value.level).toBeUndefined();
  });

  it("a 403 from the server says to open the new URL and is not a reconnect loop", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify({ ok: false, error: { code: "USAGE", message: "no" } }), { status: 403 })),
    );
    await loadProject();
    expect(status.value.level).toBe("error");
    expect(status.value.message).toContain("open the new URL printed by");
    expect(status.value.message).toContain("protodactyl serve");
    expect(status.value.authFailed).toBe(true);
    applyInvalid({ type: "invalid", file: "screens/home.json", message: "x" });
    expect(status.value.message).toContain("open the new URL printed by");
  });

  it("markAuthFailed produces the same message for a refused WebSocket", () => {
    markAuthFailed();
    expect(status.value.authFailed).toBe(true);
    expect(status.value.live).toBe(false);
    expect(status.value.message).toContain("open the new URL printed by");
  });

  it("keeps per-file revisions and prefers an adopted one until a newer load", async () => {
    stubFetch({ ...PROJECT, fileRevs: { "screens/login.json": "a1", "screens/home.json": "h1" } });
    await loadProject();
    expect(fileRevFor("screens/login.json")).toBe("a1");
    expect(fileRevFor("screens/missing.json")).toBeNull();
    const resolvers: ((value: Response) => void)[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(() => new Promise<Response>((resolve) => resolvers.push(resolve))),
    );
    const inFlight = loadProject();
    adoptFileRevs({ "screens/login.json": "a2" });
    resolvers[0](new Response(JSON.stringify({ ...PROJECT, fileRevs: { "screens/login.json": "a1", "screens/home.json": "h1" } })));
    await vi.waitFor(() => expect(resolvers).toHaveLength(2));
    resolvers[1](new Response(JSON.stringify({ ...PROJECT, fileRevs: { "screens/login.json": "a2", "screens/home.json": "h1" } })));
    await inFlight;
    expect(fileRevFor("screens/login.json")).toBe("a2");
    expect(fileRevFor("screens/home.json")).toBe("h1");
    stubFetch({ ...PROJECT, fileRevs: { "screens/login.json": "a2", "screens/home.json": "h2" } });
    await loadProject();
    expect(fileRevFor("screens/login.json")).toBe("a2");
    expect(fileRevFor("screens/home.json")).toBe("h2");
  });
});

describe("live data", () => {
  it("unique pulse ids and activity ids even in the same millisecond", async () => {
    vi.useFakeTimers();
    stubFetch();
    const message = (id: string) => ({
      type: "changed" as const,
      projectRev: "r",
      files: [{ path: "screens/login.json", rev: "a", kind: "screen" }],
      nodes: [{ screen: "login", ids: [id] }],
      source: "disk" as const,
    });
    await applyChanged(message("a"));
    await applyChanged(message("b"));
    expect(new Set(pulses.value.map((p) => p.id)).size).toBe(2);
    expect(new Set(activity.value.map((a) => a.id)).size).toBe(2);
    vi.advanceTimersByTime(1250);
    expect(pulses.value).toEqual([]);
  });

  it("a slow older project response never overwrites a newer one", async () => {
    const resolvers: ((value: Response) => void)[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(() => new Promise<Response>((resolve) => resolvers.push(resolve))),
    );
    const first = loadProject();
    const second = loadProject();
    resolvers[1](new Response(JSON.stringify({ ...PROJECT, projectRev: "new" })));
    await second;
    resolvers[0](new Response(JSON.stringify({ ...PROJECT, projectRev: "old" })));
    await first;
    expect(projectRev.value).toBe("new");
    expect(project.value?.projectRev).toBe("new");
  });

  it("a load overtaken by a newer one is done only when the newer one has landed, and gives its answer", async () => {
    const resolvers: ((value: Response) => void)[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(() => new Promise<Response>((resolve) => resolvers.push(resolve))),
    );
    const seen: string[] = [];
    const first = loadProject().then((ok) => {
      seen.push(`${ok} ${projectRev.value}`);
    });
    const second = loadProject();
    resolvers[0](new Response(JSON.stringify({ ...PROJECT, projectRev: "old" })));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(seen).toEqual([]);
    resolvers[1](new Response(JSON.stringify({ ...PROJECT, projectRev: "new" })));
    await Promise.all([first, second]);
    expect(seen).toEqual(["true new"]);
  });

  it("an invalid banner survives reloads and clears only when the file changes again", async () => {
    stubFetch();
    await handleMessage({ type: "hello", projectRev: "r2" });
    applyInvalid({ type: "invalid", file: "screens/login.json", message: "bad" });
    applyInvalid({ type: "invalid", file: "screens/home.json", message: "bad" });
    await handleMessage({ type: "hello", projectRev: "r2" });
    expect(status.value.level).toBe("error");
    expect(status.value.message).toContain("screens/");
    const changed = (path: string) => ({
      type: "changed" as const,
      projectRev: "r3",
      files: [{ path, rev: "a", kind: "screen" }],
      nodes: [],
      source: "disk" as const,
    });
    await handleMessage(changed("screens/login.json"));
    expect(Object.keys(invalidFiles.value)).toEqual(["screens/home.json"]);
    expect(status.value.level).toBe("error");
    expect(status.value.message).toContain("screens/home.json");
    await handleMessage(changed("screens/home.json"));
    expect(invalidFiles.value).toEqual({});
    expect(status.value.level).toBe("info");
  });

  it("asset changes are published for the renderer", async () => {
    stubFetch();
    await applyChanged({
      type: "changed",
      projectRev: "r2",
      files: [{ path: "assets/images/a.png", rev: null, kind: "asset" }],
      nodes: [],
      source: "disk",
    });
    expect(assetChanges.value.paths).toEqual(["assets/images/a.png"]);
  });

  it("changed_message_updates_activity_and_pulses", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-17T10:00:00Z"));
    const fetchFn = stubFetch();
    await applyChanged({
      type: "changed",
      projectRev: "r2",
      files: [{ path: "screens/login.json", rev: "a", kind: "screen" }],
      nodes: [{ screen: "login", ids: ["title", "root"], truncated: false }],
      source: "disk",
    });
    expect(fetchFn).toHaveBeenCalledTimes(2);
    expect(project.value?.manifest).toEqual({ name: "Acme" });
    expect(projectRev.value).toBe("r2");
    expect(activity.value).toHaveLength(1);
    expect(activity.value[0]).toMatchObject({
      time: Date.parse("2026-12-17T10:00:00Z"),
      source: "disk",
      files: ["screens/login.json"],
      nodes: [{ screen: "login", ids: ["title", "root"] }],
    });
    expect(pulses.value).toEqual([{ id: expect.any(Number), screen: "login", ids: ["title", "root"], at: Date.now() }]);
    expect(status.value.message).toContain("login/title");
    vi.advanceTimersByTime(2000);
    expect(pulses.value).toEqual([]);
  });

  it("keeps only the last 50 activity entries", async () => {
    stubFetch();
    for (let i = 0; i < 55; i++) {
      await applyChanged({
        type: "changed",
        projectRev: `r${i}`,
        files: [{ path: `screens/s${i}.json`, rev: "a", kind: "screen" }],
        nodes: [],
        source: "editor",
      });
    }
    expect(activity.value).toHaveLength(50);
    expect(activity.value[0].files[0]).toBe("screens/s54.json");
  });

  it("hello refetches the project every time", async () => {
    const fetchFn = stubFetch();
    await handleMessage({ type: "hello", projectRev: "r2" });
    await handleMessage({ type: "hello", projectRev: "r2" });
    await vi.waitFor(() => expect(fetchFn.mock.calls.filter((call) => String(call[0]).startsWith("/api/history"))).toHaveLength(2));
    expect(fetchFn.mock.calls.filter((call) => String(call[0]) === "/api/project")).toHaveLength(2);
    expect(projectRev.value).toBe("r2");
  });

  it("invalid shows an error naming the file and keeps the project", async () => {
    stubFetch();
    await handleMessage({ type: "hello", projectRev: "r2" });
    applyInvalid({ type: "invalid", file: "screens/login.json", message: "bad json" });
    expect(status.value.level).toBe("error");
    expect(status.value.message).toContain("screens/login.json");
    expect(project.value).not.toBeNull();
  });

  it("a failed refetch keeps the last project and reports the error", async () => {
    stubFetch();
    await handleMessage({ type: "hello", projectRev: "r2" });
    vi.stubGlobal("fetch", vi.fn(async () => new Response("{}", { status: 500 })));
    await handleMessage({ type: "hello", projectRev: "r3" });
    expect(project.value).not.toBeNull();
    expect(status.value.level).toBe("error");
  });
});

describe("notify", () => {
  it("shows a message at the given level and keeps the live flag", () => {
    setLive(true);
    notify('couldn\'t apply "move": nope', "error");
    expect(status.value).toEqual({ live: true, message: 'couldn\'t apply "move": nope', level: "error" });
  });

  it("does not replace the sign-in message", () => {
    markAuthFailed();
    notify("something", "error");
    expect(status.value.message).toBe(AUTH_MESSAGE);
  });
});

describe("a load that started before the newest confirmed revision", () => {
  it("never overwrites it: the stale answer is dropped and a fresh load takes its place", async () => {
    const resolvers: ((value: Response) => void)[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(() => new Promise<Response>((resolve) => resolvers.push(resolve))),
    );
    const inFlight = loadProject();
    adoptFileRevs({ "screens/login.json": "a2" });
    const stale = { ...PROJECT, projectRev: "old", files: { "screens/login.json": { name: "old" } }, fileRevs: { "screens/login.json": "a1" } };
    resolvers[0](new Response(JSON.stringify(stale)));
    await vi.waitFor(() => expect(resolvers).toHaveLength(2));
    expect(project.value).toBeNull();
    const fresh = { ...PROJECT, projectRev: "new", files: { "screens/login.json": { name: "new" } }, fileRevs: { "screens/login.json": "a2" } };
    resolvers[1](new Response(JSON.stringify(fresh)));
    expect(await inFlight).toBe(true);
    expect(projectRev.value).toBe("new");
    expect(project.value?.files["screens/login.json"]).toEqual({ name: "new" });
  });

  it("a load that started before an adoption but already holds the adopted revisions is kept", async () => {
    const resolvers: ((value: Response) => void)[] = [];
    const fetchMock = vi.fn(() => new Promise<Response>((resolve) => resolvers.push(resolve)));
    vi.stubGlobal("fetch", fetchMock);
    const inFlight = loadProject();
    adoptFileRevs({ "screens/login.json": "a2" });
    resolvers[0](new Response(JSON.stringify({ ...PROJECT, projectRev: "kept", fileRevs: { "screens/login.json": "a2" } })));
    await inFlight;
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(projectRev.value).toBe("kept");
  });
});

function routed(history: () => unknown, projectBody: unknown = PROJECT) {
  const fn = vi.fn(async (url: string) => {
    if (String(url).startsWith("/api/history")) {
      const body = history();
      if (body === null) return new Response("nope", { status: 500 });
      return new Response(JSON.stringify(body), { status: 200 });
    }
    return new Response(JSON.stringify(projectBody), { status: 200 });
  });
  vi.stubGlobal("fetch", fn);
  return fn;
}

const changedFor = (path: string, source: "disk" | "editor", label?: string, seqs?: number[], kinds?: ("write" | "undo" | "redo")[]) => ({
  type: "changed" as const,
  projectRev: "r",
  files: [{ path, rev: "a", kind: "screen" }],
  nodes: [],
  source,
  label,
  ...(seqs ? { seqs, kinds: kinds ?? seqs.map(() => "write" as const), ...(seqs.length === 1 ? { seq: seqs[0], kind: (kinds ?? ["write"])[0] } : {}) } : {}),
});

const empty = { undo: [], redo: [], undoTotal: 0, redoTotal: 0 };

const rec = (seq: number, label: string, source: "cli" | "editor", atMs: number, undone = false) => ({
  seq,
  label,
  source,
  atMs,
  files: ["screens/login.json"],
  undone,
});

describe("the activity list merged with the recorded history", () => {
  it("lists recorded writes from both sides newest first, with who made them as the history says and whether they were undone", () => {
    const rows = mergeActivity(
      [],
      [
        rec(3, "change fill", "editor", 3000),
        rec(2, "change fill", "editor", 2000, true),
        rec(1, "node set login/title", "cli", 1000),
      ],
    );
    expect(rows.map((row) => [row.who, row.what, row.undone])).toEqual([
      ["you", "change fill", false],
      ["you", "change fill", true],
      ["agent", "node set login/title", false],
    ]);
  });

  it("pairs a message with its entry by seq, however long after the edit the undo came", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-17T10:00:00Z"));
    let body: unknown = empty;
    routed(() => body);
    await loadHistory();
    const edited = Date.now();
    body = { undo: [rec(1, "add note on title", "editor", edited)], redo: [], undoTotal: 1, redoTotal: 0 };
    await applyChanged(changedFor("screens/login.json", "editor", "add note on title", [1]));
    vi.setSystemTime(new Date("2026-12-17T10:00:20Z"));
    body = { undo: [], redo: [rec(1, "add note on title", "editor", Date.now())], undoTotal: 0, redoTotal: 1 };
    await applyChanged(changedFor("screens/login.json", "editor", "undo add note on title", [1], ["undo"]));
    expect(activityRows.value.map((row) => [row.who, row.what, row.undone])).toEqual([["you", "add note on title", true]]);
  });

  it("an undo recorded as a write of its own reads as Undo: with the label and who the history says, and does not guess which entry it undid", async () => {
    routed(() => ({
      undo: [rec(2, "undo add note on title", "editor", Date.now()), rec(1, "add note on title", "editor", Date.now() - 20000)],
      redo: [],
      undoTotal: 2,
      redoTotal: 0,
    }));
    await loadHistory();
    expect(activityRows.value.map((row) => [row.who, row.what, row.undone])).toEqual([
      ["you", "Undo: add note on title", false],
      ["you", "add note on title", false],
    ]);
  });

  it("a redo recorded as a write of its own reads as Redo: and pairs by its own seq", async () => {
    routed(() => ({
      undo: [
        rec(3, "redo add note on title", "editor", Date.now()),
        rec(2, "undo add note on title", "editor", Date.now() - 1000),
        rec(1, "add note on title", "editor", Date.now() - 2000),
      ],
      redo: [],
      undoTotal: 3,
      redoTotal: 0,
    }));
    await loadHistory();
    expect(activityRows.value.map((row) => [row.what, row.undone])).toEqual([
      ["Redo: add note on title", false],
      ["Undo: add note on title", false],
      ["add note on title", false],
    ]);
  });

  it("a shared-history undo message marks the existing row undone before the history catches up, and a redo message restores it", async () => {
    let body: unknown = { undo: [rec(1, "add note on title", "editor", Date.now())], redo: [], undoTotal: 1, redoTotal: 0 };
    routed(() => body);
    await loadHistory();
    expect(activityRows.value.map((row) => row.undone)).toEqual([false]);
    body = null;
    await applyChanged(changedFor("screens/login.json", "editor", "undo add note on title", [1], ["undo"]));
    expect(activityRows.value.map((row) => [row.what, row.undone])).toEqual([["add note on title", true]]);
    await applyChanged(changedFor("screens/login.json", "editor", "redo add note on title", [1], ["redo"]));
    expect(activityRows.value.map((row) => [row.what, row.undone])).toEqual([["add note on title", false]]);
  });

  it("the newest message about a seq decides until the history is read again", async () => {
    const entries = [rec(1, "add note on title", "editor", 1000)];
    const message = (id: number, kind: "write" | "undo" | "redo") => ({
      id,
      time: 2000 + id,
      source: "editor" as const,
      files: ["screens/login.json"],
      nodes: [],
      label: "undo add note on title",
      seqs: [1],
      kinds: [kind],
    });
    expect(mergeActivity([message(1, "undo")], entries).map((row) => [row.what, row.undone])).toEqual([["add note on title", true]]);
    expect(mergeActivity([message(2, "redo"), message(1, "undo")], entries).map((row) => row.undone)).toEqual([false]);
    expect(mergeActivity([message(1, "undo")], entries, 5).map((row) => row.undone)).toEqual([false]);
  });

  it("shows a hand edit close to a CLI write as its own row", async () => {
    const now = Date.now();
    routed(() => ({ undo: [rec(1, "node set login/title", "cli", now - 100)], redo: [], undoTotal: 1, redoTotal: 0 }));
    await loadHistory();
    await applyChanged(changedFor("screens/login.json", "disk", undefined, [1]));
    await applyChanged(changedFor("screens/login.json", "disk"));
    expect(activityRows.value.map((row) => row.who).sort()).toEqual(["agent", "disk"]);
  });

  it("shows the history at load, before any message arrives", async () => {
    routed(() => ({
      undo: [rec(1, "node set login/title", "cli", 1000)],
      redo: [rec(2, "undone one", "editor", 2000)],
      undoTotal: 1,
      redoTotal: 1,
    }));
    await loadHistory();
    expect(recorded.value.map((entry) => [entry.seq, entry.undone])).toEqual([
      [1, false],
      [2, true],
    ]);
    expect(activityRows.value.map((row) => row.what)).toEqual(["undone one", "node set login/title"]);
  });

  it("a message whose seq the history does not hold yet shows until it does, then merges", async () => {
    let body: unknown = empty;
    routed(() => body);
    await applyChanged(changedFor("screens/login.json", "disk", undefined, [7]));
    expect(activityRows.value.map((row) => row.who)).toEqual(["disk"]);
    body = { undo: [rec(7, "node set login/title", "cli", Date.now())], redo: [], undoTotal: 1, redoTotal: 0 };
    await loadHistory();
    expect(activityRows.value.map((row) => [row.who, row.what])).toEqual([["agent", "node set login/title"]]);
  });

  it("a merged message lists every write in it once", async () => {
    const now = Date.now();
    routed(() => ({
      undo: [rec(2, "b", "cli", now), rec(1, "a", "cli", now - 10)],
      redo: [],
      undoTotal: 2,
      redoTotal: 0,
    }));
    await applyChanged(changedFor("screens/login.json", "disk", undefined, [1, 2]));
    expect(activityRows.value.map((row) => row.what)).toEqual(["b", "a"]);
  });

  it("a failed history request leaves the message row, and the next good one takes its place", async () => {
    let body: unknown = empty;
    routed(() => body);
    await loadHistory();
    body = null;
    await applyChanged(changedFor("screens/login.json", "disk", undefined, [1]));
    expect(activityRows.value.map((row) => row.who)).toEqual(["disk"]);
    body = { undo: [rec(1, "node set login/title", "cli", Date.now())], redo: [], undoTotal: 1, redoTotal: 0 };
    await loadHistory();
    expect(activityRows.value.map((row) => [row.who, row.what])).toEqual([["agent", "node set login/title"]]);
  });

  it("ignores an answer that is not a history", async () => {
    stubFetch({ nothing: true });
    expect(await loadHistory()).toBe(false);
    expect(recorded.value).toEqual([]);
  });

  it("names an editor message by its label", async () => {
    routed(() => empty);
    await applyChanged(changedFor("screens/login.json", "editor", "add note on title"));
    expect(status.value.message).toBe("you: add note on title");
    expect(status.value.at).toBeGreaterThan(0);
    await applyChanged(changedFor("screens/login.json", "editor", "redo add note on title"));
    expect(status.value.message).toBe("Redo: add note on title");
    expect(activityRows.value.map((row) => row.what)).toContain("Redo: add note on title");
  });

  it("a message from the activity list carries its age, a plain notice does not", async () => {
    routed(() => empty);
    notify("Undo: x", "info");
    expect(status.value.at).toBeUndefined();
    await applyChanged(changedFor("screens/login.json", "disk"));
    expect(status.value.at).toBeGreaterThan(0);
    notify("Undo: y", "info");
    expect(status.value.at).toBeUndefined();
  });

  it("the row is added before the history answers, and a burst of messages makes at most two requests", async () => {
    const releases: (() => void)[] = [];
    const fn = vi.fn(async (url: string) => {
      if (String(url).startsWith("/api/history")) {
        await new Promise<void>((resolve) => releases.push(resolve));
        return new Response(JSON.stringify(empty), { status: 200 });
      }
      return new Response(JSON.stringify(PROJECT), { status: 200 });
    });
    vi.stubGlobal("fetch", fn);
    const first = applyChanged(changedFor("screens/login.json", "disk"));
    await vi.waitFor(() => expect(releases).toHaveLength(1));
    expect(activity.value).toHaveLength(1);
    expect(status.value.message).toContain("agent edited");
    const burst = [1, 2, 3, 4, 5].map(() => applyChanged(changedFor("screens/login.json", "disk")));
    await vi.waitFor(() => expect(activity.value).toHaveLength(6));
    releases[0]();
    await vi.waitFor(() => expect(releases).toHaveLength(2));
    releases[1]();
    await Promise.all([first, ...burst]);
    expect(fn.mock.calls.filter((call) => String(call[0]).startsWith("/api/history"))).toHaveLength(2);
  });
});
