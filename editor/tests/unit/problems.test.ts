import { h, render } from "preact";
import { act } from "preact/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Problems } from "../../src/shell/ProblemsList";
import {
  countsOf,
  goTo,
  locate,
  parseProblems,
  problemsOpen,
  problemsState,
  refreshProblems,
  resetProblems,
  startProblems,
  summaryOf,
  type Problem,
} from "../../src/shell/problems";
import { loadProject, project, projectRev, resetStore, selection, view, viewDir } from "../../src/store";

const problem = (extra: Partial<Problem> = {}): Problem => ({
  severity: "error",
  code: "UNKNOWN_TOKEN",
  file: "screens/login.json",
  at: "title.fill",
  message: 'token "{color.nope}" does not exist',
  hint: null,
  ...extra,
});

const body = (items: unknown[], rev = "r1") => ({ diagnostics: items, projectRev: rev });

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((done, fail) => {
    resolve = done;
    reject = fail;
  });
  return { promise, resolve, reject };
}

const tick = async () => {
  for (let index = 0; index < 20; index += 1) await Promise.resolve();
};

beforeEach(() => {
  resetStore();
  resetProblems();
});

afterEach(() => {
  resetProblems();
});

describe("the problems model", () => {
  it("counts by severity and words the total", () => {
    const items = [problem(), problem({ severity: "warning" }), problem({ severity: "warning" })];
    expect(countsOf(items)).toEqual({ errors: 1, warnings: 2 });
    expect(summaryOf({ status: "ready", items, message: null })).toBe("1 error, 2 warnings");
    expect(summaryOf({ status: "ready", items: [], message: null })).toBe("no problems");
    expect(summaryOf({ status: "ready", items: [problem()], message: null })).toBe("1 error");
    expect(summaryOf({ status: "failed", items: [], message: "x" })).toBe("problems unknown");
    expect(summaryOf({ status: "idle", items: [], message: null })).toBe("checking");
  });

  it("reads what the server sends and drops what is not a diagnostic", () => {
    const parsed = parseProblems(
      body([
        { severity: "error", code: "A", file: "tokens.json", at: null, message: "m", hint: "h" },
        { severity: "warning", code: "B", file: "screens/x.json", at: "n.fill", message: "w" },
        { severity: "other", code: "C", file: "f", message: "x" },
        "junk",
        null,
      ]),
    );
    expect(parsed).toEqual([
      { severity: "error", code: "A", file: "tokens.json", at: null, message: "m", hint: "h" },
      { severity: "warning", code: "B", file: "screens/x.json", at: "n.fill", message: "w", hint: null },
    ]);
    expect(parseProblems({ data: body([{ severity: "error", code: "A", file: "f", message: "m" }]) })).toHaveLength(1);
    expect(parseProblems("nope")).toBeNull();
    expect(parseProblems({})).toBeNull();
  });

  it("waits for the project that is loading, checks once, and still checks when the load fails", async () => {
    for (const status of [200, 500]) {
      resetStore();
      const reply = deferred<Response>();
      vi.stubGlobal("fetch", vi.fn(() => reply.promise));
      const loading = loadProject();
      const fetcher = vi.fn(async (_signal?: AbortSignal) => body([]));
      const stop = startProblems(fetcher);
      await tick();
      expect(fetcher).toHaveBeenCalledTimes(0);
      const loaded = { projectRev: "r1", manifest: {}, screens: {}, components: {}, tokens: {}, flows: {}, files: {}, fileRevs: {} };
      reply.resolve(new Response(JSON.stringify(status === 200 ? loaded : { message: "broken" }), { status, headers: { "content-type": "application/json" } }));
      expect(await loading).toBe(status === 200);
      await tick();
      expect(fetcher).toHaveBeenCalledTimes(1);
      expect(fetcher.mock.calls[0][0]!.aborted).toBe(false);
      stop();
      vi.unstubAllGlobals();
    }
  });

  it("refreshes when the project revision changes and not when it does not", async () => {
    const fetcher = vi.fn(async () => body([problem()]));
    const stop = startProblems(fetcher);
    await tick();
    expect(fetcher).toHaveBeenCalledTimes(1);
    projectRev.value = "a";
    await tick();
    expect(fetcher).toHaveBeenCalledTimes(2);
    projectRev.value = "a";
    await tick();
    expect(fetcher).toHaveBeenCalledTimes(2);
    projectRev.value = "b";
    await tick();
    expect(fetcher).toHaveBeenCalledTimes(3);
    expect(problemsState.value.items).toHaveLength(1);
    stop();
    projectRev.value = "c";
    await tick();
    expect(fetcher).toHaveBeenCalledTimes(3);
  });

  it("keeps the answer to the latest request when an older one finishes later", async () => {
    const first = deferred<unknown>();
    const second = deferred<unknown>();
    const fetcher = vi.fn().mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    const one = refreshProblems(fetcher);
    const two = refreshProblems(fetcher);
    second.resolve(body([problem({ message: "new" })]));
    await two;
    first.resolve(body([problem({ message: "old" }), problem({ message: "older" })]));
    await one;
    expect(problemsState.value.items.map((entry) => entry.message)).toEqual(["new"]);
  });

  it("aborts the request it supersedes", async () => {
    const signals: AbortSignal[] = [];
    const fetcher = vi.fn((signal?: AbortSignal) => {
      signals.push(signal!);
      return new Promise<unknown>(() => {});
    });
    void refreshProblems(fetcher);
    void refreshProblems(fetcher);
    expect(signals[0].aborted).toBe(true);
    expect(signals[1].aborted).toBe(false);
  });

  it("shows a short message and no stale list when the request fails", async () => {
    await refreshProblems(async () => body([problem(), problem()]));
    expect(problemsState.value.items).toHaveLength(2);
    await refreshProblems(async () => {
      throw new Error("socket hang up");
    });
    expect(problemsState.value.status).toBe("failed");
    expect(problemsState.value.items).toEqual([]);
    expect(problemsState.value.message).toBe("couldn't check the project");
    await refreshProblems(async () => "not a body");
    expect(problemsState.value.status).toBe("failed");
    await refreshProblems(async () => body([]));
    expect(problemsState.value).toMatchObject({ status: "ready", items: [], message: null });
  });

  it("does not show an aborted request as a failure", async () => {
    await refreshProblems(async () => body([problem()]));
    await refreshProblems(async () => {
      throw new DOMException("aborted", "AbortError");
    });
    expect(problemsState.value.status).toBe("ready");
    expect(problemsState.value.items).toHaveLength(1);
  });
});

describe("choosing a problem", () => {
  const login = { id: "login", root: { id: "root", children: [{ id: "title" }, { id: "form", children: [{ id: "email" }] }] } };

  beforeEach(() => {
    project.value = {
      projectRev: "r",
      manifest: {},
      tokens: {},
      screens: { login: {} },
      components: { chip: {} },
      flows: null,
      files: { "screens/login.json": login },
      reports: [],
      imports: [],
      skipped: { reports: 0, imports: 0 },
    } as never;
  });

  it("finds the screen and node of a node diagnostic", () => {
    expect(locate(problem())).toEqual({ kind: "screen", screen: "login", node: "title" });
    expect(locate(problem({ at: "login/email" }))).toEqual({ kind: "screen", screen: "login", node: "email" });
    expect(locate(problem({ at: "email.layout.gap" }))).toEqual({ kind: "screen", screen: "login", node: "email" });
  });

  it("falls back to the screen when the node is not there", () => {
    expect(locate(problem({ at: "gone.fill" }))).toEqual({ kind: "screen", screen: "login", node: null });
    expect(locate(problem({ at: null }))).toEqual({ kind: "screen", screen: "login", node: null });
  });

  it("finds a component, the tokens, the flows and nothing for the rest", () => {
    expect(locate(problem({ file: "components/chip.json", at: "label.text" }))).toEqual({ kind: "component", id: "chip" });
    expect(locate(problem({ file: "tokens.json", at: "color.primary" }))).toEqual({ kind: "tokens", path: "color.primary" });
    expect(locate(problem({ file: "flows.json", at: null }))).toEqual({ kind: "flows" });
    expect(locate(problem({ file: "protodactyl.json", at: null }))).toBeNull();
    expect(locate(problem({ file: "screens/gone.json" }))).toBeNull();
  });

  it("goes to the screen and selects the node", () => {
    view.value = "flows";
    problemsOpen.value = true;
    expect(goTo(problem())).toBe(true);
    expect(view.value).toBe("screen");
    expect(selection.value.screen).toBe("login");
    expect(selection.value.node).toBe("title");
    expect(problemsOpen.value).toBe(false);
  });

  it("opens a component and the token table", () => {
    goTo(problem({ file: "components/chip.json" }));
    expect(view.value).toBe("component");
    expect(viewDir.value).toBe("chip");
    goTo(problem({ file: "tokens.json", at: "color.primary" }));
    expect(view.value).toBe("tokens");
    expect(viewDir.value).toBe("color.primary");
  });

  it("does nothing for a problem that has no place", () => {
    view.value = "screen";
    expect(goTo(problem({ file: "protodactyl.json", at: null }))).toBe(false);
    expect(view.value).toBe("screen");
  });
});

describe("the problems list", () => {
  it("closes on Escape from anywhere and returns focus to its button", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    problemsOpen.value = true;
    await act(async () => {
      render(h("div", null, h("button", { "data-testid": "problems-toggle" }, "1 error"), h(Problems, null)), host);
    });
    const other = document.createElement("input");
    document.body.appendChild(other);
    other.focus();
    await act(async () => {
      other.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    expect(problemsOpen.value).toBe(false);
    expect(document.activeElement).toBe(host.querySelector("button"));
    await act(async () => {
      render(null, host);
    });
    problemsOpen.value = true;
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(problemsOpen.value).toBe(true);
    problemsOpen.value = false;
    other.remove();
    host.remove();
  });
});
