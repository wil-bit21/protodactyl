import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, getApiJson } from "../../src/api";
import {
  actionAvailable,
  editable,
  type EditRoute,
  type EditTarget,
  isPlainTarget,
  labelFor,
  nodeActionOps,
  nodeFor,
  NOT_AVAILABLE_HERE,
  planEdit,
  planNodeAction,
  planOf,
  previewBatch,
  registerEditRoute,
  routeFor,
} from "../../src/edit-target";
import type { PlanOutcome, View } from "../../src/ops";
import { applyHash, currentHash, formatHash, openComponent, openTokens, parseHash, resetStore, selection, view, viewDir } from "../../src/store";

const PLAIN: EditTarget = { screen: "login", node: "title", state: null };
const STATE: EditTarget = { screen: "login", node: "title", state: "loading" };
const COMPONENT: EditTarget = { screen: "login", node: "title", state: null, component: "button" };

function fakeView(): View {
  return {
    file: () => null,
    node: (screen, id) => (screen === "login" && id === "title" ? { id: "title", from: "screen" } : null),
  };
}

function fakeRoute(extra: Partial<EditRoute> = {}): EditRoute {
  return {
    claims: (target) => Boolean(target.component),
    node: (_view, target) => ({ id: target.node, from: "route" }),
    plan: (_view, target, changes, label) => ({ batch: [{ op: "component.set", id: target.component, n: changes.length }], label }),
    ...extra,
  };
}

const unregister: (() => void)[] = [];

function register(route: EditRoute) {
  const off = registerEditRoute(route);
  unregister.push(off);
  return off;
}

afterEach(() => {
  while (unregister.length) unregister.pop()?.();
  resetStore();
  vi.unstubAllGlobals();
});

describe("edit routes", () => {
  it("treats a target without state or component as plain", () => {
    expect(isPlainTarget(PLAIN)).toBe(true);
    expect(isPlainTarget({ ...PLAIN, component: null })).toBe(true);
    expect(isPlainTarget(STATE)).toBe(false);
    expect(isPlainTarget(COMPONENT)).toBe(false);
  });

  it("changes nothing with no route registered", () => {
    expect(routeFor(PLAIN)).toBeNull();
    expect(routeFor(STATE)).toBeNull();
    expect(routeFor(COMPONENT)).toBeNull();
    expect(editable(PLAIN)).toBe(true);
    expect(editable(STATE)).toBe(false);
    expect(editable(COMPONENT)).toBe(false);
    expect(nodeFor(fakeView(), STATE)).toEqual({ id: "title", from: "screen" });
    expect(nodeFor(fakeView(), COMPONENT)).toEqual({ id: "title", from: "screen" });
    expect(planEdit(COMPONENT, [{ kind: "set", field: "text", value: "x" }]).batch).toEqual([]);
    expect(previewBatch(fakeView(), COMPONENT, [{ kind: "set", field: "text", value: "x" }])).toEqual([]);
  });

  it("builds the plain label as planEdit does", () => {
    const set = [{ kind: "set", field: "size.w", value: 3 }] as const;
    expect(labelFor(PLAIN, [...set])).toBe("change width of title");
    expect(labelFor(PLAIN, [...set])).toBe(planEdit(PLAIN, [...set]).label);
    expect(labelFor(PLAIN, [{ kind: "unset", field: "fill" }])).toBe("reset fill of title");
    expect(labelFor(PLAIN, [{ kind: "unset", field: "fill", verb: "remove" }])).toBe("remove fill of title");
    expect(labelFor(PLAIN, [])).toBe("change node of title");
    expect(labelFor(PLAIN, [...set], "named")).toBe("named");
  });

  it("claims, finds the node and plans through a registered route", () => {
    register(fakeRoute());
    expect(routeFor(COMPONENT)).not.toBeNull();
    expect(routeFor(PLAIN)).toBeNull();
    expect(routeFor(STATE)).toBeNull();
    expect(editable(COMPONENT)).toBe(true);
    expect(editable(STATE)).toBe(false);
    expect(editable(PLAIN)).toBe(true);
    expect(nodeFor(fakeView(), COMPONENT)).toEqual({ id: "title", from: "route" });
    expect(nodeFor(fakeView(), PLAIN)).toEqual({ id: "title", from: "screen" });
  });

  it("routes planOf and labels it as labelFor", () => {
    register(fakeRoute());
    const changes = [{ kind: "set", field: "size.w", value: 3 }] as const;
    const outcome = planOf(COMPONENT, [...changes])(fakeView());
    expect(outcome).toEqual({ batch: [{ op: "component.set", id: "button", n: 1 }], label: labelFor(COMPONENT, [...changes]) });
    const named = planOf(COMPONENT, [...changes], "my label")(fakeView());
    expect(named).toEqual({ batch: [{ op: "component.set", id: "button", n: 1 }], label: "my label" });
  });

  it("resolves planned changes against the routed node", () => {
    const seen: unknown[] = [];
    register(fakeRoute());
    const outcome = planOf(COMPONENT, (node) => {
      seen.push(node);
      return [{ kind: "set", field: "text", value: "a" }];
    })(fakeView());
    expect(seen).toEqual([{ id: "title", from: "route" }]);
    expect("batch" in outcome && outcome.batch.length).toBe(1);
  });

  it("refuses planOf when the routed node is gone", () => {
    register(fakeRoute({ node: () => null }));
    const outcome = planOf(COMPONENT, [{ kind: "set", field: "text", value: "a" }])(fakeView());
    expect("refused" in outcome).toBe(true);
  });

  it("keeps planOf on plain targets unrouted", () => {
    register(fakeRoute());
    const outcome = planOf(PLAIN, [{ kind: "set", field: "size.w", value: 3 }])(fakeView());
    expect(outcome).toEqual({
      batch: [{ op: "node.set", screen: "login", id: "title", set: { "size.w": 3 } }],
      label: "change width of title",
    });
  });

  it("routes previewBatch and returns an empty batch for a refusal", () => {
    register(fakeRoute());
    const changes = [{ kind: "set", field: "size.w", value: 3 } as const];
    expect(previewBatch(fakeView(), COMPONENT, changes)).toEqual([{ op: "component.set", id: "button", n: 1 }]);
    expect(previewBatch(fakeView(), PLAIN, changes)).toEqual([{ op: "node.set", screen: "login", id: "title", set: { "size.w": 3 } }]);
    const refusing = registerEditRoute(fakeRoute({ claims: (target) => target.state === "loading", plan: () => ({ refused: "no" }) as PlanOutcome }));
    unregister.push(refusing);
    expect(previewBatch(fakeView(), STATE, changes)).toEqual([]);
  });

  it("uses the first route that claims a target", () => {
    register(fakeRoute({ plan: (_v, _t, _c, label) => ({ batch: [{ op: "first" }], label }) }));
    register(fakeRoute({ plan: (_v, _t, _c, label) => ({ batch: [{ op: "second" }], label }) }));
    expect(previewBatch(fakeView(), COMPONENT, [])).toEqual([{ op: "first" }]);
  });

  it("restores plain behaviour when a route is unregistered", () => {
    const off = register(fakeRoute());
    expect(editable(COMPONENT)).toBe(true);
    off();
    expect(routeFor(COMPONENT)).toBeNull();
    expect(editable(COMPONENT)).toBe(false);
    expect(nodeFor(fakeView(), COMPONENT)).toEqual({ id: "title", from: "screen" });
    off();
    expect(editable(COMPONENT)).toBe(false);
  });
});

describe("node actions", () => {
  const add = { kind: "add", parent: "root", node: { id: "n1", type: "rect" } } as const;

  it("builds the plain operations for all four kinds", () => {
    expect(nodeActionOps("login", add)).toEqual([{ op: "node.add", screen: "login", parent: "root", node: { id: "n1", type: "rect" } }]);
    expect(nodeActionOps("login", { ...add, index: 2 })).toEqual([
      { op: "node.add", screen: "login", parent: "root", node: { id: "n1", type: "rect" }, index: 2 },
    ]);
    expect(nodeActionOps("login", { kind: "remove", id: "n1" })).toEqual([{ op: "node.rm", screen: "login", id: "n1" }]);
    expect(nodeActionOps("login", { kind: "remove", id: "n1", cascade: false })).toEqual([{ op: "node.rm", screen: "login", id: "n1" }]);
    expect(nodeActionOps("login", { kind: "remove", id: "n1", cascade: true })).toEqual([
      { op: "node.rm", screen: "login", id: "n1", cascade: true },
    ]);
    expect(nodeActionOps("login", { kind: "move", id: "n1", parent: "box" })).toEqual([
      { op: "node.mv", screen: "login", id: "n1", parent: "box" },
    ]);
    expect(nodeActionOps("login", { kind: "move", id: "n1", parent: "box", index: 0 })).toEqual([
      { op: "node.mv", screen: "login", id: "n1", parent: "box", index: 0 },
    ]);
    expect(nodeActionOps("login", { kind: "dup", id: "n1", newId: "n2" })).toEqual([
      { op: "node.dup", screen: "login", id: "n1", newId: "n2" },
    ]);
  });

  it("plans a plain target with the default operations", () => {
    const outcome = planNodeAction(PLAIN, () => ({ kind: "remove", id: "n1" }), "delete n1")(fakeView());
    expect(outcome).toEqual({ batch: [{ op: "node.rm", screen: "login", id: "n1" }], label: "delete n1" });
  });

  it("passes a refusal from build through", () => {
    const outcome = planNodeAction(PLAIN, () => ({ refused: "gone" }), "delete n1")(fakeView());
    expect(outcome).toEqual({ refused: "gone", label: "delete n1" });
  });

  it("hands the view to build", () => {
    const given = fakeView();
    let got: View | null = null;
    planNodeAction(PLAIN, (v) => {
      got = v;
      return add;
    }, "add")(given);
    expect(got).toBe(given);
  });

  it("refuses a state or component target that has no route", () => {
    expect(planNodeAction(STATE, () => add, "add")(fakeView())).toEqual({ refused: NOT_AVAILABLE_HERE, label: "add" });
    expect(planNodeAction(COMPONENT, () => add, "add")(fakeView())).toEqual({ refused: NOT_AVAILABLE_HERE, label: "add" });
    expect(NOT_AVAILABLE_HERE).toBe("This change is not available here. Select the base screen to make it.");
  });

  it("refuses when the route has no action handler", () => {
    register(fakeRoute());
    expect(planNodeAction(COMPONENT, () => add, "add")(fakeView())).toEqual({ refused: NOT_AVAILABLE_HERE, label: "add" });
  });

  it("calls the route action handler", () => {
    const action = vi.fn((_v: View, _t: EditTarget, a: unknown, label: string): PlanOutcome => ({ batch: [{ op: "state.override", a }], label }));
    register(fakeRoute({ actions: ["add", "remove"], action: action as EditRoute["action"] }));
    const outcome = planNodeAction(COMPONENT, () => add, "add it")(fakeView());
    expect(outcome).toEqual({ batch: [{ op: "state.override", a: add }], label: "add it" });
    expect(action).toHaveBeenCalledTimes(1);
  });

  it("reports availability", () => {
    for (const kind of ["add", "remove", "move", "dup"] as const) {
      expect(actionAvailable(PLAIN, kind)).toBe(true);
      expect(actionAvailable(STATE, kind)).toBe(false);
      expect(actionAvailable(COMPONENT, kind)).toBe(false);
    }
    register(fakeRoute({ actions: ["add", "remove"] }));
    expect(actionAvailable(COMPONENT, "add")).toBe(true);
    expect(actionAvailable(COMPONENT, "remove")).toBe(true);
    expect(actionAvailable(COMPONENT, "move")).toBe(false);
    expect(actionAvailable(COMPONENT, "dup")).toBe(false);
    expect(actionAvailable(STATE, "add")).toBe(false);
    register(fakeRoute({ claims: (target) => target.state === "loading" }));
    expect(actionAvailable(STATE, "add")).toBe(false);
  });
});

describe("navigation", () => {
  it("round trips the component and tokens hashes", () => {
    expect(parseHash("#/component/button")).toMatchObject({ view: "component", dir: "button" });
    expect(formatHash(parseHash("#/component/button"))).toBe("#/component/button");
    expect(parseHash("#/tokens/color.primary")).toMatchObject({ view: "tokens", dir: "color.primary" });
    expect(formatHash(parseHash("#/tokens/color.primary"))).toBe("#/tokens/color.primary");
    expect(parseHash("#/tokens")).toMatchObject({ view: "tokens", dir: null });
    expect(formatHash(parseHash("#/tokens"))).toBe("#/tokens");
  });

  it("opens a component and tokens without touching the selection", () => {
    applyHash("#/screen/login?node=title");
    const before = { ...selection.value };
    openComponent("button");
    expect(view.value).toBe("component");
    expect(viewDir.value).toBe("button");
    expect(selection.value).toEqual(before);
    expect(currentHash()).toBe("#/component/button?node=title");
    openTokens("color.primary");
    expect(view.value).toBe("tokens");
    expect(viewDir.value).toBe("color.primary");
    openTokens();
    expect(view.value).toBe("tokens");
    expect(viewDir.value).toBeNull();
    expect(selection.value).toEqual(before);
  });
});

describe("getApiJson", () => {
  it("returns the parsed body as it is", async () => {
    const fn = vi.fn(async (_url?: unknown, _init?: unknown) => new Response(JSON.stringify({ items: [1, 2], error: null }), { status: 200 }));
    vi.stubGlobal("fetch", fn);
    const controller = new AbortController();
    const body = await getApiJson<{ items: number[] }>("/api/snippets", controller.signal);
    expect(body).toEqual({ items: [1, 2], error: null });
    expect(fn).toHaveBeenCalledWith("/api/snippets", { credentials: "same-origin", signal: controller.signal });
  });

  it("throws an ApiError carrying the status and body on failure", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => new Response(JSON.stringify({ error: { code: "NOT_FOUND", message: "no such thing" } }), { status: 404 })),
    );
    const failure = await getApiJson("/api/devices").then(
      () => null,
      (error: unknown) => error,
    );
    expect(failure).toBeInstanceOf(ApiError);
    expect((failure as ApiError).status).toBe(404);
    expect((failure as ApiError).body?.code).toBe("NOT_FOUND");
  });
});
